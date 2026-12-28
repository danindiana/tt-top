//! Zero-contention live sidecar telemetry bridge for `tt-damned-fw` workloads.
//!
//! Passively reads JSON sidecar snapshots written by `damned-loader` or `tt-damned`
//! (e.g. `/dev/shm/tt_damned_live_dev{N}.json`, `/tmp/tt_damned_live_dev{N}.json`,
//! or an explicit `--watch-metrics <path>`), without ever opening `/dev/tenstorrent/*`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

use super::sysfs::sanitize_display;
use super::types::DamnedLiveMetrics;

const DEFAULT_MAX_AGE_SECS: u64 = 15;
const MAX_SIDECAR_FILE_BYTES: u64 = 512 * 1024;

/// Attempts to read live `tt-damned-fw` telemetry for a card ordinal.
/// When `watch_path` is explicitly provided, reads that file (or `<dir>/tt_damned_live_dev{ordinal}.json`)
/// without strict staleness expiry; otherwise checks `/dev/shm` and `/tmp` with a 15-second freshness window.
pub fn read_damned_live_metrics(
    ordinal: u32,
    watch_path: Option<&Path>,
) -> Option<DamnedLiveMetrics> {
    if let Some(p) = watch_path {
        let candidate = if p.is_dir() {
            let dev_file = p.join(format!("tt_damned_live_dev{ordinal}.json"));
            if dev_file.is_file() {
                dev_file
            } else {
                p.join(format!("dev{ordinal}.json"))
            }
        } else {
            p.to_path_buf()
        };
        return read_sidecar_file(&candidate, ordinal, None);
    }

    let candidates = [
        PathBuf::from(format!("/dev/shm/tt_damned_live_dev{ordinal}.json")),
        PathBuf::from(format!("/tmp/tt_damned_live_dev{ordinal}.json")),
    ];
    for c in &candidates {
        if let Some(m) = read_sidecar_file(c, ordinal, Some(DEFAULT_MAX_AGE_SECS)) {
            return Some(m);
        }
    }
    None
}

fn read_sidecar_file(
    path: &Path,
    expected_ordinal: u32,
    max_age_secs: Option<u64>,
) -> Option<DamnedLiveMetrics> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_SIDECAR_FILE_BYTES {
        return None;
    }

    let age_secs = meta
        .modified()
        .ok()
        .and_then(|mt| SystemTime::now().duration_since(mt).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let stale = max_age_secs.is_some_and(|limit| age_secs > limit);
    if max_age_secs.is_some() && age_secs > max_age_secs.unwrap_or(0).saturating_mul(4) {
        return None;
    }

    let raw = fs::read_to_string(path).ok()?;
    let mut parsed = parse_damned_live_json(&raw, expected_ordinal)?;
    parsed.source_path = sanitize_display(&path.display().to_string());
    parsed.stale = stale;
    Some(parsed)
}

/// Parses either a live `tt_damned_live_dev{N}.json` sidecar or a `damned-loader --json` output.
/// Enforces finite numbers, non-negative bounds, and sanitized display strings.
pub fn parse_damned_live_json(raw: &str, expected_ordinal: u32) -> Option<DamnedLiveMetrics> {
    let val: Value = serde_json::from_str(raw).ok()?;
    let obj = val.as_object()?;

    // If the JSON specifies a dev_id / ordinal, ensure it is non-negative and matches expected_ordinal
    if let Some(raw_id) = obj
        .get("dev_id")
        .or_else(|| obj.get("device"))
        .or_else(|| obj.get("ordinal"))
        && let Some(dev_id) = raw_id.as_i64()
        && dev_id != expected_ordinal as i64
    {
        return None;
    }

    let scenario = obj
        .get("scenario")
        .or_else(|| obj.get("workload"))
        .or_else(|| obj.get("name"))
        .and_then(|v| v.as_str())
        .map(sanitize_display)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "damned-fw".to_string());

    let guard_mode = obj
        .get("guard_mode")
        .or_else(|| obj.get("guard"))
        .and_then(|v| v.as_str())
        .map(sanitize_display)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "2009L-opt".to_string());

    let active_tiles = obj
        .get("active_tiles")
        .or_else(|| obj.get("tiles_used"))
        .or_else(|| obj.get("tiles"))
        .and_then(|v| v.as_u64())
        .map(|v| v.min(1024) as u32)
        .unwrap_or(0);

    let waves_completed = obj
        .get("waves_completed")
        .or_else(|| obj.get("waves"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    let chip_p50_us = finite_nonneg(
        obj.get("chip_p50_us")
            .or_else(|| obj.get("chip_us_per_wave"))
            .or_else(|| obj.get("p50_us"))
            .and_then(|v| v.as_f64()),
    );

    let waves_per_sec = finite_nonneg(obj.get("waves_per_sec").and_then(|v| v.as_f64()))
        .or_else(|| {
            chip_p50_us
                .filter(|&us| us > 0.01)
                .map(|us| 1_000_000.0 / us)
        })
        .unwrap_or(0.0);

    let spikes_total = obj
        .get("spikes_total")
        .or_else(|| obj.get("spikes_verified"))
        .or_else(|| obj.get("spikes_last"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    let noc0_pkts = obj
        .get("noc0_pkts")
        .or_else(|| obj.get("noc0_ev_pkts"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    let noc1_pkts = obj
        .get("noc1_pkts")
        .or_else(|| obj.get("noc1_ctrl_pkts"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    let ooo_errors = obj
        .get("ooo_errors")
        .or_else(|| obj.get("ooo"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    let per_tile_util = obj
        .get("per_tile_util")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .take(256)
                .map(|item| {
                    let f = item.as_f64().unwrap_or(0.0);
                    if f.is_finite() {
                        if f > 1.0 && f <= 100.0 {
                            (f / 100.0).clamp(0.0, 1.0)
                        } else {
                            f.clamp(0.0, 1.0)
                        }
                    } else {
                        0.0
                    }
                })
                .collect::<Vec<f64>>()
        })
        .filter(|v| !v.is_empty());

    // Require at least one meaningful telemetry metric to avoid accepting arbitrary empty JSON `{}`
    let has_signal = waves_completed > 0
        || waves_per_sec > 0.0
        || chip_p50_us.is_some()
        || spikes_total > 0
        || noc0_pkts > 0
        || noc1_pkts > 0
        || active_tiles > 0
        || per_tile_util.is_some();
    if !has_signal {
        return None;
    }

    Some(DamnedLiveMetrics {
        scenario,
        guard_mode,
        active_tiles,
        waves_completed,
        waves_per_sec,
        chip_p50_us: chip_p50_us.unwrap_or(0.0),
        spikes_total,
        noc0_pkts,
        noc1_pkts,
        ooo_errors,
        per_tile_util,
        source_path: String::new(),
        stale: false,
    })
}

fn finite_nonneg(val: Option<f64>) -> Option<f64> {
    val.filter(|v| v.is_finite() && *v >= 0.0)
}
