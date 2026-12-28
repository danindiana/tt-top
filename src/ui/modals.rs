use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use crate::theme::{Theme, ThemeId};
use crate::ui::{centered_rect, panel_block};

pub fn render_theme_picker(frame: &mut Frame, area: Rect, cursor: usize, theme: &Theme) {
    let popup = centered_rect(76, 76, area);
    frame.render_widget(Clear, popup);

    let block = panel_block(
        "Color Scheme Selector — Live Preview (↑/↓ or 1-8, Enter apply, Esc cancel)",
        theme,
        true,
    );
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(ThemeId::ALL.len() as u16 + 1),
            Constraint::Min(4),
        ])
        .split(inner);

    let mut lines = Vec::new();
    for (idx, tid) in ThemeId::ALL.iter().enumerate() {
        let pal = tid.palette();
        let selected = idx == cursor;
        let marker = if selected {
            format!(" ▶ [{}] ", idx + 1)
        } else {
            format!("   [{}] ", idx + 1)
        };
        let name_style = if selected {
            Style::default()
                .fg(theme.selection_fg)
                .bg(theme.selection_bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.text)
        };

        let swatches = pal.swatch_colors();
        let mut spans = vec![
            Span::styled(marker, name_style),
            Span::styled(format!("{:<20}", tid.display_name()), name_style),
            Span::styled(format!(" ({:<13})  ", tid.slug()), theme.muted_style()),
        ];

        for swatch in swatches {
            spans.push(Span::styled("██", Style::default().fg(swatch)));
            spans.push(Span::raw(" "));
        }
        lines.push(Line::from(spans));
    }

    frame.render_widget(Paragraph::new(lines), chunks[0]);

    let active_tid = ThemeId::ALL
        .get(cursor)
        .copied()
        .unwrap_or(ThemeId::Tenstorrent);
    let desc = vec![
        Line::from(vec![
            Span::styled("Selected: ", theme.muted_style()),
            Span::styled(
                format!(
                    "{} — --theme {}",
                    active_tid.display_name(),
                    active_tid.slug()
                ),
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(Span::styled(
            active_tid.description(),
            Style::default().fg(theme.text),
        )),
    ];
    frame.render_widget(
        Paragraph::new(desc)
            .block(panel_block("Palette Notes", theme, false))
            .wrap(Wrap { trim: true }),
        chunks[1],
    );
}

pub fn render_help(frame: &mut Frame, area: Rect, theme: &Theme) {
    let popup = centered_rect(68, 76, area);
    frame.render_widget(Clear, popup);

    let block = panel_block(
        "TT-TOP Keybindings & Reference (Press ? or Esc to close)",
        theme,
        true,
    );
    let key = |k: &'static str, d: &'static str| {
        Line::from(vec![
            Span::styled(
                format!("  {:<18}", k),
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(d, Style::default().fg(theme.text)),
        ])
    };

    let lines = vec![
        Line::from(Span::styled(
            "Navigation & Views",
            Style::default()
                .fg(theme.title)
                .add_modifier(Modifier::BOLD),
        )),
        key(
            "1 .. 8",
            "Overview / Telemetry / Tensix / Silicon / PCIe / Net-Sys / Procs / Alerts",
        ),
        key(
            "Tab / Click",
            "Cycle views or click any tab / card row / Tensix core square",
        ),
        key(
            "↑ / ↓ or Wheel",
            "Select card (or scroll active list in Procs/Alerts tabs)",
        ),
        key("← / → or h / l", "Select previous / next Tenstorrent card"),
        key(
            "PgUp / PgDn",
            "Scroll tt-kmd kernel parameters (Tab 7) or Alerts log (Tab 8)",
        ),
        Line::from(""),
        Line::from(Span::styled(
            "Color Schemes (8 Built-in Themes · Auto-Saved to config.toml)",
            Style::default()
                .fg(theme.title)
                .add_modifier(Modifier::BOLD),
        )),
        key(
            "c (then 1-8)",
            "Open interactive Color Scheme Selector with live preview",
        ),
        key("t / T", "Cycle next / previous color scheme immediately"),
        Line::from(""),
        Line::from(Span::styled(
            "Telemetry Controls, Tensix Inspector & Flight Recorder",
            Style::default()
                .fg(theme.title)
                .add_modifier(Modifier::BOLD),
        )),
        key(
            "+ / -",
            "Increase / decrease refresh rate (0.2 Hz / 5000ms .. 20 Hz / 50ms)",
        ),
        key(
            "Space / f / [,]",
            "Pause-resume / Force poll / Step backward-forward in --replay mode",
        ),
        key("a", "Toggle Fleet Overlay (Tab 2) / Step core left (Tab 3)"),
        key(
            "v / g / w,a,x,d",
            "Tab 3: % labels / Tile size / Step locked Tensix core (Esc clear)",
        ),
        key("W", "Start / stop continuous CSV Flight Recorder (● REC)"),
        key(
            "s / r",
            "Export JSON snapshot / Reset history & session energy (Wh)",
        ),
        key("? / q / Ctrl+C", "Toggle help / Quit tt-top cleanly"),
        Line::from(""),
        Line::from(Span::styled(
            "Safety Note: Default mode is 100% passive Linux sysfs/hwmon/PCIe/procfs — it never opens",
            theme.muted_style(),
        )),
        Line::from(Span::styled(
            "/dev/tenstorrent/*. Pass --bar0 for opt-in read-only BAR0 CSM (ARC2/fuse) on idle cards.",
            theme.muted_style(),
        )),
    ];

    frame.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false }),
        popup,
    );
}
