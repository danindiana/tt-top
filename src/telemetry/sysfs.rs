use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::Local;

use super::CollectorOptions;
use super::bar0::probe_grayskull_bar0_readonly;
use super::firmware::{discover_damned_fw_stack, scan_damned_hw_locks};
use super::live_fw::read_damned_live_metrics;
use super::types::{
    AerCounters, Arc2ProbeStatus, Arc2SupervisorState, CardSnapshot, ClockTelemetry,
    DamnedFwStackInfo, FirmwareInfo, FleetSnapshot, GrayskullHarvestMap, HostInfo, HostSensor,
    KmdInfo, ListeningSocket, NetInterfaceInfo, NetworkTelemetry, PcieBar, PcieHop, PcieInfo,
    ProcessInfo, RuntimeStack, SensorTelemetry, SiliconArch, SimplexBoardProfile, SimplexSource,
    SimplexStatus, SimplexVetoFlags, arc2_eval_simplex_step, compute_card_status,
    pcie_speed_to_gen_and_gbs_per_lane,
};

const SYS_CLASS_TENSTORRENT: &str = "/sys/class/tenstorrent";
const SYS_MODULE_TENSTORRENT: &str = "/sys/module/tenstorrent";

#[derive(Clone, Copy)]
struct CpuSample {
    total: u64,
    idle: u64,
}

#[derive(Clone, Copy)]
struct NetSample {
    rx_bytes: u64,
    tx_bytes: u64,
    rx_pkts: u64,
    tx_pkts: u64,
    ts: Instant,
}

#[derive(Clone, Copy)]
struct DiskSample {
    read_sectors: u64,
    write_sectors: u64,
    ts: Instant,
}

pub struct SysfsCollector {
    options: CollectorOptions,
    prev_irq_counts: HashMap<u32, (u64, Instant)>,
    prev_cpu_total: Option<CpuSample>,
    prev_per_cpu: Vec<CpuSample>,
    prev_net: HashMap<String, NetSample>,
    prev_disk: Option<DiskSample>,
    prev_simplex_flags: HashMap<u32, (u32, u32)>,
    cached_harvesting: HashMap<u32, GrayskullHarvestMap>,
    cached_arc2: HashMap<u32, (Instant, Arc2SupervisorState)>,
    damned_fw_cache: Option<(Instant, DamnedFwStackInfo)>,
    uid_map: HashMap<u32, String>,
}

impl Default for SysfsCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl SysfsCollector {
    pub fn new() -> Self {
        Self::with_options(CollectorOptions::default())
    }

