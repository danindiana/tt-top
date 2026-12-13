use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::Local;

use super::types::{
    AerCounters, CardSnapshot, ClockTelemetry, FirmwareInfo, FleetSnapshot, HostInfo, KmdInfo,
    PcieBar, PcieInfo, ProcessInfo, SensorTelemetry, SiliconArch, compute_card_status,
    pcie_speed_to_gen_and_gbs_per_lane,
};

const SYS_CLASS_TENSTORRENT: &str = "/sys/class/tenstorrent";
const SYS_MODULE_TENSTORRENT: &str = "/sys/module/tenstorrent";

pub struct SysfsCollector {
    prev_irq_counts: HashMap<u32, (u64, Instant)>,
    uid_map: HashMap<u32, String>,
}

impl Default for SysfsCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl SysfsCollector {
    pub fn new() -> Self {
        Self {
            prev_irq_counts: HashMap::new(),
            uid_map: load_uid_map(),
        }
    }

    pub fn has_hardware() -> bool {
        let class_dir = Path::new(SYS_CLASS_TENSTORRENT);
        if let Ok(entries) = fs::read_dir(class_dir) {
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy().contains("tenstorrent") {
                    return true;
                }
            }
        }
        false
    }

    pub fn collect(&mut self) -> FleetSnapshot {
        let now = Instant::now();
        let host = read_host_info();
        let kmd = read_kmd_info();
        let irq_totals = read_proc_interrupts();
        let processes = scan_tenstorrent_processes(&self.uid_map);

        let mut pid_by_card: HashMap<u32, Vec<u32>> = HashMap::new();
        for proc_info in &processes {
            for &ord in &proc_info.card_ordinals {
                pid_by_card.entry(ord).or_default().push(proc_info.pid);
            }
        }

        let mut card_entries = discover_sysfs_cards();
        card_entries.sort_by_key(|(ord, _)| *ord);

        let mut cards = Vec::with_capacity(card_entries.len());
        for (ordinal, class_path) in card_entries {
            let attached_pids = pid_by_card.remove(&ordinal).unwrap_or_default();
            let card = self.read_card(ordinal, &class_path, &irq_totals, now, attached_pids);
            cards.push(card);
        }

        let total_power_w: f64 = cards.iter().filter_map(|c| c.sensors.power_w).sum();
        let total_power_max_w: f64 = cards.iter().filter_map(|c| c.sensors.power_max_w).sum();
        let peak_temp_c: f64 = cards
            .iter()
            .filter_map(|c| c.sensors.asic_temp_c)
            .fold(0.0_f64, f64::max);

        FleetSnapshot {
            timestamp: Local::now(),
            demo_mode: false,
            host,
            kmd,
            cards,
            processes,
            total_power_w,
            total_power_max_w,
            peak_temp_c,
        }
    }

    fn read_card(
        &mut self,
        ordinal: u32,
        class_path: &Path,
        irq_totals: &HashMap<u32, u64>,
        now: Instant,
        attached_pids: Vec<u32>,
    ) -> CardSnapshot {
        let dev_major_minor = read_trimmed(&class_path.join("dev")).unwrap_or_else(|| "N/A".into());
        let dev_path = format!("/dev/tenstorrent/{ordinal}");

        let card_type =
            read_trimmed(&class_path.join("tt_card_type")).unwrap_or_else(|| "unknown".to_string());
        let serial =
            read_trimmed(&class_path.join("tt_serial")).unwrap_or_else(|| "UNKNOWN".to_string());

        let firmware = FirmwareInfo {
            fw_bundle_ver: read_trimmed(&class_path.join("tt_fw_bundle_ver")),
            arc_fw_ver: read_trimmed(&class_path.join("tt_arc_fw_ver")),
            ttflash_ver: read_trimmed(&class_path.join("tt_ttflash_ver")),
            eth_fw_ver: read_trimmed(&class_path.join("tt_eth_fw_ver")),
            m3bl_fw_ver: read_trimmed(&class_path.join("tt_m3bl_fw_ver")),
            m3app_fw_ver: read_trimmed(&class_path.join("tt_m3app_fw_ver")),
        };

        let mut raw_sysfs_attrs = Vec::new();
        if let Ok(entries) = fs::read_dir(class_path) {
            let mut map = BTreeMap::new();
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("tt_")
                    && let Some(val) = read_trimmed(&entry.path())
                {
                    map.insert(name, val);
                }
            }
            raw_sysfs_attrs = map.into_iter().collect();
        }

        let device_dir = class_path.join("device");
        let mut pcie = read_pcie_info(&device_dir, irq_totals);

        if let Some(irq) = pcie.irq {
            let count = pcie.irq_count;
            let rate = if let Some((prev_count, prev_ts)) = self.prev_irq_counts.get(&irq) {
                let dt = now.duration_since(*prev_ts).as_secs_f64();
                if dt > 0.01 && count >= *prev_count {
                    (count - *prev_count) as f64 / dt
                } else {
                    0.0
                }
            } else {
                0.0
            };
            self.prev_irq_counts.insert(irq, (count, now));
            pcie.irq_rate_per_sec = rate;
        }

        let mut sensors = read_hwmon_sensors(&device_dir);

        let mut arch = SiliconArch::from_pci_device_id(&pcie.device_id);
        if arch == SiliconArch::Unknown
            && let Some(ref hw_name) = sensors.hwmon_name
        {
            arch = SiliconArch::from_name(hw_name);
        }
        if arch == SiliconArch::Unknown {
            arch = SiliconArch::from_name(&card_type);
        }

        let specs = arch.specs(&card_type);
        // Apply architectural nominal ceilings if KMD/hwmon (e.g. Blackhole) omits *_max files
        if sensors.asic_temp_max_c.is_none_or(|v| v <= 0.0) {
            sensors.asic_temp_max_c = Some(specs.nominal_temp_max_c);
        }
        if sensors.power_max_w.is_none_or(|v| v <= 0.0) {
            sensors.power_max_w = Some(specs.nominal_tdp_w);
        }
        if sensors.current_max_a.is_none_or(|v| v <= 0.0) {
            sensors.current_max_a = Some(specs.nominal_tdc_a);
        }
        if sensors.vcore_max_v.is_none_or(|v| v <= 0.0) {
            sensors.vcore_max_v = Some(specs.nominal_vcore_max_v);
        }

        let clocks = ClockTelemetry {
            aiclk_mhz: read_u32(&class_path.join("tt_aiclk")),
            axiclk_mhz: read_u32(&class_path.join("tt_axiclk")),
            arcclk_mhz: read_u32(&class_path.join("tt_arcclk")),
            nominal_max_aiclk_mhz: specs.nominal_max_aiclk_mhz,
        };

        let status = compute_card_status(&sensors, &pcie, &clocks, &attached_pids);

        CardSnapshot {
            ordinal,
            dev_path,
            dev_major_minor,
            card_type,
            arch,
            serial,
            clocks,
            sensors,
            firmware,
            pcie,
            status,
            attached_pids,
            raw_sysfs_attrs,
        }
    }
}

