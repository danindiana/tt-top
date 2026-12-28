use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Gauge, Paragraph, Row, Table};

use crate::app::App;
use crate::telemetry::types::{CardSnapshot, safe_unit_ratio};
use crate::theme::Theme;
use crate::ui::panel_block;

pub fn render(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let Some(card) = app.selected_card() else {
        frame.render_widget(
            Paragraph::new("No Tenstorrent cards detected.").block(panel_block(
                "PCIe & Bus Diagnostics",
                theme,
                true,
            )),
            area,
        );
        return;
    };

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(10), // PCIe link & bandwidth health
            Constraint::Min(9),     // Topology Tree + BARs + System binding
            Constraint::Length(8),  // AER error counters
        ])
        .split(area);

    render_link_health(frame, rows[0], card, theme);

    if area.width >= 112 {
        let mid = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(34),
                Constraint::Percentage(34),
                Constraint::Percentage(32),
            ])
            .split(rows[1]);

        render_topology_tree(frame, mid[0], card, theme);
        render_bar_regions(frame, mid[1], card, theme);
        render_system_binding(frame, mid[2], card, theme);
    } else {
        let mid = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
            .split(rows[1]);

        render_topology_tree(frame, mid[0], card, theme);
        render_system_binding(frame, mid[1], card, theme);
    }
    render_aer_counters(frame, rows[2], card, theme);
}

