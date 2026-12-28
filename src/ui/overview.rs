use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::symbols;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Axis, Cell, Chart, Dataset, GraphType, Paragraph, Row, Sparkline, Table};

use crate::app::App;
use crate::telemetry::types::{CardHistory, CardSnapshot};
use crate::theme::Theme;
use crate::ui::{panel_block, render_metric_gauge, status_style};

pub fn render(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    if app.snapshot.cards.is_empty() {
        render_empty_state(frame, area, theme);
        return;
    }

    let card_table_height = (app.snapshot.cards.len() as u16 + 4).clamp(6, 10);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(card_table_height), // Fleet table
            Constraint::Min(12),                   // Middle: gauges + charts
            Constraint::Length(7),                 // Bottom: silicon mini-summary + processes
        ])
        .split(area);

    render_fleet_table(frame, rows[0], app, theme);

    let middle = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(46), Constraint::Percentage(54)])
        .split(rows[1]);

    if let Some(card) = app.selected_card() {
        let hist = app.selected_card_history();
        let card_wh = app.energy_wh.get(&card.ordinal).copied().unwrap_or(0.0);
        render_selected_gauges(
            frame,
            middle[0],
            card,
            hist,
            card_wh,
            app.kwh_rate_usd,
            theme,
        );
        render_live_charts(frame, middle[1], card, hist, theme);

        let bottom = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(46), Constraint::Percentage(54)])
            .split(rows[2]);

        render_card_identity_strip(frame, bottom[0], card, theme);
        render_active_processes_strip(frame, bottom[1], app, theme);
    }
}