fn discover_sysfs_cards() -> Vec<(u32, PathBuf)> {
    let mut found = Vec::new();
    let class_dir = Path::new(SYS_CLASS_TENSTORRENT);
    let Ok(entries) = fs::read_dir(class_dir) else {
        return found;
    };

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some(ord) = parse_tenstorrent_ordinal(&name) {
            found.push((ord, entry.path()));
        }
    }
    found
}

pub fn parse_tenstorrent_ordinal(name: &str) -> Option<u32> {
    if let Some(rest) = name.strip_prefix("tenstorrent!") {
        return rest.parse::<u32>().ok();
    }
    if let Some(rest) = name.strip_prefix("tenstorrent") {
        let trimmed = rest.trim_start_matches(['!', '/', '_', '-']);
        return trimmed.parse::<u32>().ok();
    }
    None
}

fn read_hwmon_sensors(device_dir: &Path) -> SensorTelemetry {
    let mut sensors = SensorTelemetry::default();
    let hwmon_root = device_dir.join("hwmon");
    let Ok(entries) = fs::read_dir(&hwmon_root) else {
        return sensors;
    };

    let mut hwmon_dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("hwmon"))
        })
        .collect();
    hwmon_dirs.sort();
    let Some(hwmon_dir) = hwmon_dirs.into_iter().next() else {
        return sensors;
    };

    sensors.hwmon_path = Some(hwmon_dir.display().to_string());
    sensors.hwmon_name = read_trimmed(&hwmon_dir.join("name"));

    // Standard tt-kmd hwmon units:
    // temp1_input / temp1_max: millidegrees C -> / 1000.0
    // power1_input / power1_max: microwatts -> / 1_000_000.0
    // curr1_input / curr1_max: milliamps -> / 1000.0
    // in0_input / in0_max: millivolts -> / 1000.0
    sensors.asic_temp_c = read_f64(&hwmon_dir.join("temp1_input")).map(|v| v / 1000.0);
    sensors.asic_temp_max_c = read_f64(&hwmon_dir.join("temp1_max")).map(|v| v / 1000.0);
    sensors.power_w = read_f64(&hwmon_dir.join("power1_input")).map(|v| v / 1_000_000.0);
    sensors.power_max_w = read_f64(&hwmon_dir.join("power1_max")).map(|v| v / 1_000_000.0);
    sensors.current_a = read_f64(&hwmon_dir.join("curr1_input")).map(|v| v / 1000.0);
    sensors.current_max_a = read_f64(&hwmon_dir.join("curr1_max")).map(|v| v / 1000.0);
    sensors.vcore_v = read_f64(&hwmon_dir.join("in0_input")).map(|v| v / 1000.0);
    sensors.vcore_max_v = read_f64(&hwmon_dir.join("in0_max")).map(|v| v / 1000.0);
    sensors.fan_rpm = read_u32(&hwmon_dir.join("fan1_input"));

    // Capture any additional hwmon inputs (e.g. secondary temp/power rails on Wormhole/Blackhole)
    if let Ok(files) = fs::read_dir(&hwmon_dir) {
        let mut extras = BTreeMap::new();
        for f in files.flatten() {
            let fname = f.file_name().to_string_lossy().to_string();
            if fname.ends_with("_input")
                && !matches!(
                    fname.as_str(),
                    "temp1_input" | "power1_input" | "curr1_input" | "in0_input" | "fan1_input"
                )
                && let Some(val) = read_trimmed(&f.path())
            {
                extras.insert(fname, val);
            }
        }
        sensors.extra_sensors = extras.into_iter().collect();
    }

    sensors
}

