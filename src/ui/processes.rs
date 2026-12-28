use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table, Wrap};

use crate::app::App;
use crate::theme::Theme;
use crate::ui::panel_block;

pub fn render(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
        .split(area);

    let left_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
        .split(cols[0]);

    let right_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(11), Constraint::Min(8)])
        .split(cols[1]);

    render_processes_table(frame, left_rows[0], app, theme);
    render_process_inspector(frame, left_rows[1], app, theme);
    render_kmd_summary(frame, right_rows[0], app, theme);
    render_kmd_parameters(frame, right_rows[1], app, theme);
}

fn render_processes_table(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let header = Row::new(
        [
            "PID", "User", "Stack", "Cards", "FDs", "RSS", "CPU(s)", "Command",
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

    if app.snapshot.processes.is_empty() {
        let p = Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled(
                "  No processes currently hold open file descriptors to /dev/tenstorrent/*.",
                theme.muted_style(),
            )),
            Line::from(""),
            Line::from(Span::styled(
                "  Note: Non-root users can inspect their own processes via /proc/<pid>/fd.",
                theme.muted_style(),
            )),
        ])
        .block(panel_block(
            "Active Tenstorrent Client Processes (0)",
            theme,
            true,
        ));
        frame.render_widget(p, area);
        return;
    }

    let rows = app.snapshot.processes.iter().enumerate().map(|(idx, p)| {
        let is_sel = idx == app.selected_proc;
        let cards_str = p
            .card_ordinals
            .iter()
            .map(|c| format!("TT{c}"))
            .collect::<Vec<_>>()
            .join(",");
        let style = if is_sel {
            Style::default()
                .bg(theme.selection_bg)
                .fg(theme.selection_fg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.text)
        };

        let stack_style = if is_sel {
            style
        } else if p.runtime_stack == crate::telemetry::types::RuntimeStack::DamnedFwNative {
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.accent_alt)
        };

        Row::new(vec![
            Cell::from(format!("{}{}", if is_sel { "▶ " } else { "  " }, p.pid)),
            Cell::from(p.user.clone()),
            Cell::from(p.runtime_stack.label()).style(stack_style),
            Cell::from(cards_str).style(if is_sel {
                style
            } else {
                Style::default().fg(theme.ok)
            }),
            Cell::from(p.fd_count.to_string()),
            Cell::from(p.rss_human()),
            Cell::from(format!("{:.1}", p.cpu_time_secs)),
            Cell::from(p.comm.clone()),
        ])
        .style(style)
    });

    let widths = [
        Constraint::Length(10),
        Constraint::Length(10),
        Constraint::Length(10),
        Constraint::Length(9),
        Constraint::Length(5),
        Constraint::Length(10),
        Constraint::Length(8),
        Constraint::Min(14),
    ];

    let table = Table::new(rows, widths).header(header).block(panel_block(
        format!(
            "Active Tenstorrent Client Processes ({}) [↑/↓ select]",
            app.snapshot.processes.len()
        ),
        theme,
        true,
    ));
    frame.render_widget(table, area);
}