fn render_topology_tree(frame: &mut Frame, area: Rect, card: &CardSnapshot, theme: &Theme) {
    let hops = &card.pcie.topology_hops;
    let mut lines = Vec::new();
    lines.push(Line::from(Span::styled(
        "CPU Host Root Complex",
        Style::default()
            .fg(theme.title)
            .add_modifier(Modifier::BOLD),
    )));

    if hops.is_empty() {
        lines.push(Line::from(Span::styled(
            "  └─ (topology unavailable)",
            theme.muted_style(),
        )));
    } else {
        for (idx, hop) in hops.iter().enumerate() {
            let indent = "  ".repeat(idx.min(5));
            let branch = if hop.is_endpoint {
                "└─▶ "
            } else {
                "├─ "
            };
            let is_bottleneck = (hop.current_gen > 0
                && card.pcie.max_gen > 0
                && hop.current_gen < card.pcie.max_gen)
                || (hop.current_width > 0
                    && card.pcie.max_link_width > 0
                    && hop.current_width < card.pcie.max_link_width);

            let link_txt = if hop.current_gen > 0 && hop.current_width > 0 {
                format!("Gen{} x{}", hop.current_gen, hop.current_width)
            } else {
                "bridge".into()
            };

            let link_style = if is_bottleneck {
                Style::default().fg(theme.warn).add_modifier(Modifier::BOLD)
            } else if hop.is_endpoint {
                Style::default().fg(theme.ok).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.accent_alt)
            };

            let mut spans = vec![
                Span::styled(format!("{indent}{branch}"), theme.muted_style()),
                Span::styled(
                    hop.bdf.clone(),
                    if hop.is_endpoint {
                        Style::default()
                            .fg(theme.accent)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(theme.text)
                    },
                ),
                Span::styled(format!(" [{link_txt}]"), link_style),
            ];
            if hop.is_endpoint {
                spans.push(Span::styled(
                    format!(" TT{} {}", card.ordinal, card.card_type),
                    Style::default()
                        .fg(theme.title)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            if is_bottleneck && !hop.is_endpoint {
                spans.push(Span::styled(" ⚠", Style::default().fg(theme.warn)));
            }
            lines.push(Line::from(spans));

            if !hop.shared_devices.is_empty() {
                let shared_indent = "  ".repeat((idx + 1).min(6));
                lines.push(Line::from(vec![
                    Span::styled(format!("{shared_indent}└─ shared: "), theme.muted_style()),
                    Span::styled(
                        hop.shared_devices.join(", "),
                        Style::default().fg(theme.warn),
                    ),
                ]));
            }
        }
    }

    frame.render_widget(
        Paragraph::new(lines).block(panel_block(
            "Live PCIe Bus Topology & Switches",
            theme,
            false,
        )),
        area,
    );
}

fn render_link_health(frame: &mut Frame, area: Rect, card: &CardSnapshot, theme: &Theme) {
    let p = &card.pcie;
    let block = panel_block(
        format!(
            "TT{} {} — PCIe Link Health & Bandwidth ({})",
            card.ordinal, card.card_type, p.bdf
        ),
        theme,
        true,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(2),
        ])
        .split(inner);

    let bw_ratio = if p.max_bw_gbs > 0.0 {
        safe_unit_ratio(p.current_bw_gbs / p.max_bw_gbs)
    } else {
        0.0
    };
    let link_color = if p.link_degraded {
        theme.warn
    } else {
        theme.ok
    };

    let summary = Line::from(vec![
        Span::styled("Current Link: ", theme.muted_style()),
        Span::styled(
            format!("{} ({})", p.link_summary(), p.current_link_speed),
            Style::default().fg(link_color).add_modifier(Modifier::BOLD),
        ),
        Span::styled("   │   Max Capable: ", theme.muted_style()),
        Span::styled(
            format!("{} ({})", p.max_link_summary(), p.max_link_speed),
            Style::default().fg(theme.text),
        ),
        Span::styled("   │   Status: ", theme.muted_style()),
        if p.link_degraded {
            Span::styled(
                "⚠ LINK DEGRADED",
                Style::default()
                    .fg(theme.bg)
                    .bg(theme.warn)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(
                "✓ FULL NEGOTIATED SPEED",
                Style::default().fg(theme.ok).add_modifier(Modifier::BOLD),
            )
        },
    ]);
    frame.render_widget(Paragraph::new(summary), layout[0]);

    // Lane visualizer (bounded to 1..=32 lanes against corrupted inputs)
    let total_lanes = p.max_link_width.max(p.current_link_width).clamp(16, 32) as usize;
    let active_lanes = (p.current_link_width as usize).min(total_lanes);
    let mut lane_spans = vec![Span::styled("PCIe Lanes:   ", theme.muted_style())];
    for i in 0..total_lanes {
        if i < active_lanes {
            lane_spans.push(Span::styled("██ ", Style::default().fg(link_color)));
        } else {
            lane_spans.push(Span::styled("░░ ", Style::default().fg(theme.border)));
        }
    }
    lane_spans.push(Span::styled(
        format!(" ({}/{} active lanes)", active_lanes, total_lanes),
        theme.muted_style(),
    ));
    frame.render_widget(Paragraph::new(Line::from(lane_spans)), layout[2]);

    let gauge = Gauge::default()
        .gauge_style(Style::default().fg(link_color).bg(theme.gauge_bg))
        .ratio(bw_ratio)
        .label(Span::styled(
            format!(
                "Theoretical Unidirectional BW: {:.2} GB/s / {:.2} GB/s ({:.0}%)",
                p.current_bw_gbs,
                p.max_bw_gbs,
                bw_ratio * 100.0
            ),
            Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(gauge, layout[4]);
}

fn render_bar_regions(frame: &mut Frame, area: Rect, card: &CardSnapshot, theme: &Theme) {
    let header = Row::new(
        ["BAR", "Start Address", "End Address", "Size", "Attributes"]
            .into_iter()
            .map(|h| {
                Cell::from(h).style(
                    Style::default()
                        .fg(theme.title)
                        .add_modifier(Modifier::BOLD),
                )
            }),
    );

    let rows: Vec<Row> = card
        .pcie
        .bars
        .iter()
        .map(|bar| {
            let mut attrs = Vec::new();
            attrs.push(if bar.is_io { "I/O" } else { "MMIO" });
            if bar.is_64bit {
                attrs.push("64-bit");
            } else {
                attrs.push("32-bit");
            }
            if bar.is_prefetchable {
                attrs.push("Prefetch");
            }
            Row::new(vec![
                Cell::from(format!("BAR{}", bar.index)).style(
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                ),
                Cell::from(format!("0x{:012x}", bar.start)),
                Cell::from(format!("0x{:012x}", bar.end)),
                Cell::from(bar.size_human()).style(Style::default().fg(theme.accent_alt)),
                Cell::from(attrs.join(", ")),
            ])
        })
        .collect();

    let widths = [
        Constraint::Length(6),
        Constraint::Length(16),
        Constraint::Length(16),
        Constraint::Length(10),
        Constraint::Min(14),
    ];

    let table = Table::new(rows, widths).header(header).block(panel_block(
        "PCIe BAR Memory Mappings",
        theme,
        false,
    ));
    frame.render_widget(table, area);
}

fn render_system_binding(frame: &mut Frame, area: Rect, card: &CardSnapshot, theme: &Theme) {
    let p = &card.pcie;
    let rows = vec![
        Row::new(vec![
            Cell::from("Vendor / Device ID").style(theme.muted_style()),
            Cell::from(format!(
                "{} : {} (rev {})",
                p.vendor_id, p.device_id, p.revision
            )),
        ]),
        Row::new(vec![
            Cell::from("Subsystem ID").style(theme.muted_style()),
            Cell::from(format!("{} : {}", p.subsystem_vendor, p.subsystem_device)),
        ]),
        Row::new(vec![
            Cell::from("PCI Class Code").style(theme.muted_style()),
            Cell::from(format!("{} (Processing Accelerator)", p.class_code)),
        ]),
        Row::new(vec![
            Cell::from("MSI Interrupt / Count").style(theme.muted_style()),
            Cell::from(format!(
                "IRQ {} │ {} total ({:.1}/s)",
                p.irq.map(|v| v.to_string()).unwrap_or_else(|| "N/A".into()),
                p.irq_count,
                p.irq_rate_per_sec
            ))
            .style(Style::default().fg(theme.accent_alt)),
        ]),
        Row::new(vec![
            Cell::from("IOMMU Group / NUMA").style(theme.muted_style()),
            Cell::from(format!(
                "Group {} │ NUMA node {} │ CPUs {}",
                p.iommu_group.as_deref().unwrap_or("none"),
                p.numa_node,
                if p.local_cpulist.is_empty() {
                    "N/A"
                } else {
                    p.local_cpulist.as_str()
                }
            )),
        ]),
        Row::new(vec![
            Cell::from("DMA Mask / Power State").style(theme.muted_style()),
            Cell::from(format!(
                "{}-bit DMA │ State {} │ D3cold={}",
                p.dma_mask_bits.unwrap_or(0),
                p.power_state,
                p.d3cold_allowed
                    .map(|b| if b { "allowed" } else { "disabled" })
                    .unwrap_or("?")
            )),
        ]),
        Row::new(vec![
            Cell::from("Reset Method").style(theme.muted_style()),
            Cell::from(p.reset_method.clone().unwrap_or_else(|| "default".into())),
        ]),
    ];

    let table = Table::new(rows, [Constraint::Length(23), Constraint::Min(20)]).block(panel_block(
        "PCIe Identity, IRQ, IOMMU & DMA",
        theme,
        false,
    ));
    frame.render_widget(table, area);
}

fn render_aer_counters(frame: &mut Frame, area: Rect, card: &CardSnapshot, theme: &Theme) {
    let aer = &card.pcie.aer;
    let format_nz = |items: &[(String, u64)]| -> String {
        if items.is_empty() {
            "None (Clean)".to_string()
        } else {
            items
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(", ")
        }
    };

    let header = Row::new(
        [
            "AER Error Class",
            "Total Count",
            "Status",
            "Non-Zero Breakdown",
        ]
        .into_iter()
        .map(|h| {
            Cell::from(h).style(
                Style::default()
                    .fg(theme.title)
                    .add_modifier(Modifier::BOLD),
            )
        }),
    );

    let rows = vec![
        Row::new(vec![
            Cell::from("Correctable Errors"),
            Cell::from(aer.correctable_total.to_string()),
            Cell::from(if aer.correctable_total == 0 {
                "OK"
            } else {
                "WARN"
            })
            .style(Style::default().fg(if aer.correctable_total == 0 {
                theme.ok
            } else {
                theme.warn
            })),
            Cell::from(format_nz(&aer.correctable_nonzero)),
        ]),
        Row::new(vec![
            Cell::from("Uncorrectable Non-Fatal"),
            Cell::from(aer.nonfatal_total.to_string()),
            Cell::from(if aer.nonfatal_total == 0 {
                "OK"
            } else {
                "ALERT"
            })
            .style(Style::default().fg(if aer.nonfatal_total == 0 {
                theme.ok
            } else {
                theme.crit
            })),
            Cell::from(format_nz(&aer.nonfatal_nonzero)),
        ]),
        Row::new(vec![
            Cell::from("Uncorrectable Fatal"),
            Cell::from(aer.fatal_total.to_string()),
            Cell::from(if aer.fatal_total == 0 { "OK" } else { "CRIT" }).style(
                Style::default().fg(if aer.fatal_total == 0 {
                    theme.ok
                } else {
                    theme.crit
                }),
            ),
            Cell::from(format_nz(&aer.fatal_nonzero)),
        ]),
    ];

    let table = Table::new(
        rows,
        [
            Constraint::Length(25),
            Constraint::Length(13),
            Constraint::Length(10),
            Constraint::Min(28),
        ],
    )
    .header(header)
    .block(panel_block(
        format!(
            "PCIe AER (Advanced Error Reporting) — Total Errors: {}",
            aer.total_errors()
        ),
        theme,
        false,
    ));

    frame.render_widget(table, area);
}
