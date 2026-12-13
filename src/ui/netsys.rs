use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::symbols;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Axis, Cell, Chart, Dataset, GraphType, Paragraph, Row, Table, Wrap};

use crate::app::App;
use crate::theme::Theme;
use crate::ui::panel_block;

pub fn render(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
        .split(area);

    let top = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(54), Constraint::Percentage(46)])
        .split(rows[0]);

    let bottom = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
        .split(rows[1]);

    render_nic_table(frame, top[0], app, theme);
    render_net_chart_and_fabric(frame, top[1], app, theme);
    render_listening_sockets(frame, bottom[0], app, theme);
    render_host_bottleneck_and_thermals(frame, bottom[1], app, theme);
}

fn render_nic_table(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let header = Row::new(
        [
            "Iface", "State", "Speed", "RX Rate", "TX Rate", "Pkts/s", "Err/Drop", "PCIe BDF",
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

    let rows: Vec<Row> = app
        .snapshot
        .network
        .interfaces
        .iter()
        .filter(|i| !i.is_loopback)
        .map(|nic| {
            let state_style = if nic.operstate == "up" {
                Style::default().fg(theme.ok).add_modifier(Modifier::BOLD)
            } else {
                theme.muted_style()
            };
            let speed = nic
                .speed_mbps
                .map(|m| {
                    if m >= 1000 {
                        format!("{}G", m / 1000)
                    } else {
                        format!("{m}M")
                    }
                })
                .unwrap_or_else(|| "—".into());
            let err_drop = nic.rx_errors + nic.tx_errors + nic.rx_drops + nic.tx_drops;
            let err_style = if err_drop > 0 {
                Style::default().fg(theme.warn).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.ok)
            };

            Row::new(vec![
                Cell::from(nic.name.clone()).style(Style::default().fg(theme.accent)),
                Cell::from(nic.operstate.clone()).style(state_style),
                Cell::from(speed),
                Cell::from(fmt_rate(nic.rx_bytes_per_sec))
                    .style(Style::default().fg(theme.chart_power)),
                Cell::from(fmt_rate(nic.tx_bytes_per_sec))
                    .style(Style::default().fg(theme.chart_clock)),
                Cell::from(format!(
                    "{:.0}",
                    nic.rx_packets_per_sec + nic.tx_packets_per_sec
                )),
                Cell::from(err_drop.to_string()).style(err_style),
                Cell::from(nic.pcie_bdf.clone().unwrap_or_else(|| "virtual".into()))
                    .style(theme.muted_style()),
            ])
        })
        .collect();

    let widths = [
        Constraint::Length(11),
        Constraint::Length(7),
        Constraint::Length(6),
        Constraint::Length(11),
        Constraint::Length(11),
        Constraint::Length(8),
        Constraint::Length(9),
        Constraint::Min(12),
    ];

    let total_rx = fmt_rate(app.snapshot.network.total_rx_bytes_per_sec);
    let total_tx = fmt_rate(app.snapshot.network.total_tx_bytes_per_sec);
    let table = Table::new(rows, widths).header(header).block(panel_block(
        format!("Host Network Interfaces (RX {total_rx} │ TX {total_tx})"),
        theme,
        true,
    ));
    frame.render_widget(table, area);
}

fn render_net_chart_and_fabric(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
        .split(area);

    let rx_pts: Vec<(f64, f64)> = app
        .net_rx_mbps_history
        .iter()
        .enumerate()
        .map(|(i, &v)| (i as f64, v))
        .collect();
    let tx_pts: Vec<(f64, f64)> = app
        .net_tx_mbps_history
        .iter()
        .enumerate()
        .map(|(i, &v)| (i as f64, v))
        .collect();
    let x_max = rx_pts.len().max(30) as f64;
    let y_max = rx_pts
        .iter()
        .chain(tx_pts.iter())
        .map(|(_, y)| *y)
        .fold(1.0_f64, f64::max)
        * 1.2;

    let datasets = vec![
        Dataset::default()
            .name("RX Mbps")
            .marker(symbols::Marker::Braille)
            .graph_type(GraphType::Line)
            .style(Style::default().fg(theme.chart_power))
            .data(&rx_pts),
        Dataset::default()
            .name("TX Mbps")
            .marker(symbols::Marker::Braille)
            .graph_type(GraphType::Line)
            .style(Style::default().fg(theme.chart_clock))
            .data(&tx_pts),
    ];

    let chart = Chart::new(datasets)
        .block(panel_block(
            "Network Throughput Oscilloscope (Mbps)",
            theme,
            false,
        ))
        .x_axis(
            Axis::default()
                .style(theme.muted_style())
                .bounds([0.0, x_max])
                .labels(vec![Span::raw("old"), Span::raw("now")]),
        )
        .y_axis(
            Axis::default()
                .style(theme.muted_style())
                .bounds([0.0, y_max])
                .labels(vec![
                    Span::raw("0"),
                    Span::raw(format!("{:.1}", y_max / 2.0)),
                    Span::raw(format!("{:.1}M", y_max)),
                ]),
        )
        .style(theme.panel_style());
    frame.render_widget(chart, split[0]);

    // Bottom: Tenstorrent Inter-Chip Ethernet Mesh Fabric summary
    let mut lines = Vec::new();
    for card in &app.snapshot.cards {
        let specs = card.arch_specs();
        if specs.eth_cores > 0 {
            let link_desc = match card.arch {
                crate::telemetry::types::SiliconArch::Blackhole => "400GbE QSFP-DD Mesh",
                _ => "100GbE Inter-Chip Mesh",
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("TT{} {} ", card.ordinal, card.card_type),
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("◈ {} Eth cores ", specs.eth_cores),
                    Style::default().fg(theme.die_eth),
                ),
                Span::styled(
                    format!(
                        "({link_desc} │ ETH FW {})",
                        card.firmware.eth_fw_ver.as_deref().unwrap_or("builtin")
                    ),
                    theme.muted_style(),
                ),
            ]));
        } else {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("TT{} {} ", card.ordinal, card.card_type),
                    Style::default().fg(theme.text),
                ),
                Span::styled(
                    format!(
                        "PCIe-only ({} │ {:.1} GB/s host fabric)",
                        card.pcie.link_summary(),
                        card.pcie.current_bw_gbs
                    ),
                    theme.muted_style(),
                ),
            ]));
        }
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            "No Tenstorrent cards discovered.",
            theme.muted_style(),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .block(panel_block(
                "Tenstorrent Inter-Chip Ethernet & Host Fabric",
                theme,
                false,
            ))
            .wrap(Wrap { trim: true }),
        split[1],
    );
}

