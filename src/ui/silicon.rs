use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table, Wrap};

use crate::app::App;
use crate::telemetry::types::{CardSnapshot, SiliconArch};
use crate::theme::Theme;
use crate::ui::panel_block;

pub fn render(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let Some(card) = app.selected_card() else {
        frame.render_widget(
            Paragraph::new("No Tenstorrent cards detected.").block(panel_block(
                "Silicon & Firmware",
                theme,
                true,
            )),
            area,
        );
        return;
    };

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(54), Constraint::Percentage(46)])
        .split(area);

    let left_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
        .split(cols[0]);

    let right_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(9),  // Clocks & Firmware
            Constraint::Length(10), // Architecture specs
            Constraint::Min(6),     // Raw sysfs attributes
        ])
        .split(cols[1]);

    render_die_floorplan(frame, left_rows[0], card, theme);
    render_clock_and_power_summary(frame, left_rows[1], card, theme);
    render_firmware_manifest(frame, right_rows[0], card, theme);
    render_arch_specs(frame, right_rows[1], card, theme);
    render_raw_sysfs_attrs(frame, right_rows[2], card, theme);
}

fn render_die_floorplan(frame: &mut Frame, area: Rect, card: &CardSnapshot, theme: &Theme) {
    let specs = card.arch_specs();
    let temp_ratio = card.sensors.temp_ratio();
    let core_color = if temp_ratio >= 0.82 {
        theme.die_hot
    } else if temp_ratio >= 0.62 {
        theme.die_warm
    } else {
        theme.die_active
    };

    let mut lines: Vec<Line> = Vec::new();

    // Top DRAM / Ethernet fabric header
    if specs.eth_cores > 0 {
        let mut eth_spans = vec![Span::styled(
            "  ETH  ",
            Style::default().fg(theme.text_muted),
        )];
        let eth_cols = specs.tensix_cols.min(12);
        for i in 0..eth_cols {
            let label = if i % 2 == 0 { "◈ " } else { "◇ " };
            eth_spans.push(Span::styled(
                label,
                Style::default()
                    .fg(theme.die_eth)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        lines.push(Line::from(eth_spans));
    }

    let mut top_dram = vec![Span::styled(
        "  MEM  ",
        Style::default().fg(theme.text_muted),
    )];
    for c in 0..specs.tensix_cols {
        let sym = if c % 3 == 0 { "▓█" } else { "──" };
        top_dram.push(Span::styled(sym, Style::default().fg(theme.die_dram)));
    }
    lines.push(Line::from(top_dram));

    // Tensix Core Grid with harvested rows visualization
    let harvested_start = specs.tensix_rows.saturating_sub(specs.harvested_rows);
    for r in 0..specs.tensix_rows {
        let is_harvested = r >= harvested_start && specs.harvested_rows > 0;
        let mut row_spans = vec![Span::styled(
            format!("  R{:02} │", r),
            Style::default().fg(theme.text_muted),
        )];

        for c in 0..specs.tensix_cols {
            if c == 0 && r == 0 {
                // ARC management processor
                row_spans.push(Span::styled(
                    "▲ ",
                    Style::default()
                        .fg(theme.die_arc)
                        .add_modifier(Modifier::BOLD),
                ));
            } else if c == specs.tensix_cols - 1 && (r == 0 || r == 1) {
                // PCIe host interface
                row_spans.push(Span::styled(
                    "◉ ",
                    Style::default()
                        .fg(theme.accent_alt)
                        .add_modifier(Modifier::BOLD),
                ));
            } else if is_harvested {
                row_spans.push(Span::styled("░░", Style::default().fg(theme.die_harvested)));
            } else {
                row_spans.push(Span::styled("██", Style::default().fg(core_color)));
            }
        }

        row_spans.push(Span::styled("│", Style::default().fg(theme.text_muted)));
        if is_harvested {
            row_spans.push(Span::styled(
                " harvested",
                Style::default().fg(theme.text_muted),
            ));
        } else if r == 0 {
            row_spans.push(Span::styled(
                " ARC+PCIe",
                Style::default().fg(theme.die_arc),
            ));
        }
        lines.push(Line::from(row_spans));
    }

    // Bottom DRAM controllers
    let mut bot_dram = vec![Span::styled(
        "  MEM  ",
        Style::default().fg(theme.text_muted),
    )];
    for c in 0..specs.tensix_cols {
        let sym = if c % 3 == 0 { "▓█" } else { "──" };
        bot_dram.push(Span::styled(sym, Style::default().fg(theme.die_dram)));
    }
    lines.push(Line::from(bot_dram));
    lines.push(Line::from(""));

    // Legend
    lines.push(Line::from(vec![
        Span::styled("  ██ ", Style::default().fg(core_color)),
        Span::styled(
            format!("Tensix ({} active)  ", specs.active_tensix_cores),
            Style::default().fg(theme.text),
        ),
        Span::styled("░░ ", Style::default().fg(theme.die_harvested)),
        Span::styled("Harvested  ", Style::default().fg(theme.text_muted)),
        Span::styled("▓█ ", Style::default().fg(theme.die_dram)),
        Span::styled(
            format!("{} ({}ch)", specs.dram_type, specs.dram_channels),
            Style::default().fg(theme.die_dram),
        ),
    ]));
    lines.push(Line::from(vec![
        Span::styled("  ▲  ", Style::default().fg(theme.die_arc)),
        Span::styled("ARC Telemetry Core  ", Style::default().fg(theme.text)),
        Span::styled("◉  ", Style::default().fg(theme.accent_alt)),
        Span::styled("PCIe Endpoint  ", Style::default().fg(theme.text)),
        if specs.eth_cores > 0 {
            Span::styled(
                format!("◈ {}x Eth", specs.eth_cores),
                Style::default().fg(theme.die_eth),
            )
        } else {
            Span::styled("(Single-host NoC)", theme.muted_style())
        },
    ]));

    let arch_note = match card.arch {
        SiliconArch::Grayskull => "Grayskull 10×12 Tensix Array — Schematic Die Floorplan",
        SiliconArch::Wormhole => "Wormhole Tensix + 100GbE Mesh — Schematic Die Floorplan",
        SiliconArch::Blackhole => "Blackhole 6nm Tensix + 400GbE — Schematic Die Floorplan",
        SiliconArch::Unknown => "Tenstorrent Silicon Floorplan",
    };

    frame.render_widget(
        Paragraph::new(lines)
            .block(panel_block(
                format!("TT{} {} — {arch_note}", card.ordinal, card.card_type),
                theme,
                true,
            ))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn render_clock_and_power_summary(
    frame: &mut Frame,
    area: Rect,
    card: &CardSnapshot,
    theme: &Theme,
) {
    let aiclk = card
        .clocks
        .aiclk_mhz
        .map(|v| {
            format!(
                "{v} MHz (nominal max {} MHz)",
                card.clocks.nominal_max_aiclk_mhz
            )
        })
        .unwrap_or_else(|| "N/A".into());
    let axiclk = card
        .clocks
        .axiclk_mhz
        .map(|v| format!("{v} MHz"))
        .unwrap_or_else(|| "N/A".into());
    let arcclk = card
        .clocks
        .arcclk_mhz
        .map(|v| format!("{v} MHz"))
        .unwrap_or_else(|| "N/A".into());
    let hwmon = card.sensors.hwmon_path.as_deref().unwrap_or("N/A");

    let rows = vec![
        Row::new(vec![
            Cell::from("AI Clock (AICLK)").style(Style::default().fg(theme.chart_clock)),
            Cell::from(aiclk).style(Style::default().fg(theme.text).add_modifier(Modifier::BOLD)),
        ]),
        Row::new(vec![
            Cell::from("AXI Bus Clock (AXICLK)").style(theme.muted_style()),
            Cell::from(axiclk),
        ]),
        Row::new(vec![
            Cell::from("ARC Mgmt Clock (ARCCLK)").style(theme.muted_style()),
            Cell::from(arcclk),
        ]),
        Row::new(vec![
            Cell::from("Board Serial Number").style(theme.muted_style()),
            Cell::from(card.serial.clone()).style(Style::default().fg(theme.accent)),
        ]),
        Row::new(vec![
            Cell::from("Device Node / DevID").style(theme.muted_style()),
            Cell::from(format!("{} (char {})", card.dev_path, card.dev_major_minor)),
        ]),
        Row::new(vec![
            Cell::from("Hwmon Sensor Path").style(theme.muted_style()),
            Cell::from(hwmon.to_string()),
        ]),
    ];

    let table = Table::new(rows, [Constraint::Length(24), Constraint::Min(24)]).block(panel_block(
        format!("TT{} Clock Domains & Sensor Binding", card.ordinal),
        theme,
        false,
    ));
    frame.render_widget(table, area);
}

fn render_firmware_manifest(frame: &mut Frame, area: Rect, card: &CardSnapshot, theme: &Theme) {
    let fw = &card.firmware;
    let fmt = |v: &Option<String>| v.clone().unwrap_or_else(|| "—".into());

    let rows = vec![
        Row::new(vec![
            Cell::from("FW Bundle Version").style(theme.muted_style()),
            Cell::from(fmt(&fw.fw_bundle_ver)).style(
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Row::new(vec![
            Cell::from("ARC Firmware").style(theme.muted_style()),
            Cell::from(fmt(&fw.arc_fw_ver)),
        ]),
        Row::new(vec![
            Cell::from("tt-flash Version").style(theme.muted_style()),
            Cell::from(fmt(&fw.ttflash_ver)),
        ]),
        Row::new(vec![
            Cell::from("Ethernet Firmware").style(theme.muted_style()),
            Cell::from(fmt(&fw.eth_fw_ver)),
        ]),
        Row::new(vec![
            Cell::from("M3 Bootloader / App").style(theme.muted_style()),
            Cell::from(format!(
                "{} / {}",
                fmt(&fw.m3bl_fw_ver),
                fmt(&fw.m3app_fw_ver)
            )),
        ]),
    ];

    let table = Table::new(rows, [Constraint::Length(22), Constraint::Min(18)]).block(panel_block(
        format!("TT{} Firmware Manifest", card.ordinal),
        theme,
        false,
    ));
    frame.render_widget(table, area);
}

fn render_arch_specs(frame: &mut Frame, area: Rect, card: &CardSnapshot, theme: &Theme) {
    let s = card.arch_specs();
    let rows = vec![
        Row::new(vec![
            Cell::from("Architecture / SKU").style(theme.muted_style()),
            Cell::from(format!(
                "{} / {} ({})",
                card.arch.as_str(),
                card.card_type,
                s.process_node
            ))
            .style(
                Style::default()
                    .fg(theme.title)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Row::new(vec![
            Cell::from("Tensix Cores").style(theme.muted_style()),
            Cell::from(format!(
                "{} active ({}×{} grid, {} harvested row(s))",
                s.active_tensix_cores, s.tensix_rows, s.tensix_cols, s.harvested_rows
            )),
        ]),
        Row::new(vec![
            Cell::from("On-Chip L1 SRAM").style(theme.muted_style()),
            Cell::from(format!(
                "{:.0} MiB total ({} KiB / Tensix core)",
                s.total_sram_mb(),
                s.sram_per_core_kb
            )),
        ]),
        Row::new(vec![
            Cell::from("Board Memory").style(theme.muted_style()),
            Cell::from(format!(
                "{} GB {} ({} channels)",
                s.dram_gb, s.dram_type, s.dram_channels
            )),
        ]),
        Row::new(vec![
            Cell::from("Interconnect / NoC").style(theme.muted_style()),
            Cell::from(s.noc_links),
        ]),
        Row::new(vec![
            Cell::from("Matrix Precision").style(theme.muted_style()),
            Cell::from(s.compute_formats),
        ]),
        Row::new(vec![
            Cell::from("Host Interface").style(theme.muted_style()),
            Cell::from(s.pcie_spec),
        ]),
    ];

    let table = Table::new(rows, [Constraint::Length(20), Constraint::Min(22)]).block(panel_block(
        "Silicon Architecture Specifications",
        theme,
        false,
    ));
    frame.render_widget(table, area);
}

fn render_raw_sysfs_attrs(frame: &mut Frame, area: Rect, card: &CardSnapshot, theme: &Theme) {
    let rows: Vec<Row> = card
        .raw_sysfs_attrs
        .iter()
        .map(|(k, v)| {
            Row::new(vec![
                Cell::from(k.clone()).style(Style::default().fg(theme.accent_alt)),
                Cell::from(v.clone()).style(Style::default().fg(theme.text)),
            ])
        })
        .collect();

    let table = Table::new(rows, [Constraint::Length(22), Constraint::Min(18)]).block(panel_block(
        format!("Raw /sys/class/tenstorrent/tenstorrent!{}/*", card.ordinal),
        theme,
        false,
    ));
    frame.render_widget(table, area);
}