    pub fn with_options(options: CollectorOptions) -> Self {
        Self {
            options,
            prev_irq_counts: HashMap::new(),
            prev_cpu_total: None,
            prev_per_cpu: Vec::new(),
            prev_net: HashMap::new(),
            prev_disk: None,
            prev_simplex_flags: HashMap::new(),
            cached_harvesting: HashMap::new(),
            cached_arc2: HashMap::new(),
            damned_fw_cache: None,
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
        let mut host = read_host_info();
        let (cpu_pct, per_cpu) = self.sample_cpu_utilization();
        host.cpu_util_pct = cpu_pct;
        host.per_cpu_util = per_cpu;
        let (disk_r, disk_w) = self.sample_disk_io(now);
        host.disk_read_mbs = disk_r;
        host.disk_write_mbs = disk_w;
        host.chassis_sensors = read_host_chassis_sensors();

        let kmd = read_kmd_info();
        let irq_totals = read_proc_interrupts();
        let (processes, socket_owners) = scan_tenstorrent_processes(&self.uid_map);
        let network = self.collect_network(now, &socket_owners);

        // Build map of upstream PCIe bridges -> NIC names for bottleneck attribution
        let nic_paths = collect_nic_pci_paths(&network.interfaces);

        let mut pid_by_card: HashMap<u32, Vec<u32>> = HashMap::new();
        for proc_info in &processes {
            for &ord in &proc_info.card_ordinals {
                pid_by_card.entry(ord).or_default().push(proc_info.pid);
            }
        }

        let mut card_entries = discover_sysfs_cards();
        card_entries.sort_by_key(|(ord, _)| *ord);

        let ordinals: Vec<u32> = card_entries.iter().map(|(ord, _)| *ord).collect();
        let flock_state = scan_damned_hw_locks(&ordinals);

        // Refresh on-disk damned-fw stack metadata at most once every 5 seconds
        let damned_fw = match &self.damned_fw_cache {
            Some((ts, info)) if now.duration_since(*ts).as_secs() < 5 => info.clone(),
            _ => {
                let info = discover_damned_fw_stack(self.options.fw_dir.as_deref());
                self.damned_fw_cache = Some((now, info.clone()));
                info
            }
        };

        let mut cards = Vec::with_capacity(card_entries.len());
        for (ordinal, class_path) in card_entries {
            let attached_pids = pid_by_card.remove(&ordinal).unwrap_or_default();
            let flock_entry = flock_state.get(&ordinal).copied();
            let flock_file_present = flock_entry.is_some();
            let flock_holder_pid = flock_entry.flatten();
            let card = self.read_card(
                ordinal,
                &class_path,
                &irq_totals,
                &nic_paths,
                now,
                attached_pids,
                flock_file_present,
                flock_holder_pid,
            );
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
            bar0_probe_enabled: self.options.bar0_probe,
            host,
            network,
            kmd,
            damned_fw,
            cards,
            processes,
            total_power_w,
            total_power_max_w,
            peak_temp_c,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn read_card(
        &mut self,
        ordinal: u32,
        class_path: &Path,
        irq_totals: &HashMap<u32, u64>,
        nic_paths: &[(String, String)],
        now: Instant,
        attached_pids: Vec<u32>,
        flock_file_present: bool,
        flock_holder_pid: Option<u32>,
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
        let mut pcie = read_pcie_info(&device_dir, irq_totals, nic_paths);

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

        // Optional, strictly read-only BAR0 CSM probe (Grayskull only; disabled by default).
        // Rate-limited to once every 2s per card so high-Hz UI polling (up to 20Hz) avoids
        // repeated /dev/tenstorrent/N open/release transitions.
        let (harvesting, arc2) = if self.options.bar0_probe {
            if arch == SiliconArch::Grayskull {
                let busy = !attached_pids.is_empty() || flock_holder_pid.is_some();
                if busy {
                    (
                        self.cached_harvesting.get(&ordinal).cloned(),
                        Arc2SupervisorState {
                            probe_status: Arc2ProbeStatus::SkippedBusy,
                            ..Default::default()
                        },
                    )
                } else {
                    let cached_fresh = self
                        .cached_arc2
                        .get(&ordinal)
                        .filter(|(ts, _)| now.duration_since(*ts).as_secs() < 2)
                        .map(|(_, st)| st.clone());
                    if let Some(st) = cached_fresh {
                        (self.cached_harvesting.get(&ordinal).cloned(), st)
                    } else {
                        let res = probe_grayskull_bar0_readonly(ordinal, false, false);
                        if let Some(ref h) = res.harvesting {
                            self.cached_harvesting.insert(ordinal, h.clone());
                        }
                        self.cached_arc2.insert(ordinal, (now, res.arc2.clone()));
                        (
                            res.harvesting
                                .or_else(|| self.cached_harvesting.get(&ordinal).cloned()),
                            res.arc2,
                        )
                    }
                }
            } else {
                (
                    None,
                    Arc2SupervisorState {
                        probe_status: Arc2ProbeStatus::Unsupported,
                        ..Default::default()
                    },
                )
            }
        } else {
            (
                self.cached_harvesting.get(&ordinal).cloned(),
                Arc2SupervisorState {
                    probe_status: if arch == SiliconArch::Grayskull {
                        Arc2ProbeStatus::Disabled
                    } else {
                        Arc2ProbeStatus::Unsupported
                    },
                    ..Default::default()
                },
            )
        };

        // Evaluate hysteresis-latched Simplex thermal/power guardrail (ARC2 HW when active,
        // otherwise exact bit-equivalent passive emulator matching `damned_arc2_supervisor.c`).
        let profile = SimplexBoardProfile::from_card(arch, &card_type);
        let simplex = if arc2.active {
            SimplexStatus {
                profile: if arc2.board_profile != SimplexBoardProfile::Generic {
                    arc2.board_profile
                } else {
                    profile
                },
                source: SimplexSource::Arc2Hardware,
                temp_soft_limit_c: if arc2.temp_soft_limit_c > 0 {
                    arc2.temp_soft_limit_c
                } else {
                    specs.simplex_temp_warn_c
                },
                temp_hard_limit_c: if arc2.temp_hard_limit_c > 0 {
                    arc2.temp_hard_limit_c
                } else {
                    specs.simplex_temp_crit_c
                },
                power_soft_limit_w: if arc2.power_soft_limit_w > 0 {
                    arc2.power_soft_limit_w
                } else {
                    specs.simplex_power_cap_w
                },
                veto_flags: arc2.veto_flags,
                veto_events_total: arc2.veto_events_total,
            }
        } else {
            let temp_c = sensors
                .asic_temp_c
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
                .clamp(0.0, 4000.0);
            let raw_temp_q4 = ((temp_c * 16.0).round() as u32).min(0xFFFF);
            let power_w = sensors
                .power_w
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
                .clamp(0.0, 100_000.0)
                .round() as u32;
            let (prev_flags, prev_events) = self
                .prev_simplex_flags
                .get(&ordinal)
                .copied()
                .unwrap_or((0, 0));
            let next_flags = arc2_eval_simplex_step(
                raw_temp_q4,
                power_w,
                specs.simplex_temp_warn_c,
                specs.simplex_temp_crit_c,
                specs.simplex_power_cap_w,
                prev_flags,
            );
            let next_events =
                if next_flags != SimplexVetoFlags::NONE && prev_flags == SimplexVetoFlags::NONE {
                    prev_events.saturating_add(1)
                } else {
                    prev_events
                };
            self.prev_simplex_flags
                .insert(ordinal, (next_flags, next_events));
            SimplexStatus {
                profile,
                source: SimplexSource::PassiveGuard,
                temp_soft_limit_c: specs.simplex_temp_warn_c,
                temp_hard_limit_c: specs.simplex_temp_crit_c,
                power_soft_limit_w: specs.simplex_power_cap_w,
                veto_flags: SimplexVetoFlags::from_bits(next_flags),
                veto_events_total: next_events,
            }
        };

        let status = compute_card_status(&sensors, &pcie, &clocks, &attached_pids);
        let live_fw = read_damned_live_metrics(ordinal, self.options.watch_metrics.as_deref());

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
            harvesting,
            arc2,
            simplex,
            live_fw,
            flock_file_present,
            flock_holder_pid,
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

fn read_pcie_info(
    device_dir: &Path,
    irq_totals: &HashMap<u32, u64>,
    nic_paths: &[(String, String)],
) -> PcieInfo {
    let canonical = fs::canonicalize(device_dir).ok();
    let bdf = canonical
        .as_deref()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| "unknown".to_string());
    let topology_hops = canonical
        .as_deref()
        .map(|p| read_pcie_topology_hops(p, nic_paths))
        .unwrap_or_default();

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
        topology_hops,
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

    let version = read_trimmed(&root.join("version")).unwrap_or_else(|| "unknown".into());
    let p2p_dmabuf_capable = version.to_ascii_lowercase().contains("p2p");
    let active_overrides = detect_kmd_active_overrides(&parameters);

    KmdInfo {
        loaded: true,
        version,
        initstate: read_trimmed(&root.join("initstate")).unwrap_or_else(|| "unknown".into()),
        refcnt: read_i32(&root.join("refcnt")).unwrap_or(0) as i64,
        coresize_bytes: read_u64(&root.join("coresize")).unwrap_or(0),
        srcversion: read_trimmed(&root.join("srcversion")).unwrap_or_default(),
        taint: read_trimmed(&root.join("taint")).unwrap_or_default(),
        p2p_dmabuf_capable,
        active_overrides,
        parameters,
    }
}

/// Identifies non-default firmware/clock/harvesting override parameters in `tt-kmd`.
pub fn detect_kmd_active_overrides(parameters: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (k, v) in parameters {
        let is_active = match k.as_str() {
            "arc_fw_override" | "watchdog_fw_override" | "smbus_fw_override" | "ddr_test_mode" => {
                v == "Y" || v == "1"
            }
            "aiclk_fmax_override"
            | "axiclk_override"
            | "ddr_frequency_override"
            | "arc_fw_feat_dis_override" => v != "0" && !v.is_empty(),
            "tensix_harvest_override" => v != "4294967295" && v != "0xffffffff" && !v.is_empty(),
            "aiclk_ppm_en" | "watchdog_fw_en" | "smbus_fw_en" | "ddr_train_en" => {
                v == "N" || v == "0"
            }
            _ => false,
        };
        if is_active {
            out.push((k.clone(), v.clone()));
        }
    }
    out
}

type SocketOwnerMap = HashMap<u64, (u32, String, bool)>;

fn scan_tenstorrent_processes(
    uid_map: &HashMap<u32, String>,
) -> (Vec<ProcessInfo>, SocketOwnerMap) {
    let mut procs = Vec::new();
    let mut socket_owners: SocketOwnerMap = HashMap::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return (procs, socket_owners);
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
        let mut watcher_files = Vec::new();
        let mut fw_artifacts = Vec::new();
        let mut proc_socket_inodes = Vec::new();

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
                } else if let Some(rest) = target_str
                    .strip_prefix("socket:[")
                    .and_then(|s| s.strip_suffix(']'))
                    && let Ok(inode) = rest.parse::<u64>()
                {
                    proc_socket_inodes.push(inode);
                } else if target_str.contains("tt_damned_hw")
                    || target_str.contains("damned_brisc")
                    || target_str.contains("damned_ncrisc")
                    || target_str.contains("damned_arc2")
                    || target_str.contains("libdamned_fw")
                {
                    let clean = sanitize_display(&target_str);
                    if !clean.is_empty() && !fw_artifacts.contains(&clean) && fw_artifacts.len() < 4
                    {
                        fw_artifacts.push(clean);
                    }
                } else if target_str.contains("watcher")
                    || target_str.contains("tt-metal")
                    || target_str.contains("tt_metal")
                {
                    let clean = sanitize_display(&target_str);
                    if !clean.is_empty()
                        && !watcher_files.contains(&clean)
                        && watcher_files.len() < 4
                    {
                        watcher_files.push(clean);
                    }
                }
            }
        }

        let is_tt = !card_ordinals.is_empty();
        if !proc_socket_inodes.is_empty() {
            let comm = sanitize_display(
                &read_trimmed(&proc_dir.join("comm")).unwrap_or_else(|| "?".into()),
            );
            for inode in proc_socket_inodes {
                socket_owners.insert(inode, (pid, comm.clone(), is_tt));
            }
        }

        if !is_tt {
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
        let runtime_stack = classify_runtime_stack(&comm, &cmdline, &watcher_files, &fw_artifacts);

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
            runtime_stack,
            watcher_files,
            fw_artifacts,
        });
    }

    procs.sort_by_key(|p| p.pid);
    (procs, socket_owners)
}

