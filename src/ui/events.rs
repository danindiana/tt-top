use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Cell, Paragraph, Row, Table};

use crate::app::App;
use crate::telemetry::types::EventSeverity;
use crate::theme::Theme;
use crate::ui::panel_block;

pub fn render(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let audit_height = (app.snapshot.cards.len() as u16 + 4).clamp(6, 10);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(audit_height), Constraint::Min(10)])
        .split(area);

    render_health_audit(frame, rows[0], app, theme);
    render_event_log(frame, rows[1], app, theme);
}

fn render_health_audit(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let header = Row::new(
        [
            "Card",
            "Thermal",
            "Power/TDP",
            "Simplex",
            "PCIe Link",
            "AER Errors",
            "FW Loaded",
            "Overall",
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
        .cards
        .iter()
        .map(|card| {
            let temp_ok = card.sensors.temp_ratio() < 0.85;
            let pwr_ok = card.sensors.power_ratio() < 0.90;
            let simplex_ok = card.simplex.veto_flags.is_nominal();
            let simplex_crit = card.simplex.veto_flags.has_thermal_crit()
                || card.simplex.veto_flags.has_watchdog();
            let link_ok = !card.pcie.link_degraded;
            let aer_ok = card.pcie.aer.fatal_total == 0 && card.pcie.aer.nonfatal_total == 0;
            let fw_ok = card.firmware.fw_bundle_ver.is_some();

            let badge = |ok: bool, good: &'static str, bad: &'static str, warn_only: bool| {
                if ok {
                    Cell::from(good)
                        .style(Style::default().fg(theme.ok).add_modifier(Modifier::BOLD))
                } else {
                    Cell::from(bad).style(
                        Style::default()
                            .fg(if warn_only { theme.warn } else { theme.crit })
                            .add_modifier(Modifier::BOLD),
                    )
                }
            };

            let all_ok = temp_ok && pwr_ok && simplex_ok && link_ok && aer_ok && fw_ok;
            let critical = !temp_ok || !aer_ok || simplex_crit;
            let overall = if all_ok {
                Cell::from("✓ HEALTHY")
                    .style(Style::default().fg(theme.ok).add_modifier(Modifier::BOLD))
            } else if critical {
                Cell::from("✖ ATTENTION")
                    .style(Style::default().fg(theme.crit).add_modifier(Modifier::BOLD))
            } else {
                Cell::from("⚠ ADVISORY")
                    .style(Style::default().fg(theme.warn).add_modifier(Modifier::BOLD))
            };

            let simplex_cell = Cell::from(card.simplex.veto_flags.short_badge()).style(
                Style::default()
                    .fg(if simplex_ok {
                        theme.ok
                    } else if simplex_crit {
                        theme.crit
                    } else {
                        theme.warn
                    })
                    .add_modifier(Modifier::BOLD),
            );

            Row::new(vec![
                Cell::from(format!("TT{} {}", card.ordinal, card.card_type)).style(
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                ),
                badge(temp_ok, "OK", "HOT", false),
                badge(pwr_ok, "OK", "HIGH", true),
                simplex_cell,
                badge(link_ok, "FULL", "DEGRADED", true),
                badge(
                    aer_ok && card.pcie.aer.correctable_total == 0,
                    "CLEAN",
                    if aer_ok { "CORR" } else { "UNCORR" },
                    aer_ok,
                ),
                badge(fw_ok, "YES", "MISSING", true),
                overall,
            ])
        })
        .collect();

    let widths = [
        Constraint::Length(12),
        Constraint::Length(10),
        Constraint::Length(11),
        Constraint::Length(11),
        Constraint::Length(11),
        Constraint::Length(11),
        Constraint::Length(11),
        Constraint::Min(13),
    ];

    let table = Table::new(rows, widths).header(header).block(panel_block(
        "Automated Hardware Health Audit Matrix",
        theme,
        false,
    ));
    frame.render_widget(table, area);
}

fn render_event_log(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    if app.events.is_empty() {
        frame.render_widget(
            Paragraph::new("No diagnostic events recorded yet.").block(panel_block(
                "Event & Alert Stream",
                theme,
                true,
            )),
            area,
        );
        return;
    }

    let skip = app.event_scroll.min(app.events.len().saturating_sub(1));

    let header = Row::new(
        ["Time", "Level", "Card", "Diagnostic Event"]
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
        .events
        .iter()
        .skip(skip)
        .map(|ev| {
            let sev_style = match ev.severity {
                EventSeverity::Info => Style::default().fg(theme.info),
                EventSeverity::Warn => Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
                EventSeverity::Crit => Style::default().fg(theme.crit).add_modifier(Modifier::BOLD),
            };
            let card_str = ev
                .card_ordinal
                .map(|o| format!("TT{o}"))
                .unwrap_or_else(|| "SYS".into());

            Row::new(vec![
                Cell::from(ev.timestamp.format("%H:%M:%S").to_string()).style(theme.muted_style()),
                Cell::from(ev.severity.tag()).style(sev_style),
                Cell::from(card_str).style(Style::default().fg(theme.accent_alt)),
                Cell::from(ev.message.clone()).style(Style::default().fg(theme.text)),
            ])
        })
        .collect();

    let widths = [
        Constraint::Length(10),
        Constraint::Length(7),
        Constraint::Length(6),
        Constraint::Min(30),
    ];

    let table = Table::new(rows, widths).header(header).block(panel_block(
        format!(
            "Live Event & Alert Stream ({} events) [↑/↓ scroll]",
            app.events.len()
        ),
        theme,
        true,
    ));

    frame.render_widget(table, area);
}