fn read_pcie_info(device_dir: &Path, irq_totals: &HashMap<u32, u64>) -> PcieInfo {
    let bdf = fs::canonicalize(device_dir)
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| "unknown".to_string());

    let current_link_speed =
        read_trimmed(&device_dir.join("current_link_speed")).unwrap_or_default();
    let max_link_speed = read_trimmed(&device_dir.join("max_link_speed")).unwrap_or_default();
    let current_link_width = read_u32(&device_dir.join("current_link_width")).unwrap_or(0);
    let max_link_width = read_u32(&device_dir.join("max_link_width")).unwrap_or(0);

    let (current_gen, cur_lane_bw) = pcie_speed_to_gen_and_gbs_per_lane(&current_link_speed);
    let (max_gen, max_lane_bw) = pcie_speed_to_gen_and_gbs_per_lane(&max_link_speed);
    let current_bw_gbs = cur_lane_bw * current_link_width as f64;
    let max_bw_gbs = max_lane_bw * max_link_width as f64;
    let link_degraded = (current_gen > 0 && max_gen > 0 && current_gen < max_gen)
        || (current_link_width > 0 && max_link_width > 0 && current_link_width < max_link_width);

    let iommu_group = fs::read_link(device_dir.join("iommu_group"))
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()));

    let irq = read_u32(&device_dir.join("irq"));
    let irq_count = irq.and_then(|n| irq_totals.get(&n).copied()).unwrap_or(0);

    let bars = read_trimmed(&device_dir.join("resource"))
        .map(|s| parse_pci_resource_bars(&s))
        .unwrap_or_default();

    let mut aer = AerCounters::default();
    if let Some(txt) = read_raw(&device_dir.join("aer_dev_correctable")) {
        let (tot, nz) = parse_aer_counters(&txt, "TOTAL_ERR_COR");
        aer.correctable_total = tot;
        aer.correctable_nonzero = nz;
    }
    if let Some(txt) = read_raw(&device_dir.join("aer_dev_nonfatal")) {
        let (tot, nz) = parse_aer_counters(&txt, "TOTAL_ERR_NONFATAL");
        aer.nonfatal_total = tot;
        aer.nonfatal_nonzero = nz;
    }
    if let Some(txt) = read_raw(&device_dir.join("aer_dev_fatal")) {
        let (tot, nz) = parse_aer_counters(&txt, "TOTAL_ERR_FATAL");
        aer.fatal_total = tot;
        aer.fatal_nonzero = nz;
    }

    PcieInfo {
        bdf,
        vendor_id: read_trimmed(&device_dir.join("vendor")).unwrap_or_default(),
        device_id: read_trimmed(&device_dir.join("device")).unwrap_or_default(),
        subsystem_vendor: read_trimmed(&device_dir.join("subsystem_vendor")).unwrap_or_default(),
        subsystem_device: read_trimmed(&device_dir.join("subsystem_device")).unwrap_or_default(),
        revision: read_trimmed(&device_dir.join("revision")).unwrap_or_default(),
        class_code: read_trimmed(&device_dir.join("class")).unwrap_or_default(),
        current_link_speed,
        max_link_speed,
        current_link_width,
        max_link_width,
        current_gen,
        max_gen,
        current_bw_gbs,
        max_bw_gbs,
        link_degraded,
        power_state: read_trimmed(&device_dir.join("power_state")).unwrap_or_else(|| "?".into()),
        d3cold_allowed: read_trimmed(&device_dir.join("d3cold_allowed")).map(|s| s == "1"),
        numa_node: read_i32(&device_dir.join("numa_node")).unwrap_or(-1),
        local_cpulist: read_trimmed(&device_dir.join("local_cpulist")).unwrap_or_default(),
        iommu_group,
        irq,
        irq_count,
        irq_rate_per_sec: 0.0,
        dma_mask_bits: read_u32(&device_dir.join("dma_mask_bits")),
        consistent_dma_mask_bits: read_u32(&device_dir.join("consistent_dma_mask_bits")),
        reset_method: read_trimmed(&device_dir.join("reset_method")),
        bars,
        aer,
    }
}