pub fn classify_runtime_stack(
    comm: &str,
    cmdline: &str,
    watcher_files: &[String],
    fw_artifacts: &[String],
) -> RuntimeStack {
    let lower_cmd = cmdline.to_ascii_lowercase();
    let lower_comm = comm.to_ascii_lowercase();
    if !fw_artifacts.is_empty()
        || lower_comm.contains("damned")
        || lower_cmd.contains("damned-loader")
        || lower_cmd.contains("damned_fw")
        || lower_cmd.contains("damned-fw")
        || lower_cmd.contains("tt-damned")
        || lower_cmd.contains("native-fw")
    {
        RuntimeStack::DamnedFwNative
    } else if !watcher_files.is_empty()
        || lower_cmd.contains("tt_metal")
        || lower_cmd.contains("tt-metal")
        || lower_cmd.contains("ttnn")
        || lower_cmd.contains("vllm-tt")
        || lower_comm.contains("ttnn")
    {
        RuntimeStack::TtMetal
    } else if lower_comm.contains("tt-smi")
        || lower_comm.contains("tt-flash")
        || lower_cmd.contains("tt_smi")
        || lower_cmd.contains("luwen")
    {
        RuntimeStack::TtSmiUmd
    } else {
        RuntimeStack::Custom
    }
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

    let (mem_total_mb, mem_used_mb, swap_total_mb, swap_used_mb) =
        read_raw(Path::new("/proc/meminfo"))
            .map(|s| {
                let mut total_kb = 0u64;
                let mut avail_kb = 0u64;
                let mut swap_total_kb = 0u64;
                let mut swap_free_kb = 0u64;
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
                    } else if let Some(rest) = line.strip_prefix("SwapTotal:") {
                        swap_total_kb = rest
                            .split_whitespace()
                            .next()
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0);
                    } else if let Some(rest) = line.strip_prefix("SwapFree:") {
                        swap_free_kb = rest
                            .split_whitespace()
                            .next()
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0);
                    }
                }
                let used_kb = total_kb.saturating_sub(avail_kb);
                let swap_used_kb = swap_total_kb.saturating_sub(swap_free_kb);
                (
                    total_kb / 1024,
                    used_kb / 1024,
                    swap_total_kb / 1024,
                    swap_used_kb / 1024,
                )
            })
            .unwrap_or((0, 0, 0, 0));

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
        swap_total_mb,
        swap_used_mb,
        cpu_count,
        cpu_util_pct: 0.0,
        per_cpu_util: Vec::new(),
        disk_read_mbs: 0.0,
        disk_write_mbs: 0.0,
        chassis_sensors: Vec::new(),
    }
}