fn render_empty_state(frame: &mut Frame, area: Rect, theme: &Theme) {
    let block = panel_block("No Tenstorrent Hardware Detected", theme, true);
    let msg = vec![
        Line::from(""),
        Line::from(Span::styled(
            "No /sys/class/tenstorrent/tenstorrent!* devices were found on this host.",
            Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Troubleshooting checklist:",
            Style::default()
                .fg(theme.title)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from("  • Verify the Tenstorrent kernel module is loaded:  lsmod | grep tenstorrent"),
        Line::from("  • Check PCIe enumeration:                          lspci -d 1e52:"),
        Line::from("  • Verify device permissions & udev rules:          ls -la /dev/tenstorrent"),
        Line::from("  • Launch simulated multi-card fleet preview:       tt-top --demo"),
    ];
    frame.render_widget(Paragraph::new(msg).block(block), area);
}

fn render_fleet_table(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let header_cells = [
        "ID",
        "Card",
        "Arch",
        "Status",
        "Temp",
        "Power / TDP",
        "Current",
        "VCore",
        "AICLK",
        "PCIe Link",
        "Procs",
        "BDF",
    ]
    .into_iter()
    .map(|h| {
        Cell::from(h).style(
            Style::default()
                .fg(theme.title)
                .add_modifier(Modifier::BOLD),
        )
    });
    let header = Row::new(header_cells).height(1);

    let rows = app.snapshot.cards.iter().enumerate().map(|(idx, card)| {
        let is_selected = idx == app.selected_card;
        let temp_str = card
            .sensors
            .asic_temp_c
            .map(|t| format!("{t:.1}°C"))
            .unwrap_or_else(|| "N/A".into());
        let pwr_str = match (card.sensors.power_w, card.sensors.power_max_w) {
            (Some(p), Some(m)) => format!("{p:.1} / {m:.0}W"),
            (Some(p), None) => format!("{p:.1}W"),
            _ => "N/A".into(),
        };
        let curr_str = card
            .sensors
            .current_a
            .map(|c| format!("{c:.1}A"))
            .unwrap_or_else(|| "N/A".into());
        let vcore_str = card
            .sensors
            .vcore_v
            .map(|v| format!("{v:.3}V"))
            .unwrap_or_else(|| "N/A".into());
        let aiclk_str = card
            .clocks
            .aiclk_mhz
            .map(|c| format!("{c} MHz"))
            .unwrap_or_else(|| "N/A".into());
        let pcie_str = if card.pcie.link_degraded {
            format!("⚠ {}", card.pcie.link_summary())
        } else {
            card.pcie.link_summary()
        };
        let procs_str = if card.attached_pids.is_empty() {
            "0".into()
        } else {
            format!("{} ({})", card.attached_pids.len(), card.attached_pids[0])
        };

        let base_row_style = if is_selected {
            Style::default()
                .bg(theme.selection_bg)
                .fg(theme.selection_fg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.text)
        };

        Row::new(vec![
            Cell::from(format!(
                "{}TT{}",
                if is_selected { "▶ " } else { "  " },
                card.ordinal
            )),
            Cell::from(card.card_type.clone()),
            Cell::from(card.arch.as_str()),
            Cell::from(card.status.label()).style(if is_selected {
                base_row_style
            } else {
                status_style(card.status, theme)
            }),
            Cell::from(temp_str).style(if is_selected {
                base_row_style
            } else {
                Style::default().fg(theme.ratio_color(card.sensors.temp_ratio()))
            }),
            Cell::from(pwr_str).style(if is_selected {
                base_row_style
            } else {
                Style::default().fg(theme.ratio_color(card.sensors.power_ratio()))
            }),
            Cell::from(curr_str),
            Cell::from(vcore_str),
            Cell::from(aiclk_str).style(if is_selected {
                base_row_style
            } else {
                Style::default().fg(theme.chart_clock)
            }),
            Cell::from(pcie_str).style(if is_selected {
                base_row_style
            } else if card.pcie.link_degraded {
                Style::default().fg(theme.warn).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.ok)
            }),
            Cell::from(procs_str),
            Cell::from(card.pcie.bdf.clone()),
        ])
        .style(base_row_style)
    });

    let widths = [
        Constraint::Length(7),
        Constraint::Length(9),
        Constraint::Length(10),
        Constraint::Length(10),
        Constraint::Length(8),
        Constraint::Length(13),
        Constraint::Length(8),
        Constraint::Length(8),
        Constraint::Length(10),
        Constraint::Length(12),
        Constraint::Length(11),
        Constraint::Min(13),
    ];

    let table = Table::new(rows, widths)
        .header(header)
        .block(panel_block(
            format!(
                "Tenstorrent Fleet Summary ({} Device{}) [Click row or ↑/↓]",
                app.snapshot.cards.len(),
                if app.snapshot.cards.len() == 1 {
                    ""
                } else {
                    "s"
                }
            ),
            theme,
            true,
        ))
        .column_spacing(1);

    // Record clickable card row hit regions (header occupies inner.y, rows start at inner.y + 1)
    {
        let mut hits = app.hit_regions.borrow_mut();
        let inner_y = area.y.saturating_add(2);
        for idx in 0..app.snapshot.cards.len() {
            let row_y = inner_y.saturating_add(idx as u16);
            if row_y < area.y + area.height.saturating_sub(1) {
                hits.overview_card_rows.push((
                    Rect::new(area.x + 1, row_y, area.width.saturating_sub(2), 1),
                    idx,
                ));
            }
        }
    }

    frame.render_widget(table, area);
}

fn render_selected_gauges(
    frame: &mut Frame,
    area: Rect,
    card: &CardSnapshot,
    hist: Option<&CardHistory>,
    card_wh: f64,
    kwh_rate_usd: f64,
    theme: &Theme,
) {
    let block = panel_block(
        format!(
            "TT{} {} — Live Hardware Gauges",
            card.ordinal, card.card_type
        ),
        theme,
        false,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(1), // Temp
            Constraint::Length(1),
            Constraint::Length(1), // Power
            Constraint::Length(1),
            Constraint::Length(1), // Current
            Constraint::Length(1),
            Constraint::Length(1), // VCore
            Constraint::Length(1),
            Constraint::Length(1), // AICLK
            Constraint::Min(2),    // Derived metrics + sparkline
        ])
        .split(inner);

    let temp_txt = match (card.sensors.asic_temp_c, card.sensors.asic_temp_max_c) {
        (Some(t), Some(m)) => format!("{t:.1}°C / {m:.0}°C (Δ {:.1}°C)", m - t),
        (Some(t), None) => format!("{t:.1}°C"),
        _ => "N/A".into(),
    };
    render_metric_gauge(
        frame,
        layout[0],
        "ASIC TEMP",
        card.sensors.temp_ratio(),
        temp_txt,
        theme.ratio_color(card.sensors.temp_ratio()),
        theme,
    );

    let pwr_txt = match (card.sensors.power_w, card.sensors.power_max_w) {
        (Some(p), Some(m)) => format!(
            "{p:.1}W / {m:.0}W ({:.0}%)",
            card.sensors.power_ratio() * 100.0
        ),
        (Some(p), None) => format!("{p:.1}W"),
        _ => "N/A".into(),
    };
    render_metric_gauge(
        frame,
        layout[2],
        "BOARD PWR",
        card.sensors.power_ratio(),
        pwr_txt,
        theme.chart_power,
        theme,
    );

    let curr_txt = match (card.sensors.current_a, card.sensors.current_max_a) {
        (Some(c), Some(m)) => format!(
            "{c:.1}A / {m:.0}A ({:.0}%)",
            card.sensors.current_ratio() * 100.0
        ),
        (Some(c), None) => format!("{c:.1}A"),
        _ => "N/A".into(),
    };
    render_metric_gauge(
        frame,
        layout[4],
        "CURRENT",
        card.sensors.current_ratio(),
        curr_txt,
        theme.chart_current,
        theme,
    );

    let vcore_txt = match (card.sensors.vcore_v, card.sensors.vcore_max_v) {
        (Some(v), Some(m)) => format!("{:.0}mV / {:.0}mV", v * 1000.0, m * 1000.0),
        (Some(v), None) => format!("{:.0}mV", v * 1000.0),
        _ => "N/A".into(),
    };
    render_metric_gauge(
        frame,
        layout[6],
        "VCORE RAIL",
        card.sensors.vcore_ratio(),
        vcore_txt,
        theme.chart_vcore,
        theme,
    );

    let clk_txt = card
        .clocks
        .aiclk_mhz
        .map(|c| {
            format!(
                "{c} / {} MHz ({:.0}%)",
                card.clocks.nominal_max_aiclk_mhz,
                card.clocks.aiclk_pct()
            )
        })
        .unwrap_or_else(|| "N/A".into());
    render_metric_gauge(
        frame,
        layout[8],
        "AI CLOCK",
        card.clocks.aiclk_pct() / 100.0,
        clk_txt,
        theme.chart_clock,
        theme,
    );

    // Derived metrics footer inside gauges panel
    let eff = card
        .sensors
        .mhz_per_watt(card.clocks.aiclk_mhz)
        .map(|v| format!("{v:.1} MHz/W"))
        .unwrap_or_else(|| "N/A".into());
    let vi_w = card
        .sensors
        .apparent_vi_w()
        .map(|v| format!("{v:.1}W"))
        .unwrap_or_else(|| "N/A".into());
    let (p_min, p_max) = hist
        .map(|h| (h.power_stats.min, h.power_stats.max))
        .unwrap_or((0.0, 0.0));

    let cost_usd = (card_wh / 1000.0) * kwh_rate_usd;
    let extra = Line::from(vec![
        Span::styled("Eff: ", theme.muted_style()),
        Span::styled(
            eff,
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" │ V×I: ", theme.muted_style()),
        Span::styled(vi_w, Style::default().fg(theme.text)),
        Span::styled(" │ ", theme.muted_style()),
        Span::styled(
            format!("{p_min:.0}–{p_max:.0}W"),
            Style::default().fg(theme.accent_alt),
        ),
        Span::styled(" │ ⚡", theme.muted_style()),
        Span::styled(
            format!("{card_wh:.2}Wh (${cost_usd:.4})"),
            Style::default().fg(theme.ok),
        ),
    ]);
    frame.render_widget(Paragraph::new(extra), layout[9]);
}

