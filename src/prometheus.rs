use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;

use anyhow::Result;

use crate::telemetry::types::{FleetSnapshot, TensixCoreGrid};

#[derive(Debug, Default, Clone)]
pub struct PrometheusState {
    pub rendered_metrics: String,
}

pub struct PrometheusExporter {
    pub bind_addr: String,
    state: Arc<RwLock<PrometheusState>>,
}

impl PrometheusExporter {
    pub fn start(bind_addr: &str) -> Result<Self> {
        let listener = TcpListener::bind(bind_addr)?;
        let actual_addr = listener.local_addr()?.to_string();
        let state = Arc::new(RwLock::new(PrometheusState::default()));
        let bg_state = Arc::clone(&state);

        thread::Builder::new()
            .name("tt-top-prometheus".to_string())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    handle_http_client(stream, &bg_state);
                }
            })?;

        Ok(Self {
            bind_addr: actual_addr,
            state,
        })
    }

    pub fn update(
        &self,
        snap: &FleetSnapshot,
        grids: &HashMap<u32, TensixCoreGrid>,
        energy_wh: &HashMap<u32, f64>,
    ) {
        let payload = render_prometheus_metrics(snap, grids, energy_wh);
        if let Ok(mut guard) = self.state.write() {
            guard.rendered_metrics = payload;
        }
    }
}

