//! Flight Recorder CSV Replay Collector (`tt-top --replay <trace.csv>`).
//!
//! Parses RFC 4180 CSV files recorded by `FlightRecorder` (both v0.2.0 20-column and
//! v0.3.0 23-column schemas), groups rows by timestamp into multi-card `FleetSnapshot`
//! frames, and supports looping playback plus manual forward/backward frame stepping.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local};

use super::sysfs::sanitize_display;
use super::types::{
    AerCounters, Arc2ProbeStatus, Arc2SupervisorState, CardSnapshot, CardStatus, ClockTelemetry,
    DamnedFwStackInfo, FirmwareInfo, FleetSnapshot, HostInfo, KmdInfo, NetInterfaceInfo,
    NetworkTelemetry, PcieInfo, SensorTelemetry, SiliconArch, SimplexBoardProfile, SimplexSource,
    SimplexStatus, SimplexVetoFlags, compute_card_status,
};

const MAX_REPLAY_BYTES: u64 = 64 * 1024 * 1024;
const MAX_REPLAY_FRAMES: usize = 100_000;

pub struct ReplayCollector {
    pub path: String,
    frames: Vec<FleetSnapshot>,
    cursor: usize,
    advanced_once: bool,
}

impl ReplayCollector {
    pub fn from_csv_path(path: &Path) -> Result<Self> {
        let meta = fs::metadata(path)
            .with_context(|| format!("Failed to stat replay CSV: {}", path.display()))?;
        if meta.len() > MAX_REPLAY_BYTES {
            bail!(
                "Replay CSV '{}' exceeds maximum supported size ({} MiB)",
                path.display(),
                MAX_REPLAY_BYTES / (1024 * 1024)
            );
        }
        let raw = fs::read_to_string(path)
            .with_context(|| format!("Failed to read replay CSV: {}", path.display()))?;
        let frames = parse_replay_csv(&raw)?;
        if frames.is_empty() {
            bail!(
                "Replay CSV '{}' contains no valid telemetry rows",
                path.display()
            );
        }
        Ok(Self {
            path: sanitize_display(&path.display().to_string()),
            frames,
            cursor: 0,
            advanced_once: false,
        })
    }

    pub fn from_csv_str(raw: &str, label: &str) -> Result<Self> {
        let frames = parse_replay_csv(raw)?;
        if frames.is_empty() {
            bail!("Replay CSV '{label}' contains no valid telemetry rows");
        }
        Ok(Self {
            path: sanitize_display(label),
            frames,
            cursor: 0,
            advanced_once: false,
        })
    }

    pub fn total_frames(&self) -> usize {
        self.frames.len()
    }

    pub fn current_frame_index(&self) -> usize {
        self.cursor
    }

    pub fn step_forward(&mut self) -> FleetSnapshot {
        if !self.frames.is_empty() {
            self.cursor = (self.cursor + 1) % self.frames.len();
            self.advanced_once = true;
        }
        self.current_snapshot()
    }

    pub fn step_backward(&mut self) -> FleetSnapshot {
        if !self.frames.is_empty() {
            self.cursor = (self.cursor + self.frames.len() - 1) % self.frames.len();
            self.advanced_once = true;
        }
        self.current_snapshot()
    }

    pub fn current_snapshot(&self) -> FleetSnapshot {
        self.frames[self.cursor].clone()
    }

    pub fn collect(&mut self) -> FleetSnapshot {
        if !self.advanced_once {
            self.advanced_once = true;
            return self.current_snapshot();
        }
        self.step_forward()
    }
}

