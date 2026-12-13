use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::symbols;
use ratatui::text::Span;
use ratatui::widgets::{Axis, Cell, Chart, Dataset, GraphType, Paragraph, Row, Table};

use crate::app::App;
use crate::theme::Theme;
use crate::ui::panel_block;

pub fn render(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let Some(card) = app.selected_card() else {
        frame.render_widget(
            Paragraph::new("No Tenstorrent cards available.").block(panel_block(
                "Telemetry Oscilloscope",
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
            Constraint::Percentage(38), // Power & Current chart
            Constraint::Percentage(34), // Temp & AICLK chart
            Constraint::Min(9),         // Exhaustive stats table
        ])
        .split(area);

    let top_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[0]);

    let mid_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[1]);

    if app.compare_fleet && app.snapshot.cards.len() > 1 {
        render_fleet_compare_chart(frame, top_cols[0], app, theme, MetricKind::Power);
        render_fleet_compare_chart(frame, top_cols[1], app, theme, MetricKind::Temp);
        render_fleet_compare_chart(frame, mid_cols[0], app, theme, MetricKind::Current);
        render_fleet_compare_chart(frame, mid_cols[1], app, theme, MetricKind::Aiclk);
    } else {
        let hist = app.selected_card_history();
        render_single_chart(
            frame,
            top_cols[0],
            format!("TT{} Power Draw (W) [a: Fleet Overlay]", card.ordinal),
            hist.map(|h| h.power_w.iter().copied().collect())
                .unwrap_or_default(),
            card.sensors.power_max_w.unwrap_or(170.0),
            "W",
            theme.chart_power,
            theme,
        );
        render_single_chart(
            frame,
            top_cols[1],
            format!("TT{} ASIC Temperature (°C)", card.ordinal),
            hist.map(|h| h.temp_c.iter().copied().collect())
                .unwrap_or_default(),
            card.sensors.asic_temp_max_c.unwrap_or(85.0),
            "°C",
            theme.chart_temp,
            theme,
        );
        render_single_chart(
            frame,
            mid_cols[0],
            format!("TT{} Board Current / TDC (A)", card.ordinal),
            hist.map(|h| h.current_a.iter().copied().collect())
                .unwrap_or_default(),
            card.sensors.current_max_a.unwrap_or(300.0),
            "A",
            theme.chart_current,
            theme,
        );
        let vcore_note = card
            .sensors
            .vcore_v
            .map(|v| format!(" [VCore: {:.0}mV]", v * 1000.0))
            .unwrap_or_default();
        render_single_chart(
            frame,
            mid_cols[1],
            format!("TT{} AI Clock (MHz){vcore_note}", card.ordinal),
            hist.map(|h| h.aiclk_mhz.iter().copied().collect())
                .unwrap_or_default(),
            card.clocks.nominal_max_aiclk_mhz as f64,
            "MHz",
            theme.chart_clock,
            theme,
        );
    }

    render_stats_table(frame, rows[2], app, theme);
}

#[derive(Clone, Copy)]
enum MetricKind {
    Power,
    Temp,
    Current,
    Aiclk,
}

#[allow(clippy::too_many_arguments)]
fn render_single_chart(
    frame: &mut Frame,
    area: Rect,
    title: String,
    values: Vec<f64>,
    limit: f64,
    unit: &str,
    color: ratatui::style::Color,
    theme: &Theme,
) {
    let pts: Vec<(f64, f64)> = values
        .iter()
        .enumerate()
        .map(|(i, &v)| (i as f64, v))
        .collect();
    let x_max = pts.len().max(30) as f64;
    let peak = values.iter().copied().fold(0.0_f64, f64::max);
    let y_max = peak.max(limit * 0.6).max(10.0) * 1.15;

    let label = if let Some(&last) = values.last() {
        format!("{last:.1} {unit}")
    } else {
        unit.to_string()
    };

    let datasets = vec![
        Dataset::default()
            .name(label)
            .marker(symbols::Marker::Braille)
            .graph_type(GraphType::Line)
            .style(Style::default().fg(color))
            .data(&pts),
    ];

    let chart = Chart::new(datasets)
        .block(panel_block(title, theme, false))
        .x_axis(
            Axis::default()
                .style(theme.muted_style())
                .bounds([0.0, x_max])
                .labels(vec![Span::raw("-"), Span::raw("now")]),
        )
        .y_axis(
            Axis::default()
                .style(theme.muted_style())
                .bounds([0.0, y_max])
                .labels(vec![
                    Span::raw("0"),
                    Span::raw(format!("{:.0}", y_max / 2.0)),
                    Span::raw(format!("{:.0}{unit}", y_max)),
                ]),
        )
        .style(theme.panel_style());

    frame.render_widget(chart, area);
}

