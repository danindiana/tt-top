use chrono::Local;

use super::types::{
    AerCounters, Arc2ProbeStatus, Arc2SupervisorState, CardSnapshot, ClockTelemetry,
    DamnedFwArtifact, DamnedFwStackInfo, DamnedLiveMetrics, FirmwareInfo, FleetSnapshot,
    GrayskullHarvestMap, HostInfo, HostSensor, KmdInfo, ListeningSocket, NetInterfaceInfo,
    NetworkTelemetry, PcieBar, PcieHop, PcieInfo, ProcessInfo, RuntimeStack, SensorTelemetry,
    SiliconArch, SimplexBoardProfile, SimplexSource, SimplexStatus, SimplexVetoFlags,
    arc2_eval_simplex_step, compute_card_status, decode_grayskull_harvesting_mask,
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

        let e150_harvest = Some(decode_grayskull_harvesting_mask(0x0000_0000));
        // e75 demo fuse mask: bits 8 & 9 -> physical NoC Y=1 and Y=11 harvested (96 active tiles)
        let e75_harvest = Some(decode_grayskull_harvesting_mask(0x0000_0300));

        let gs0_arc2 = Arc2SupervisorState {
            probe_status: Arc2ProbeStatus::Active,
            active: true,
            heartbeat: 42_000 + (self.tick as u32) * 500,
            telemetry_csm_addr: Some(0x1007_8B9C),
            pr0_noc0_xy: Some((1, 1)),
            temp_soft_limit_c: 72,
            temp_hard_limit_c: 78,
            power_soft_limit_w: 145,
            live_temp_c: Some(gs0_temp),
            live_power_w: Some(gs0_power.round() as u32),
            live_vcore_mv: Some((gs0_vcore * 1000.0).round() as u32),
            live_aiclk_mhz: Some(gs0_aiclk),
            veto_flags: SimplexVetoFlags::from_bits(arc2_eval_simplex_step(
                (gs0_temp * 16.0).round() as u32,
                gs0_power.round() as u32,
                72,
                78,
                145,
                0,
            )),
            veto_events_total: 0,
            board_profile: SimplexBoardProfile::GrayskullE150,
        };

        let gs1_arc2 = Arc2SupervisorState {
            probe_status: Arc2ProbeStatus::Active,
            active: true,
            heartbeat: 38_500 + (self.tick as u32) * 500,
            telemetry_csm_addr: Some(0x1007_8B9C),
            pr0_noc0_xy: Some((1, 2)),
            temp_soft_limit_c: 68,
            temp_hard_limit_c: 74,
            power_soft_limit_w: 50,
            live_temp_c: Some(gs1_temp),
            live_power_w: Some(gs1_power.round() as u32),
            live_vcore_mv: Some((gs1_vcore * 1000.0).round() as u32),
            live_aiclk_mhz: Some(gs1_aiclk),
            veto_flags: SimplexVetoFlags::from_bits(arc2_eval_simplex_step(
                (gs1_temp * 16.0).round() as u32,
                gs1_power.round() as u32,
                68,
                74,
                50,
                0,
            )),
            veto_events_total: 0,
            board_profile: SimplexBoardProfile::GrayskullE75,
        };

        let gs0_live = Some(DamnedLiveMetrics {
            scenario: "cortical-216t".into(),
            guard_mode: "2009L-opt".into(),
            active_tiles: 120,
            waves_completed: 2_400 + self.tick * 120,
            waves_per_sec: 8_523.0 + 240.0 * gs0_wave,
            chip_p50_us: 117.3 - 2.1 * gs0_wave,
            spikes_total: 412_000 + self.tick * 3_840,
            noc0_pkts: 1_240_000 + self.tick * 14_200,
            noc1_pkts: 184_000 + self.tick * 2_140,
            ooo_errors: 0,
            per_tile_util: None,
            source_path: "/dev/shm/tt_damned_live_dev0.json".into(),
            stale: false,
        });
        let gs1_live = Some(DamnedLiveMetrics {
            scenario: "cortical-216t".into(),
            guard_mode: "2009L-opt".into(),
            active_tiles: 96,
            waves_completed: 2_400 + self.tick * 110,
            waves_per_sec: 7_628.0 + 180.0 * gs1_wave,
            chip_p50_us: 131.1 - 1.8 * gs1_wave,
            spikes_total: 328_000 + self.tick * 2_980,
            noc0_pkts: 980_000 + self.tick * 11_100,
            noc1_pkts: 146_000 + self.tick * 1_690,
            ooo_errors: 0,
            per_tile_util: None,
            source_path: "/dev/shm/tt_damned_live_dev1.json".into(),
            stale: false,
        });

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
                e150_harvest,
                gs0_arc2,
                gs0_live,
                Some(42010),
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
                e75_harvest,
                gs1_arc2,
                gs1_live,
                Some(42010),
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
                None,
                Arc2SupervisorState {
                    probe_status: Arc2ProbeStatus::Unsupported,
                    ..Default::default()
                },
                None,
                None,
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
                None,
                Arc2SupervisorState {
                    probe_status: Arc2ProbeStatus::Unsupported,
                    ..Default::default()
                },
                None,
                None,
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
                comm: "damned-loader".into(),
                cmdline: "./bin/damned-loader --fw-dir build --cross-asic-cortical --waves 200 --guard 2009L-opt".into(),
                state: "R (running)".into(),
                threads: 6,
                rss_kb: 184_320,
                vmsize_kb: 1_540_000,
                cpu_time_secs: 420.5 + self.tick as f64 * 0.4,
                card_ordinals: vec![0, 1],
                fd_count: 4,
                runtime_stack: RuntimeStack::DamnedFwNative,
                watcher_files: vec![],
                fw_artifacts: vec![
                    "/tmp/tt_damned_hw_dev0.lock".into(),
                    "/tmp/tt_damned_hw_dev1.lock".into(),
                ],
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
                runtime_stack: RuntimeStack::TtMetal,
                watcher_files: vec!["tt-metal/generated/watcher/watcher.log".into()],
                fw_artifacts: vec![],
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
                runtime_stack: RuntimeStack::TtMetal,
                watcher_files: vec![],
                fw_artifacts: vec![],
            },
        ];

        let total_power_w: f64 = cards.iter().filter_map(|c| c.sensors.power_w).sum();
        let total_power_max_w: f64 = cards.iter().filter_map(|c| c.sensors.power_max_w).sum();
        let peak_temp_c: f64 = cards
            .iter()
            .filter_map(|c| c.sensors.asic_temp_c)
            .fold(0.0_f64, f64::max);

        let rx_25g = (420.0 + 280.0 * gs0_wave) * 1024.0 * 1024.0;
        let tx_25g = (310.0 + 210.0 * wh_wave) * 1024.0 * 1024.0;
        let rx_1g = (18.0 + 12.0 * bh_wave) * 1024.0 * 1024.0;
        let tx_1g = (24.0 + 15.0 * gs1_wave) * 1024.0 * 1024.0;

        let network = NetworkTelemetry {
            interfaces: vec![
                NetInterfaceInfo {
                    name: "ens1f0np0".into(),
                    operstate: "up".into(),
                    speed_mbps: Some(25_000),
                    mac_addr: "b8:ce:f6:42:10:a0".into(),
                    pcie_bdf: Some("0000:c1:00.0".into()),
                    is_loopback: false,
                    is_virtual: false,
                    rx_bytes_total: 42_800_000_000 + self.tick * 450_000_000,
                    tx_bytes_total: 31_200_000_000 + self.tick * 340_000_000,
                    rx_bytes_per_sec: rx_25g,
                    tx_bytes_per_sec: tx_25g,
                    rx_packets_per_sec: 48_200.0 + 22_000.0 * gs0_wave,
                    tx_packets_per_sec: 39_100.0 + 18_000.0 * wh_wave,
                    rx_errors: 0,
                    tx_errors: 0,
                    rx_drops: 0,
                    tx_drops: 0,
                },
                NetInterfaceInfo {
                    name: "enp12s0f1".into(),
                    operstate: "up".into(),
                    speed_mbps: Some(1_000),
                    mac_addr: "04:42:1a:91:c4:01".into(),
                    pcie_bdf: Some("0000:0c:00.1".into()),
                    is_loopback: false,
                    is_virtual: false,
                    rx_bytes_total: 1_900_000_000 + self.tick * 18_000_000,
                    tx_bytes_total: 2_600_000_000 + self.tick * 24_000_000,
                    rx_bytes_per_sec: rx_1g,
                    tx_bytes_per_sec: tx_1g,
                    rx_packets_per_sec: 14_200.0,
                    tx_packets_per_sec: 18_900.0,
                    rx_errors: 0,
                    tx_errors: 0,
                    rx_drops: 0,
                    tx_drops: 0,
                },
                NetInterfaceInfo {
                    name: "docker0".into(),
                    operstate: "down".into(),
                    speed_mbps: None,
                    mac_addr: "02:42:ac:11:00:01".into(),
                    pcie_bdf: None,
                    is_loopback: false,
                    is_virtual: true,
                    ..Default::default()
                },
            ],
            listening_sockets: vec![
                ListeningSocket {
                    proto: "tcp".into(),
                    local_addr: "0.0.0.0".into(),
                    port: 8000,
                    inode: 991_001,
                    owner_pid: Some(42305),
                    owner_comm: Some("vllm-tt".into()),
                    is_tt_process: true,
                },
                ListeningSocket {
                    proto: "tcp".into(),
                    local_addr: "0.0.0.0".into(),
                    port: 29500,
                    inode: 991_002,
                    owner_pid: Some(42188),
                    owner_comm: Some("ttnn-train".into()),
                    is_tt_process: true,
                },
                ListeningSocket {
                    proto: "tcp".into(),
                    local_addr: "127.0.0.1".into(),
                    port: 9108,
                    inode: 991_003,
                    owner_pid: Some(std::process::id()),
                    owner_comm: Some("tt-top".into()),
                    is_tt_process: false,
                },
            ],
            total_rx_bytes_per_sec: rx_25g + rx_1g,
            total_tx_bytes_per_sec: tx_25g + tx_1g,
        };

        let per_cpu_util: Vec<f64> = (0..16)
            .map(|c| {
                let phase = t * 0.7 + c as f64 * 0.45;
                (22.0 + 48.0 * (0.5 + 0.5 * phase.sin()) + if c < 4 { 18.0 } else { 0.0 })
                    .clamp(4.0, 98.0)
            })
            .collect();
        let cpu_util_pct = per_cpu_util.iter().sum::<f64>() / per_cpu_util.len() as f64;

        let damned_fw = DamnedFwStackInfo {
            detected: true,
            fw_dir: Some("damned-fw/build (simulated)".into()),
            abi_version: Some("v50.0.0".into()),
            shared_lib_present: true,
            loader_present: true,
            artifacts: vec![
                DamnedFwArtifact {
                    name: "BRISC".into(),
                    target: "NoC0 Data / L1".into(),
                    filename: "damned_brisc_fw.bin".into(),
                    size_bytes: 27_492,
                    budget_bytes: 28 * 1024,
                    within_budget: true,
                },
                DamnedFwArtifact {
                    name: "NCRISC".into(),
                    target: "NoC1 Ctrl / 16KB IRAM".into(),
                    filename: "damned_ncrisc_fw.bin".into(),
                    size_bytes: 7_156,
                    budget_bytes: 14 * 1024,
                    within_budget: true,
                },
                DamnedFwArtifact {
                    name: "TRISC0".into(),
                    target: "STDP Stage 0 / L1".into(),
                    filename: "damned_trisc0_fw.bin".into(),
                    size_bytes: 1_212,
                    budget_bytes: 4 * 1024,
                    within_budget: true,
                },
                DamnedFwArtifact {
                    name: "TRISC1".into(),
                    target: "STDP Stage 1 / L1".into(),
                    filename: "damned_trisc1_fw.bin".into(),
                    size_bytes: 1_800,
                    budget_bytes: 4 * 1024,
                    within_budget: true,
                },
                DamnedFwArtifact {
                    name: "TRISC2".into(),
                    target: "STDP/Homeo / L1".into(),
                    filename: "damned_trisc2_fw.bin".into(),
                    size_bytes: 1_624,
                    budget_bytes: 4 * 1024,
                    within_budget: true,
                },
                DamnedFwArtifact {
                    name: "SFPU".into(),
                    target: "64-Lane SFPU / TRISC2".into(),
                    filename: "damned_sfpu_trisc2.bin".into(),
                    size_bytes: 628,
                    budget_bytes: 4 * 1024,
                    within_budget: true,
                },
                DamnedFwArtifact {
                    name: "ARC2".into(),
                    target: "Simplex Gov / 4KB ICCM".into(),
                    filename: "damned_arc2_supervisor.bin".into(),
                    size_bytes: 624,
                    budget_bytes: 4 * 1024,
                    within_budget: true,
                },
            ],
        };

        FleetSnapshot {
            timestamp: Local::now(),
            demo_mode: true,
            bar0_probe_enabled: true,
            host: HostInfo {
                hostname: "tt-lab-sim01".into(),
                kernel: "6.8.0-163-generic".into(),
                uptime_secs: 184_320.0 + self.tick as f64 * 0.5,
                load_avg: (3.42, 2.89, 2.54),
                mem_total_mb: 131_072,
                mem_used_mb: 44_620,
                swap_total_mb: 8_192,
                swap_used_mb: 128,
                cpu_count: 16,
                cpu_util_pct,
                per_cpu_util,
                disk_read_mbs: 142.0 + 88.0 * gs0_wave,
                disk_write_mbs: 34.0 + 26.0 * wh_wave,
                chassis_sensors: vec![
                    HostSensor {
                        chip: "k10temp".into(),
                        label: "Tctl".into(),
                        temp_c: 54.5 + 6.0 * gs0_wave,
                    },
                    HostSensor {
                        chip: "nvme".into(),
                        label: "Composite".into(),
                        temp_c: 41.0 + 3.0 * wh_wave,
                    },
                    HostSensor {
                        chip: "gigabyte_wmi".into(),
                        label: "VRM/System".into(),
                        temp_c: 38.0 + 2.0 * bh_wave,
                    },
                ],
            },
            network,
            kmd: KmdInfo {
                loaded: true,
                version: "1.33-p2p".into(),
                initstate: "simulated".into(),
                refcnt: 4,
                coresize_bytes: 98_304,
                srcversion: "BD51E8697D85DADBFAF6776".into(),
                taint: "O".into(),
                p2p_dmabuf_capable: true,
                active_overrides: vec![],
                parameters: vec![
                    ("aiclk_fmax_override".into(), "0".into()),
                    ("aiclk_ppm_en".into(), "Y".into()),
                    ("arc_fw_init".into(), "Y".into()),
                    ("arc_fw_override".into(), "N".into()),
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
            damned_fw,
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
    harvesting: Option<GrayskullHarvestMap>,
    arc2: Arc2SupervisorState,
    live_fw: Option<DamnedLiveMetrics>,
    flock_holder_pid: Option<u32>,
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
        topology_hops: build_demo_topology(ordinal, bdf, cur_link),
    };

    let status = compute_card_status(&sensors, &pcie, &clocks, &attached_pids);
    let specs = arch.specs(card_type);
    let profile = SimplexBoardProfile::from_card(arch, card_type);
    let simplex = if arc2.active {
        SimplexStatus {
            profile: arc2.board_profile,
            source: SimplexSource::Arc2Hardware,
            temp_soft_limit_c: arc2.temp_soft_limit_c,
            temp_hard_limit_c: arc2.temp_hard_limit_c,
            power_soft_limit_w: arc2.power_soft_limit_w,
            veto_flags: arc2.veto_flags,
            veto_events_total: arc2.veto_events_total,
        }
    } else {
        let flags = arc2_eval_simplex_step(
            (sensor_vals.0 * 16.0).round() as u32,
            sensor_vals.2.round() as u32,
            specs.simplex_temp_warn_c,
            specs.simplex_temp_crit_c,
            specs.simplex_power_cap_w,
            0,
        );
        SimplexStatus {
            profile,
            source: SimplexSource::PassiveGuard,
            temp_soft_limit_c: specs.simplex_temp_warn_c,
            temp_hard_limit_c: specs.simplex_temp_crit_c,
            power_soft_limit_w: specs.simplex_power_cap_w,
            veto_flags: SimplexVetoFlags::from_bits(flags),
            veto_events_total: 0,
        }
    };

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
        harvesting,
        arc2,
        simplex,
        live_fw,
        flock_file_present: flock_holder_pid.is_some(),
        flock_holder_pid,
        pcie,
        status,
        attached_pids,
        raw_sysfs_attrs,
    }
}