/// Parses RFC 4180 CSV content written by `FlightRecorder` into ordered `FleetSnapshot` frames.
pub fn parse_replay_csv(raw: &str) -> Result<Vec<FleetSnapshot>> {
    let mut lines = raw.lines().filter(|l| !l.trim().is_empty());
    let Some(header_line) = lines.next() else {
        return Ok(Vec::new());
    };
    let headers = parse_csv_row(header_line);
    if headers.len() < 16 || headers[0].trim() != "timestamp" {
        bail!(
            "Unrecognized replay CSV header (expected tt-top FlightRecorder CSV starting with 'timestamp')"
        );
    }

    struct ReplayFrameGroup {
        ts_str: String,
        timestamp: DateTime<Local>,
        host_cpu_pct: f64,
        net_rx_mbps: f64,
        net_tx_mbps: f64,
        cards: BTreeMap<u32, CardSnapshot>,
    }

    // Group rows by timestamp preserving chronological order of appearance
    let mut groups: Vec<ReplayFrameGroup> = Vec::new();

    for line in lines {
        let cols = parse_csv_row(line);
        if cols.len() < 20 {
            continue;
        }
        let ts_str = cols[0].trim().to_string();
        let timestamp = DateTime::parse_from_rfc3339(&ts_str)
            .map(|dt| dt.with_timezone(&Local))
            .unwrap_or_else(|_| Local::now());

        let Ok(ordinal) = cols[1].trim().parse::<u32>() else {
            continue;
        };
        let card_type = sanitize_display(&cols[2]);
        let arch = SiliconArch::from_name(&cols[3]);
        let specs = arch.specs(&card_type);

        let asic_temp_c = parse_finite_f64(&cols[5]);
        let power_w = parse_finite_f64(&cols[6]);
        let power_max_w = parse_finite_f64(&cols[7])
            .filter(|&v| v > 0.0)
            .or(Some(specs.nominal_tdp_w));
        let current_a = parse_finite_f64(&cols[8]);
        let vcore_v = parse_finite_f64(&cols[9]);
        let aiclk_mhz = cols[10].trim().parse::<u32>().ok();
        let pcie_gen = cols[11].trim().parse::<u8>().unwrap_or(0).min(7);
        let pcie_width = cols[12].trim().parse::<u32>().unwrap_or(0).min(64);
        let link_degraded = cols[13].trim().eq_ignore_ascii_case("true");
        let aer_total = cols[14].trim().parse::<u64>().unwrap_or(0);
        let host_cpu_pct = parse_finite_f64(&cols[17]).unwrap_or(0.0).clamp(0.0, 100.0);
        let net_rx_mbps = parse_finite_f64(&cols[18]).unwrap_or(0.0).max(0.0);
        let net_tx_mbps = parse_finite_f64(&cols[19]).unwrap_or(0.0).max(0.0);

        // Optional v0.3.0 columns: active_tensix (20), simplex_veto (21), arc2_active (22)
        let simplex_bits = cols
            .get(21)
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let arc2_active = cols
            .get(22)
            .map(|s| s.trim() == "1" || s.trim().eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        let lane_bw = match pcie_gen {
            1 => 0.25,
            2 => 0.5,
            3 => 0.985,
            4 => 1.969,
            5 => 3.938,
            6 => 7.563,
            _ => 0.0,
        };
        let current_bw_gbs = lane_bw * pcie_width as f64;
        let max_gen = if arch == SiliconArch::Blackhole { 5 } else { 4 };
        let max_lane_bw = if max_gen == 5 { 3.938 } else { 1.969 };

        let sensors = SensorTelemetry {
            hwmon_name: Some(arch.as_str().to_ascii_lowercase()),
            hwmon_path: Some("replay-csv".into()),
            asic_temp_c,
            asic_temp_max_c: Some(specs.nominal_temp_max_c),
            power_w,
            power_max_w,
            current_a,
            current_max_a: Some(specs.nominal_tdc_a),
            vcore_v,
            vcore_max_v: Some(specs.nominal_vcore_max_v),
            fan_rpm: None,
            extra_sensors: vec![],
        };
        let clocks = ClockTelemetry {
            aiclk_mhz,
            axiclk_mhz: None,
            arcclk_mhz: None,
            nominal_max_aiclk_mhz: specs.nominal_max_aiclk_mhz,
        };
        let pcie = PcieInfo {
            bdf: format!("replay:{ordinal:02}:00.0"),
            current_link_speed: format!("Gen{pcie_gen}"),
            max_link_speed: format!("Gen{max_gen}"),
            current_link_width: pcie_width,
            max_link_width: 16,
            current_gen: pcie_gen,
            max_gen,
            current_bw_gbs,
            max_bw_gbs: max_lane_bw * 16.0,
            link_degraded,
            power_state: "D0".into(),
            aer: AerCounters {
                correctable_total: aer_total,
                ..Default::default()
            },
            ..Default::default()
        };

        let parsed_status = match cols[4].trim().to_ascii_uppercase().as_str() {
            "ACTIVE" => CardStatus::Active,
            "IDLE" => CardStatus::Idle,
            "WARM" => CardStatus::Warm,
            "HOT" => CardStatus::Hot,
            "THROTTLE" => CardStatus::Throttling,
            "LINK WARN" => CardStatus::Degraded,
            _ => compute_card_status(&sensors, &pcie, &clocks, &[]),
        };

        let profile = SimplexBoardProfile::from_card(arch, &card_type);
        let veto_flags = SimplexVetoFlags::from_bits(simplex_bits);
        let arc2 = Arc2SupervisorState {
            probe_status: if arc2_active {
                Arc2ProbeStatus::Active
            } else {
                Arc2ProbeStatus::Disabled
            },
            active: arc2_active,
            veto_flags,
            board_profile: profile,
            ..Default::default()
        };
        let simplex = SimplexStatus {
            profile,
            source: if arc2_active {
                SimplexSource::Arc2Hardware
            } else {
                SimplexSource::PassiveGuard
            },
            temp_soft_limit_c: specs.simplex_temp_warn_c,
            temp_hard_limit_c: specs.simplex_temp_crit_c,
            power_soft_limit_w: specs.simplex_power_cap_w,
            veto_flags,
            veto_events_total: u32::from(!veto_flags.is_nominal()),
        };

        let card = CardSnapshot {
            ordinal,
            dev_path: format!("/dev/tenstorrent/{ordinal}"),
            dev_major_minor: format!("234:{ordinal}"),
            card_type,
            arch,
            serial: format!("REPLAY-TT{ordinal}"),
            clocks,
            sensors,
            firmware: FirmwareInfo {
                fw_bundle_ver: Some("replay".into()),
                ..Default::default()
            },
            harvesting: None,
            arc2,
            simplex,
            live_fw: None,
            flock_file_present: false,
            flock_holder_pid: None,
            pcie,
            status: parsed_status,
            attached_pids: vec![],
            raw_sysfs_attrs: vec![("source".into(), "flight-recorder-replay".into())],
        };

        if let Some(last) = groups.last_mut()
            && last.ts_str == ts_str
            && !last.cards.contains_key(&ordinal)
        {
            last.cards.insert(ordinal, card);
        } else {
            if groups.len() >= MAX_REPLAY_FRAMES {
                break;
            }
            let mut map = BTreeMap::new();
            map.insert(ordinal, card);
            groups.push(ReplayFrameGroup {
                ts_str,
                timestamp,
                host_cpu_pct,
                net_rx_mbps,
                net_tx_mbps,
                cards: map,
            });
        }
    }

    let mut frames = Vec::with_capacity(groups.len());
    for g in groups {
        let ReplayFrameGroup {
            timestamp,
            host_cpu_pct,
            net_rx_mbps,
            net_tx_mbps,
            cards: card_map,
            ..
        } = g;
        let cards: Vec<CardSnapshot> = card_map.into_values().collect();
        let total_power_w: f64 = cards.iter().filter_map(|c| c.sensors.power_w).sum();
        let total_power_max_w: f64 = cards.iter().filter_map(|c| c.sensors.power_max_w).sum();
        let peak_temp_c: f64 = cards
            .iter()
            .filter_map(|c| c.sensors.asic_temp_c)
            .fold(0.0_f64, f64::max);

        let rx_bps = net_rx_mbps * 1_000_000.0 / 8.0;
        let tx_bps = net_tx_mbps * 1_000_000.0 / 8.0;

        frames.push(FleetSnapshot {
            timestamp,
            demo_mode: false,
            bar0_probe_enabled: false,
            host: HostInfo {
                hostname: "replay-trace".into(),
                kernel: "flight-recorder".into(),
                cpu_count: 1,
                cpu_util_pct: host_cpu_pct,
                per_cpu_util: vec![host_cpu_pct],
                ..Default::default()
            },
            network: NetworkTelemetry {
                interfaces: vec![NetInterfaceInfo {
                    name: "replay0".into(),
                    operstate: "up".into(),
                    rx_bytes_per_sec: rx_bps,
                    tx_bytes_per_sec: tx_bps,
                    ..Default::default()
                }],
                listening_sockets: vec![],
                total_rx_bytes_per_sec: rx_bps,
                total_tx_bytes_per_sec: tx_bps,
            },
            kmd: KmdInfo {
                loaded: true,
                version: "replay".into(),
                initstate: "recorded".into(),
                ..Default::default()
            },
            damned_fw: DamnedFwStackInfo::default(),
            cards,
            processes: vec![],
            total_power_w,
            total_power_max_w,
            peak_temp_c,
        });
    }

    Ok(frames)
}

/// Strict RFC 4180 single-line CSV parser supporting quoted commas and escaped `""`.
pub fn parse_csv_row(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    let mut in_quotes = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(ch);
            }
        } else {
            match ch {
                ',' => {
                    fields.push(std::mem::take(&mut cur));
                }
                '"' if cur.is_empty() => {
                    in_quotes = true;
                }
                '\r' => {}
                _ => cur.push(ch),
            }
        }
    }
    fields.push(cur);
    fields
}

fn parse_finite_f64(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}
