use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Gauge, Paragraph, Sparkline};

use crate::app::App;
use crate::telemetry::types::{CardSnapshot, SiliconArch, TensixCoreGrid, safe_unit_ratio};
use crate::theme::Theme;
use crate::ui::panel_block;

const EIGHTHS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

pub fn render(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let Some(card) = app.selected_card() else {
        frame.render_widget(
            Paragraph::new("No Tenstorrent cards detected (run with --demo to preview).")
                .block(panel_block("Tensix Core Utilization Matrix", theme, true)),
            area,
        );
        return;
    };

    let Some(grid) = app.selected_tensix_grid() else {
        return;
    };

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(68), Constraint::Percentage(32)])
        .split(area);

    render_core_matrix(frame, cols[0], card, grid, app, theme);

    let side = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(11), // Aggregate or Locked Core Inspector
            Constraint::Length(8),  // 4-bucket distribution histogram
            Constraint::Min(8),     // Aggregate sparkline + row averages
        ])
        .split(cols[1]);

    if let Some((sr, sc)) = app.selected_core {
        render_locked_core_inspector(frame, side[0], card, grid, sr, sc, theme);
    } else {
        render_summary_panel(frame, side[0], card, grid, theme);
    }
    render_histogram_panel(frame, side[1], grid, theme);
    render_history_and_rows(frame, side[2], grid, theme);
}