pub fn parse_pci_resource_bars(content: &str) -> Vec<PcieBar> {
    let mut bars = Vec::new();
    for (idx, line) in content.lines().take(6).enumerate() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let start = parse_hex_u64(parts[0]).unwrap_or(0);
        let end = parse_hex_u64(parts[1]).unwrap_or(0);
        let flags = parse_hex_u64(parts[2]).unwrap_or(0);
        if (start == 0 && end == 0) || end < start {
            continue;
        }
        let size_bytes = end.saturating_sub(start).saturating_add(1);
        // Linux IORESOURCE flags: IO=0x100, MEM=0x200, PREFETCH=0x2000, MEM_64=0x100000
        let is_io = (flags & 0x100) != 0;
        let is_prefetchable = (flags & 0x2000) != 0;
        let is_64bit = (flags & 0x100000) != 0;
        bars.push(PcieBar {
            index: idx,
            start,
            end,
            size_bytes,
            flags,
            is_64bit,
            is_prefetchable,
            is_io,
        });
    }
    bars
}

pub fn parse_aer_counters(content: &str, total_key: &str) -> (u64, Vec<(String, u64)>) {
    let mut total = 0u64;
    let mut nonzero = Vec::new();
    let mut found_total = false;

    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let Some(val_str) = parts.next() else {
            continue;
        };
        let Ok(val) = val_str.parse::<u64>() else {
            continue;
        };

        if key == total_key {
            total = val;
            found_total = true;
        } else if val > 0 {
            nonzero.push((key.to_string(), val));
        }
    }

    if !found_total {
        total = nonzero.iter().map(|(_, v)| *v).sum();
    }
    (total, nonzero)
}

