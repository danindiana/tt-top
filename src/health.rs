//! Non-interactive Hardware Health Gate (`tt-top --check`) for CI pipelines and silicon soaks.
//!
//! Evaluates `tt-kmd` status, per-card thermals, Simplex guardrails, PCIe link/AER health,
//! optional BAR0 harvesting/ARC2 integrity, live `damned-fw` OOO counters, and Tier-2 binary
//! SRAM/IRAM/ICCM budgets. Returns structured pass/fail diagnostics suitable for both humans
//! and `--json` automation.

use serde::{Deserialize, Serialize};

use crate::telemetry::types::{Arc2ProbeStatus, FleetSnapshot, SiliconArch};

#[derive(Debug, Clone, Default)]
pub struct HealthGateOptions {
    pub max_temp_c: Option<f64>,
    pub allow_degraded_link: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthCheckItem {
    pub scope: String,
    pub check: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthGateReport {
    pub passed: bool,
    pub cards_checked: usize,
    pub failures: usize,
    pub warnings: usize,
    pub checks: Vec<HealthCheckItem>,
}

impl HealthGateReport {
    pub fn format_human(&self) -> String {
        let mut out = String::new();
        let verdict = if self.passed { "PASS" } else { "FAIL" };
        out.push_str(&format!(
            "TT-TOP HEALTH GATE: {verdict} (cards={}, checks={}, failures={})\n",
            self.cards_checked,
            self.checks.len(),
            self.failures
        ));
        out.push_str(&"─".repeat(96));
        out.push('\n');
        for item in &self.checks {
            let tag = if item.passed { "[PASS]" } else { "[FAIL]" };
            out.push_str(&format!(
                "{tag} {:<10} {:<22} {}\n",
                item.scope, item.check, item.detail
            ));
        }
        out
    }
}

pub fn evaluate_health_gate(snap: &FleetSnapshot, opts: &HealthGateOptions) -> HealthGateReport {
    let mut checks = Vec::new();
    let mut warnings = 0usize;

    // 1. Kernel driver loaded
    checks.push(HealthCheckItem {
        scope: "KMD".into(),
        check: "driver_loaded".into(),
        passed: snap.kmd.loaded,
        detail: if snap.kmd.loaded {
            format!("tt-kmd v{} ({})", snap.kmd.version, snap.kmd.initstate)
        } else {
            "tt-kmd kernel module not loaded".into()
        },
    });

    // 2. At least one card discovered
    checks.push(HealthCheckItem {
        scope: "FLEET".into(),
        check: "cards_present".into(),
        passed: !snap.cards.is_empty(),
        detail: if snap.cards.is_empty() {
            "0 Tenstorrent cards discovered".into()
        } else {
            format!("{} card(s) discovered", snap.cards.len())
        },
    });

    // 3. Tier-2 damned-fw binary budgets (if discovered)
    if snap.damned_fw.detected && !snap.damned_fw.artifacts.is_empty() {
        let over: Vec<&str> = snap
            .damned_fw
            .artifacts
            .iter()
            .filter(|a| !a.within_budget)
            .map(|a| a.name.as_str())
            .collect();
        checks.push(HealthCheckItem {
            scope: "DAMNED-FW".into(),
            check: "binary_budgets".into(),
            passed: over.is_empty(),
            detail: if over.is_empty() {
                format!(
                    "{}/{} binaries within SRAM/IRAM/ICCM budget ({})",
                    snap.damned_fw.artifacts.len(),
                    snap.damned_fw.artifacts.len(),
                    snap.damned_fw.abi_version.as_deref().unwrap_or("detected")
                )
            } else {
                format!("exceeded/empty budget: {}", over.join(", "))
            },
        });
    }

    // 4. Per-card checks
    for card in &snap.cards {
        let scope = format!("TT{} {}", card.ordinal, card.card_type);

        // Thermal ceiling check
        let limit_c = opts
            .max_temp_c
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or_else(|| {
                let simplex_lim = card.simplex.temp_soft_limit_c as f64;
                if simplex_lim > 0.0 {
                    simplex_lim
                } else {
                    card.sensors.asic_temp_max_c.unwrap_or(75.0) - 5.0
                }
            });
        let (temp_ok, temp_detail) = match card.sensors.asic_temp_c {
            Some(t) if t.is_finite() && t > -20.0 => {
                (t < limit_c, format!("{t:.1}°C (limit < {limit_c:.1}°C)"))
            }
            Some(t) => (false, format!("invalid ASIC temperature reading ({t})")),
            None => (false, "ASIC temperature unreadable".into()),
        };
        checks.push(HealthCheckItem {
            scope: scope.clone(),
            check: "thermal_headroom".into(),
            passed: temp_ok,
            detail: temp_detail,
        });

        // Simplex thermal/power guardrail
        let simplex_ok = card.simplex.veto_flags.is_nominal();
        checks.push(HealthCheckItem {
            scope: scope.clone(),
            check: "simplex_guardrail".into(),
            passed: simplex_ok,
            detail: format!(
                "{} [{}] ({}/{}°C, {}W cap)",
                card.simplex.veto_flags.detail_list(),
                card.simplex.source.label(),
                card.simplex.temp_soft_limit_c,
                card.simplex.temp_hard_limit_c,
                card.simplex.power_soft_limit_w
            ),
        });

        // PCIe AER uncorrectable errors
        let aer_ok = card.pcie.aer.fatal_total == 0 && card.pcie.aer.nonfatal_total == 0;
        if card.pcie.aer.correctable_total > 0 {
            warnings += 1;
        }
        checks.push(HealthCheckItem {
            scope: scope.clone(),
            check: "pcie_aer_uncorr".into(),
            passed: aer_ok,
            detail: format!(
                "fatal={}, nonfatal={}, corr={}",
                card.pcie.aer.fatal_total,
                card.pcie.aer.nonfatal_total,
                card.pcie.aer.correctable_total
            ),
        });

        // PCIe link speed/width
        let link_ok = !card.pcie.link_degraded || opts.allow_degraded_link;
        if card.pcie.link_degraded && opts.allow_degraded_link {
            warnings += 1;
        }
        checks.push(HealthCheckItem {
            scope: scope.clone(),
            check: "pcie_link".into(),
            passed: link_ok,
            detail: if card.pcie.link_degraded {
                format!(
                    "{} vs max {}{}",
                    card.pcie.link_summary(),
                    card.pcie.max_link_summary(),
                    if opts.allow_degraded_link {
                        " (allowed)"
                    } else {
                        " (DEGRADED)"
                    }
                )
            } else {
                format!("{} (full speed)", card.pcie.link_summary())
            },
        });

        // Firmware manifest loaded
        let fw_ok = card.firmware.fw_bundle_ver.is_some();
        checks.push(HealthCheckItem {
            scope: scope.clone(),
            check: "firmware_loaded".into(),
            passed: fw_ok,
            detail: card
                .firmware
                .fw_bundle_ver
                .clone()
                .unwrap_or_else(|| "missing tt_fw_bundle_ver".into()),
        });

        // Optional BAR0 probe integrity (Grayskull)
        if snap.bar0_probe_enabled && card.arch == SiliconArch::Grayskull {
            let bar0_ok = !matches!(
                card.arc2.probe_status,
                Arc2ProbeStatus::ReadError | Arc2ProbeStatus::PermissionDenied
            ) && card.harvesting.as_ref().is_none_or(|h| h.active_tiles > 0);
            let detail = match &card.harvesting {
                Some(h) => format!(
                    "fuse=0x{:x} ({}t/{} RV32), ARC2={}",
                    h.raw_fuse_mask,
                    h.active_tiles,
                    h.active_rv32_cores,
                    card.arc2.probe_status.label()
                ),
                None => format!("ARC2={}", card.arc2.probe_status.label()),
            };
            checks.push(HealthCheckItem {
                scope: scope.clone(),
                check: "bar0_csm_probe".into(),
                passed: bar0_ok,
                detail,
            });
        }

        // Live sidecar OOO check (if active)
        if let Some(ref live) = card.live_fw {
            checks.push(HealthCheckItem {
                scope,
                check: "damned_fw_ooo".into(),
                passed: live.ooo_errors == 0,
                detail: format!(
                    "{} [{}] waves={} ooo={}",
                    live.scenario, live.guard_mode, live.waves_completed, live.ooo_errors
                ),
            });
        }
    }

    let failures = checks.iter().filter(|c| !c.passed).count();
    HealthGateReport {
        passed: failures == 0,
        cards_checked: snap.cards.len(),
        failures,
        warnings,
        checks,
    }
}