fn render_core_matrix(
    frame: &mut Frame,
    area: Rect,
    card: &CardSnapshot,
    grid: &TensixCoreGrid,
    app: &App,
    theme: &Theme,
) {
    let mode_tag = if card
        .live_fw
        .as_ref()
        .is_some_and(|m| !m.stale && m.per_tile_util.is_some())
    {
        "Live damned-fw Per-Tile Sidecar"
    } else if card.live_fw.is_some() {
        "Live damned-fw Sidecar + Power"
    } else if app.snapshot.demo_mode {
        "Simulated Per-Core Dispatch"
    } else {
        "Live Power/TDC/AICLK Telemetry"
    };
    let rows_needed_spaced = grid.rows * 3 + 4;
    let rows_needed_tight = grid.rows * 2 + 4;
    let cols_needed_wide = 6 + grid.cols * 5;
    let cols_needed_med = 6 + grid.cols * 4;

    let avail_w = area.width.saturating_sub(2) as usize;
    let avail_h = area.height.saturating_sub(2) as usize;
    let auto_compact = avail_h < rows_needed_tight || avail_w < cols_needed_med;
    let use_compact = app.tensix_compact || auto_compact;

    let tile_label = if app.tensix_compact {
        "Compact"
    } else if auto_compact {
        "Compact (auto)"
    } else if app.tensix_show_pct {
        "Square+%"
    } else {
        "Square 16-lvl"
    };

    let block = panel_block(
        format!(
            "TT{} {} ({}) — {} Tensix Core Squares ({} RV32) [{} │ v: % │ g: size] — {}",
            card.ordinal,
            card.card_type,
            card.arch.as_str(),
            card.active_tensix_cores(),
            card.active_rv32_cores(),
            tile_label,
            mode_tag
        ),
        theme,
        true,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.width < 20 || inner.height < 6 {
        return;
    }

    let mut core_hits: Vec<(Rect, usize, usize)> = Vec::with_capacity(grid.rows * grid.cols);
    let mut lines: Vec<Line> = Vec::new();

    if use_compact {
        // Compact mode: 2-wide x 1-tall squares with 8-level vertical fill (▁..█)
        let mut hdr = vec![Span::styled("      ", theme.muted_style())];
        for c in 0..grid.cols {
            let nx = grid.col_noc_x.get(c).copied().unwrap_or(c);
            hdr.push(Span::styled(format!("X{nx:02} "), theme.muted_style()));
        }
        lines.push(Line::from(hdr));

        for r in 0..grid.rows {
            let ny = grid.row_noc_y.get(r).copied().unwrap_or(r);
            let screen_y = inner.y + 1 + r as u16;
            let mut spans = vec![Span::styled(
                format!(" Y{ny:02}  "),
                Style::default()
                    .fg(theme.text_muted)
                    .add_modifier(Modifier::BOLD),
            )];
            for c in 0..grid.cols {
                let screen_x = inner.x + 6 + (c * 4) as u16;
                core_hits.push((Rect::new(screen_x, screen_y, 3, 1), r, c));
                let is_sel = app.selected_core == Some((r, c));
                let bg = if is_sel {
                    theme.selection_bg
                } else {
                    theme.gauge_bg
                };

                match grid.get(r, c) {
                    None => {
                        spans.push(Span::styled(
                            "░░",
                            Style::default().fg(theme.die_harvested).bg(bg),
                        ));
                    }
                    Some(u) => {
                        let color = if is_sel {
                            theme.selection_fg
                        } else {
                            core_util_color(u, theme)
                        };
                        let glyph = compact_fill_glyph(u);
                        spans.push(Span::styled(glyph, Style::default().fg(color).bg(bg)));
                    }
                }
                spans.push(Span::raw("  "));
            }
            if let Some(ravg) = grid.row_avg(r) {
                spans.push(Span::styled(
                    format!("{:>3.0}%", ravg * 100.0),
                    theme.muted_style(),
                ));
            } else {
                spans.push(Span::styled(
                    "HRV",
                    Style::default().fg(theme.die_harvested),
                ));
            }
            lines.push(Line::from(spans));
        }
    } else {
        // Full Geometric Square mode: 4-wide x 2-tall (or 3-wide x 2-tall if tighter) with 16 smooth fill levels!
        let tile_w: usize = if (inner.width as usize) >= cols_needed_wide {
            4
        } else {
            3
        };
        let add_row_gap = (inner.height as usize) >= rows_needed_spaced;
        let row_stride: u16 = if add_row_gap { 3 } else { 2 };

        // Column coordinate header (physical NoC0 X on Grayskull)
        let mut hdr = vec![Span::styled("      ", theme.muted_style())];
        for c in 0..grid.cols {
            let nx = grid.col_noc_x.get(c).copied().unwrap_or(c);
            let col_lbl = if tile_w == 4 {
                format!(" X{nx:02} ")
            } else {
                format!("X{nx:02} ")
            };
            hdr.push(Span::styled(col_lbl, theme.muted_style()));
        }
        lines.push(Line::from(hdr));

        for r in 0..grid.rows {
            let ny = grid.row_noc_y.get(r).copied().unwrap_or(r);
            let screen_y = inner.y + 1 + (r as u16) * row_stride;
            let mut top_spans = vec![Span::styled(
                format!(" Y{ny:02}  "),
                Style::default()
                    .fg(theme.text_muted)
                    .add_modifier(Modifier::BOLD),
            )];
            let mut bot_spans = vec![Span::styled("      ", theme.muted_style())];

            for c in 0..grid.cols {
                let screen_x = inner.x + 6 + (c * (tile_w + 1)) as u16;
                core_hits.push((Rect::new(screen_x, screen_y, tile_w as u16, 2), r, c));
                let is_sel = app.selected_core == Some((r, c));
                let cell_bg = if is_sel {
                    theme.selection_bg
                } else {
                    theme.gauge_bg
                };

                match grid.get(r, c) {
                    None => {
                        let fill = "░".repeat(tile_w);
                        let st = Style::default()
                            .fg(if is_sel {
                                theme.selection_fg
                            } else {
                                theme.die_harvested
                            })
                            .bg(cell_bg);
                        top_spans.push(Span::styled(fill.clone(), st));
                        bot_spans.push(Span::styled(fill, st));
                    }
                    Some(u) => {
                        let color = core_util_color(u, theme);
                        let (top_str, bot_str, mut bot_style) =
                            square_fill_rows(u, tile_w, app.tensix_show_pct, color, theme);
                        let top_style = if is_sel {
                            Style::default()
                                .fg(theme.selection_fg)
                                .bg(theme.selection_bg)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(color).bg(cell_bg)
                        };
                        if is_sel {
                            bot_style = Style::default()
                                .fg(theme.selection_fg)
                                .bg(theme.selection_bg)
                                .add_modifier(Modifier::BOLD);
                        }
                        top_spans.push(Span::styled(top_str, top_style));
                        bot_spans.push(Span::styled(bot_str, bot_style));
                    }
                }
                let sep = if is_sel { "◀" } else { " " };
                let sep_style = if is_sel {
                    Style::default().fg(theme.accent)
                } else {
                    Style::default()
                };
                top_spans.push(Span::styled(sep, sep_style));
                bot_spans.push(Span::raw(" "));
            }

            // Right-edge row utilization readout
            if let Some(ravg) = grid.row_avg(r) {
                top_spans.push(Span::styled(
                    format!("{:>3.0}%", ravg * 100.0),
                    Style::default()
                        .fg(core_util_color(ravg, theme))
                        .add_modifier(Modifier::BOLD),
                ));
            } else {
                top_spans.push(Span::styled(
                    "HRV",
                    Style::default().fg(theme.die_harvested),
                ));
            }

            lines.push(Line::from(top_spans));
            lines.push(Line::from(bot_spans));
            if add_row_gap && r + 1 < grid.rows {
                lines.push(Line::from(""));
            }
        }
    }

    app.hit_regions.borrow_mut().tensix_core_cells = core_hits;

    // Legend footer inside matrix panel
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(" Fill: ", theme.muted_style()),
        Span::styled(
            "··",
            Style::default().fg(theme.text_muted).bg(theme.gauge_bg),
        ),
        Span::styled(" 0%  ", theme.muted_style()),
        Span::styled("▄▄", Style::default().fg(theme.info).bg(theme.gauge_bg)),
        Span::styled(" 25%  ", theme.muted_style()),
        Span::styled("██", Style::default().fg(theme.ok).bg(theme.gauge_bg)),
        Span::styled(" 50%  ", theme.muted_style()),
        Span::styled("██", Style::default().fg(theme.warn).bg(theme.gauge_bg)),
        Span::styled(" 75%  ", theme.muted_style()),
        Span::styled("██", Style::default().fg(theme.crit).bg(theme.gauge_bg)),
        Span::styled(" 95%+  ", theme.muted_style()),
        Span::styled(
            "░░",
            Style::default().fg(theme.die_harvested).bg(theme.gauge_bg),
        ),
        Span::styled(" Harvested", theme.muted_style()),
    ]));

    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_locked_core_inspector(
    frame: &mut Frame,
    area: Rect,
    card: &CardSnapshot,
    grid: &TensixCoreGrid,
    r: usize,
    c: usize,
    theme: &Theme,
) {
    let (nx, ny) = grid.noc0_xy(r, c);
    let block = panel_block(
        format!("Core Inspector (X{c:02}, Y{r:02}) [Esc: clear]"),
        theme,
        true,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let chunks = Layout::default()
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

    let specs = card.arch_specs();
    match grid.get(r, c) {
        None => {
            frame.render_widget(
                Paragraph::new(Span::styled(
                    format!("HARVESTED TILE NoC0({nx},{ny}) (fused off)"),
                    Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
                )),
                chunks[0],
            );
            frame.render_widget(
                Paragraph::new(Span::styled(
                    "Click another square or press w/a/x/d to step",
                    theme.muted_style(),
                )),
                chunks[1],
            );
        }
        Some(u) => {
            let ratio = safe_unit_ratio(u);
            let color = core_util_color(ratio, theme);
            let gauge = Gauge::default()
                .gauge_style(Style::default().fg(color).bg(theme.gauge_bg))
                .ratio(ratio)
                .label(Span::styled(
                    format!("Tile NoC0({nx},{ny}): {:.1}%", ratio * 100.0),
                    Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
                ));
            frame.render_widget(gauge, chunks[0]);

            let delta = grid.delta(r, c) * 100.0;
            let (trend_txt, trend_color) = if delta > 1.0 {
                (format!("▲ +{delta:.1}%"), theme.ok)
            } else if delta < -1.0 {
                (format!("▼ {delta:.1}%"), theme.accent_alt)
            } else {
                ("● steady".to_string(), theme.text_muted)
            };
            let noc_info = if card.arch == SiliconArch::Grayskull {
                let (x1, y1) = grid.grayskull_noc1_xy(r, c);
                format!(" │ NoC1({x1},{y1})")
            } else {
                String::new()
            };
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled("Trend: ", theme.muted_style()),
                    Span::styled(
                        trend_txt,
                        Style::default()
                            .fg(trend_color)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("{noc_info} │ {} KiB L1", specs.sram_per_core_kb),
                        Style::default().fg(theme.text),
                    ),
                ])),
                chunks[1],
            );
            frame.render_widget(
                Paragraph::new(Span::styled(
                    "5×RV32: BRISC(NoC0) NCRISC(16K IRAM) TRISC0..2",
                    Style::default().fg(theme.accent_alt),
                )),
                chunks[2],
            );
            frame.render_widget(
                Paragraph::new(Span::styled(
                    "Click square or w/a/x/d to step · Esc clear",
                    theme.muted_style(),
                )),
                chunks[3],
            );

            let core_hist = grid.core_history_pct(r, c);
            let spark = Sparkline::default()
                .data(&core_hist)
                .max(100)
                .style(Style::default().fg(color));
            frame.render_widget(spark, chunks[4]);
        }
    }
}