fn render_fleet_compare_chart(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    theme: &Theme,
    kind: MetricKind,
) {
    let (title, unit) = match kind {
        MetricKind::Power => ("Fleet Overlay — Power (W) [a: Single Card]", "W"),
        MetricKind::Temp => ("Fleet Overlay — ASIC Temperature (°C)", "°C"),
        MetricKind::Current => ("Fleet Overlay — Current (A)", "A"),
        MetricKind::Aiclk => ("Fleet Overlay — AICLK (MHz)", "MHz"),
    };

    let colors = [
        theme.chart_power,
        theme.chart_temp,
        theme.chart_clock,
        theme.chart_current,
        theme.chart_vcore,
        theme.ok,
    ];

    type SeriesItem = (String, Vec<(f64, f64)>, ratatui::style::Color);
    let mut series_data: Vec<SeriesItem> = Vec::new();
    let mut x_max = 30.0_f64;
    let mut y_max = 10.0_f64;

    for (idx, card) in app.snapshot.cards.iter().enumerate() {
        if let Some(hist) = app.histories.get(&card.ordinal) {
            let src = match kind {
                MetricKind::Power => &hist.power_w,
                MetricKind::Temp => &hist.temp_c,
                MetricKind::Current => &hist.current_a,
                MetricKind::Aiclk => &hist.aiclk_mhz,
            };
            let pts: Vec<(f64, f64)> = src
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    if v > y_max {
                        y_max = v;
                    }
                    (i as f64, v)
                })
                .collect();
            x_max = x_max.max(pts.len() as f64);
            let name = format!("TT{} {}", card.ordinal, card.card_type);
            series_data.push((name, pts, colors[idx % colors.len()]));
        }
    }

    y_max *= 1.15;

    let datasets: Vec<Dataset> = series_data
        .iter()
        .map(|(name, pts, color)| {
            Dataset::default()
                .name(name.as_str())
                .marker(symbols::Marker::Braille)
                .graph_type(GraphType::Line)
                .style(Style::default().fg(*color))
                .data(pts)
        })
        .collect();

    let chart = Chart::new(datasets)
        .block(panel_block(title, theme, false))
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
                    Span::raw(format!("{:.0}", y_max / 2.0)),
                    Span::raw(format!("{:.0}{unit}", y_max)),
                ]),
        )
        .style(theme.panel_style());

    frame.render_widget(chart, area);
}

