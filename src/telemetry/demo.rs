use chrono::Local;

use super::types::{
    AerCounters, CardSnapshot, ClockTelemetry, FirmwareInfo, FleetSnapshot, HostInfo, KmdInfo,
    PcieBar, PcieInfo, ProcessInfo, SensorTelemetry, SiliconArch, compute_card_status,
};

pub struct DemoCollector {
    tick: u64,
}

impl Default for DemoCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoCollector {
    pub fn new() -> Self {
        Self { tick: 0 }
    }

    pub fn collect(&mut self) -> FleetSnapshot {
        self.tick += 1;
        let t = self.tick as f64 * 0.22;

        // Card 0: Grayskull e150 — active LLM inference bursts
        let gs0_wave = 0.5 + 0.5 * (t * 0.65).sin();
        let gs0_burst = if (self.tick % 24) < 14 { 1.0 } else { 0.35 };
        let gs0_power = 42.0 + 78.0 * gs0_wave * gs0_burst;
        let gs0_temp = 44.0 + 18.0 * gs0_wave + 2.2 * (t * 0.25).cos();
        let gs0_vcore = 0.84 + 0.06 * gs0_wave;
        let gs0_curr = (gs0_power / gs0_vcore) * 1.05;
        let gs0_aiclk = (920.0 + 282.0 * gs0_burst * (0.7 + 0.3 * gs0_wave)).round() as u32;

        // Card 1: Grayskull e75 — steady workload on a degraded Gen3 x4 slot (like real host!)
        let gs1_wave = 0.5 + 0.5 * (t * 0.45 + 1.1).sin();
        let gs1_power = 28.0 + 19.0 * gs1_wave;
        let gs1_temp = 52.0 + 9.0 * gs1_wave;
        let gs1_vcore = 0.75 + 0.05 * gs1_wave;
        let gs1_curr = (gs1_power / gs1_vcore) * 1.03;
        let gs1_aiclk = (850.0 + 150.0 * gs1_wave).round() as u32;

        // Card 2: Wormhole n300 — heavy multi-chip tensor-parallel training
        let wh_wave = 0.5 + 0.5 * (t * 0.8 + 2.2).sin();
        let wh_power = 125.0 + 62.0 * wh_wave;
        let wh_temp = 61.0 + 10.5 * wh_wave;
        let wh_vcore = 0.82 + 0.05 * wh_wave;
        let wh_curr = (wh_power / wh_vcore) * 1.06;
        let wh_aiclk = (940.0 + 60.0 * wh_wave).round() as u32;

        // Card 3: Blackhole p150 — high-throughput FP8 serving (PCIe Gen5 x16)
        let bh_wave = 0.5 + 0.5 * (t * 0.55 + 3.7).cos();
        let bh_power = 165.0 + 95.0 * bh_wave;
        let bh_temp = 56.0 + 14.0 * bh_wave;
        let bh_vcore = 0.86 + 0.04 * bh_wave;
        let bh_curr = (bh_power / bh_vcore) * 1.04;
        let bh_aiclk = (1180.0 + 170.0 * bh_wave).round() as u32;

        let cards = vec![
            build_demo_card(
                0,
                "e150",
                SiliconArch::Grayskull,
                "010000361171A0FE",
                "0000:01:00.0",
                "0xfaca",
                "0x0003",
                ("16.0 GT/s PCIe", 16, 4, 31.50),
                ("16.0 GT/s PCIe", 16, 4, 31.50),
                146,
                self.tick * 18,
                36.0 + 12.0 * gs0_wave,
                12,
                (
                    gs0_temp, 75.0, gs0_power, 170.0, gs0_curr, 300.0, gs0_vcore, 0.93,
                ),
                (gs0_aiclk, 900, 675, 1202),
                FirmwareInfo {
                    fw_bundle_ver: Some("80.17.0.0".into()),
                    arc_fw_ver: Some("1.7.0.0".into()),
                    ttflash_ver: Some("0.3.2.0".into()),
                    ..Default::default()
                },
                vec![42010],
                0x0000_00fc_c000_0000,
                512 * 1024 * 1024,
                AerCounters::default(),
            ),
            build_demo_card(
                1,
                "e75",
                SiliconArch::Grayskull,
                "010000741171F143",
                "0000:10:00.0",
                "0xfaca",
                "0x0007",
                ("8.0 GT/s PCIe", 4, 3, 3.94),
                ("16.0 GT/s PCIe", 16, 4, 31.50),
                153,
                self.tick * 9,
                18.0 + 6.0 * gs1_wave,
                20,
                (
                    gs1_temp, 75.0, gs1_power, 56.0, gs1_curr, 170.0, gs1_vcore, 0.84,
                ),
                (gs1_aiclk, 900, 675, 1000),
                FirmwareInfo {
                    fw_bundle_ver: Some("80.17.0.0".into()),
                    arc_fw_ver: Some("1.7.0.0".into()),
                    ttflash_ver: Some("0.3.2.0".into()),
                    ..Default::default()
                },
                vec![42010],
                0x0000_00fc_8000_0000,
                512 * 1024 * 1024,
                AerCounters {
                    correctable_total: 2,
                    nonfatal_total: 0,
                    fatal_total: 0,
                    correctable_nonzero: vec![("RxErr".into(), 2)],
                    nonfatal_nonzero: vec![],
                    fatal_nonzero: vec![],
                },
            ),
            build_demo_card(
                2,
                "n300",
                SiliconArch::Wormhole,
                "010001402298B4C1",
                "0000:41:00.0",
                "0x401e",
                "0x0014",
                ("16.0 GT/s PCIe", 16, 4, 31.50),
                ("16.0 GT/s PCIe", 16, 4, 31.50),
                172,
                self.tick * 42,
                84.0 + 25.0 * wh_wave,
                28,
                (
                    wh_temp, 85.0, wh_power, 200.0, wh_curr, 260.0, wh_vcore, 0.95,
                ),
                (wh_aiclk, 1000, 700, 1000),
                FirmwareInfo {
                    fw_bundle_ver: Some("80.18.1.0".into()),
                    arc_fw_ver: Some("2.18.0.0".into()),
                    ttflash_ver: Some("3.1.0.0".into()),
                    eth_fw_ver: Some("6.12.0".into()),
                    m3bl_fw_ver: Some("2.6.0.0".into()),
                    m3app_fw_ver: Some("5.11.0.0".into()),
                },
                vec![42188],
                0x0000_00fd_0000_0000,
                512 * 1024 * 1024,
                AerCounters::default(),
            ),
            build_demo_card(
                3,
                "p150",
                SiliconArch::Blackhole,
                "010002B099A1E011",
                "0000:81:00.0",
                "0xb140",
                "0x0036",
                ("32.0 GT/s PCIe", 16, 5, 63.01),
                ("32.0 GT/s PCIe", 16, 5, 63.01),
                194,
                self.tick * 64,
                128.0 + 40.0 * bh_wave,
                34,
                (
                    bh_temp, 90.0, bh_power, 300.0, bh_curr, 360.0, bh_vcore, 0.98,
                ),
                (bh_aiclk, 1200, 800, 1350),
                FirmwareInfo {
                    fw_bundle_ver: Some("18.5.0.0".into()),
                    m3app_fw_ver: Some("8.4.0.0".into()),
                    ..Default::default()
                },
                vec![42305],
                0x0000_00fe_0000_0000,
                1024 * 1024 * 1024,
                AerCounters::default(),
            ),
        ];

        let processes = vec![
            ProcessInfo {
                pid: 42010,
                uid: 1000,
                user: "researcher".into(),
                comm: "python3".into(),
                cmdline: "python3 -m tt_metal.demos.llama3_8b --devices 0,1 --dtype bfp8 --batch 16".into(),
                state: "R (running)".into(),
                threads: 24,
                rss_kb: 4_820_400,
                vmsize_kb: 18_400_000,
                cpu_time_secs: 1420.5 + self.tick as f64 * 0.4,
                card_ordinals: vec![0, 1],
                fd_count: 2,
            },
            ProcessInfo {
                pid: 42188,
                uid: 1000,
                user: "researcher".into(),
                comm: "ttnn-train".into(),
                cmdline: "ttnn-train --arch wormhole_b0 --mesh 1x2 --model mistral-7b-lora --seq-len 4096".into(),
                state: "R (running)".into(),
                threads: 32,
                rss_kb: 9_640_200,
                vmsize_kb: 32_100_000,
                cpu_time_secs: 4890.2 + self.tick as f64 * 0.9,
                card_ordinals: vec![2],
                fd_count: 2,
            },
            ProcessInfo {
                pid: 42305,
                uid: 1000,
                user: "serving".into(),
                comm: "vllm-tt".into(),
                cmdline: "vllm-tt serve Qwen2.5-32B-FP8 --device blackhole:3 --port 8000 --max-num-seqs 64".into(),
                state: "S (sleeping)".into(),
                threads: 48,
                rss_kb: 14_200_800,
                vmsize_kb: 46_800_000,
                cpu_time_secs: 9120.0 + self.tick as f64 * 1.1,
                card_ordinals: vec![3],
                fd_count: 1,
            },
        ];

        let total_power_w: f64 = cards.iter().filter_map(|c| c.sensors.power_w).sum();
        let total_power_max_w: f64 = cards.iter().filter_map(|c| c.sensors.power_max_w).sum();
        let peak_temp_c: f64 = cards
            .iter()
            .filter_map(|c| c.sensors.asic_temp_c)
            .fold(0.0_f64, f64::max);

        FleetSnapshot {
            timestamp: Local::now(),
            demo_mode: true,
            host: HostInfo {
                hostname: "tt-lab-sim01".into(),
                kernel: "6.8.0-149-generic".into(),
                uptime_secs: 184_320.0 + self.tick as f64 * 0.5,
                load_avg: (3.42, 2.89, 2.54),
                mem_total_mb: 131_072,
                mem_used_mb: 44_620,
                cpu_count: 32,
            },
            kmd: KmdInfo {
                loaded: true,
                version: "1.33 (simulated)".into(),
                initstate: "live".into(),
                refcnt: 4,
                coresize_bytes: 98_304,
                srcversion: "BE88E2C817E0BA4136290AA".into(),
                taint: "O".into(),
                parameters: vec![
                    ("aiclk_fmax_override".into(), "0".into()),
                    ("aiclk_ppm_en".into(), "Y".into()),
                    ("arc_fw_init".into(), "Y".into()),
                    ("arc_fw_stage2_init".into(), "Y".into()),
                    ("auto_reset_timeout".into(), "10".into()),
                    ("axiclk_override".into(), "0".into()),
                    ("ddr_train_en".into(), "Y".into()),
                    ("dma_address_bits".into(), "0".into()),
                    ("max_devices".into(), "16".into()),
                    ("reset_limit".into(), "10".into()),
                    ("smbus_fw_en".into(), "Y".into()),
                    ("tensix_harvest_override".into(), "4294967295".into()),
                    ("watchdog_fw_en".into(), "Y".into()),
                ],
            },
            cards,
            processes,
            total_power_w,
            total_power_max_w,
            peak_temp_c,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_demo_card(
    ordinal: u32,
    card_type: &str,
    arch: SiliconArch,
    serial: &str,
    bdf: &str,
    device_id: &str,
    subsystem_device: &str,
    cur_link: (&str, u32, u8, f64),
    max_link: (&str, u32, u8, f64),
    irq: u32,
    irq_count: u64,
    irq_rate_per_sec: f64,
    iommu_group: u32,
    sensor_vals: (f64, f64, f64, f64, f64, f64, f64, f64),
    clock_vals: (u32, u32, u32, u32),
    firmware: FirmwareInfo,
    attached_pids: Vec<u32>,
    bar0_start: u64,
    bar0_size: u64,
    aer: AerCounters,
) -> CardSnapshot {
    let sensors = SensorTelemetry {
        hwmon_name: Some(arch.as_str().to_ascii_lowercase()),
        hwmon_path: Some(format!("/sys/class/hwmon/hwmon{}", 5 + ordinal)),
        asic_temp_c: Some(sensor_vals.0),
        asic_temp_max_c: Some(sensor_vals.1),
        power_w: Some(sensor_vals.2),
        power_max_w: Some(sensor_vals.3),
        current_a: Some(sensor_vals.4),
        current_max_a: Some(sensor_vals.5),
        vcore_v: Some(sensor_vals.6),
        vcore_max_v: Some(sensor_vals.7),
        fan_rpm: None,
        extra_sensors: vec![],
    };

    let clocks = ClockTelemetry {
        aiclk_mhz: Some(clock_vals.0),
        axiclk_mhz: Some(clock_vals.1),
        arcclk_mhz: Some(clock_vals.2),
        nominal_max_aiclk_mhz: clock_vals.3,
    };

    let link_degraded = cur_link.2 < max_link.2 || cur_link.1 < max_link.1;
    let pcie = PcieInfo {
        bdf: bdf.into(),
        vendor_id: "0x1e52".into(),
        device_id: device_id.into(),
        subsystem_vendor: "0x1e52".into(),
        subsystem_device: subsystem_device.into(),
        revision: "0x00".into(),
        class_code: "0x120000".into(),
        current_link_speed: cur_link.0.into(),
        max_link_speed: max_link.0.into(),
        current_link_width: cur_link.1,
        max_link_width: max_link.1,
        current_gen: cur_link.2,
        max_gen: max_link.2,
        current_bw_gbs: cur_link.3,
        max_bw_gbs: max_link.3,
        link_degraded,
        power_state: "D0".into(),
        d3cold_allowed: Some(true),
        numa_node: if ordinal < 2 { 0 } else { 1 },
        local_cpulist: if ordinal < 2 {
            "0-15".into()
        } else {
            "16-31".into()
        },
        iommu_group: Some(iommu_group.to_string()),
        irq: Some(irq),
        irq_count,
        irq_rate_per_sec,
        dma_mask_bits: Some(64),
        consistent_dma_mask_bits: Some(64),
        reset_method: Some("flr bus".into()),
        bars: vec![PcieBar {
            index: 0,
            start: bar0_start,
            end: bar0_start + bar0_size - 1,
            size_bytes: bar0_size,
            flags: 0x14220c,
            is_64bit: true,
            is_prefetchable: true,
            is_io: false,
        }],
        aer,
    };

    let status = compute_card_status(&sensors, &pcie, &clocks, &attached_pids);

    let mut raw_sysfs_attrs = vec![
        ("tt_aiclk".into(), clock_vals.0.to_string()),
        ("tt_arcclk".into(), clock_vals.2.to_string()),
        ("tt_axiclk".into(), clock_vals.1.to_string()),
        ("tt_card_type".into(), card_type.into()),
        ("tt_serial".into(), serial.into()),
    ];
    if let Some(ref fw) = firmware.fw_bundle_ver {
        raw_sysfs_attrs.push(("tt_fw_bundle_ver".into(), fw.clone()));
    }
    if let Some(ref fw) = firmware.arc_fw_ver {
        raw_sysfs_attrs.push(("tt_arc_fw_ver".into(), fw.clone()));
    }

    CardSnapshot {
        ordinal,
        dev_path: format!("/dev/tenstorrent/{ordinal}"),
        dev_major_minor: format!("234:{ordinal}"),
        card_type: card_type.into(),
        arch,
        serial: serial.into(),
        clocks,
        sensors,
        firmware,
        pcie,
        status,
        attached_pids,
        raw_sysfs_attrs,
    }
}
