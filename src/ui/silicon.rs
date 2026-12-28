use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table, Wrap};

use crate::app::App;
use crate::telemetry::types::{CardSnapshot, GS_TENSIX_NOC_Y, SiliconArch};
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
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(area);

    let left_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(cols[0]);

    let right_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(10), // Tier-1 SPI/ARC & ARC2 Simplex Supervisor
            Constraint::Length(10), // Tier-2 tt-damned-fw Native Stack / Specs
            Constraint::Min(6),     // Raw sysfs attributes
        ])
        .split(cols[1]);

    render_die_floorplan(frame, left_rows[0], card, theme);
    render_clock_and_power_summary(frame, left_rows[1], card, theme);
    render_firmware_manifest(frame, right_rows[0], card, theme);
    render_tier2_and_arch_specs(frame, right_rows[1], card, app, theme);
    render_raw_sysfs_attrs(frame, right_rows[2], card, theme);
}

fn render_die_floorplan(frame: &mut Frame, area: Rect, card: &CardSnapshot, theme: &Theme) {
    let specs = card.arch_specs();
    let harvested_flags = card.harvested_row_flags();
    let temp_ratio = card.sensors.temp_ratio();
    let core_color = if temp_ratio >= 0.82 {
        theme.die_hot
    } else if temp_ratio >= 0.62 {
        theme.die_warm
    } else {
        theme.die_active
    };

    let mut lines: Vec<Line> = Vec::new();

    if card.arch == SiliconArch::Grayskull {
        // Exact Grayskull 13x12 NoC floorplan:
        //   X=0 edge: ARC (0,2) [ARC0/1/2/3] and PCIe (0,4)
        //   Y=0 & Y=6: LPDDR4 DRAM controller rows (8 channels)
        //   Y=1..5 and Y=7..11: 10x12 Tensix core array (X=1..12)
        let mut hdr = vec![Span::styled(
            "  Y00 │",
            Style::default().fg(theme.text_muted),
        )];
        hdr.push(Span::styled("──", Style::default().fg(theme.text_muted)));
        for c in 0..specs.tensix_cols {
            let sym = if c % 3 == 0 { "▓█" } else { "──" };
            hdr.push(Span::styled(sym, Style::default().fg(theme.die_dram)));
        }
        hdr.push(Span::styled("│ DRAM North", theme.muted_style()));
        lines.push(Line::from(hdr));

        for (r, &noc_y) in GS_TENSIX_NOC_Y.iter().enumerate() {
            if noc_y == 7 {
                // Insert physical middle DRAM row Y=6 between Y=5 and Y=7
                let mut mid = vec![Span::styled(
                    "  Y06 │",
                    Style::default().fg(theme.text_muted),
                )];
                mid.push(Span::styled("──", Style::default().fg(theme.text_muted)));
                for c in 0..specs.tensix_cols {
                    let sym = if c % 3 == 0 { "▓█" } else { "──" };
                    mid.push(Span::styled(sym, Style::default().fg(theme.die_dram)));
                }
                mid.push(Span::styled("│ DRAM South", theme.muted_style()));
                lines.push(Line::from(mid));
            }

            let is_harvested = harvested_flags.get(r).copied().unwrap_or(false);
            let mut row_spans = vec![Span::styled(
                format!("  Y{noc_y:02} │"),
                Style::default().fg(theme.text_muted),
            )];

            // Column X=0: ARC at (0,2), PCIe at (0,4)
            if noc_y == 2 {
                row_spans.push(Span::styled(
                    "▲ ",
                    Style::default()
                        .fg(if card.arc2.active {
                            theme.ok
                        } else {
                            theme.die_arc
                        })
                        .add_modifier(Modifier::BOLD),
                ));
            } else if noc_y == 4 {
                row_spans.push(Span::styled(
                    "◉ ",
                    Style::default()
                        .fg(theme.accent_alt)
                        .add_modifier(Modifier::BOLD),
                ));
            } else {
                row_spans.push(Span::styled("· ", Style::default().fg(theme.border)));
            }

            for _c in 0..specs.tensix_cols {
                if is_harvested {
                    row_spans.push(Span::styled("░░", Style::default().fg(theme.die_harvested)));
                } else {
                    row_spans.push(Span::styled("██", Style::default().fg(core_color)));
                }
            }
            row_spans.push(Span::styled("│", Style::default().fg(theme.text_muted)));

            if is_harvested {
                row_spans.push(Span::styled(
                    " harvested",
                    Style::default().fg(theme.die_harvested),
                ));
            } else if noc_y == 2 {
                let arc_tag = if card.arc2.active {
                    " ARC(0,2) ARC2:ON"
                } else {
                    " ARC(0,2) 4×ARCv2"
                };
                row_spans.push(Span::styled(arc_tag, Style::default().fg(theme.die_arc)));
            } else if noc_y == 4 {
                row_spans.push(Span::styled(
                    " PCIe(0,4) Gen4",
                    Style::default().fg(theme.accent_alt),
                ));
            }
            lines.push(Line::from(row_spans));
        }
    } else {
        // Wormhole / Blackhole schematic die floorplan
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

        for r in 0..specs.tensix_rows {
            let is_harvested = harvested_flags.get(r).copied().unwrap_or(false);
            let mut row_spans = vec![Span::styled(
                format!("  R{r:02} │"),
                Style::default().fg(theme.text_muted),
            )];

            for c in 0..specs.tensix_cols {
                if c == 0 && r == 0 {
                    row_spans.push(Span::styled(
                        "▲ ",
                        Style::default()
                            .fg(theme.die_arc)
                            .add_modifier(Modifier::BOLD),
                    ));
                } else if c == specs.tensix_cols - 1 && (r == 0 || r == 1) {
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

        let mut bot_dram = vec![Span::styled(
            "  MEM  ",
            Style::default().fg(theme.text_muted),
        )];
        for c in 0..specs.tensix_cols {
            let sym = if c % 3 == 0 { "▓█" } else { "──" };
            bot_dram.push(Span::styled(sym, Style::default().fg(theme.die_dram)));
        }
        lines.push(Line::from(bot_dram));
    }

    lines.push(Line::from(""));

    // Legend
    lines.push(Line::from(vec![
        Span::styled("  ██ ", Style::default().fg(core_color)),
        Span::styled(
            format!(
                "Tensix ({}t / {} RV32)  ",
                card.active_tensix_cores(),
                card.active_rv32_cores()
            ),
            Style::default().fg(theme.text),
        ),
        Span::styled("░░ ", Style::default().fg(theme.die_harvested)),
        Span::styled("Harvested  ", Style::default().fg(theme.text_muted)),
        Span::styled("▓█ ", Style::default().fg(theme.die_dram)),
        Span::styled(
            format!(
                "{}{} ({}ch)",
                specs.dram_type,
                specs
                    .ddr_speed_mts
                    .map(|m| format!("-{m}"))
                    .unwrap_or_default(),
                specs.dram_channels
            ),
            Style::default().fg(theme.die_dram),
        ),
    ]));
    lines.push(Line::from(vec![
        Span::styled("  ▲  ", Style::default().fg(theme.die_arc)),
        Span::styled("ARC0/1/2/3  ", Style::default().fg(theme.text)),
        Span::styled("◉  ", Style::default().fg(theme.accent_alt)),
        Span::styled("PCIe Endpoint  ", Style::default().fg(theme.text)),
        if let Some(ref h) = card.harvesting {
            Span::styled(
                format!("Fuse: 0x{:08x}", h.raw_fuse_mask),
                Style::default().fg(theme.accent),
            )
        } else if specs.eth_cores > 0 {
            Span::styled(
                format!("◈ {}x Eth", specs.eth_cores),
                Style::default().fg(theme.die_eth),
            )
        } else {
            Span::styled("Split-Plane Dual-NoC", theme.muted_style())
        },
    ]));

    let arch_note = match card.arch {
        SiliconArch::Grayskull => "Grayskull 13×12 NoC Floorplan (Y0/Y6 DRAM, X0 ARC+PCIe)",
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
    let specs = card.arch_specs();
    let aiclk = card
        .clocks
        .aiclk_mhz
        .map(|v| {
            format!(
                "{v} MHz (max {} MHz │ AXI {} │ ARC {})",
                card.clocks.nominal_max_aiclk_mhz,
                card.clocks
                    .axiclk_mhz
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "?".into()),
                card.clocks
                    .arcclk_mhz
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "?".into()),
            )
        })
        .unwrap_or_else(|| "N/A".into());

    let simplex_style = if card.simplex.veto_flags.is_nominal() {
        Style::default().fg(theme.ok).add_modifier(Modifier::BOLD)
    } else if card.simplex.veto_flags.has_thermal_crit() || card.simplex.veto_flags.has_watchdog() {
        Style::default().fg(theme.crit).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.warn).add_modifier(Modifier::BOLD)
    };
    let simplex_str = format!(
        "{} [{}] ({}/{}°C, {}W cap, {} evts)",
        card.simplex.veto_flags.detail_list(),
        card.simplex.source.label(),
        card.simplex.temp_soft_limit_c,
        card.simplex.temp_hard_limit_c,
        card.simplex.power_soft_limit_w,
        card.simplex.veto_events_total,
    );

    let flock_str = if let Some(pid) = card.flock_holder_pid {
        format!(
            "LOCKED by PID {pid} (/tmp/tt_damned_hw_dev{}.lock)",
            card.ordinal
        )
    } else if card.flock_file_present {
        format!(
            "Unlocked (/tmp/tt_damned_hw_dev{}.lock present)",
            card.ordinal
        )
    } else {
        "No lockfile (idle)".to_string()
    };

    let ddr_str = format!(
        "{} GB {}{} ({}ch) │ {} │ Shutdown {:.0}°C",
        specs.dram_gb,
        specs.dram_type,
        specs
            .ddr_speed_mts
            .map(|m| format!("-{m} MT/s"))
            .unwrap_or_default(),
        specs.dram_channels,
        specs.cooling_mode,
        specs.thermal_shutdown_c,
    );

    let rows = vec![
        Row::new(vec![
            Cell::from("Clocks (AI/AXI/ARC)").style(Style::default().fg(theme.chart_clock)),
            Cell::from(aiclk).style(Style::default().fg(theme.text).add_modifier(Modifier::BOLD)),
        ]),
        Row::new(vec![
            Cell::from("Simplex Guardrail").style(theme.muted_style()),
            Cell::from(simplex_str).style(simplex_style),
        ]),
        Row::new(vec![
            Cell::from("Board Memory/Cooling").style(theme.muted_style()),
            Cell::from(ddr_str),
        ]),
        Row::new(vec![
            Cell::from("DAMNED HW Lock").style(theme.muted_style()),
            Cell::from(flock_str).style(if card.flock_holder_pid.is_some() {
                Style::default().fg(theme.warn).add_modifier(Modifier::BOLD)
            } else {
                theme.muted_style()
            }),
        ]),
        Row::new(vec![
            Cell::from("Board Serial / Dev").style(theme.muted_style()),
            Cell::from(format!(
                "{} │ {} ({})",
                card.serial, card.dev_path, card.dev_major_minor
            ))
            .style(Style::default().fg(theme.accent)),
        ]),
        Row::new(vec![
            Cell::from("Hwmon Sensor Path").style(theme.muted_style()),
            Cell::from(card.sensors.hwmon_path.as_deref().unwrap_or("N/A")),
        ]),
    ];

    let table = Table::new(rows, [Constraint::Length(22), Constraint::Min(24)]).block(panel_block(
        format!(
            "TT{} Clocks, Simplex Guardrail & Board Profile",
            card.ordinal
        ),
        theme,
        false,
    ));
    frame.render_widget(table, area);
}

fn render_firmware_manifest(frame: &mut Frame, area: Rect, card: &CardSnapshot, theme: &Theme) {
    let fw = &card.firmware;
    let fmt = |v: &Option<String>| v.clone().unwrap_or_else(|| "—".into());

    let arc2_detail = if card.arc2.active {
        let pr0 = card
            .arc2
            .pr0_noc0_xy
            .map(|(x, y)| format!(" Pr0=({x},{y})"))
            .unwrap_or_default();
        format!(
            "ACTIVE hb={} {} ({:.1}°C/{}W){pr0}",
            card.arc2.heartbeat,
            card.arc2.board_profile.label(),
            card.arc2.live_temp_c.unwrap_or(0.0),
            card.arc2.live_power_w.unwrap_or(0),
        )
    } else {
        card.arc2.probe_status.label().to_string()
    };

    let arc2_style = if card.arc2.active {
        Style::default().fg(theme.ok).add_modifier(Modifier::BOLD)
    } else {
        theme.muted_style()
    };

    let rows = vec![
        Row::new(vec![
            Cell::from("SPI FW Bundle").style(theme.muted_style()),
            Cell::from(fmt(&fw.fw_bundle_ver)).style(
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Row::new(vec![
            Cell::from("ARC0/1/3 System FW").style(theme.muted_style()),
            Cell::from(format!(
                "ARC {} │ tt-flash {}",
                fmt(&fw.arc_fw_ver),
                fmt(&fw.ttflash_ver)
            )),
        ]),
        Row::new(vec![
            Cell::from("ARC2 Supervisor").style(theme.muted_style()),
            Cell::from(arc2_detail).style(arc2_style),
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
        Row::new(vec![
            Cell::from("Tile Architecture").style(theme.muted_style()),
            Cell::from(format!(
                "{}t × {} RV32 = {} cores ({:.0} MiB L1)",
                card.active_tensix_cores(),
                card.arch_specs().rv32_cores_per_tile,
                card.active_rv32_cores(),
                (card.active_tensix_cores() * card.arch_specs().sram_per_core_kb) as f64 / 1024.0
            )),
        ]),
    ];

    let table = Table::new(rows, [Constraint::Length(20), Constraint::Min(22)]).block(panel_block(
        format!(
            "TT{} Tier-1 SPI/ARC Firmware & ARC2 Supervisor",
            card.ordinal
        ),
        theme,
        false,
    ));
    frame.render_widget(table, area);
}

fn render_tier2_and_arch_specs(
    frame: &mut Frame,
    area: Rect,
    card: &CardSnapshot,
    app: &App,
    theme: &Theme,
) {
    let dfw = &app.snapshot.damned_fw;
    if card.arch == SiliconArch::Grayskull && dfw.detected && !dfw.artifacts.is_empty() {
        let header = Row::new(
            ["Core", "Plane / Target", "Size", "Budget", "Status"]
                .into_iter()
                .map(|h| {
                    Cell::from(h).style(
                        Style::default()
                            .fg(theme.title)
                            .add_modifier(Modifier::BOLD),
                    )
                }),
        );

        let rows: Vec<Row> = dfw
            .artifacts
            .iter()
            .map(|a| {
                let st_cell = if a.within_budget {
                    Cell::from(format!("OK {:.0}%", a.budget_pct()))
                        .style(Style::default().fg(theme.ok).add_modifier(Modifier::BOLD))
                } else {
                    Cell::from(format!("OVER {:.0}%", a.budget_pct()))
                        .style(Style::default().fg(theme.crit).add_modifier(Modifier::BOLD))
                };
                Row::new(vec![
                    Cell::from(a.name.clone()).style(
                        Style::default()
                            .fg(theme.accent)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Cell::from(a.target.clone()).style(theme.muted_style()),
                    Cell::from(format!("{} B", a.size_bytes)),
                    Cell::from(format!("{} KiB", a.budget_bytes / 1024)),
                    st_cell,
                ])
            })
            .collect();

        let title = format!(
            "Tier-2 Native FW: tt-damned-fw {} [lib:{}]",
            dfw.abi_version.as_deref().unwrap_or("detected"),
            if dfw.shared_lib_present { "OK" } else { "—" }
        );
        let table = Table::new(
            rows,
            [
                Constraint::Length(8),
                Constraint::Min(18),
                Constraint::Length(9),
                Constraint::Length(8),
                Constraint::Length(10),
            ],
        )
        .header(header)
        .block(panel_block(title, theme, false));
        frame.render_widget(table, area);
        return;
    }

    // Fallback: architectural specs table when no local damned-fw build is present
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
            Cell::from("Tensix / RV32 Cores").style(theme.muted_style()),
            Cell::from(format!(
                "{} active tiles ({} RV32IM @ 5/tile)",
                card.active_tensix_cores(),
                card.active_rv32_cores()
            )),
        ]),
        Row::new(vec![
            Cell::from("On-Chip L1 SRAM").style(theme.muted_style()),
            Cell::from(format!(
                "{:.0} MiB total ({} KiB / tile)",
                s.total_sram_mb(),
                s.sram_per_core_kb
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