fn render_stats_table(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let Some(card) = app.selected_card() else {
        return;
    };
    let hist = app.selected_card_history();

    let header = Row::new(
        [
            "Metric",
            "Current",
            "Min",
            "Average",
            "Max",
            "Limit",
            "Headroom / Util",
            "Samples",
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

    let mut rows = Vec::new();

    if let Some(h) = hist {
        let fmt_stat = |st: &crate::telemetry::types::MetricStats, unit: &str, prec: usize| {
            if st.count == 0 {
                (
                    "N/A".to_string(),
                    "N/A".to_string(),
                    "N/A".to_string(),
                    "N/A".to_string(),
                )
            } else {
                (
                    format!("{:.prec$} {unit}", st.current),
                    format!("{:.prec$} {unit}", st.min),
                    format!("{:.prec$} {unit}", st.avg()),
                    format!("{:.prec$} {unit}", st.max),
                )
            }
        };

        let (t_cur, t_min, t_avg, t_max) = fmt_stat(&h.temp_stats, "°C", 2);
        let t_lim = card
            .sensors
            .asic_temp_max_c
            .map(|v| format!("{v:.1} °C"))
            .unwrap_or_else(|| "N/A".into());
        let t_head = card
            .sensors
            .thermal_headroom_c()
            .map(|d| format!("+{d:.1} °C ({:.0}%)", card.sensors.temp_ratio() * 100.0))
            .unwrap_or_else(|| "N/A".into());
        rows.push(Row::new(vec![
            Cell::from("ASIC Temperature").style(Style::default().fg(theme.chart_temp)),
            Cell::from(t_cur),
            Cell::from(t_min),
            Cell::from(t_avg),
            Cell::from(t_max),
            Cell::from(t_lim),
            Cell::from(t_head),
            Cell::from(h.temp_stats.count.to_string()),
        ]));

        let (p_cur, p_min, p_avg, p_max) = fmt_stat(&h.power_stats, "W", 2);
        let p_lim = card
            .sensors
            .power_max_w
            .map(|v| format!("{v:.1} W"))
            .unwrap_or_else(|| "N/A".into());
        let p_head = card
            .sensors
            .power_max_w
            .zip(card.sensors.power_w)
            .map(|(m, p)| {
                format!(
                    "{:.1} W free ({:.0}%)",
                    m - p,
                    card.sensors.power_ratio() * 100.0
                )
            })
            .unwrap_or_else(|| "N/A".into());
        rows.push(Row::new(vec![
            Cell::from("Board Power (TDP)").style(Style::default().fg(theme.chart_power)),
            Cell::from(p_cur),
            Cell::from(p_min),
            Cell::from(p_avg),
            Cell::from(p_max),
            Cell::from(p_lim),
            Cell::from(p_head),
            Cell::from(h.power_stats.count.to_string()),
        ]));

        let (c_cur, c_min, c_avg, c_max) = fmt_stat(&h.current_stats, "A", 1);
        let c_lim = card
            .sensors
            .current_max_a
            .map(|v| format!("{v:.1} A"))
            .unwrap_or_else(|| "N/A".into());
        let c_head = if h.current_stats.count == 0 {
            "N/A".into()
        } else {
            format!("{:.0}% TDC", card.sensors.current_ratio() * 100.0)
        };
        rows.push(Row::new(vec![
            Cell::from("Core Current (TDC)").style(Style::default().fg(theme.chart_current)),
            Cell::from(c_cur),
            Cell::from(c_min),
            Cell::from(c_avg),
            Cell::from(c_max),
            Cell::from(c_lim),
            Cell::from(c_head),
            Cell::from(h.current_stats.count.to_string()),
        ]));

        let (v_cur, v_min, v_avg, v_max) = fmt_stat(&h.vcore_stats, "mV", 0);
        let v_lim = card
            .sensors
            .vcore_max_v
            .map(|v| format!("{:.0} mV", v * 1000.0))
            .unwrap_or_else(|| "N/A".into());
        let vi_str = card
            .sensors
            .apparent_vi_w()
            .map(|w| format!("V×I = {w:.1}W ({:.0}%)", card.sensors.vcore_ratio() * 100.0))
            .unwrap_or_else(|| "N/A".into());
        rows.push(Row::new(vec![
            Cell::from("VCore Voltage").style(Style::default().fg(theme.chart_vcore)),
            Cell::from(v_cur),
            Cell::from(v_min),
            Cell::from(v_avg),
            Cell::from(v_max),
            Cell::from(v_lim),
            Cell::from(vi_str),
            Cell::from(h.vcore_stats.count.to_string()),
        ]));

        let (a_cur, a_min, a_avg, a_max) = fmt_stat(&h.aiclk_stats, "MHz", 0);
        let eff_str = card
            .sensors
            .mhz_per_watt(card.clocks.aiclk_mhz)
            .map(|e| format!("{e:.1} MHz/W ({:.0}%)", card.clocks.aiclk_pct()))
            .unwrap_or_else(|| format!("{:.0}%", card.clocks.aiclk_pct()));
        rows.push(Row::new(vec![
            Cell::from("AI Clock (AICLK)").style(Style::default().fg(theme.chart_clock)),
            Cell::from(a_cur),
            Cell::from(a_min),
            Cell::from(a_avg),
            Cell::from(a_max),
            Cell::from(format!("{} MHz", card.clocks.nominal_max_aiclk_mhz)),
            Cell::from(eff_str),
            Cell::from(h.aiclk_stats.count.to_string()),
        ]));
    }

    let widths = [
        Constraint::Length(19),
        Constraint::Length(11),
        Constraint::Length(11),
        Constraint::Length(11),
        Constraint::Length(11),
        Constraint::Length(11),
        Constraint::Min(20),
        Constraint::Length(8),
    ];

    let table = Table::new(rows, widths).header(header).block(panel_block(
        format!(
            "TT{} {} — Exhaustive Sensor Statistics (r: Reset Stats, a: Toggle Fleet Overlay)",
            card.ordinal, card.card_type
        ),
        theme,
        true,
    ));

    frame.render_widget(table, area);
}