fn render_process_inspector(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let block = panel_block("Selected Process Inspector", theme, false);
    let Some(proc) = app.snapshot.processes.get(app.selected_proc) else {
        frame.render_widget(Paragraph::new("No process selected.").block(block), area);
        return;
    };

    let cards_str = proc
        .card_ordinals
        .iter()
        .map(|c| format!("/dev/tenstorrent/{c}"))
        .collect::<Vec<_>>()
        .join(", ");

    let mut lines = vec![
        Line::from(vec![
            Span::styled("PID: ", theme.muted_style()),
            Span::styled(
                proc.pid.to_string(),
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("  │  User: ", theme.muted_style()),
            Span::styled(
                format!("{} (uid {})", proc.user, proc.uid),
                Style::default().fg(theme.text),
            ),
            Span::styled("  │  State: ", theme.muted_style()),
            Span::styled(&proc.state, Style::default().fg(theme.ok)),
        ]),
        Line::from(vec![
            Span::styled("Memory: ", theme.muted_style()),
            Span::styled(
                format!(
                    "RSS {} │ VmSize {:.1} MiB │ Threads {} │ CPU {:.1}s",
                    proc.rss_human(),
                    proc.vmsize_kb as f64 / 1024.0,
                    proc.threads,
                    proc.cpu_time_secs
                ),
                Style::default().fg(theme.accent_alt),
            ),
        ]),
        Line::from(vec![
            Span::styled("Devices: ", theme.muted_style()),
            Span::styled(
                format!("{cards_str} ({} open FDs)", proc.fd_count),
                Style::default().fg(theme.ok),
            ),
            Span::styled("  │  Stack: ", theme.muted_style()),
            Span::styled(
                proc.runtime_stack.label(),
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
    ];

    if !proc.fw_artifacts.is_empty() {
        lines.push(Line::from(vec![
            Span::styled("damned-fw Locks/FW: ", theme.muted_style()),
            Span::styled(
                proc.fw_artifacts.join(", "),
                Style::default().fg(theme.accent_alt),
            ),
        ]));
    }

    if !proc.watcher_files.is_empty() {
        lines.push(Line::from(vec![
            Span::styled("tt-metal Watcher: ", theme.muted_style()),
            Span::styled(
                proc.watcher_files.join(", "),
                Style::default().fg(theme.warn),
            ),
        ]));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Command Line:",
        theme.muted_style(),
    )));
    lines.push(Line::from(Span::styled(
        proc.cmdline.clone(),
        Style::default().fg(theme.text),
    )));

    frame.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn render_kmd_summary(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let kmd = &app.snapshot.kmd;
    let host = &app.snapshot.host;

    let status_cell = if kmd.loaded {
        Cell::from(format!("LOADED ({})", kmd.initstate))
            .style(Style::default().fg(theme.ok).add_modifier(Modifier::BOLD))
    } else {
        Cell::from("NOT LOADED").style(Style::default().fg(theme.crit).add_modifier(Modifier::BOLD))
    };

    let rows = vec![
        Row::new(vec![
            Cell::from("Driver Status").style(theme.muted_style()),
            status_cell,
        ]),
        Row::new(vec![
            Cell::from("tt-kmd Version").style(theme.muted_style()),
            Cell::from(if kmd.p2p_dmabuf_capable {
                format!("{} [P2P BAR0 dma-buf]", kmd.version)
            } else {
                kmd.version.clone()
            })
            .style(
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Row::new(vec![
            Cell::from("FW Overrides").style(theme.muted_style()),
            if kmd.active_overrides.is_empty() {
                Cell::from("None (stock defaults)").style(Style::default().fg(theme.ok))
            } else {
                Cell::from(
                    kmd.active_overrides
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join(", "),
                )
                .style(Style::default().fg(theme.warn).add_modifier(Modifier::BOLD))
            },
        ]),
        Row::new(vec![
            Cell::from("Refcount / Size").style(theme.muted_style()),
            Cell::from(format!(
                "refcnt={} │ {:.1} KiB",
                kmd.refcnt,
                kmd.coresize_bytes as f64 / 1024.0
            )),
        ]),
        Row::new(vec![
            Cell::from("Source Hash").style(theme.muted_style()),
            Cell::from(if kmd.srcversion.is_empty() {
                "N/A".into()
            } else {
                kmd.srcversion.clone()
            }),
        ]),
        Row::new(vec![
            Cell::from("Host Uptime / Load").style(theme.muted_style()),
            Cell::from(format!(
                "{} │ load {:.2} {:.2} {:.2}",
                host.uptime_human(),
                host.load_avg.0,
                host.load_avg.1,
                host.load_avg.2
            )),
        ]),
        Row::new(vec![
            Cell::from("Host Memory / CPUs").style(theme.muted_style()),
            Cell::from(format!(
                "{:.1}/{:.1} GiB │ {} logical CPUs",
                host.mem_used_mb as f64 / 1024.0,
                host.mem_total_mb as f64 / 1024.0,
                host.cpu_count
            )),
        ]),
    ];

    let table = Table::new(rows, [Constraint::Length(20), Constraint::Min(18)]).block(panel_block(
        "Tenstorrent KMD & Host Context",
        theme,
        false,
    ));
    frame.render_widget(table, area);
}

fn render_kmd_parameters(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let params = &app.snapshot.kmd.parameters;
    let skip = app.kmd_scroll.min(params.len().saturating_sub(1));

    let header = Row::new(["Kernel Parameter", "Value"].into_iter().map(|h| {
        Cell::from(h).style(
            Style::default()
                .fg(theme.title)
                .add_modifier(Modifier::BOLD),
        )
    }));

    let rows: Vec<Row> = params
        .iter()
        .skip(skip)
        .map(|(k, v)| {
            let val_style = match v.as_str() {
                "Y" => Style::default().fg(theme.ok).add_modifier(Modifier::BOLD),
                "N" => Style::default().fg(theme.text_muted),
                _ => Style::default().fg(theme.accent_alt),
            };
            Row::new(vec![
                Cell::from(k.clone()).style(Style::default().fg(theme.text)),
                Cell::from(v.clone()).style(val_style),
            ])
        })
        .collect();

    let table = Table::new(rows, [Constraint::Length(26), Constraint::Min(12)])
        .header(header)
        .block(panel_block(
            format!(
                "/sys/module/tenstorrent/parameters ({}) [PgUp/PgDn]",
                params.len()
            ),
            theme,
            false,
        ));
    frame.render_widget(table, area);
}
