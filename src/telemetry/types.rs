use std::collections::VecDeque;

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

pub const HISTORY_CAPACITY: usize = 240;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiliconArch {
    Grayskull,
    Wormhole,
    Blackhole,
    Unknown,
}

impl SiliconArch {
    pub fn from_pci_device_id(device_id: &str) -> Self {
        let normalized = device_id
            .trim()
            .trim_start_matches("0x")
            .to_ascii_lowercase();
        match normalized.as_str() {
            "faca" => Self::Grayskull,
            "401e" => Self::Wormhole,
            "b140" => Self::Blackhole,
            _ => Self::Unknown,
        }
    }

    pub fn from_name(name: &str) -> Self {
        let lower = name.trim().to_ascii_lowercase();
        if lower.contains("grayskull")
            || lower.contains("greyskull")
            || lower == "e75"
            || lower == "e150"
        {
            Self::Grayskull
        } else if lower.contains("wormhole")
            || lower == "n150"
            || lower == "n300"
            || lower.contains("galaxy")
        {
            Self::Wormhole
        } else if lower.contains("blackhole") || lower.starts_with("p1") || lower.starts_with("p3")
        {
            Self::Blackhole
        } else {
            Self::Unknown
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Grayskull => "Grayskull",
            Self::Wormhole => "Wormhole",
            Self::Blackhole => "Blackhole",
            Self::Unknown => "Unknown",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            Self::Grayskull => "GS",
            Self::Wormhole => "WH",
            Self::Blackhole => "BH",
            Self::Unknown => "TT",
        }
    }