fn render_live_charts(
    frame: &mut Frame,
    area: Rect,
    card: &CardSnapshot,
    hist: Option<&CardHistory>,
    theme: &Theme,
) {
    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(68), Constraint::Percentage(32)])
        .split(area);

    // Top: Braille dual-trace chart (Power W & ASIC Temp C)
    let power_pts: Vec<(f64, f64)> = hist
        .map(|h| {
            h.power_w
                .iter()
                .enumerate()
                .map(|(i, &v)| (i as f64, v))
                .collect()
        })
        .unwrap_or_default();

    let temp_pts: Vec<(f64, f64)> = hist
        .map(|h| {
            h.temp_c
                .iter()
                .enumerate()
                .map(|(i, &v)| (i as f64, v))
                .collect()
        })
        .unwrap_or_default();

    let x_max = power_pts.len().max(temp_pts.len()).max(30) as f64;
    let y_max = power_pts
        .iter()
        .chain(temp_pts.iter())
        .map(|(_, y)| *y)
        .fold(80.0_f64, f64::max)
        .max(card.sensors.asic_temp_max_c.unwrap_or(75.0))
        * 1.1;

    let datasets = vec![
        Dataset::default()
            .name("Power (W)")
            .marker(symbols::Marker::Braille)
            .graph_type(GraphType::Line)
            .style(Style::default().fg(theme.chart_power))
            .data(&power_pts),
        Dataset::default()
            .name("Temp (°C)")
            .marker(symbols::Marker::Braille)
            .graph_type(GraphType::Line)
            .style(Style::default().fg(theme.chart_temp))
            .data(&temp_pts),
    ];

    let chart = Chart::new(datasets)
        .block(panel_block(
            format!("TT{} Real-Time Power & Thermal Trace", card.ordinal),
            theme,
            false,
        ))
        .x_axis(
            Axis::default()
                .style(theme.muted_style())
                .bounds([0.0, x_max])
                .labels(vec![
                    Span::raw("old"),
                    Span::raw("samples"),
                    Span::raw("now"),
                ]),
        )
        .y_axis(
            Axis::default()
                .style(theme.muted_style())
                .bounds([0.0, y_max])
                .labels(vec![
                    Span::raw("0"),
                    Span::raw(format!("{:.0}", y_max / 2.0)),
                    Span::raw(format!("{:.0}", y_max)),
                ]),
        )
        .style(theme.panel_style());

    frame.render_widget(chart, split[0]);

    // Bottom: AICLK sparkline
    let clk_data: Vec<u64> = hist
        .map(|h| h.aiclk_mhz.iter().map(|&v| v.max(0.0) as u64).collect())
        .unwrap_or_default();
    let spark_title = format!(
        "AICLK History (Now: {} MHz │ AXI: {} MHz │ ARC: {} MHz)",
        card.clocks
            .aiclk_mhz
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".into()),
        card.clocks
            .axiclk_mhz
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".into()),
        card.clocks
            .arcclk_mhz
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".into()),
    );
    let sparkline = Sparkline::default()
        .block(panel_block(spark_title, theme, false))
        .data(&clk_data)
        .max(card.clocks.nominal_max_aiclk_mhz as u64)
        .style(Style::default().fg(theme.chart_clock));

    frame.render_widget(sparkline, split[1]);
}