fn render_listening_sockets(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let header = Row::new(
        ["Proto", "Bind Address", "Port", "Owner", "Tag"]
            .into_iter()
            .map(|h| {
                Cell::from(h).style(
                    Style::default()
                        .fg(theme.title)
                        .add_modifier(Modifier::BOLD),
                )
            }),
    );

    let rows: Vec<Row> = app
        .snapshot
        .network
        .listening_sockets
        .iter()
        .take(24)
        .map(|s| {
            let owner = match (s.owner_pid, s.owner_comm.as_deref()) {
                (Some(pid), Some(comm)) => format!("{comm} ({pid})"),
                (Some(pid), None) => format!("pid {pid}"),
                _ => "system".into(),
            };
            let tag_cell = if s.is_tt_process {
                Cell::from("TT WORKLOAD")
                    .style(Style::default().fg(theme.ok).add_modifier(Modifier::BOLD))
            } else if matches!(s.port, 8000 | 8080 | 9108 | 11434 | 29500) {
                Cell::from("API / METRICS").style(Style::default().fg(theme.accent_alt))
            } else {
                Cell::from("LISTEN").style(theme.muted_style())
            };

            Row::new(vec![
                Cell::from(s.proto.clone()),
                Cell::from(s.local_addr.clone()),
                Cell::from(s.port.to_string()).style(Style::default().fg(theme.accent)),
                Cell::from(owner),
                tag_cell,
            ])
        })
        .collect();

    let widths = [
        Constraint::Length(6),
        Constraint::Length(17),
        Constraint::Length(7),
        Constraint::Min(14),
        Constraint::Length(14),
    ];

    let prom_note = app
        .prometheus
        .as_ref()
        .map(|p| format!(" │ Prom :{}", p.bind_addr))
        .unwrap_or_default();

    let table = Table::new(rows, widths).header(header).block(panel_block(
        format!(
            "Active TCP Listening Ports ({}){prom_note}",
            app.snapshot.network.listening_sockets.len()
        ),
        theme,
        false,
    ));
    frame.render_widget(table, area);
}