fn render_summary_panel(
    frame: &mut Frame,
    area: Rect,
    card: &CardSnapshot,
    grid: &TensixCoreGrid,
    theme: &Theme,
) {
    let block = panel_block(format!("TT{} Tensix Aggregate", card.ordinal), theme, false);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(1), // Gauge
            Constraint::Length(1),
            Constraint::Length(1), // Peak / Min
            Constraint::Length(1), // Rising / Draining
            Constraint::Length(1), // Cores / SRAM
            Constraint::Min(1),    // Driving sensors
        ])
        .split(inner);

    let avg = safe_unit_ratio(grid.avg_util());
    let gauge = Gauge::default()
        .gauge_style(
            Style::default()
                .fg(core_util_color(avg, theme))
                .bg(theme.gauge_bg),
        )
        .ratio(avg)
        .label(Span::styled(
            format!("Mean Util: {:.1}%", avg * 100.0),
            Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(gauge, chunks[0]);

    let (pr, pc, peak) = grid.peak_core();
    let min_u = grid.min_active_util();
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Peak: ", theme.muted_style()),
            Span::styled(
                format!("{:.0}% @ (X{pc:02},Y{pr:02})", peak * 100.0),
                Style::default()
                    .fg(core_util_color(peak, theme))
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" │ Min: ", theme.muted_style()),
            Span::styled(
                format!("{:.0}%", min_u * 100.0),
                Style::default().fg(theme.text),
            ),
        ])),
        chunks[2],
    );

    let (rising, falling) = grid.rising_and_falling();
    let steady = grid.active_count().saturating_sub(rising + falling);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                format!("▲ {rising} rising"),
                Style::default().fg(theme.ok).add_modifier(Modifier::BOLD),
            ),
            Span::styled(" │ ", theme.muted_style()),
            Span::styled(
                format!("▼ {falling} draining"),
                Style::default().fg(theme.accent_alt),
            ),
            Span::styled(format!(" │ ● {steady}"), theme.muted_style()),
        ])),
        chunks[3],
    );

    let specs = card.arch_specs();
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Active: ", theme.muted_style()),
            Span::styled(
                format!(
                    "{}/{}t ({} RV32)",
                    grid.active_count(),
                    grid.rows * grid.cols,
                    grid.active_count() * specs.rv32_cores_per_tile
                ),
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    " │ {:.0} MiB",
                    (grid.active_count() * specs.sram_per_core_kb) as f64 / 1024.0
                ),
                Style::default().fg(theme.text),
            ),
        ])),
        chunks[4],
    );

    if let Some(ref live) = card.live_fw {
        let ooo_style = if live.ooo_errors == 0 {
            Style::default().fg(theme.ok).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.crit).add_modifier(Modifier::BOLD)
        };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("FW: ", theme.muted_style()),
                Span::styled(
                    format!(
                        "{} {:.0}w/s {:.1}µs ",
                        live.guard_mode, live.waves_per_sec, live.chip_p50_us
                    ),
                    Style::default().fg(theme.accent_alt),
                ),
                Span::styled(format!("OOO:{}", live.ooo_errors), ooo_style),
            ])),
            chunks[5],
        );
    } else {
        let pwr = card
            .sensors
            .power_w
            .map(|w| format!("{w:.1}W"))
            .unwrap_or_else(|| "N/A".into());
        let clk = card
            .clocks
            .aiclk_mhz
            .map(|m| format!("{m}MHz"))
            .unwrap_or_else(|| "N/A".into());
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("Drive: ", theme.muted_style()),
                Span::styled(
                    format!("{pwr} │ {clk}"),
                    Style::default().fg(theme.accent_alt),
                ),
            ])),
            chunks[5],
        );
    }
}

