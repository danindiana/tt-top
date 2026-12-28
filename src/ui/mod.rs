pub mod events;
pub mod modals;
pub mod netsys;
pub mod overview;
pub mod pcie;
pub mod processes;
pub mod silicon;
pub mod telemetry;
pub mod tensix;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Gauge, Paragraph, Tabs};

use crate::app::{ActiveTab, App, Modal};
use crate::telemetry::types::{CardStatus, safe_unit_ratio};
use crate::theme::Theme;

pub fn render(frame: &mut Frame, app: &App) {
    let theme = app.theme();
    let area = frame.area();

    // Fill root background with theme bg
    frame.render_widget(Block::default().style(theme.base_style()), area);

    if area.width < 42 || area.height < 14 {
        let msg = Paragraph::new(vec![
            Line::from(Span::styled(
                "◆ TT-TOP",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(format!(
                "Terminal too small ({}×{}).",
                area.width, area.height
            )),
            Line::from("Resize to at least 60×18 (or press q)."),
        ])
        .alignment(Alignment::Center)
        .block(panel_block("Resize Required", &theme, true));
        frame.render_widget(msg, area);
        return;
    }

    // Clear previous frame hit regions before rendering
    app.hit_regions.borrow_mut().tab_rects.clear();
    app.hit_regions.borrow_mut().overview_card_rows.clear();
    app.hit_regions.borrow_mut().tensix_core_cells.clear();

    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Top telemetry header
            Constraint::Length(3), // Tab bar
            Constraint::Min(10),   // Active view body
            Constraint::Length(1), // Footer keybind bar
        ])
        .split(area);

    render_header(frame, root[0], app, &theme);
    render_tabs(frame, root[1], app, &theme);

    match app.active_tab {
        ActiveTab::Overview => overview::render(frame, root[2], app, &theme),
        ActiveTab::Telemetry => telemetry::render(frame, root[2], app, &theme),
        ActiveTab::Tensix => tensix::render(frame, root[2], app, &theme),
        ActiveTab::Silicon => silicon::render(frame, root[2], app, &theme),
        ActiveTab::Pcie => pcie::render(frame, root[2], app, &theme),
        ActiveTab::NetSys => netsys::render(frame, root[2], app, &theme),
        ActiveTab::Processes => processes::render(frame, root[2], app, &theme),
        ActiveTab::Events => events::render(frame, root[2], app, &theme),
    }

    render_footer(frame, root[3], app, &theme);

    match app.modal {
        Modal::None => {}
        Modal::ThemePicker { cursor, .. } => {
            modals::render_theme_picker(frame, area, cursor, &theme)
        }
        Modal::Help => modals::render_help(frame, area, &theme),
    }
}

