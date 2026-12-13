use std::path::PathBuf;

use clap::Parser;

use crate::telemetry::types::FleetSnapshot;
use crate::theme::ThemeId;

#[derive(Debug, Parser)]
#[command(
    name = "tt-top",
    version,
    about = "Cool, utilitarian, exhaustive Ratatui CLI/TUI monitor for Tenstorrent AI accelerators",
    long_about = "tt-top is a zero-side-effect Linux telemetry CLI/TUI for Tenstorrent Grayskull, Wormhole, and Blackhole cards.\n\nReads live clocks, hwmon sensors (ASIC temp, board power, current, VCore), PCIe link/topology/BAR/AER/IRQ diagnostics, host networking & CPU/chassis thermals, active client processes, and tt-kmd kernel parameters."
)]
pub struct Cli {
    /// Initial color scheme for the TUI (overrides ~/.config/tt-top/config.toml)
    #[arg(short, long, value_enum)]
    pub theme: Option<ThemeId>,

    /// Telemetry polling interval in milliseconds (50 - 10000; adjust live with +/- keys)
    #[arg(short, long)]
    pub interval: Option<u64>,

    /// Run with simulated 4-card Tenstorrent fleet (Grayskull e150/e75, Wormhole n300, Blackhole p150)
    #[arg(short, long)]
    pub demo: bool,

    /// Print a utilitarian one-shot hardware telemetry summary table and exit
    #[arg(long, conflicts_with = "json")]
    pub once: bool,

    /// Output exhaustive fleet telemetry snapshot as pretty JSON and exit
    #[arg(long, conflicts_with = "once")]
    pub json: bool,

    /// List all built-in color schemes and exit
    #[arg(long)]
    pub list_themes: bool,

    /// Initial selected card index (0-based)
    #[arg(short, long, default_value_t = 0)]
    pub card: usize,

    /// Stream continuous CSV telemetry to a file (Flight Recorder mode; also toggleable via 'W')
    #[arg(long, value_name = "CSV_PATH")]
    pub record: Option<PathBuf>,

    /// Start built-in Prometheus /metrics HTTP exporter on host:port (e.g. 127.0.0.1:9108)
    #[arg(long, value_name = "ADDR")]
    pub prometheus: Option<String>,

    /// Run headless Prometheus /metrics exporter only (no interactive TUI; requires --prometheus)
    #[arg(long, requires = "prometheus")]
    pub prometheus_only: bool,

    /// Electricity rate in USD per kWh for live session energy cost estimation
    #[arg(long, value_name = "USD")]
    pub kwh_rate: Option<f64>,

    /// Do not read or save ~/.config/tt-top/config.toml
    #[arg(long)]
    pub no_config: bool,
}

pub fn print_themes_list() {
    println!("Available tt-top color schemes (use --theme <slug> or press 'c'/'t' inside TUI):\n");
    for tid in ThemeId::ALL {
        println!(
            "  {:<15}  {:<20}  {}",
            tid.slug(),
            tid.display_name(),
            tid.description()
        );
    }
}

pub fn format_once_report(snap: &FleetSnapshot) -> String {
    let mut out = String::new();
    let mode = if snap.demo_mode { "DEMO" } else { "LIVE" };
    let kmd = if snap.kmd.loaded {
        format!("tt-kmd v{} ({})", snap.kmd.version, snap.kmd.initstate)
    } else {
        "tt-kmd not loaded".into()
    };

    out.push_str(&format!(
        "TT-TOP v{} [{}]  Host: {} ({})  {}  Time: {}\n",
        env!("CARGO_PKG_VERSION"),
        mode,
        snap.host.hostname,
        snap.host.kernel,
        kmd,
        snap.timestamp.format("%Y-%m-%d %H:%M:%S")
    ));
    out.push_str(&format!(
        "Fleet: {} card(s) | Total Power: {:.1}W / {:.0}W | Peak ASIC Temp: {:.1}°C | Active Procs: {}\n",
        snap.cards.len(),
        snap.total_power_w,
        snap.total_power_max_w,
        snap.peak_temp_c,
        snap.processes.len()
    ));
    out.push_str(&"─".repeat(118));
    out.push('\n');

    if snap.cards.is_empty() {
        out.push_str("No Tenstorrent devices detected under /sys/class/tenstorrent.\n");
        out.push_str(
            "Tip: run `tt-top --demo` to preview with a simulated 4-card Tenstorrent fleet.\n",
        );
        return out;
    }

    out.push_str(&format!(
        "{:<5} {:<7} {:<10} {:<10} {:<10} {:<14} {:<9} {:<8} {:<10} {:<13} {:<13}\n",
        "ID",
        "CARD",
        "ARCH",
        "STATUS",
        "TEMP",
        "POWER/TDP",
        "CURRENT",
        "VCORE",
        "AICLK",
        "PCIE LINK",
        "BDF"
    ));
    out.push_str(&"─".repeat(118));
    out.push('\n');

    for c in &snap.cards {
        let temp = c
            .sensors
            .asic_temp_c
            .map(|t| format!("{t:.1}°C"))
            .unwrap_or_else(|| "N/A".into());
        let power = match (c.sensors.power_w, c.sensors.power_max_w) {
            (Some(p), Some(m)) => format!("{p:.1}/{m:.0}W"),
            (Some(p), None) => format!("{p:.1}W"),
            _ => "N/A".into(),
        };
        let curr = c
            .sensors
            .current_a
            .map(|v| format!("{v:.1}A"))
            .unwrap_or_else(|| "N/A".into());
        let vcore = c
            .sensors
            .vcore_v
            .map(|v| format!("{v:.3}V"))
            .unwrap_or_else(|| "N/A".into());
        let clk = c
            .clocks
            .aiclk_mhz
            .map(|v| format!("{v} MHz"))
            .unwrap_or_else(|| "N/A".into());
        let link = if c.pcie.link_degraded {
            format!("!{}", c.pcie.link_summary())
        } else {
            c.pcie.link_summary()
        };

        out.push_str(&format!(
            "TT{:<3} {:<7} {:<10} {:<10} {:<10} {:<14} {:<9} {:<8} {:<10} {:<13} {:<13}\n",
            c.ordinal,
            c.card_type,
            c.arch.as_str(),
            c.status.label(),
            temp,
            power,
            curr,
            vcore,
            clk,
            link,
            c.pcie.bdf
        ));
        out.push_str(&format!(
            "      Serial: {} | FW Bundle: {} | ARC FW: {} | AER Errs: {} | Max Link: {} ({:.1}/{:.1} GB/s)\n",
            c.serial,
            c.firmware.fw_bundle_ver.as_deref().unwrap_or("N/A"),
            c.firmware.arc_fw_ver.as_deref().unwrap_or("N/A"),
            c.pcie.aer.total_errors(),
            c.pcie.max_link_summary(),
            c.pcie.current_bw_gbs,
            c.pcie.max_bw_gbs
        ));
    }

    if !snap.processes.is_empty() {
        out.push_str(&"─".repeat(118));
        out.push('\n');
        out.push_str("Active Processes:\n");
        for p in &snap.processes {
            let cards = p
                .card_ordinals
                .iter()
                .map(|o| format!("TT{o}"))
                .collect::<Vec<_>>()
                .join(",");
            out.push_str(&format!(
                "  PID {:<7} user={:<10} cards=[{:<7}] rss={:<10} cmd={}\n",
                p.pid,
                p.user,
                cards,
                p.rss_human(),
                p.cmdline
            ));
        }
    }

    out
}