impl SysfsCollector {
    fn sample_cpu_utilization(&mut self) -> (f64, Vec<f64>) {
        let Some(content) = read_raw(Path::new("/proc/stat")) else {
            return (0.0, Vec::new());
        };
        let mut cur_total: Option<CpuSample> = None;
        let mut cur_cores: Vec<CpuSample> = Vec::new();

        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("cpu ") {
                cur_total = parse_cpu_sample(rest);
            } else if line.starts_with("cpu") {
                if let Some((_, rest)) = line.split_once(char::is_whitespace)
                    && let Some(sample) = parse_cpu_sample(rest)
                {
                    cur_cores.push(sample);
                }
            } else {
                break;
            }
        }

        let total_pct = match (self.prev_cpu_total, cur_total) {
            (Some(prev), Some(cur)) => cpu_delta_pct(prev, cur),
            _ => 0.0,
        };
        self.prev_cpu_total = cur_total;

        let per_core: Vec<f64> = cur_cores
            .iter()
            .enumerate()
            .map(|(i, &cur)| {
                self.prev_per_cpu
                    .get(i)
                    .map(|&prev| cpu_delta_pct(prev, cur))
                    .unwrap_or(0.0)
            })
            .collect();
        self.prev_per_cpu = cur_cores;

        (total_pct, per_core)
    }

    fn sample_disk_io(&mut self, now: Instant) -> (f64, f64) {
        let Some(content) = read_raw(Path::new("/proc/diskstats")) else {
            return (0.0, 0.0);
        };
        let mut read_sectors = 0u64;
        let mut write_sectors = 0u64;

        for line in content.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 10 {
                continue;
            }
            let dev = parts[2];
            // Count whole block devices (nvme*n*, sd*, vd*) and skip partitions/loops
            let is_whole_nvme = dev.starts_with("nvme") && !dev.contains('p');
            let is_whole_sd = (dev.starts_with("sd") || dev.starts_with("vd"))
                && !dev.chars().last().is_some_and(|c| c.is_ascii_digit());
            if !(is_whole_nvme || is_whole_sd) {
                continue;
            }
            read_sectors = read_sectors.saturating_add(parts[5].parse::<u64>().unwrap_or(0));
            write_sectors = write_sectors.saturating_add(parts[9].parse::<u64>().unwrap_or(0));
        }

        let (r_mbs, w_mbs) = if let Some(prev) = self.prev_disk {
            let dt = now.duration_since(prev.ts).as_secs_f64();
            if dt > 0.02 {
                let dr = read_sectors.saturating_sub(prev.read_sectors) as f64 * 512.0;
                let dw = write_sectors.saturating_sub(prev.write_sectors) as f64 * 512.0;
                (dr / dt / (1024.0 * 1024.0), dw / dt / (1024.0 * 1024.0))
            } else {
                (0.0, 0.0)
            }
        } else {
            (0.0, 0.0)
        };

        self.prev_disk = Some(DiskSample {
            read_sectors,
            write_sectors,
            ts: now,
        });
        (r_mbs, w_mbs)
    }

    fn collect_network(
        &mut self,
        now: Instant,
        socket_owners: &SocketOwnerMap,
    ) -> NetworkTelemetry {
        let mut interfaces = Vec::new();
        let net_root = Path::new("/sys/class/net");
        if let Ok(entries) = fs::read_dir(net_root) {
            let mut names: Vec<(String, PathBuf)> = entries
                .flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
                .collect();
            names.sort_by(|a, b| a.0.cmp(&b.0));

            for (name, path) in names {
                let is_loopback = name == "lo";
                let operstate =
                    read_trimmed(&path.join("operstate")).unwrap_or_else(|| "unknown".into());
                let speed_mbps = read_i32(&path.join("speed"))
                    .filter(|&v| v > 0)
                    .map(|v| v as u32);
                let mac_addr = read_trimmed(&path.join("address")).unwrap_or_else(|| "—".into());
                let pcie_bdf = fs::canonicalize(path.join("device"))
                    .ok()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()));
                let is_virtual = pcie_bdf.is_none();

                let stats = path.join("statistics");
                let rx_bytes_total = read_u64(&stats.join("rx_bytes")).unwrap_or(0);
                let tx_bytes_total = read_u64(&stats.join("tx_bytes")).unwrap_or(0);
                let rx_pkts = read_u64(&stats.join("rx_packets")).unwrap_or(0);
                let tx_pkts = read_u64(&stats.join("tx_packets")).unwrap_or(0);
                let rx_errors = read_u64(&stats.join("rx_errors")).unwrap_or(0);
                let tx_errors = read_u64(&stats.join("tx_errors")).unwrap_or(0);
                let rx_drops = read_u64(&stats.join("rx_dropped")).unwrap_or(0);
                let tx_drops = read_u64(&stats.join("tx_dropped")).unwrap_or(0);

                let (rx_bps, tx_bps, rx_pps, tx_pps) = if let Some(prev) = self.prev_net.get(&name)
                {
                    let dt = now.duration_since(prev.ts).as_secs_f64();
                    if dt > 0.02 {
                        (
                            rx_bytes_total.saturating_sub(prev.rx_bytes) as f64 / dt,
                            tx_bytes_total.saturating_sub(prev.tx_bytes) as f64 / dt,
                            rx_pkts.saturating_sub(prev.rx_pkts) as f64 / dt,
                            tx_pkts.saturating_sub(prev.tx_pkts) as f64 / dt,
                        )
                    } else {
                        (0.0, 0.0, 0.0, 0.0)
                    }
                } else {
                    (0.0, 0.0, 0.0, 0.0)
                };

                self.prev_net.insert(
                    name.clone(),
                    NetSample {
                        rx_bytes: rx_bytes_total,
                        tx_bytes: tx_bytes_total,
                        rx_pkts,
                        tx_pkts,
                        ts: now,
                    },
                );

                interfaces.push(NetInterfaceInfo {
                    name,
                    operstate,
                    speed_mbps,
                    mac_addr,
                    pcie_bdf,
                    is_loopback,
                    is_virtual,
                    rx_bytes_total,
                    tx_bytes_total,
                    rx_bytes_per_sec: rx_bps,
                    tx_bytes_per_sec: tx_bps,
                    rx_packets_per_sec: rx_pps,
                    tx_packets_per_sec: tx_pps,
                    rx_errors,
                    tx_errors,
                    rx_drops,
                    tx_drops,
                });
            }
        }

        // Sort physical UP interfaces first
        interfaces.sort_by(|a, b| {
            let rank = |n: &NetInterfaceInfo| -> u8 {
                if !n.is_loopback && !n.is_virtual && n.operstate == "up" {
                    0
                } else if !n.is_loopback && !n.is_virtual {
                    1
                } else if !n.is_loopback {
                    2
                } else {
                    3
                }
            };
            rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name))
        });

        let total_rx_bytes_per_sec: f64 = interfaces
            .iter()
            .filter(|i| !i.is_loopback)
            .map(|i| i.rx_bytes_per_sec)
            .sum();
        let total_tx_bytes_per_sec: f64 = interfaces
            .iter()
            .filter(|i| !i.is_loopback)
            .map(|i| i.tx_bytes_per_sec)
            .sum();

        let mut listening_sockets = Vec::new();
        if let Some(txt) = read_raw(Path::new("/proc/net/tcp")) {
            listening_sockets.extend(parse_proc_net_tcp(&txt, "tcp", socket_owners));
        }
        if let Some(txt) = read_raw(Path::new("/proc/net/tcp6")) {
            listening_sockets.extend(parse_proc_net_tcp(&txt, "tcp6", socket_owners));
        }
        listening_sockets.sort_by(|a, b| {
            b.is_tt_process
                .cmp(&a.is_tt_process)
                .then_with(|| a.port.cmp(&b.port))
        });

        NetworkTelemetry {
            interfaces,
            listening_sockets,
            total_rx_bytes_per_sec,
            total_tx_bytes_per_sec,
        }
    }
}