fn render_header(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let snap = &app.snapshot;
    let mode_span = if let Some((cur, tot)) = app.source.replay_progress() {
        Span::styled(
            format!(" REPLAY {cur}/{tot} "),
            Style::default()
                .fg(theme.bg)
                .bg(theme.accent_alt)
                .add_modifier(Modifier::BOLD),
        )
    } else if snap.demo_mode {
        Span::styled(
            " DEMO ",
            Style::default()
                .fg(theme.bg)
                .bg(theme.warn)
                .add_modifier(Modifier::BOLD),
        )
    } else if snap.bar0_probe_enabled {
        Span::styled(
            " LIVE+BAR0 ",
            Style::default()
                .fg(theme.bg)
                .bg(theme.accent_alt)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled(
            " LIVE ",
            Style::default()
                .fg(theme.bg)
                .bg(theme.ok)
                .add_modifier(Modifier::BOLD),
        )
    };

    let pause_span = if app.paused {
        Span::styled(
            " PAUSED ",
            Style::default()
                .fg(theme.bg)
                .bg(theme.crit)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled(
            format!(" {} ", app.refresh_rate_label()),
            Style::default().fg(theme.text).bg(theme.gauge_bg),
        )
    };

    let rec_span = app.recorder.as_ref().map(|r| {
        Span::styled(
            format!(" ● REC({}) ", r.rows_written),
            Style::default()
                .fg(theme.bg)
                .bg(theme.crit)
                .add_modifier(Modifier::BOLD),
        )
    });

    let power_ratio = if snap.total_power_max_w > 0.0 {
        snap.total_power_w / snap.total_power_max_w
    } else {
        0.0
    };
    let kmd_str = if snap.kmd.loaded {
        format!("tt-kmd v{}", snap.kmd.version)
    } else {
        "tt-kmd N/A".to_string()
    };

    let mut left_spans = vec![
        Span::styled(
            " ◆ TT-TOP ",
            Style::default()
                .fg(theme.bg)
                .bg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        mode_span,
        Span::raw(" "),
        pause_span,
    ];
    if let Some(rs) = rec_span {
        left_spans.push(Span::raw(" "));
        left_spans.push(rs);
    }
    left_spans.extend(vec![
        Span::styled(" │ ", theme.muted_style()),
        Span::styled(
            &snap.host.hostname,
            Style::default()
                .fg(theme.title)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" │ ", theme.muted_style()),
        Span::styled(kmd_str, Style::default().fg(theme.accent_alt)),
        Span::styled(" │ ", theme.muted_style()),
        Span::styled(
            format!("Cards:{}", snap.cards.len()),
            Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" │ ", theme.muted_style()),
        Span::styled(
            format!("{:.1}W/{:.0}W", snap.total_power_w, snap.total_power_max_w),
            Style::default()
                .fg(theme.ratio_color(power_ratio))
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" │ ", theme.muted_style()),
        Span::styled(
            format!("{:.1}°C", snap.peak_temp_c),
            Style::default()
                .fg(theme.ratio_color(safe_unit_ratio(snap.peak_temp_c / 80.0)))
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" │ ", theme.muted_style()),
        Span::styled(
            format!("⚡{:.2}Wh", app.total_energy_wh()),
            Style::default().fg(theme.accent_alt),
        ),
    ]);
    let left = Line::from(left_spans);

    let right = Line::from(vec![
        Span::styled("Theme: ", theme.muted_style()),
        Span::styled(
            format!("[{}]", app.theme_id.display_name()),
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" │ ", theme.muted_style()),
        Span::styled(
            snap.timestamp.format("%H:%M:%S").to_string(),
            Style::default().fg(theme.text),
        ),
        Span::raw(" "),
    ]);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(theme.border_style(true))
        .style(Style::default().bg(theme.header_bg).fg(theme.text));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let right_width = if inner.width >= 105 {
        38
    } else if inner.width >= 72 {
        12
    } else {
        0
    };

    let header_split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(20), Constraint::Length(right_width)])
        .split(inner);

    frame.render_widget(Paragraph::new(left), header_split[0]);
    if right_width >= 30 {
        frame.render_widget(
            Paragraph::new(right).alignment(Alignment::Right),
            header_split[1],
        );
    } else if right_width > 0 {
        let compact_right = Line::from(Span::styled(
            format!("{} ", snap.timestamp.format("%H:%M:%S")),
            Style::default().fg(theme.text),
        ));
        frame.render_widget(
            Paragraph::new(compact_right).alignment(Alignment::Right),
            header_split[1],
        );
    }
}

fn render_tabs(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let titles: Vec<Line> = ActiveTab::ALL
        .iter()
        .map(|tab| {
            let is_active = *tab == app.active_tab;
            if is_active {
                Line::from(Span::styled(
                    format!(" {} ", tab.title()),
                    Style::default()
                        .fg(theme.bg)
                        .bg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                ))
            } else {
                Line::from(Span::styled(
                    format!(" {} ", tab.title()),
                    Style::default().fg(theme.text_muted),
                ))
            }
        })
        .collect();

    let selected_info = if let Some(card) = app.selected_card() {
        format!(
            " Selected: TT{} {} ({}) [←/→ or ↑/↓] ",
            card.ordinal,
            card.card_type,
            card.arch.as_str()
        )
    } else {
        " No Tenstorrent cards detected (run with --demo to simulate) ".to_string()
    };

    let tabs_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(theme.border_style(false))
        .title(Span::styled(
            " Views [1-8 / Tab / Click] ",
            Style::default()
                .fg(theme.title)
                .add_modifier(Modifier::BOLD),
        ))
        .title_bottom(
            Line::from(Span::styled(
                selected_info,
                Style::default().fg(theme.accent_alt),
            ))
            .right_aligned(),
        )
        .style(theme.panel_style());

    // Record exact clickable tab rectangles (padding("", "") makes stride exact: width + 1 divider)
    let tabs_inner = tabs_block.inner(area);
    {
        let mut hits = app.hit_regions.borrow_mut();
        hits.tab_bar = Some(tabs_inner);
        let mut cursor_x = tabs_inner.x;
        for tab in ActiveTab::ALL {
            let w = (tab.title().chars().count() + 2) as u16;
            hits.tab_rects
                .push((Rect::new(cursor_x, tabs_inner.y, w, 1), tab));
            cursor_x = cursor_x.saturating_add(w + 1);
        }
    }

    let tabs = Tabs::new(titles)
        .block(tabs_block)
        .select(app.active_tab.index())
        .padding("", "")
        .divider(Span::styled("│", theme.muted_style()));

    frame.render_widget(tabs, area);
}

fn render_footer(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    if let Some(toast) = app.active_toast() {
        let bar = Paragraph::new(Line::from(vec![
            Span::styled(
                " ★ ",
                Style::default()
                    .fg(theme.bg)
                    .bg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" {toast} "),
                Style::default()
                    .fg(theme.text)
                    .bg(theme.header_bg)
                    .add_modifier(Modifier::BOLD),
            ),
        ]))
        .style(Style::default().bg(theme.header_bg));
        frame.render_widget(bar, area);
        return;
    }

    let key = |k: &'static str, label: &'static str| -> Vec<Span<'static>> {
        vec![
            Span::styled(
                format!(" {k} "),
                Style::default()
                    .fg(theme.bg)
                    .bg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!(" {label} "), Style::default().fg(theme.text_muted)),
        ]
    };

    let mut spans = Vec::new();
    spans.extend(key("1-8/Tab", "View"));
    spans.extend(key("↑↓/Click", "Card"));
    if app.active_tab == ActiveTab::Tensix {
        spans.extend(key("v/g", "Tile"));
    }
    if app.source.is_replay() {
        spans.extend(key("[/]", "Step"));
    }
    spans.extend(key("t/c", "Theme"));
    spans.extend(key("+/-", "Hz"));
    spans.extend(key("Space", "Pause"));
    spans.extend(key("W", "Rec"));
    spans.extend(key("s", "JSON"));
    spans.extend(key("?", "Help"));
    spans.extend(key("q", "Quit"));

    let bar = Paragraph::new(Line::from(spans)).style(Style::default().bg(theme.header_bg));
    frame.render_widget(bar, area);
}