fn handle_http_client(mut stream: TcpStream, state: &Arc<RwLock<PrometheusState>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

    let mut req_buf = [0u8; 512];
    let n = stream.read(&mut req_buf).unwrap_or(0);
    let req = String::from_utf8_lossy(&req_buf[..n]);
    let first_line = req.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let raw_path = parts.next().unwrap_or("/");
    let path = raw_path.split('?').next().unwrap_or(raw_path);

    let (status, content_type, body) = if !matches!(method, "GET" | "HEAD") {
        (
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            "only GET and HEAD are supported\n".to_string(),
        )
    } else if path == "/metrics" || path == "/" {
        let body = state
            .read()
            .map(|g| g.rendered_metrics.clone())
            .unwrap_or_default();
        ("200 OK", "text/plain; version=0.0.4; charset=utf-8", body)
    } else if path == "/healthz" {
        ("200 OK", "text/plain; charset=utf-8", "ok\n".to_string())
    } else {
        (
            "404 Not Found",
            "text/plain; charset=utf-8",
            "not found (try /metrics or /healthz)\n".to_string(),
        )
    };

    let content_len = body.len();
    let response = if method == "HEAD" {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {content_len}\r\nConnection: close\r\n\r\n"
        )
    } else {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {content_len}\r\nConnection: close\r\n\r\n{body}"
        )
    };
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// Renders strictly compliant Prometheus 0.0.4 text exposition format (each metric family grouped).
pub fn render_prometheus_metrics(
    snap: &FleetSnapshot,
    grids: &HashMap<u32, TensixCoreGrid>,
    energy_wh: &HashMap<u32, f64>,
) -> String {
    let mut out = String::with_capacity(4096);

    // Fleet-level metrics
    out.push_str("# HELP tt_fleet_cards_total Number of discovered Tenstorrent cards\n");
    out.push_str("# TYPE tt_fleet_cards_total gauge\n");
    out.push_str(&format!("tt_fleet_cards_total {}\n", snap.cards.len()));

    out.push_str(
        "# HELP tt_fleet_power_watts Total instantaneous Tenstorrent fleet power draw in Watts\n",
    );
    out.push_str("# TYPE tt_fleet_power_watts gauge\n");
    out.push_str(&format!(
        "tt_fleet_power_watts {:.3}\n",
        finite_or_zero(snap.total_power_w)
    ));

    out.push_str(
        "# HELP tt_active_processes Total active Linux processes holding /dev/tenstorrent/*\n",
    );
    out.push_str("# TYPE tt_active_processes gauge\n");
    out.push_str(&format!("tt_active_processes {}\n", snap.processes.len()));

    out.push_str(
        "# HELP tt_host_cpu_utilization_percent Host aggregate CPU utilization percentage\n",
    );
    out.push_str("# TYPE tt_host_cpu_utilization_percent gauge\n");
    out.push_str(&format!(
        "tt_host_cpu_utilization_percent {:.2}\n",
        finite_or_zero(snap.host.cpu_util_pct)
    ));

    // Precompute per-card label sets once
    let card_labels: Vec<String> = snap
        .cards
        .iter()
        .map(|c| {
            format!(
                "ordinal=\"{}\",card_type=\"{}\",arch=\"{}\",bdf=\"{}\",serial=\"{}\"",
                c.ordinal,
                esc(&c.card_type),
                esc(c.arch.as_str()),
                esc(&c.pcie.bdf),
                esc(&c.serial),
            )
        })
        .collect();

    // Grouped per-card metric families (strict Prometheus 0.0.4 ordering)
    out.push_str("# HELP tt_asic_temperature_celsius Tenstorrent ASIC temperature in Celsius\n");
    out.push_str("# TYPE tt_asic_temperature_celsius gauge\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        if let Some(t) = c.sensors.asic_temp_c.filter(|v| v.is_finite()) {
            out.push_str(&format!("tt_asic_temperature_celsius{{{labels}}} {t:.3}\n"));
        }
    }

    out.push_str("# HELP tt_board_power_watts Tenstorrent board power draw in Watts\n");
    out.push_str("# TYPE tt_board_power_watts gauge\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        if let Some(p) = c.sensors.power_w.filter(|v| v.is_finite()) {
            out.push_str(&format!("tt_board_power_watts{{{labels}}} {p:.3}\n"));
        }
    }

    out.push_str("# HELP tt_board_power_limit_watts Tenstorrent board TDP limit in Watts\n");
    out.push_str("# TYPE tt_board_power_limit_watts gauge\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        if let Some(pm) = c.sensors.power_max_w.filter(|v| v.is_finite()) {
            out.push_str(&format!("tt_board_power_limit_watts{{{labels}}} {pm:.3}\n"));
        }
    }

    out.push_str("# HELP tt_core_current_amps Tenstorrent core current in Amps\n");
    out.push_str("# TYPE tt_core_current_amps gauge\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        if let Some(a) = c.sensors.current_a.filter(|v| v.is_finite()) {
            out.push_str(&format!("tt_core_current_amps{{{labels}}} {a:.3}\n"));
        }
    }

    out.push_str("# HELP tt_vcore_volts Tenstorrent VCore rail voltage in Volts\n");
    out.push_str("# TYPE tt_vcore_volts gauge\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        if let Some(v) = c.sensors.vcore_v.filter(|v| v.is_finite()) {
            out.push_str(&format!("tt_vcore_volts{{{labels}}} {v:.4}\n"));
        }
    }

    out.push_str("# HELP tt_aiclk_mhz Tenstorrent AI clock frequency in MHz\n");
    out.push_str("# TYPE tt_aiclk_mhz gauge\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        if let Some(clk) = c.clocks.aiclk_mhz {
            out.push_str(&format!("tt_aiclk_mhz{{{labels}}} {clk}\n"));
        }
    }

    out.push_str("# HELP tt_pcie_link_degraded Whether PCIe link is running below max speed or width (1=degraded)\n");
    out.push_str("# TYPE tt_pcie_link_degraded gauge\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        out.push_str(&format!(
            "tt_pcie_link_degraded{{{labels}}} {}\n",
            if c.pcie.link_degraded { 1 } else { 0 }
        ));
    }

    out.push_str("# HELP tt_pcie_aer_errors_total Total PCIe AER errors recorded for this card\n");
    out.push_str("# TYPE tt_pcie_aer_errors_total counter\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        out.push_str(&format!(
            "tt_pcie_aer_errors_total{{{labels}}} {}\n",
            c.pcie.aer.total_errors()
        ));
    }

    out.push_str(
        "# HELP tt_tensix_utilization_ratio Estimated mean Tensix core array utilization (0..1)\n",
    );
    out.push_str("# TYPE tt_tensix_utilization_ratio gauge\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        let util = grids
            .get(&c.ordinal)
            .map(|g| finite_or_zero(g.avg_util()))
            .unwrap_or(0.0);
        out.push_str(&format!(
            "tt_tensix_utilization_ratio{{{labels}}} {util:.4}\n"
        ));
    }

    out.push_str("# HELP tt_session_energy_wh Cumulative session energy consumed in Watt-hours\n");
    out.push_str("# TYPE tt_session_energy_wh counter\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        let wh = finite_or_zero(energy_wh.get(&c.ordinal).copied().unwrap_or(0.0));
        out.push_str(&format!("tt_session_energy_wh{{{labels}}} {wh:.6}\n"));
    }

    out.push_str("# HELP tt_active_tensix_cores Active non-harvested Tensix tiles on this card\n");
    out.push_str("# TYPE tt_active_tensix_cores gauge\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        out.push_str(&format!(
            "tt_active_tensix_cores{{{labels}}} {}\n",
            c.active_tensix_cores()
        ));
    }

    out.push_str(
        "# HELP tt_active_rv32_cores Active bare-metal Tensix RISC-V cores (5 per active tile)\n",
    );
    out.push_str("# TYPE tt_active_rv32_cores gauge\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        out.push_str(&format!(
            "tt_active_rv32_cores{{{labels}}} {}\n",
            c.active_rv32_cores()
        ));
    }

    out.push_str("# HELP tt_simplex_veto_flags Simplex thermal/power guardrail bitmask (0=nominal, 1=warn, 2=crit, 4=pwr_cap, 8=watchdog)\n");
    out.push_str("# TYPE tt_simplex_veto_flags gauge\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        out.push_str(&format!(
            "tt_simplex_veto_flags{{{labels}}} {}\n",
            c.simplex.veto_flags.bits()
        ));
    }

    out.push_str(
        "# HELP tt_arc2_supervisor_active Whether the clean-room ARC2 supervisor is active in CSM (1=active)\n",
    );
    out.push_str("# TYPE tt_arc2_supervisor_active gauge\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        out.push_str(&format!(
            "tt_arc2_supervisor_active{{{labels}}} {}\n",
            if c.arc2.active { 1 } else { 0 }
        ));
    }

    out.push_str("# HELP tt_arc2_heartbeat_total Monotonic heartbeat counter from ARC2 supervisor CSM block\n");
    out.push_str("# TYPE tt_arc2_heartbeat_total counter\n");
    for (c, labels) in snap.cards.iter().zip(&card_labels) {
        out.push_str(&format!(
            "tt_arc2_heartbeat_total{{{labels}}} {}\n",
            c.arc2.heartbeat
        ));
    }

    // Optional live tt-damned-fw sidecar metrics (strictly grouped)
    let has_live_fw = snap.cards.iter().any(|c| c.live_fw.is_some());
    if has_live_fw {
        out.push_str("# HELP tt_damned_waves_per_sec Live tt-damned-fw autonomous wave throughput (waves/sec)\n");
        out.push_str("# TYPE tt_damned_waves_per_sec gauge\n");
        for (c, labels) in snap.cards.iter().zip(&card_labels) {
            if let Some(ref live) = c.live_fw {
                out.push_str(&format!(
                    "tt_damned_waves_per_sec{{{labels}}} {:.2}\n",
                    finite_or_zero(live.waves_per_sec)
                ));
            }
        }

        out.push_str("# HELP tt_damned_chip_p50_us Live tt-damned-fw on-chip p50 wave latency in microseconds\n");
        out.push_str("# TYPE tt_damned_chip_p50_us gauge\n");
        for (c, labels) in snap.cards.iter().zip(&card_labels) {
            if let Some(ref live) = c.live_fw {
                out.push_str(&format!(
                    "tt_damned_chip_p50_us{{{labels}}} {:.3}\n",
                    finite_or_zero(live.chip_p50_us)
                ));
            }
        }

        out.push_str("# HELP tt_damned_ooo_errors_total Total out-of-order causal errors reported by tt-damned-fw sidecar\n");
        out.push_str("# TYPE tt_damned_ooo_errors_total counter\n");
        for (c, labels) in snap.cards.iter().zip(&card_labels) {
            if let Some(ref live) = c.live_fw {
                out.push_str(&format!(
                    "tt_damned_ooo_errors_total{{{labels}}} {}\n",
                    live.ooo_errors
                ));
            }
        }
    }

    // Grouped network metric families
    let net_items: Vec<(String, f64, f64)> = snap
        .network
        .interfaces
        .iter()
        .filter(|n| !n.is_loopback)
        .map(|nic| {
            let nl = format!(
                "iface=\"{}\",operstate=\"{}\"",
                esc(&nic.name),
                esc(&nic.operstate)
            );
            (
                nl,
                finite_or_zero(nic.rx_bytes_per_sec),
                finite_or_zero(nic.tx_bytes_per_sec),
            )
        })
        .collect();

    out.push_str(
        "# HELP tt_net_rx_bytes_per_sec Host network interface receive throughput (bytes/sec)\n",
    );
    out.push_str("# TYPE tt_net_rx_bytes_per_sec gauge\n");
    for (nl, rx, _) in &net_items {
        out.push_str(&format!("tt_net_rx_bytes_per_sec{{{nl}}} {rx:.1}\n"));
    }

    out.push_str(
        "# HELP tt_net_tx_bytes_per_sec Host network interface transmit throughput (bytes/sec)\n",
    );
    out.push_str("# TYPE tt_net_tx_bytes_per_sec gauge\n");
    for (nl, _, tx) in &net_items {
        out.push_str(&format!("tt_net_tx_bytes_per_sec{{{nl}}} {tx:.1}\n"));
    }

    out
}

fn finite_or_zero(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "")
}