fn parse_cpu_sample(rest: &str) -> Option<CpuSample> {
    let vals: Vec<u64> = rest
        .split_whitespace()
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if vals.len() < 4 {
        return None;
    }
    let total: u64 = vals.iter().copied().sum();
    let idle = vals[3].saturating_add(vals.get(4).copied().unwrap_or(0));
    Some(CpuSample { total, idle })
}

fn cpu_delta_pct(prev: CpuSample, cur: CpuSample) -> f64 {
    let dt = cur.total.saturating_sub(prev.total);
    let di = cur.idle.saturating_sub(prev.idle);
    if dt == 0 {
        0.0
    } else {
        ((dt.saturating_sub(di)) as f64 / dt as f64 * 100.0).clamp(0.0, 100.0)
    }
}

fn read_host_chassis_sensors() -> Vec<HostSensor> {
    let mut sensors = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/hwmon") else {
        return sensors;
    };
    let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    dirs.sort();

    for dir in dirs {
        let chip = read_trimmed(&dir.join("name")).unwrap_or_default();
        let lower = chip.to_ascii_lowercase();
        if chip.is_empty()
            || lower.contains("grayskull")
            || lower.contains("wormhole")
            || lower.contains("blackhole")
        {
            continue;
        }
        // Take first readable temperature input (temp1_input..temp3_input)
        for idx in 1..=3 {
            let input_path = dir.join(format!("temp{idx}_input"));
            if let Some(millic) = read_f64(&input_path) {
                let temp_c = millic / 1000.0;
                if (-20.0..=150.0).contains(&temp_c) {
                    let label = read_trimmed(&dir.join(format!("temp{idx}_label")))
                        .unwrap_or_else(|| format!("temp{idx}"));
                    sensors.push(HostSensor {
                        chip: sanitize_display(&chip),
                        label: sanitize_display(&label),
                        temp_c,
                    });
                    break;
                }
            }
        }
    }
    sensors
}