fn render_card_identity_strip(frame: &mut Frame, area: Rect, card: &CardSnapshot, theme: &Theme) {
    let specs = card.arch_specs();
    let simplex_color = if card.simplex.veto_flags.is_nominal() {
        theme.ok
    } else if card.simplex.veto_flags.has_thermal_crit() || card.simplex.veto_flags.has_watchdog() {
        theme.crit
    } else {
        theme.warn
    };
    let arc2_tag = if card.arc2.active {
        format!("ARC2:ON(hb={})", card.arc2.heartbeat)
    } else {
        "ARC2:idle".to_string()
    };
    let lines = vec![
        Line::from(vec![
            Span::styled("Serial: ", theme.muted_style()),
            Span::styled(
                &card.serial,
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("  │  Dev: ", theme.muted_style()),
            Span::styled(
                format!("{} ({})", card.dev_path, card.dev_major_minor),
                Style::default().fg(theme.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("Silicon: ", theme.muted_style()),
            Span::styled(
                format!(
                    "{} {} ({}t / {} RV32, {:.0} MiB L1, {} GB {})",
                    card.arch.as_str(),
                    card.card_type,
                    card.active_tensix_cores(),
                    card.active_rv32_cores(),
                    (card.active_tensix_cores() * specs.sram_per_core_kb) as f64 / 1024.0,
                    specs.dram_gb,
                    specs.dram_type
                ),
                Style::default().fg(theme.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("Firmware: ", theme.muted_style()),
            Span::styled(
                format!(
                    "SPI {} │ ARC {} │ {arc2_tag} │ Simplex: ",
                    card.firmware.fw_bundle_ver.as_deref().unwrap_or("N/A"),
                    card.firmware.arc_fw_ver.as_deref().unwrap_or("N/A"),
                ),
                Style::default().fg(theme.accent_alt),
            ),
            Span::styled(
                card.simplex.veto_flags.short_badge(),
                Style::default()
                    .fg(simplex_color)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        if let Some(ref live) = card.live_fw {
            let ooo_color = if live.ooo_errors == 0 {
                theme.ok
            } else {
                theme.crit
            };
            Line::from(vec![
                Span::styled("Live FW: ", theme.muted_style()),
                Span::styled(
                    format!(
                        "{} [{}] │ {:.0} w/s │ p50={:.1}µs │ ",
                        live.scenario, live.guard_mode, live.waves_per_sec, live.chip_p50_us,
                    ),
                    Style::default().fg(theme.accent),
                ),
                Span::styled(
                    format!("OOO={}", live.ooo_errors),
                    Style::default().fg(ooo_color).add_modifier(Modifier::BOLD),
                ),
            ])
        } else {
            Line::from(vec![
                Span::styled("PCIe: ", theme.muted_style()),
                Span::styled(
                    format!(
                        "{} ({:.1}/{:.1} GB/s) │ IRQ {} │ IOMMU {} │ AER {}",
                        card.pcie.link_summary(),
                        card.pcie.current_bw_gbs,
                        card.pcie.max_bw_gbs,
                        card.pcie
                            .irq
                            .map(|i| i.to_string())
                            .unwrap_or_else(|| "?".into()),
                        card.pcie.iommu_group.as_deref().unwrap_or("none"),
                        card.pcie.aer.total_errors(),
                    ),
                    if card.pcie.link_degraded {
                        Style::default().fg(theme.warn)
                    } else {
                        Style::default().fg(theme.ok)
                    },
                ),
            ])
        },
    ];

    frame.render_widget(
        Paragraph::new(lines).block(panel_block(
            format!("TT{} Identity & Hardware Summary", card.ordinal),
            theme,
            false,
        )),
        area,
    );
}

fn render_active_processes_strip(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let block = panel_block(
        format!(
            "Active Tenstorrent Client Processes ({})",
            app.snapshot.processes.len()
        ),
        theme,
        false,
    );

    if app.snapshot.processes.is_empty() {
        let p = Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled(
                "  No active processes currently holding /dev/tenstorrent/* file descriptors.",
                theme.muted_style(),
            )),
        ])
        .block(block);
        frame.render_widget(p, area);
        return;
    }

    let mut lines = Vec::new();
    for proc in app.snapshot.processes.iter().take(4) {
        let cards_str = proc
            .card_ordinals
            .iter()
            .map(|c| format!("TT{c}"))
            .collect::<Vec<_>>()
            .join(",");
        let cmd_short: String = proc.cmdline.chars().take(48).collect();
        lines.push(Line::from(vec![
            Span::styled(
                format!("PID {:<7}", proc.pid),
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("[{cards_str}] "), Style::default().fg(theme.ok)),
            Span::styled(
                format!("{:<10} ", proc.runtime_stack.label()),
                Style::default().fg(theme.title),
            ),
            Span::styled(
                format!("{:<9} ", proc.rss_human()),
                Style::default().fg(theme.accent_alt),
            ),
            Span::styled(cmd_short, Style::default().fg(theme.text)),
        ]));
    }
    frame.render_widget(Paragraph::new(lines).block(block), area);
}
