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
    let path = first_line.split_whitespace().nth(1).unwrap_or("/");

    let (status, content_type, body) = if path == "/metrics" || path == "/" {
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

    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

pub fn render_prometheus_metrics(
    snap: &FleetSnapshot,
    grids: &HashMap<u32, TensixCoreGrid>,
    energy_wh: &HashMap<u32, f64>,
) -> String {
    let mut out = String::with_capacity(4096);

    out.push_str("# HELP tt_fleet_cards_total Number of discovered Tenstorrent cards\n");
    out.push_str("# TYPE tt_fleet_cards_total gauge\n");
    out.push_str(&format!("tt_fleet_cards_total {}\n", snap.cards.len()));

    out.push_str(
        "# HELP tt_fleet_power_watts Total instantaneous Tenstorrent fleet power draw in Watts\n",
    );
    out.push_str("# TYPE tt_fleet_power_watts gauge\n");
    out.push_str(&format!("tt_fleet_power_watts {:.3}\n", snap.total_power_w));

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
        snap.host.cpu_util_pct
    ));

    out.push_str("# HELP tt_asic_temperature_celsius Tenstorrent ASIC temperature in Celsius\n");
    out.push_str("# TYPE tt_asic_temperature_celsius gauge\n");
    out.push_str("# HELP tt_board_power_watts Tenstorrent board power draw in Watts\n");
    out.push_str("# TYPE tt_board_power_watts gauge\n");
    out.push_str("# HELP tt_board_power_limit_watts Tenstorrent board TDP limit in Watts\n");
    out.push_str("# TYPE tt_board_power_limit_watts gauge\n");
    out.push_str("# HELP tt_core_current_amps Tenstorrent core current in Amps\n");
    out.push_str("# TYPE tt_core_current_amps gauge\n");
    out.push_str("# HELP tt_vcore_volts Tenstorrent VCore rail voltage in Volts\n");
    out.push_str("# TYPE tt_vcore_volts gauge\n");
    out.push_str("# HELP tt_aiclk_mhz Tenstorrent AI clock frequency in MHz\n");
    out.push_str("# TYPE tt_aiclk_mhz gauge\n");
    out.push_str("# HELP tt_pcie_link_degraded Whether PCIe link is running below max speed or width (1=degraded)\n");
    out.push_str("# TYPE tt_pcie_link_degraded gauge\n");
    out.push_str("# HELP tt_pcie_aer_errors_total Total PCIe AER errors recorded for this card\n");
    out.push_str("# TYPE tt_pcie_aer_errors_total counter\n");
    out.push_str(
        "# HELP tt_tensix_utilization_ratio Estimated mean Tensix core array utilization (0..1)\n",
    );
    out.push_str("# TYPE tt_tensix_utilization_ratio gauge\n");
    out.push_str("# HELP tt_session_energy_wh Cumulative session energy consumed in Watt-hours\n");
    out.push_str("# TYPE tt_session_energy_wh counter\n");

    for c in &snap.cards {
        let labels = format!(
            "ordinal=\"{}\",card_type=\"{}\",arch=\"{}\",bdf=\"{}\",serial=\"{}\"",
            c.ordinal,
            esc(&c.card_type),
            esc(c.arch.as_str()),
            esc(&c.pcie.bdf),
            esc(&c.serial),
        );
        if let Some(t) = c.sensors.asic_temp_c {
            out.push_str(&format!("tt_asic_temperature_celsius{{{labels}}} {t:.3}\n"));
        }
        if let Some(p) = c.sensors.power_w {
            out.push_str(&format!("tt_board_power_watts{{{labels}}} {p:.3}\n"));
        }
        if let Some(pm) = c.sensors.power_max_w {
            out.push_str(&format!("tt_board_power_limit_watts{{{labels}}} {pm:.3}\n"));
        }
        if let Some(a) = c.sensors.current_a {
            out.push_str(&format!("tt_core_current_amps{{{labels}}} {a:.3}\n"));
        }
        if let Some(v) = c.sensors.vcore_v {
            out.push_str(&format!("tt_vcore_volts{{{labels}}} {v:.4}\n"));
        }
        if let Some(clk) = c.clocks.aiclk_mhz {
            out.push_str(&format!("tt_aiclk_mhz{{{labels}}} {clk}\n"));
        }
        out.push_str(&format!(
            "tt_pcie_link_degraded{{{labels}}} {}\n",
            if c.pcie.link_degraded { 1 } else { 0 }
        ));
        out.push_str(&format!(
            "tt_pcie_aer_errors_total{{{labels}}} {}\n",
            c.pcie.aer.total_errors()
        ));
        let util = grids.get(&c.ordinal).map(|g| g.avg_util()).unwrap_or(0.0);
        out.push_str(&format!(
            "tt_tensix_utilization_ratio{{{labels}}} {util:.4}\n"
        ));
        let wh = energy_wh.get(&c.ordinal).copied().unwrap_or(0.0);
        out.push_str(&format!("tt_session_energy_wh{{{labels}}} {wh:.6}\n"));
    }

    out.push_str(
        "# HELP tt_net_rx_bytes_per_sec Host network interface receive throughput (bytes/sec)\n",
    );
    out.push_str("# TYPE tt_net_rx_bytes_per_sec gauge\n");
    out.push_str(
        "# HELP tt_net_tx_bytes_per_sec Host network interface transmit throughput (bytes/sec)\n",
    );
    out.push_str("# TYPE tt_net_tx_bytes_per_sec gauge\n");
    for nic in &snap.network.interfaces {
        if nic.is_loopback {
            continue;
        }
        let nl = format!(
            "iface=\"{}\",operstate=\"{}\"",
            esc(&nic.name),
            esc(&nic.operstate)
        );
        out.push_str(&format!(
            "tt_net_rx_bytes_per_sec{{{nl}}} {:.1}\n",
            nic.rx_bytes_per_sec
        ));
        out.push_str(&format!(
            "tt_net_tx_bytes_per_sec{{{nl}}} {:.1}\n",
            nic.tx_bytes_per_sec
        ));
    }

    out
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