pub fn panel_block<'a>(title: impl Into<String>, theme: &Theme, focused: bool) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(theme.border_style(focused))
        .title(Span::styled(
            format!(" {} ", title.into()),
            Style::default()
                .fg(theme.title)
                .add_modifier(Modifier::BOLD),
        ))
        .style(theme.panel_style())
}

pub fn status_style(status: CardStatus, theme: &Theme) -> Style {
    match status {
        CardStatus::Active => Style::default().fg(theme.ok).add_modifier(Modifier::BOLD),
        CardStatus::Idle => Style::default().fg(theme.info),
        CardStatus::Warm => Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
        CardStatus::Hot => Style::default().fg(theme.crit).add_modifier(Modifier::BOLD),
        CardStatus::Throttling => Style::default()
            .fg(theme.bg)
            .bg(theme.crit)
            .add_modifier(Modifier::BOLD),
        CardStatus::Degraded => Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
    }
}

pub fn render_metric_gauge(
    frame: &mut Frame,
    area: Rect,
    label: &str,
    ratio: f64,
    value_text: String,
    color: Color,
    theme: &Theme,
) {
    let split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(12), Constraint::Min(10)])
        .split(area);

    frame.render_widget(
        Paragraph::new(Span::styled(
            label,
            Style::default()
                .fg(theme.text_muted)
                .add_modifier(Modifier::BOLD),
        )),
        split[0],
    );

    let gauge = Gauge::default()
        .gauge_style(Style::default().fg(color).bg(theme.gauge_bg))
        .ratio(safe_unit_ratio(ratio))
        .label(Span::styled(
            value_text,
            Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(gauge, split[1]);
}

pub fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}