fn render_histogram_panel(frame: &mut Frame, area: Rect, grid: &TensixCoreGrid, theme: &Theme) {
    let block = panel_block("Core Load Distribution", theme, false);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let buckets = grid.histogram_4buckets();
    let total = grid.active_count().max(1) as f64;

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);

    let specs = [
        ("75-100%", buckets[3], theme.crit),
        ("50-75% ", buckets[2], theme.warn),
        ("25-50% ", buckets[1], theme.ok),
        (" 0-25% ", buckets[0], theme.info),
    ];

    for (idx, (label, count, color)) in specs.into_iter().enumerate() {
        let ratio = safe_unit_ratio(count as f64 / total);
        let split = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(8), Constraint::Min(8)])
            .split(rows[idx]);
        frame.render_widget(
            Paragraph::new(Span::styled(label, theme.muted_style())),
            split[0],
        );
        let g = Gauge::default()
            .gauge_style(Style::default().fg(color).bg(theme.gauge_bg))
            .ratio(ratio)
            .label(Span::styled(
                format!("{count} ({:.0}%)", ratio * 100.0),
                Style::default().fg(theme.text),
            ));
        frame.render_widget(g, split[1]);
    }
}

fn render_history_and_rows(frame: &mut Frame, area: Rect, grid: &TensixCoreGrid, theme: &Theme) {
    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(6), Constraint::Min(6)])
        .split(area);

    let data: Vec<u64> = grid
        .aggregate_history
        .iter()
        .map(|&v| v.clamp(0.0, 100.0).round() as u64)
        .collect();
    let spark = Sparkline::default()
        .block(panel_block(
            "Fleet Array Utilization Trend (%)",
            theme,
            false,
        ))
        .data(&data)
        .max(100)
        .style(Style::default().fg(theme.accent));
    frame.render_widget(spark, split[0]);

    // Compact per-row horizontal bar breakdown
    let block = panel_block("Per-Row Mean Activity (NoC Y)", theme, false);
    let inner = block.inner(split[1]);
    frame.render_widget(block, split[1]);

    let bar_width = inner.width.saturating_sub(12) as usize;
    let mut lines = Vec::new();
    for r in 0..grid.rows {
        let ny = grid.row_noc_y.get(r).copied().unwrap_or(r);
        match grid.row_avg(r) {
            None => {
                lines.push(Line::from(vec![
                    Span::styled(format!("Y{ny:02} "), theme.muted_style()),
                    Span::styled("harvested", Style::default().fg(theme.die_harvested)),
                ]));
            }
            Some(avg) => {
                let filled = ((avg * bar_width as f64).round() as usize).min(bar_width);
                let empty = bar_width.saturating_sub(filled);
                let color = core_util_color(avg, theme);
                lines.push(Line::from(vec![
                    Span::styled(format!("Y{ny:02} "), theme.muted_style()),
                    Span::styled("█".repeat(filled), Style::default().fg(color)),
                    Span::styled("░".repeat(empty), Style::default().fg(theme.gauge_bg)),
                    Span::styled(
                        format!(" {:>3.0}%", avg * 100.0),
                        Style::default().fg(color),
                    ),
                ]));
            }
        }
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

/// Maps 0.0..=1.0 utilization into 16 smooth bottom-to-top fill levels for a 2-row square tile.
pub fn square_fill_rows(
    util: f64,
    tile_w: usize,
    show_pct: bool,
    color: Color,
    theme: &Theme,
) -> (String, String, Style) {
    let clamped = util.clamp(0.0, 1.0);
    let level = (clamped * 16.0).round() as usize;

    let (top_str, bot_fill) = if level == 0 {
        (" ".repeat(tile_w), "·".repeat(tile_w))
    } else if level <= 8 {
        let ch = EIGHTHS[level - 1];
        (
            " ".repeat(tile_w),
            std::iter::repeat_n(ch, tile_w).collect(),
        )
    } else {
        let top_ch = EIGHTHS[(level - 9).min(7)];
        (
            std::iter::repeat_n(top_ch, tile_w).collect(),
            "█".repeat(tile_w),
        )
    };

    if show_pct {
        let pct = (clamped * 100.0).round() as u32;
        let lbl = if tile_w >= 4 {
            if pct >= 100 {
                "100%".to_string()
            } else {
                format!("{pct:>3}%")
            }
        } else {
            format!("{:>3}", pct.min(99))
        };
        let style = if level >= 6 {
            Style::default()
                .fg(theme.bg)
                .bg(color)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .fg(color)
                .bg(theme.gauge_bg)
                .add_modifier(Modifier::BOLD)
        };
        (top_str, lbl, style)
    } else {
        let style = if level == 0 {
            Style::default().fg(theme.text_muted).bg(theme.gauge_bg)
        } else {
            Style::default().fg(color).bg(theme.gauge_bg)
        };
        (top_str, bot_fill, style)
    }
}

pub fn compact_fill_glyph(util: f64) -> String {
    let level = (util.clamp(0.0, 1.0) * 8.0).round() as usize;
    if level == 0 {
        "··".to_string()
    } else {
        let ch = EIGHTHS[(level - 1).min(7)];
        format!("{ch}{ch}")
    }
}

fn core_util_color(util: f64, theme: &Theme) -> Color {
    if util >= 0.82 {
        theme.die_hot
    } else if util >= 0.58 {
        theme.die_warm
    } else if util >= 0.25 {
        theme.die_active
    } else {
        theme.info
    }
}