fn build_demo_topology(ordinal: u32, bdf: &str, cur_link: (&str, u32, u8, f64)) -> Vec<PcieHop> {
    if ordinal == 1 {
        vec![
            PcieHop {
                bdf: "0000:00:02.1".into(),
                current_speed: "16.0 GT/s PCIe".into(),
                current_width: 4,
                current_gen: 4,
                is_endpoint: false,
                shared_devices: vec!["enp12s0f1".into()],
            },
            PcieHop {
                bdf: "0000:03:00.0".into(),
                current_speed: "16.0 GT/s PCIe".into(),
                current_width: 4,
                current_gen: 4,
                is_endpoint: false,
                shared_devices: vec!["enp12s0f1".into()],
            },
            PcieHop {
                bdf: "0000:0b:04.0".into(),
                current_speed: "8.0 GT/s PCIe".into(),
                current_width: 4,
                current_gen: 3,
                is_endpoint: false,
                shared_devices: vec![],
            },
            PcieHop {
                bdf: bdf.into(),
                current_speed: cur_link.0.into(),
                current_width: cur_link.1,
                current_gen: cur_link.2,
                is_endpoint: true,
                shared_devices: vec![],
            },
        ]
    } else {
        vec![
            PcieHop {
                bdf: format!("0000:00:0{}.1", ordinal + 1),
                current_speed: cur_link.0.into(),
                current_width: cur_link.1,
                current_gen: cur_link.2,
                is_endpoint: false,
                shared_devices: vec![],
            },
            PcieHop {
                bdf: bdf.into(),
                current_speed: cur_link.0.into(),
                current_width: cur_link.1,
                current_gen: cur_link.2,
                is_endpoint: true,
                shared_devices: vec![],
            },
        ]
    }
}