fn render_host_bottleneck_and_thermals(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let host = &app.snapshot.host;
    let block = panel_block(
        format!(
            "Host CPU Bottleneck, I/O & Chassis Thermal Correlation (CPU {:.1}%)",
            host.cpu_util_pct
        ),
        theme,
        false,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines = Vec::new();
    lines.push(Line::from(vec![
        Span::styled("RAM: ", theme.muted_style()),
        Span::styled(
            format!(
                "{:.1}/{:.1} GiB",
                host.mem_used_mb as f64 / 1024.0,
                host.mem_total_mb as f64 / 1024.0
            ),
            Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" │ Swap: ", theme.muted_style()),
        Span::styled(
            format!(
                "{:.1}/{:.1} GiB",
                host.swap_used_mb as f64 / 1024.0,
                host.swap_total_mb as f64 / 1024.0
            ),
            Style::default().fg(theme.accent_alt),
        ),
        Span::styled(" │ Disk: ", theme.muted_style()),
        Span::styled(
            format!(
                "R {:.1} / W {:.1} MB/s",
                host.disk_read_mbs, host.disk_write_mbs
            ),
            Style::default().fg(theme.ok),
        ),
    ]));

    // Per-core CPU mini-bars (compact 2-column or 4-column rows so up to 32 cores stay crisp)
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Per-Core Host CPU Load (spot Python / dataloader bottlenecks):",
        theme.muted_style(),
    )));

    let per_row = if inner.width >= 60 { 4 } else { 2 };
    for chunk_start in (0..host.per_cpu_util.len().min(32)).step_by(per_row) {
        let mut spans = Vec::new();
        for (i, &pct) in host
            .per_cpu_util
            .iter()
            .enumerate()
            .skip(chunk_start)
            .take(per_row)
        {
            let ratio = (pct / 100.0).clamp(0.0, 1.0);
            let color = theme.ratio_color(ratio);
            let filled = (ratio * 5.0).round() as usize;
            let bar = format!("{}{}", "█".repeat(filled), "░".repeat(5 - filled));
            spans.push(Span::styled(format!("C{i:02} "), theme.muted_style()));
            spans.push(Span::styled(bar, Style::default().fg(color)));
            spans.push(Span::styled(
                format!("{pct:>3.0}%  "),
                Style::default().fg(color),
            ));
        }
        lines.push(Line::from(spans));
    }

    // Chassis hwmon vs Tenstorrent ASIC temp correlation
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Chassis & Host Hwmon Sensors vs Tenstorrent Peak ASIC:",
        theme.muted_style(),
    )));

    let mut sensor_spans = vec![
        Span::styled("TT Peak: ", theme.muted_style()),
        Span::styled(
            format!("{:.1}°C  ", app.snapshot.peak_temp_c),
            Style::default()
                .fg(theme.ratio_color((app.snapshot.peak_temp_c / 80.0).clamp(0.0, 1.0)))
                .add_modifier(Modifier::BOLD),
        ),
    ];
    for s in host.chassis_sensors.iter().take(6) {
        let color = theme.ratio_color((s.temp_c / 90.0).clamp(0.0, 1.0));
        sensor_spans.push(Span::styled(format!("{}: ", s.chip), theme.muted_style()));
        sensor_spans.push(Span::styled(
            format!("{:.1}°C  ", s.temp_c),
            Style::default().fg(color),
        ));
    }
    lines.push(Line::from(sensor_spans));

    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn fmt_rate(bytes_per_sec: f64) -> String {
    if bytes_per_sec >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB/s", bytes_per_sec / (1024.0 * 1024.0 * 1024.0))
    } else if bytes_per_sec >= 1024.0 * 1024.0 {
        format!("{:.1} MB/s", bytes_per_sec / (1024.0 * 1024.0))
    } else if bytes_per_sec >= 1024.0 {
        format!("{:.1} KB/s", bytes_per_sec / 1024.0)
    } else {
        format!("{:.0} B/s", bytes_per_sec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::TelemetrySource;
    use crate::theme::ThemeId;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn per_cpu_rows_preserve_indices_values_and_limit() {
        let theme = ThemeId::Tenstorrent.palette();
        let mut app = App::new(TelemetrySource::new(true), ThemeId::Tenstorrent, 500, 0);

        for (width, per_row) in [(50, 2), (80, 4)] {
            for count in [0, 3, 5, 33] {
                app.snapshot.host.per_cpu_util = (0..count).map(|i| i as f64).collect();
                let mut terminal = Terminal::new(TestBackend::new(width, 50)).unwrap();
                terminal
                    .draw(|frame| {
                        render_host_bottleneck_and_thermals(frame, frame.area(), &app, &theme)
                    })
                    .unwrap();
                let rows: Vec<String> = terminal
                    .backend()
                    .buffer()
                    .content
                    .chunks(width as usize)
                    .map(|row| row.iter().map(|cell| cell.symbol()).collect())
                    .collect();
                let first_row = rows.iter().position(|row| row.contains("C00 "));

                if count == 0 {
                    assert!(first_row.is_none());
                    continue;
                }

                let first_row = first_row.unwrap();
                for i in 0..count.min(32) {
                    let row = &rows[first_row + i / per_row];
                    assert!(row.contains(&format!("C{i:02} ")));
                    assert!(row.contains(&format!("{i:>3}%")));
                }
                assert!(!rows.iter().any(|row| row.contains("C32 ")));
            }
        }
    }
}