fn collect_nic_pci_paths(ifaces: &[NetInterfaceInfo]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for nic in ifaces {
        if nic.is_virtual || nic.is_loopback {
            continue;
        }
        let dev_path = Path::new("/sys/class/net").join(&nic.name).join("device");
        if let Ok(canon) = fs::canonicalize(dev_path) {
            out.push((nic.name.clone(), canon.to_string_lossy().to_string()));
        }
    }
    out
}

fn read_pcie_topology_hops(canonical_dev: &Path, nic_paths: &[(String, String)]) -> Vec<PcieHop> {
    let mut hops = Vec::new();
    let mut cur = PathBuf::new();

    for comp in canonical_dev.components() {
        cur.push(comp);
        let name = comp.as_os_str().to_string_lossy().to_string();
        if is_pci_bdf(&name) {
            let speed = read_trimmed(&cur.join("current_link_speed")).unwrap_or_default();
            let width = read_u32(&cur.join("current_link_width")).unwrap_or(0);
            let (pcie_gen, _) = pcie_speed_to_gen_and_gbs_per_lane(&speed);
            let is_endpoint = cur == canonical_dev;
            let mut shared_devices = Vec::new();
            if !is_endpoint {
                let hop_str = cur.to_string_lossy();
                for (nic_name, nic_canon) in nic_paths {
                    if nic_canon.starts_with(hop_str.as_ref()) && !shared_devices.contains(nic_name)
                    {
                        shared_devices.push(nic_name.clone());
                    }
                }
            }
            hops.push(PcieHop {
                bdf: name,
                current_speed: speed,
                current_width: width,
                current_gen: pcie_gen,
                is_endpoint,
                shared_devices,
            });
        }
    }
    hops
}