fn read_proc_interrupts() -> HashMap<u32, u64> {
    let mut map = HashMap::new();
    let Ok(content) = fs::read_to_string("/proc/interrupts") else {
        return map;
    };
    for line in content.lines().skip(1) {
        let Some((irq_part, rest)) = line.split_once(':') else {
            continue;
        };
        let Ok(irq_num) = irq_part.trim().parse::<u32>() else {
            continue;
        };
        let mut sum = 0u64;
        for tok in rest.split_whitespace() {
            if let Ok(n) = tok.parse::<u64>() {
                sum += n;
            } else {
                break;
            }
        }
        map.insert(irq_num, sum);
    }
    map
}

fn read_kmd_info() -> KmdInfo {
    let root = Path::new(SYS_MODULE_TENSTORRENT);
    if !root.exists() {
        return KmdInfo::default();
    }

    let mut parameters = Vec::new();
    if let Ok(entries) = fs::read_dir(root.join("parameters")) {
        let mut map = BTreeMap::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(val) = read_trimmed(&entry.path()) {
                map.insert(name, val);
            }
        }
        parameters = map.into_iter().collect();
    }

    KmdInfo {
        loaded: true,
        version: read_trimmed(&root.join("version")).unwrap_or_else(|| "unknown".into()),
        initstate: read_trimmed(&root.join("initstate")).unwrap_or_else(|| "unknown".into()),
        refcnt: read_i32(&root.join("refcnt")).unwrap_or(0) as i64,
        coresize_bytes: read_u64(&root.join("coresize")).unwrap_or(0),
        srcversion: read_trimmed(&root.join("srcversion")).unwrap_or_default(),
        taint: read_trimmed(&root.join("taint")).unwrap_or_default(),
        parameters,
    }
}

fn scan_tenstorrent_processes(uid_map: &HashMap<u32, String>) -> Vec<ProcessInfo> {
    let mut procs = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return procs;
    };

    for entry in entries.flatten() {
        let fname = entry.file_name().to_string_lossy().to_string();
        let Ok(pid) = fname.parse::<u32>() else {
            continue;
        };
        let proc_dir = entry.path();
        let fd_dir = proc_dir.join("fd");
        let Ok(fds) = fs::read_dir(&fd_dir) else {
            continue;
        };

        let mut card_ordinals = Vec::new();
        let mut fd_count = 0usize;
        for fd_entry in fds.flatten() {
            if let Ok(target) = fs::read_link(fd_entry.path()) {
                let target_str = target.to_string_lossy();
                if let Some(rest) = target_str.strip_prefix("/dev/tenstorrent/")
                    && let Ok(ord) = rest.trim_end_matches(" (deleted)").trim().parse::<u32>()
                {
                    fd_count += 1;
                    if !card_ordinals.contains(&ord) {
                        card_ordinals.push(ord);
                    }
                }
            }
        }

        if card_ordinals.is_empty() {
            continue;
        }
        card_ordinals.sort_unstable();

        let comm =
            sanitize_display(&read_trimmed(&proc_dir.join("comm")).unwrap_or_else(|| "?".into()));
        let cmdline = fs::read(proc_dir.join("cmdline"))
            .ok()
            .map(|bytes| {
                bytes
                    .split(|&b| b == 0)
                    .filter(|s| !s.is_empty())
                    .map(|s| sanitize_display(&String::from_utf8_lossy(s)))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| comm.clone());

        let (uid, state, threads, rss_kb, vmsize_kb) =
            parse_proc_status(&read_raw(&proc_dir.join("status")).unwrap_or_default());
        let cpu_time_secs =
            parse_proc_stat_cpu_secs(&read_raw(&proc_dir.join("stat")).unwrap_or_default());
        let user = uid_map
            .get(&uid)
            .cloned()
            .unwrap_or_else(|| uid.to_string());

        procs.push(ProcessInfo {
            pid,
            uid,
            user,
            comm,
            cmdline,
            state,
            threads,
            rss_kb,
            vmsize_kb,
            cpu_time_secs,
            card_ordinals,
            fd_count,
        });
    }

    procs.sort_by_key(|p| p.pid);
    procs
}