    pub fn specs(self, card_type: &str) -> ArchSpecs {
        let ct = card_type.trim().to_ascii_lowercase();
        match (self, ct.as_str()) {
            (Self::Grayskull, "e150") => ArchSpecs {
                tensix_rows: 10,
                tensix_cols: 12,
                active_tensix_cores: 120,
                harvested_rows: 0,
                rv32_cores_per_tile: 5,
                sram_per_core_kb: 1024,
                dram_gb: 8,
                dram_type: "LPDDR4",
                dram_channels: 8,
                ddr_speed_mts: Some(3700),
                eth_cores: 0,
                nominal_max_aiclk_mhz: 1202,
                nominal_temp_max_c: 75.0,
                thermal_shutdown_c: 83.0,
                nominal_tdp_w: 170.0,
                nominal_tdc_a: 300.0,
                nominal_vcore_max_v: 0.93,
                cooling_mode: "Active PWM",
                simplex_temp_warn_c: 72,
                simplex_temp_crit_c: 78,
                simplex_power_cap_w: 145,
                noc_links: "2x 2D Torus NoC (Split-Plane)",
                compute_formats: "FP16 / BF16 / BFP8 / BFP4 / INT8",
                pcie_spec: "PCIe Gen4 x16",
                process_node: "12nm",
            },
            (Self::Grayskull, "e75") => ArchSpecs {
                tensix_rows: 10,
                tensix_cols: 12,
                active_tensix_cores: 96,
                harvested_rows: 2,
                rv32_cores_per_tile: 5,
                sram_per_core_kb: 1024,
                dram_gb: 8,
                dram_type: "LPDDR4",
                dram_channels: 8,
                ddr_speed_mts: Some(3200),
                eth_cores: 0,
                nominal_max_aiclk_mhz: 1000,
                nominal_temp_max_c: 75.0,
                thermal_shutdown_c: 83.0,
                nominal_tdp_w: 56.0,
                nominal_tdc_a: 170.0,
                nominal_vcore_max_v: 0.84,
                cooling_mode: "Passive Heatsink",
                simplex_temp_warn_c: 68,
                simplex_temp_crit_c: 74,
                simplex_power_cap_w: 50,
                noc_links: "2x 2D Torus NoC (Split-Plane)",
                compute_formats: "FP16 / BF16 / BFP8 / BFP4 / INT8",
                pcie_spec: "PCIe Gen4 x16",
                process_node: "12nm",
            },
            (Self::Grayskull, _) => ArchSpecs {
                tensix_rows: 10,
                tensix_cols: 12,
                active_tensix_cores: 108,
                harvested_rows: 1,
                rv32_cores_per_tile: 5,
                sram_per_core_kb: 1024,
                dram_gb: 8,
                dram_type: "LPDDR4",
                dram_channels: 8,
                ddr_speed_mts: Some(3200),
                eth_cores: 0,
                nominal_max_aiclk_mhz: 1202,
                nominal_temp_max_c: 75.0,
                thermal_shutdown_c: 83.0,
                nominal_tdp_w: 150.0,
                nominal_tdc_a: 250.0,
                nominal_vcore_max_v: 0.93,
                cooling_mode: "Active / Passive",
                simplex_temp_warn_c: 70,
                simplex_temp_crit_c: 76,
                simplex_power_cap_w: 135,
                noc_links: "2x 2D Torus NoC (Split-Plane)",
                compute_formats: "FP16 / BF16 / BFP8 / BFP4 / INT8",
                pcie_spec: "PCIe Gen4 x16",
                process_node: "12nm",
            },
            (Self::Wormhole, "n300") => ArchSpecs {
                tensix_rows: 10,
                tensix_cols: 8,
                active_tensix_cores: 64,
                harvested_rows: 2,
                rv32_cores_per_tile: 5,
                sram_per_core_kb: 1536,
                dram_gb: 24,
                dram_type: "GDDR6",
                dram_channels: 12,
                ddr_speed_mts: None,
                eth_cores: 16,
                nominal_max_aiclk_mhz: 1000,
                nominal_temp_max_c: 85.0,
                thermal_shutdown_c: 95.0,
                nominal_tdp_w: 200.0,
                nominal_tdc_a: 260.0,
                nominal_vcore_max_v: 0.95,
                cooling_mode: "Active / Server",
                simplex_temp_warn_c: 78,
                simplex_temp_crit_c: 84,
                simplex_power_cap_w: 185,
                noc_links: "2x 2D Torus NoC + 100GbE",
                compute_formats: "FP32 / TF32 / FP16 / BF16 / BFP8 / INT8",
                pcie_spec: "PCIe Gen4 x16 (Dual ASIC)",
                process_node: "12nm",
            },
            (Self::Wormhole, _) => ArchSpecs {
                tensix_rows: 10,
                tensix_cols: 8,
                active_tensix_cores: 72,
                harvested_rows: 1,
                rv32_cores_per_tile: 5,
                sram_per_core_kb: 1536,
                dram_gb: 12,
                dram_type: "GDDR6",
                dram_channels: 12,
                ddr_speed_mts: None,
                eth_cores: 16,
                nominal_max_aiclk_mhz: 1000,
                nominal_temp_max_c: 85.0,
                thermal_shutdown_c: 95.0,
                nominal_tdp_w: 160.0,
                nominal_tdc_a: 220.0,
                nominal_vcore_max_v: 0.95,
                cooling_mode: "Active / Server",
                simplex_temp_warn_c: 78,
                simplex_temp_crit_c: 84,
                simplex_power_cap_w: 148,
                noc_links: "2x 2D Torus NoC + 100GbE",
                compute_formats: "FP32 / TF32 / FP16 / BF16 / BFP8 / INT8",
                pcie_spec: "PCIe Gen4 x16",
                process_node: "12nm",
            },
            (Self::Blackhole, "p100") => ArchSpecs {
                tensix_rows: 10,
                tensix_cols: 14,
                active_tensix_cores: 112,
                harvested_rows: 2,
                rv32_cores_per_tile: 5,
                sram_per_core_kb: 1536,
                dram_gb: 28,
                dram_type: "GDDR6",
                dram_channels: 8,
                ddr_speed_mts: None,
                eth_cores: 14,
                nominal_max_aiclk_mhz: 1350,
                nominal_temp_max_c: 90.0,
                thermal_shutdown_c: 100.0,
                nominal_tdp_w: 250.0,
                nominal_tdc_a: 320.0,
                nominal_vcore_max_v: 0.98,
                cooling_mode: "Active / Server",
                simplex_temp_warn_c: 82,
                simplex_temp_crit_c: 89,
                simplex_power_cap_w: 230,
                noc_links: "2x 2D Torus NoC + 400GbE",
                compute_formats: "FP32 / TF32 / FP16 / BF16 / FP8 / INT8",
                pcie_spec: "PCIe Gen5 x16",
                process_node: "6nm",
            },
            (Self::Blackhole, _) => ArchSpecs {
                tensix_rows: 10,
                tensix_cols: 14,
                active_tensix_cores: 140,
                harvested_rows: 0,
                rv32_cores_per_tile: 5,
                sram_per_core_kb: 1536,
                dram_gb: 32,
                dram_type: "GDDR6",
                dram_channels: 8,
                ddr_speed_mts: None,
                eth_cores: 14,
                nominal_max_aiclk_mhz: 1350,
                nominal_temp_max_c: 90.0,
                thermal_shutdown_c: 100.0,
                nominal_tdp_w: 300.0,
                nominal_tdc_a: 360.0,
                nominal_vcore_max_v: 0.98,
                cooling_mode: "Active / Server",
                simplex_temp_warn_c: 82,
                simplex_temp_crit_c: 89,
                simplex_power_cap_w: 275,
                noc_links: "2x 2D Torus NoC + 400GbE",
                compute_formats: "FP32 / TF32 / FP16 / BF16 / FP8 / INT8",
                pcie_spec: "PCIe Gen5 x16",
                process_node: "6nm",
            },
            (Self::Unknown, _) => ArchSpecs {
                tensix_rows: 8,
                tensix_cols: 8,
                active_tensix_cores: 64,
                harvested_rows: 0,
                rv32_cores_per_tile: 5,
                sram_per_core_kb: 1024,
                dram_gb: 8,
                dram_type: "DRAM",
                dram_channels: 8,
                ddr_speed_mts: None,
                eth_cores: 0,
                nominal_max_aiclk_mhz: 1000,
                nominal_temp_max_c: 85.0,
                thermal_shutdown_c: 95.0,
                nominal_tdp_w: 150.0,
                nominal_tdc_a: 200.0,
                nominal_vcore_max_v: 0.95,
                cooling_mode: "Unknown",
                simplex_temp_warn_c: 75,
                simplex_temp_crit_c: 82,
                simplex_power_cap_w: 135,
                noc_links: "2D Torus NoC",
                compute_formats: "FP16 / BF16 / INT8",
                pcie_spec: "PCIe",
                process_node: "N/A",
            },
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ArchSpecs {
    pub tensix_rows: usize,
    pub tensix_cols: usize,
    pub active_tensix_cores: usize,
    pub harvested_rows: usize,
    pub rv32_cores_per_tile: usize,
    pub sram_per_core_kb: usize,
    pub dram_gb: usize,
    pub dram_type: &'static str,
    pub dram_channels: usize,
    pub ddr_speed_mts: Option<u32>,
    pub eth_cores: usize,
    pub nominal_max_aiclk_mhz: u32,
    pub nominal_temp_max_c: f64,
    pub thermal_shutdown_c: f64,
    pub nominal_tdp_w: f64,
    pub nominal_tdc_a: f64,
    pub nominal_vcore_max_v: f64,
    pub cooling_mode: &'static str,
    pub simplex_temp_warn_c: u32,
    pub simplex_temp_crit_c: u32,
    pub simplex_power_cap_w: u32,
    pub noc_links: &'static str,
    pub compute_formats: &'static str,
    pub pcie_spec: &'static str,
    pub process_node: &'static str,
}

impl ArchSpecs {
    pub fn total_sram_mb(&self) -> f64 {
        (self.active_tensix_cores * self.sram_per_core_kb) as f64 / 1024.0
    }

    pub fn total_rv32_cores(&self) -> usize {
        self.active_tensix_cores * self.rv32_cores_per_tile
    }
}

/// Exact Grayskull fuse-bit-to-NoC0-Y mapping (verified from `damned_fw_backend.hpp` / `tt-kmd`).
pub const GS_FUSE_ROW_TO_NOC0: [u8; 10] = [5, 7, 4, 8, 3, 9, 2, 10, 1, 11];
/// Ordered physical NoC0 Y coordinates of Grayskull's 10 Tensix rows (skipping DRAM rows Y=0 and Y=6).
pub const GS_TENSIX_NOC_Y: [u8; 10] = [1, 2, 3, 4, 5, 7, 8, 9, 10, 11];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrayskullHarvestMap {
    pub raw_fuse_mask: u32,
    pub harvested_noc_y: Vec<u8>,
    pub active_noc_y: Vec<u8>,
    pub harvested_row_flags: [bool; 10],
    pub active_tiles: usize,
    pub active_rv32_cores: usize,
}

/// Decodes Grayskull's hardware harvesting fuse word (`ARC_HARVESTING_FUSE_ADDR` at `0x1007836C`)
/// into exact physical NoC0 Y coordinates and active Tensix/RV32 counts.
pub fn decode_grayskull_harvesting_mask(harvesting_mask: u32) -> GrayskullHarvestMap {
    let bad_rows = (harvesting_mask & 0x3FF) | ((harvesting_mask >> 10) & 0x3FF);
    let mut enabled_noc_y_bits = 0u32;
    for (i, &noc_y) in GS_FUSE_ROW_TO_NOC0.iter().enumerate() {
        if (bad_rows & (1u32 << i)) == 0 {
            enabled_noc_y_bits |= 1u32 << noc_y;
        }
    }

    let mut harvested_noc_y = Vec::new();
    let mut active_noc_y = Vec::new();
    let mut harvested_row_flags = [false; 10];

    for (idx, &noc_y) in GS_TENSIX_NOC_Y.iter().enumerate() {
        if (enabled_noc_y_bits & (1u32 << noc_y)) != 0 {
            active_noc_y.push(noc_y);
        } else {
            harvested_noc_y.push(noc_y);
            harvested_row_flags[idx] = true;
        }
    }

    let active_tiles = active_noc_y.len() * 12;
    GrayskullHarvestMap {
        raw_fuse_mask: harvesting_mask,
        harvested_noc_y,
        active_noc_y,
        harvested_row_flags,
        active_tiles,
        active_rv32_cores: active_tiles * 5,
    }
}

/// ARC2 / Simplex hysteresis clear bands (matches `damned_arc2_regs.h` bit-for-bit).
pub const ARC2_TEMP_HYST_C: u32 = 2;
pub const ARC2_POWER_HYST_W: u32 = 3;

/// Exact Q12.4 (1/16 °C = 62.5 mC/LSB) -> millidegrees C (matches `arc2_q12_4_to_mc` F19/F29).
/// Clamps to 16-bit Q12.4 input to guarantee zero arithmetic overflow.
pub fn arc2_q12_4_to_mc(raw_q4: u32) -> u32 {
    let q = raw_q4 & 0xFFFF;
    ((q << 7) - (q << 1) - q) >> 1
}

/// Deterministic hysteresis-latched Simplex veto evaluator (matches `arc2_eval_simplex_step`
/// in `damned_arc2_supervisor.c` bit-for-bit).
pub fn arc2_eval_simplex_step(
    raw_temp_q4: u32,
    power_w: u32,
    soft_c: u32,
    hard_c: u32,
    pwr_lim_w: u32,
    prev_flags: u32,
) -> u32 {
    let q = raw_temp_q4 & 0xFFFF;
    let soft_q4 = soft_c.min(0x0FFF) << 4;
    let soft_clr_q4 = soft_c.saturating_sub(ARC2_TEMP_HYST_C).min(0x0FFF) << 4;
    let hard_q4 = hard_c.min(0x0FFF) << 4;
    let hard_clr_q4 = hard_c.saturating_sub(ARC2_TEMP_HYST_C).min(0x0FFF) << 4;
    let pwr_clr_w = pwr_lim_w.saturating_sub(ARC2_POWER_HYST_W);

    let mut flags = SimplexVetoFlags::NONE;
    if q >= soft_q4 || ((prev_flags & SimplexVetoFlags::THERMAL_WARN) != 0 && q > soft_clr_q4) {
        flags |= SimplexVetoFlags::THERMAL_WARN;
    }
    if q >= hard_q4 || ((prev_flags & SimplexVetoFlags::THERMAL_CRIT) != 0 && q > hard_clr_q4) {
        flags |= SimplexVetoFlags::THERMAL_CRIT;
    }
    if power_w >= pwr_lim_w
        || ((prev_flags & SimplexVetoFlags::POWER_CAP) != 0 && power_w > pwr_clr_w)
    {
        flags |= SimplexVetoFlags::POWER_CAP;
    }
    flags
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SimplexBoardProfile {
    GrayskullE75,
    GrayskullE150,
    #[default]
    Generic,
}

impl SimplexBoardProfile {
    pub fn from_card(arch: SiliconArch, card_type: &str) -> Self {
        match (arch, card_type.trim().to_ascii_lowercase().as_str()) {
            (SiliconArch::Grayskull, "e75") => Self::GrayskullE75,
            (SiliconArch::Grayskull, "e150") => Self::GrayskullE150,
            _ => Self::Generic,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::GrayskullE75 => "e75 Passive (56W)",
            Self::GrayskullE150 => "e150 Active (170W)",
            Self::Generic => "Arch Nominal",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimplexVetoFlags(pub u32);

impl SimplexVetoFlags {
    pub const NONE: u32 = 0x00;
    pub const THERMAL_WARN: u32 = 0x01;
    pub const THERMAL_CRIT: u32 = 0x02;
    pub const POWER_CAP: u32 = 0x04;
    pub const DEADLOCK_WATCHDOG: u32 = 0x08;

    pub fn from_bits(bits: u32) -> Self {
        Self(bits & 0x0F)
    }

    pub fn bits(self) -> u32 {
        self.0
    }

    pub fn is_nominal(self) -> bool {
        self.0 == 0
    }

    pub fn has_thermal_warn(self) -> bool {
        (self.0 & Self::THERMAL_WARN) != 0
    }

    pub fn has_thermal_crit(self) -> bool {
        (self.0 & Self::THERMAL_CRIT) != 0
    }

    pub fn has_power_cap(self) -> bool {
        (self.0 & Self::POWER_CAP) != 0
    }

    pub fn has_watchdog(self) -> bool {
        (self.0 & Self::DEADLOCK_WATCHDOG) != 0
    }

    pub fn short_badge(self) -> &'static str {
        if self.has_watchdog() {
            "WDOG VETO"
        } else if self.has_thermal_crit() {
            "THM VETO"
        } else if self.has_power_cap() {
            "PWR CAP"
        } else if self.has_thermal_warn() {
            "THM WARN"
        } else {
            "NOMINAL"
        }
    }

    pub fn detail_list(self) -> String {
        if self.is_nominal() {
            return "NOMINAL".to_string();
        }
        let mut parts = Vec::new();
        if self.has_thermal_warn() {
            parts.push("THERMAL_WARN");
        }
        if self.has_thermal_crit() {
            parts.push("THERMAL_CRIT");
        }
        if self.has_power_cap() {
            parts.push("POWER_CAP");
        }
        if self.has_watchdog() {
            parts.push("WATCHDOG");
        }
        parts.join("|")
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SimplexSource {
    Arc2Hardware,
    #[default]
    PassiveGuard,
}

impl SimplexSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Arc2Hardware => "ARC2 HW",
            Self::PassiveGuard => "Passive",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SimplexStatus {
    pub profile: SimplexBoardProfile,
    pub source: SimplexSource,
    pub temp_soft_limit_c: u32,
    pub temp_hard_limit_c: u32,
    pub power_soft_limit_w: u32,
    pub veto_flags: SimplexVetoFlags,
    pub veto_events_total: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Arc2ProbeStatus {
    #[default]
    Disabled,
    Active,
    StandbyUnused,
    SkippedBusy,
    PermissionDenied,
    ReadError,
    Unsupported,
}

impl Arc2ProbeStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Unprobed (use --bar0)",
            Self::Active => "ACTIVE (CSM 0x1FEF0000)",
            Self::StandbyUnused => "Standby (ICCM free)",
            Self::SkippedBusy => "Skipped (device busy)",
            Self::PermissionDenied => "No /dev perms",
            Self::ReadError => "BAR0 read error",
            Self::Unsupported => "N/A (non-GS)",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Arc2SupervisorState {
    pub probe_status: Arc2ProbeStatus,
    pub active: bool,
    pub heartbeat: u32,
    pub telemetry_csm_addr: Option<u32>,
    pub pr0_noc0_xy: Option<(u8, u8)>,
    pub temp_soft_limit_c: u32,
    pub temp_hard_limit_c: u32,
    pub power_soft_limit_w: u32,
    pub live_temp_c: Option<f64>,
    pub live_power_w: Option<u32>,
    pub live_vcore_mv: Option<u32>,
    pub live_aiclk_mhz: Option<u32>,
    pub veto_flags: SimplexVetoFlags,
    pub veto_events_total: u32,
    pub board_profile: SimplexBoardProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamnedFwArtifact {
    pub name: String,
    pub target: String,
    pub filename: String,
    pub size_bytes: u64,
    pub budget_bytes: u64,
    pub within_budget: bool,
}

impl DamnedFwArtifact {
    pub fn budget_pct(&self) -> f64 {
        if self.budget_bytes == 0 {
            0.0
        } else {
            (self.size_bytes as f64 / self.budget_bytes as f64) * 100.0
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DamnedFwStackInfo {
    pub detected: bool,
    pub fw_dir: Option<String>,
    pub abi_version: Option<String>,
    pub shared_lib_present: bool,
    pub loader_present: bool,
    pub artifacts: Vec<DamnedFwArtifact>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuntimeStack {
    DamnedFwNative,
    TtMetal,
    TtSmiUmd,
    #[default]
    Custom,
}

impl RuntimeStack {
    pub fn label(self) -> &'static str {
        match self {
            Self::DamnedFwNative => "damned-fw",
            Self::TtMetal => "tt-metal",
            Self::TtSmiUmd => "tt-smi/UMD",
            Self::Custom => "custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardStatus {
    Active,
    Idle,
    Warm,
    Hot,
    Throttling,
    Degraded,
}

impl CardStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "ACTIVE",
            Self::Idle => "IDLE",
            Self::Warm => "WARM",
            Self::Hot => "HOT",
            Self::Throttling => "THROTTLE",
            Self::Degraded => "LINK WARN",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClockTelemetry {
    pub aiclk_mhz: Option<u32>,
    pub axiclk_mhz: Option<u32>,
    pub arcclk_mhz: Option<u32>,
    pub nominal_max_aiclk_mhz: u32,
}

impl ClockTelemetry {
    pub fn aiclk_pct(&self) -> f64 {
        match (self.aiclk_mhz, self.nominal_max_aiclk_mhz) {
            (Some(cur), max) if max > 0 => ((cur as f64 / max as f64) * 100.0).clamp(0.0, 100.0),
            _ => 0.0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SensorTelemetry {
    pub hwmon_name: Option<String>,
    pub hwmon_path: Option<String>,
    pub asic_temp_c: Option<f64>,
    pub asic_temp_max_c: Option<f64>,
    pub power_w: Option<f64>,
    pub power_max_w: Option<f64>,
    pub current_a: Option<f64>,
    pub current_max_a: Option<f64>,
    pub vcore_v: Option<f64>,
    pub vcore_max_v: Option<f64>,
    pub fan_rpm: Option<u32>,
    pub extra_sensors: Vec<(String, String)>,
}

pub fn safe_unit_ratio(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

impl SensorTelemetry {
    pub fn temp_ratio(&self) -> f64 {
        match (self.asic_temp_c, self.asic_temp_max_c) {
            (Some(t), Some(m)) if m > 0.0 => safe_unit_ratio(t / m),
            (Some(t), None) => safe_unit_ratio(t / 85.0),
            _ => 0.0,
        }
    }

    pub fn power_ratio(&self) -> f64 {
        match (self.power_w, self.power_max_w) {
            (Some(p), Some(m)) if m > 0.0 => safe_unit_ratio(p / m),
            _ => 0.0,
        }
    }

    pub fn current_ratio(&self) -> f64 {
        match (self.current_a, self.current_max_a) {
            (Some(c), Some(m)) if m > 0.0 => safe_unit_ratio(c / m),
            _ => 0.0,
        }
    }

    pub fn vcore_ratio(&self) -> f64 {
        match (self.vcore_v, self.vcore_max_v) {
            (Some(v), Some(m)) if m > 0.0 => safe_unit_ratio(v / m),
            _ => 0.0,
        }
    }

    pub fn thermal_headroom_c(&self) -> Option<f64> {
        Some(self.asic_temp_max_c? - self.asic_temp_c?)
    }

    pub fn apparent_vi_w(&self) -> Option<f64> {
        Some(self.vcore_v? * self.current_a?)
    }

    pub fn mhz_per_watt(&self, aiclk_mhz: Option<u32>) -> Option<f64> {
        let p = self.power_w?;
        if p <= 0.1 {
            return None;
        }
        Some(aiclk_mhz? as f64 / p)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FirmwareInfo {
    pub fw_bundle_ver: Option<String>,
    pub arc_fw_ver: Option<String>,
    pub ttflash_ver: Option<String>,
    pub eth_fw_ver: Option<String>,
    pub m3bl_fw_ver: Option<String>,
    pub m3app_fw_ver: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PcieBar {
    pub index: usize,
    pub start: u64,
    pub end: u64,
    pub size_bytes: u64,
    pub flags: u64,
    pub is_64bit: bool,
    pub is_prefetchable: bool,
    pub is_io: bool,
}

impl PcieBar {
    pub fn size_human(&self) -> String {
        if self.size_bytes >= 1024 * 1024 * 1024 {
            format!(
                "{:.1} GiB",
                self.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
            )
        } else if self.size_bytes >= 1024 * 1024 {
            format!("{:.0} MiB", self.size_bytes as f64 / (1024.0 * 1024.0))
        } else if self.size_bytes >= 1024 {
            format!("{:.0} KiB", self.size_bytes as f64 / 1024.0)
        } else {
            format!("{} B", self.size_bytes)
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AerCounters {
    pub correctable_total: u64,
    pub nonfatal_total: u64,
    pub fatal_total: u64,
    pub correctable_nonzero: Vec<(String, u64)>,
    pub nonfatal_nonzero: Vec<(String, u64)>,
    pub fatal_nonzero: Vec<(String, u64)>,
}

impl AerCounters {
    pub fn total_errors(&self) -> u64 {
        self.correctable_total + self.nonfatal_total + self.fatal_total
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PcieHop {
    pub bdf: String,
    pub current_speed: String,
    pub current_width: u32,
    pub current_gen: u8,
    pub is_endpoint: bool,
    pub shared_devices: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PcieInfo {
    pub bdf: String,
    pub vendor_id: String,
    pub device_id: String,
    pub subsystem_vendor: String,
    pub subsystem_device: String,
    pub revision: String,
    pub class_code: String,
    pub current_link_speed: String,
    pub max_link_speed: String,
    pub current_link_width: u32,
    pub max_link_width: u32,
    pub current_gen: u8,
    pub max_gen: u8,
    pub current_bw_gbs: f64,
    pub max_bw_gbs: f64,
    pub link_degraded: bool,
    pub power_state: String,
    pub d3cold_allowed: Option<bool>,
    pub numa_node: i32,
    pub local_cpulist: String,
    pub iommu_group: Option<String>,
    pub irq: Option<u32>,
    pub irq_count: u64,
    pub irq_rate_per_sec: f64,
    pub dma_mask_bits: Option<u32>,
    pub consistent_dma_mask_bits: Option<u32>,
    pub reset_method: Option<String>,
    pub bars: Vec<PcieBar>,
    pub aer: AerCounters,
    pub topology_hops: Vec<PcieHop>,
}

impl PcieInfo {
    pub fn link_summary(&self) -> String {
        if self.current_gen > 0 && self.current_link_width > 0 {
            format!("Gen{} x{}", self.current_gen, self.current_link_width)
        } else if !self.current_link_speed.is_empty() {
            format!("{} x{}", self.current_link_speed, self.current_link_width)
        } else {
            "N/A".to_string()
        }
    }

    pub fn max_link_summary(&self) -> String {
        if self.max_gen > 0 && self.max_link_width > 0 {
            format!("Gen{} x{}", self.max_gen, self.max_link_width)
        } else if !self.max_link_speed.is_empty() {
            format!("{} x{}", self.max_link_speed, self.max_link_width)
        } else {
            "N/A".to_string()
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: u32,
    pub uid: u32,
    pub user: String,
    pub comm: String,
    pub cmdline: String,
    pub state: String,
    pub threads: u32,
    pub rss_kb: u64,
    pub vmsize_kb: u64,
    pub cpu_time_secs: f64,
    pub card_ordinals: Vec<u32>,
    pub fd_count: usize,
    pub runtime_stack: RuntimeStack,
    pub watcher_files: Vec<String>,
    pub fw_artifacts: Vec<String>,
}

impl ProcessInfo {
    pub fn rss_human(&self) -> String {
        if self.rss_kb >= 1024 * 1024 {
            format!("{:.2} GiB", self.rss_kb as f64 / (1024.0 * 1024.0))
        } else if self.rss_kb >= 1024 {
            format!("{:.1} MiB", self.rss_kb as f64 / 1024.0)
        } else {
            format!("{} KiB", self.rss_kb)
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KmdInfo {
    pub loaded: bool,
    pub version: String,
    pub initstate: String,
    pub refcnt: i64,
    pub coresize_bytes: u64,
    pub srcversion: String,
    pub taint: String,
    pub p2p_dmabuf_capable: bool,
    pub active_overrides: Vec<(String, String)>,
    pub parameters: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HostSensor {
    pub chip: String,
    pub label: String,
    pub temp_c: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HostInfo {
    pub hostname: String,
    pub kernel: String,
    pub uptime_secs: f64,
    pub load_avg: (f64, f64, f64),
    pub mem_total_mb: u64,
    pub mem_used_mb: u64,
    pub swap_total_mb: u64,
    pub swap_used_mb: u64,
    pub cpu_count: usize,
    pub cpu_util_pct: f64,
    pub per_cpu_util: Vec<f64>,
    pub disk_read_mbs: f64,
    pub disk_write_mbs: f64,
    pub chassis_sensors: Vec<HostSensor>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NetInterfaceInfo {
    pub name: String,
    pub operstate: String,
    pub speed_mbps: Option<u32>,
    pub mac_addr: String,
    pub pcie_bdf: Option<String>,
    pub is_loopback: bool,
    pub is_virtual: bool,
    pub rx_bytes_total: u64,
    pub tx_bytes_total: u64,
    pub rx_bytes_per_sec: f64,
    pub tx_bytes_per_sec: f64,
    pub rx_packets_per_sec: f64,
    pub tx_packets_per_sec: f64,
    pub rx_errors: u64,
    pub tx_errors: u64,
    pub rx_drops: u64,
    pub tx_drops: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListeningSocket {
    pub proto: String,
    pub local_addr: String,
    pub port: u16,
    pub inode: u64,
    pub owner_pid: Option<u32>,
    pub owner_comm: Option<String>,
    pub is_tt_process: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NetworkTelemetry {
    pub interfaces: Vec<NetInterfaceInfo>,
    pub listening_sockets: Vec<ListeningSocket>,
    pub total_rx_bytes_per_sec: f64,
    pub total_tx_bytes_per_sec: f64,
}

impl HostInfo {
    pub fn uptime_human(&self) -> String {
        let total = self.uptime_secs as u64;
        let days = total / 86400;
        let hours = (total % 86400) / 3600;
        let mins = (total % 3600) / 60;
        if days > 0 {
            format!("{}d {:02}h {:02}m", days, hours, mins)
        } else {
            format!("{}h {:02}m", hours, mins)
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DamnedLiveMetrics {
    pub scenario: String,
    pub guard_mode: String,
    pub active_tiles: u32,
    pub waves_completed: u64,
    pub waves_per_sec: f64,
    pub chip_p50_us: f64,
    pub spikes_total: u64,
    pub noc0_pkts: u64,
    pub noc1_pkts: u64,
    pub ooo_errors: u64,
    pub per_tile_util: Option<Vec<f64>>,
    pub source_path: String,
    pub stale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CardSnapshot {
    pub ordinal: u32,
    pub dev_path: String,
    pub dev_major_minor: String,
    pub card_type: String,
    pub arch: SiliconArch,
    pub serial: String,
    pub clocks: ClockTelemetry,
    pub sensors: SensorTelemetry,
    pub firmware: FirmwareInfo,
    pub harvesting: Option<GrayskullHarvestMap>,
    pub arc2: Arc2SupervisorState,
    pub simplex: SimplexStatus,
    pub live_fw: Option<DamnedLiveMetrics>,
    pub flock_file_present: bool,
    pub flock_holder_pid: Option<u32>,
    pub pcie: PcieInfo,
    pub status: CardStatus,
    pub attached_pids: Vec<u32>,
    pub raw_sysfs_attrs: Vec<(String, String)>,
}

impl CardSnapshot {
    pub fn arch_specs(&self) -> ArchSpecs {
        self.arch.specs(&self.card_type)
    }

    pub fn active_tensix_cores(&self) -> usize {
        self.harvesting
            .as_ref()
            .map(|h| h.active_tiles)
            .unwrap_or_else(|| self.arch_specs().active_tensix_cores)
    }

    pub fn active_rv32_cores(&self) -> usize {
        self.harvesting
            .as_ref()
            .map(|h| h.active_rv32_cores)
            .unwrap_or_else(|| self.arch_specs().total_rv32_cores())
    }

    pub fn harvested_row_flags(&self) -> Vec<bool> {
        let specs = self.arch_specs();
        if let Some(ref h) = self.harvesting
            && h.harvested_row_flags.len() == specs.tensix_rows
        {
            return h.harvested_row_flags.to_vec();
        }
        let harvested_start = specs.tensix_rows.saturating_sub(specs.harvested_rows);
        (0..specs.tensix_rows)
            .map(|r| r >= harvested_start && specs.harvested_rows > 0)
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetSnapshot {
    pub timestamp: DateTime<Local>,
    pub demo_mode: bool,
    pub bar0_probe_enabled: bool,
    pub host: HostInfo,
    pub network: NetworkTelemetry,
    pub kmd: KmdInfo,
    pub damned_fw: DamnedFwStackInfo,
    pub cards: Vec<CardSnapshot>,
    pub processes: Vec<ProcessInfo>,
    pub total_power_w: f64,
    pub total_power_max_w: f64,
    pub peak_temp_c: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MetricStats {
    pub min: f64,
    pub max: f64,
    pub sum: f64,
    pub count: u64,
    pub current: f64,
}

impl MetricStats {
    pub fn push(&mut self, value: f64) {
        if !value.is_finite() {
            return;
        }
        if self.count == 0 {
            self.min = value;
            self.max = value;
        } else {
            if value < self.min {
                self.min = value;
            }
            if value > self.max {
                self.max = value;
            }
        }
        self.sum += value;
        self.count += 1;
        self.current = value;
    }

    pub fn avg(&self) -> f64 {
        if self.count == 0 {
            0.0
        } else {
            self.sum / self.count as f64
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CardHistory {
    pub temp_c: VecDeque<f64>,
    pub power_w: VecDeque<f64>,
    pub current_a: VecDeque<f64>,
    pub vcore_mv: VecDeque<f64>,
    pub aiclk_mhz: VecDeque<f64>,
    pub irq_rate: VecDeque<f64>,
    pub temp_stats: MetricStats,
    pub power_stats: MetricStats,
    pub current_stats: MetricStats,
    pub vcore_stats: MetricStats,
    pub aiclk_stats: MetricStats,
}

impl CardHistory {
    pub fn record(&mut self, card: &CardSnapshot) {
        if let Some(t) = card.sensors.asic_temp_c {
            push_bounded(&mut self.temp_c, t, HISTORY_CAPACITY);
            self.temp_stats.push(t);
        }
        if let Some(p) = card.sensors.power_w {
            push_bounded(&mut self.power_w, p, HISTORY_CAPACITY);
            self.power_stats.push(p);
        }
        if let Some(c) = card.sensors.current_a {
            push_bounded(&mut self.current_a, c, HISTORY_CAPACITY);
            self.current_stats.push(c);
        }
        if let Some(v) = card.sensors.vcore_v {
            let mv = v * 1000.0;
            push_bounded(&mut self.vcore_mv, mv, HISTORY_CAPACITY);
            self.vcore_stats.push(mv);
        }
        if let Some(clk) = card.clocks.aiclk_mhz {
            let mhz = clk as f64;
            push_bounded(&mut self.aiclk_mhz, mhz, HISTORY_CAPACITY);
            self.aiclk_stats.push(mhz);
        }
        push_bounded(
            &mut self.irq_rate,
            card.pcie.irq_rate_per_sec,
            HISTORY_CAPACITY,
        );
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

pub const CORE_HISTORY_CAPACITY: usize = 48;

#[derive(Debug, Clone)]
pub struct TensixCoreGrid {
    pub rows: usize,
    pub cols: usize,
    pub harvested_rows: usize,
    pub harvested_row_flags: Vec<bool>,
    pub row_noc_y: Vec<usize>,
    pub col_noc_x: Vec<usize>,
    pub cores: Vec<Option<f64>>,
    pub prev_cores: Vec<Option<f64>>,
    pub recent_frames: VecDeque<Vec<Option<f64>>>,
    pub aggregate_history: VecDeque<f64>,
    pub tick: u64,
}

impl TensixCoreGrid {
    pub fn from_card(card: &CardSnapshot) -> Self {
        let specs = card.arch_specs();
        let total = specs.tensix_rows * specs.tensix_cols;
        let harvested_row_flags = card.harvested_row_flags();
        let harvested_rows = harvested_row_flags.iter().filter(|&&h| h).count();
        let row_noc_y: Vec<usize> =
            if card.arch == SiliconArch::Grayskull && specs.tensix_rows == 10 {
                GS_TENSIX_NOC_Y.iter().map(|&y| y as usize).collect()
            } else {
                (0..specs.tensix_rows).collect()
            };
        let col_noc_x: Vec<usize> = if card.arch == SiliconArch::Grayskull {
            (1..=specs.tensix_cols).collect()
        } else {
            (0..specs.tensix_cols).collect()
        };

        let mut cores = Vec::with_capacity(total);
        for &harvested in &harvested_row_flags {
            for _c in 0..specs.tensix_cols {
                cores.push(if harvested { None } else { Some(0.0) });
            }
        }
        let prev_cores = cores.clone();
        let mut grid = Self {
            rows: specs.tensix_rows,
            cols: specs.tensix_cols,
            harvested_rows,
            harvested_row_flags,
            row_noc_y,
            col_noc_x,
            cores,
            prev_cores,
            recent_frames: VecDeque::with_capacity(CORE_HISTORY_CAPACITY),
            aggregate_history: VecDeque::with_capacity(HISTORY_CAPACITY),
            tick: 0,
        };
        grid.update(card);
        grid
    }

    pub fn update(&mut self, card: &CardSnapshot) {
        self.tick += 1;
        let specs = card.arch_specs();
        let new_flags = card.harvested_row_flags();
        if self.rows != specs.tensix_rows
            || self.cols != specs.tensix_cols
            || self.harvested_row_flags != new_flags
        {
            *self = Self::from_card(card);
            return;
        }

        self.prev_cores.clone_from(&self.cores);

        let base_util = estimate_chip_utilization(card);
        let t = self.tick as f64 * 0.34;
        let seed = (card.ordinal as f64 + 1.0) * 1.37;

        // Spread scales with activity so idle cards stay calm and active cards show dynamic systolic dispatch
        let dynamic_amp = if base_util < 0.12 {
            0.08
        } else {
            (0.18 + 0.24 * base_util).min(0.38)
        };

        let mut active_sum = 0.0_f64;
        let mut active_n = 0usize;
        let sidecar_tiles = card
            .live_fw
            .as_ref()
            .filter(|m| !m.stale)
            .and_then(|m| m.per_tile_util.as_deref());
        let mut active_tile_cursor = 0usize;

        for r in 0..self.rows {
            let is_harvested = self.harvested_row_flags.get(r).copied().unwrap_or(false);
            for c in 0..self.cols {
                let idx = r * self.cols + c;
                if is_harvested {
                    self.cores[idx] = None;
                    continue;
                }

                let target = if let Some(tile_vals) = sidecar_tiles {
                    let v = tile_vals
                        .get(active_tile_cursor)
                        .copied()
                        .unwrap_or(base_util);
                    active_tile_cursor += 1;
                    safe_unit_ratio(v)
                } else {
                    let rf = r as f64;
                    let cf = c as f64;
                    // 2D Torus NoC traveling dispatch waves (diagonal systolic + row/col multicast)
                    let wave_diag = (t * 0.85 + rf * 0.52 + cf * 0.38 + seed).sin();
                    let wave_noc = (t * 0.55 - rf * 0.31 + cf * 0.61 + seed * 1.7).cos();
                    let cluster_pulse =
                        ((t * 0.32 + (rf * 0.7).sin() * 1.8 + (cf * 0.55).cos() * 1.8 + seed)
                            .sin())
                            * 0.65;
                    let spatial = (0.45 * wave_diag + 0.35 * wave_noc + 0.20 * cluster_pulse)
                        .clamp(-1.0, 1.0);
                    (base_util + spatial * dynamic_amp).clamp(0.0, 1.0)
                };

                // Smooth exponential transition so squares visually fill up & drain cleanly
                let next = if self.tick == 1 {
                    target
                } else {
                    let prev = self.cores[idx].unwrap_or(target);
                    prev + (target - prev) * 0.42
                };
                let clamped = next.clamp(0.0, 1.0);
                self.cores[idx] = Some(clamped);
                active_sum += clamped;
                active_n += 1;
            }
        }

        if self.recent_frames.len() >= CORE_HISTORY_CAPACITY {
            self.recent_frames.pop_front();
        }
        self.recent_frames.push_back(self.cores.clone());

        let avg_pct = if active_n > 0 {
            (active_sum / active_n as f64) * 100.0
        } else {
            0.0
        };
        push_bounded(&mut self.aggregate_history, avg_pct, HISTORY_CAPACITY);
    }

    pub fn core_history_pct(&self, r: usize, c: usize) -> Vec<u64> {
        let idx = r * self.cols + c;
        self.recent_frames
            .iter()
            .map(|frame| {
                frame
                    .get(idx)
                    .copied()
                    .flatten()
                    .map(|u| (u * 100.0).round() as u64)
                    .unwrap_or(0)
            })
            .collect()
    }

    pub fn get(&self, r: usize, c: usize) -> Option<f64> {
        self.cores.get(r * self.cols + c).copied().flatten()
    }

    pub fn noc0_xy(&self, r: usize, c: usize) -> (usize, usize) {
        let x = self.col_noc_x.get(c).copied().unwrap_or(c);
        let y = self.row_noc_y.get(r).copied().unwrap_or(r);
        (x, y)
    }

    pub fn grayskull_noc1_xy(&self, r: usize, c: usize) -> (usize, usize) {
        let (x0, y0) = self.noc0_xy(r, c);
        (12usize.saturating_sub(x0), 11usize.saturating_sub(y0))
    }

    pub fn delta(&self, r: usize, c: usize) -> f64 {
        let cur = self.get(r, c).unwrap_or(0.0);
        let prev = self
            .prev_cores
            .get(r * self.cols + c)
            .copied()
            .flatten()
            .unwrap_or(cur);
        cur - prev
    }

    pub fn active_count(&self) -> usize {
        self.cores.iter().filter(|c| c.is_some()).count()
    }

    pub fn avg_util(&self) -> f64 {
        let mut sum = 0.0;
        let mut n = 0usize;
        for v in self.cores.iter().flatten() {
            sum += *v;
            n += 1;
        }
        if n == 0 { 0.0 } else { sum / n as f64 }
    }

    pub fn peak_core(&self) -> (usize, usize, f64) {
        let mut best = (0usize, 0usize, 0.0_f64);
        for r in 0..self.rows {
            for c in 0..self.cols {
                if let Some(u) = self.get(r, c)
                    && u > best.2
                {
                    best = (r, c, u);
                }
            }
        }
        best
    }

    pub fn min_active_util(&self) -> f64 {
        let mut lo = 1.0_f64;
        let mut found = false;
        for v in self.cores.iter().flatten() {
            if *v < lo {
                lo = *v;
            }
            found = true;
        }
        if found { lo } else { 0.0 }
    }

    pub fn rising_and_falling(&self) -> (usize, usize) {
        let mut rising = 0usize;
        let mut falling = 0usize;
        for r in 0..self.rows {
            for c in 0..self.cols {
                if self.get(r, c).is_some() {
                    let d = self.delta(r, c);
                    if d > 0.015 {
                        rising += 1;
                    } else if d < -0.015 {
                        falling += 1;
                    }
                }
            }
        }
        (rising, falling)
    }

    /// Returns counts in 4 buckets: [Idle 0-25%, Low 25-50%, High 50-75%, Peak 75-100%]
    pub fn histogram_4buckets(&self) -> [usize; 4] {
        let mut b = [0usize; 4];
        for v in self.cores.iter().flatten() {
            if *v < 0.25 {
                b[0] += 1;
            } else if *v < 0.50 {
                b[1] += 1;
            } else if *v < 0.75 {
                b[2] += 1;
            } else {
                b[3] += 1;
            }
        }
        b
    }

    pub fn row_avg(&self, r: usize) -> Option<f64> {
        let mut sum = 0.0;
        let mut n = 0usize;
        for c in 0..self.cols {
            if let Some(u) = self.get(r, c) {
                sum += u;
                n += 1;
            }
        }
        if n == 0 { None } else { Some(sum / n as f64) }
    }
}

pub fn estimate_chip_utilization(card: &CardSnapshot) -> f64 {
    let pwr_ratio = card.sensors.power_ratio();
    let curr_ratio = card.sensors.current_ratio();
    let clk_ratio = (card.clocks.aiclk_pct() / 100.0).clamp(0.0, 1.0);
    let has_procs = !card.attached_pids.is_empty();

    if !has_procs && pwr_ratio < 0.20 {
        return (pwr_ratio * 0.45).clamp(0.02, 0.14);
    }

    let proc_floor = if has_procs { 0.22 } else { 0.0 };
    let weighted = 0.48 * pwr_ratio + 0.22 * curr_ratio + 0.30 * clk_ratio;
    weighted.max(proc_floor).clamp(0.03, 0.98)
}

fn push_bounded(buf: &mut VecDeque<f64>, val: f64, cap: usize) {
    if buf.len() >= cap {
        buf.pop_front();
    }
    buf.push_back(val);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventSeverity {
    Info,
    Warn,
    Crit,
}

impl EventSeverity {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Crit => "CRIT",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventEntry {
    pub timestamp: DateTime<Local>,
    pub card_ordinal: Option<u32>,
    pub severity: EventSeverity,
    pub message: String,
}

pub fn pcie_speed_to_gen_and_gbs_per_lane(speed: &str) -> (u8, f64) {
    let s = speed.trim();
    if s.starts_with("2.5") {
        (1, 0.25)
    } else if s.starts_with("5.0") || s.starts_with("5 ") {
        (2, 0.5)
    } else if s.starts_with("8.0") || s.starts_with("8 ") {
        (3, 0.985)
    } else if s.starts_with("16.0") || s.starts_with("16 ") {
        (4, 1.969)
    } else if s.starts_with("32.0") || s.starts_with("32 ") {
        (5, 3.938)
    } else if s.starts_with("64.0") || s.starts_with("64 ") {
        (6, 7.563)
    } else {
        (0, 0.0)
    }
}

pub fn compute_card_status(
    sensors: &SensorTelemetry,
    pcie: &PcieInfo,
    clocks: &ClockTelemetry,
    attached_pids: &[u32],
) -> CardStatus {
    let temp = sensors.asic_temp_c.unwrap_or(0.0);
    let temp_max = sensors.asic_temp_max_c.unwrap_or(75.0);
    let power_ratio = sensors.power_ratio();

    if temp >= temp_max - 1.0 && temp > 0.0 {
        CardStatus::Throttling
    } else if temp >= temp_max - 8.0 && temp > 0.0 {
        CardStatus::Hot
    } else if pcie.aer.fatal_total > 0 || pcie.aer.nonfatal_total > 0 {
        CardStatus::Degraded
    } else if !attached_pids.is_empty() || power_ratio >= 0.40 || clocks.aiclk_pct() >= 75.0 {
        if temp >= temp_max - 18.0 && temp > 58.0 {
            CardStatus::Warm
        } else {
            CardStatus::Active
        }
    } else if pcie.link_degraded {
        CardStatus::Degraded
    } else {
        CardStatus::Idle
    }
}