fn is_pci_bdf(s: &str) -> bool {
    // Format: DDDD:BB:DD.F (12 chars)
    let bytes = s.as_bytes();
    bytes.len() == 12
        && bytes[4] == b':'
        && bytes[7] == b':'
        && bytes[10] == b'.'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, &b)| matches!(i, 4 | 7 | 10) || b.is_ascii_hexdigit())
}

pub fn parse_proc_net_tcp(
    content: &str,
    proto: &str,
    socket_owners: &HashMap<u64, (u32, String, bool)>,
) -> Vec<ListeningSocket> {
    let mut out = Vec::new();
    for line in content.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 10 {
            continue;
        }
        // State 0A == TCP_LISTEN
        if parts[3] != "0A" {
            continue;
        }
        let Some((ip_hex, port_hex)) = parts[1].split_once(':') else {
            continue;
        };
        let Ok(port) = u16::from_str_radix(port_hex, 16) else {
            continue;
        };
        let inode = parts[9].parse::<u64>().unwrap_or(0);
        let local_addr = decode_proc_net_ip(ip_hex);
        let (owner_pid, owner_comm, is_tt_process) = socket_owners
            .get(&inode)
            .map(|(p, c, tt)| (Some(*p), Some(c.clone()), *tt))
            .unwrap_or((None, None, false));

        out.push(ListeningSocket {
            proto: proto.to_string(),
            local_addr,
            port,
            inode,
            owner_pid,
            owner_comm,
            is_tt_process,
        });
    }
    out
}

fn decode_proc_net_ip(hex: &str) -> String {
    if hex.len() == 8
        && let Ok(v) = u32::from_str_radix(hex, 16)
    {
        let b = v.to_le_bytes();
        return format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]);
    }
    if hex.len() == 32 {
        let mut bytes = [0u8; 16];
        let mut ok = true;
        for word_idx in 0..4 {
            let slice = &hex[word_idx * 8..(word_idx + 1) * 8];
            if let Ok(w) = u32::from_str_radix(slice, 16) {
                let le = w.to_le_bytes();
                bytes[word_idx * 4..word_idx * 4 + 4].copy_from_slice(&le);
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            return std::net::Ipv6Addr::from(bytes).to_string();
        }
    }
    hex.to_string()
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