fn parse_proc_status(content: &str) -> (u32, String, u32, u64, u64) {
    let mut uid = 0u32;
    let mut state = "?".to_string();
    let mut threads = 1u32;
    let mut rss_kb = 0u64;
    let mut vmsize_kb = 0u64;

    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            uid = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("State:") {
            state = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("Threads:") {
            threads = rest.trim().parse().unwrap_or(1);
        } else if let Some(rest) = line.strip_prefix("VmRSS:") {
            rss_kb = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("VmSize:") {
            vmsize_kb = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        }
    }

    (uid, state, threads, rss_kb, vmsize_kb)
}

fn parse_proc_stat_cpu_secs(content: &str) -> f64 {
    // Format: pid (comm) state ppid ... utime(14) stime(15)
    let Some(close_paren) = content.rfind(')') else {
        return 0.0;
    };
    let after = &content[close_paren + 1..];
    let fields: Vec<&str> = after.split_whitespace().collect();
    // fields[0] is field 3 (state), so field 14 (utime) is index 11, field 15 (stime) is index 12
    if fields.len() > 12 {
        let utime = fields[11].parse::<u64>().unwrap_or(0);
        let stime = fields[12].parse::<u64>().unwrap_or(0);
        utime.saturating_add(stime) as f64 / 100.0
    } else {
        0.0
    }
}

fn read_host_info() -> HostInfo {
    let hostname = read_trimmed(Path::new("/proc/sys/kernel/hostname"))
        .or_else(|| read_trimmed(Path::new("/etc/hostname")))
        .map(|s| sanitize_display(&s))
        .unwrap_or_else(|| "localhost".into());

    let kernel =
        read_trimmed(Path::new("/proc/sys/kernel/osrelease")).unwrap_or_else(|| "linux".into());

    let uptime_secs = read_raw(Path::new("/proc/uptime"))
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0);

    let load_avg = read_raw(Path::new("/proc/loadavg"))
        .map(|s| {
            let parts: Vec<f64> = s
                .split_whitespace()
                .take(3)
                .filter_map(|p| p.parse().ok())
                .collect();
            if parts.len() == 3 {
                (parts[0], parts[1], parts[2])
            } else {
                (0.0, 0.0, 0.0)
            }
        })
        .unwrap_or((0.0, 0.0, 0.0));

    let (mem_total_mb, mem_used_mb) = read_raw(Path::new("/proc/meminfo"))
        .map(|s| {
            let mut total_kb = 0u64;
            let mut avail_kb = 0u64;
            for line in s.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    total_kb = rest
                        .split_whitespace()
                        .next()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                    avail_kb = rest
                        .split_whitespace()
                        .next()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                }
            }
            let used_kb = total_kb.saturating_sub(avail_kb);
            (total_kb / 1024, used_kb / 1024)
        })
        .unwrap_or((0, 0));

    let cpu_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    HostInfo {
        hostname,
        kernel,
        uptime_secs,
        load_avg,
        mem_total_mb,
        mem_used_mb,
        cpu_count,
    }
}

fn load_uid_map() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    let Ok(content) = fs::read_to_string("/etc/passwd") else {
        return map;
    };
    for line in content.lines() {
        let parts: Vec<&str> = line.split(':').collect();
        if parts.len() >= 3
            && let Ok(uid) = parts[2].parse::<u32>()
        {
            map.insert(uid, parts[0].to_string());
        }
    }
    map
}

fn read_raw(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_u32(path: &Path) -> Option<u32> {
    read_trimmed(path)?.parse::<u32>().ok()
}

fn read_i32(path: &Path) -> Option<i32> {
    read_trimmed(path)?.parse::<i32>().ok()
}

fn read_u64(path: &Path) -> Option<u64> {
    read_trimmed(path)?.parse::<u64>().ok()
}

fn read_f64(path: &Path) -> Option<f64> {
    read_trimmed(path)?
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn parse_hex_u64(s: &str) -> Option<u64> {
    let stripped = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    u64::from_str_radix(stripped, 16).ok()
}

pub fn sanitize_display(input: &str) -> String {
    input
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .trim()
        .to_string()
}
