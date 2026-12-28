use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

use tt_top::app::{ActiveTab, App, Modal};
use tt_top::telemetry::TelemetrySource;
use tt_top::theme::ThemeId;
use tt_top::ui;

const COLS: u16 = 136;
const ROWS: u16 = 38;
const CELL_W: f64 = 8.4;
const CELL_H: f64 = 17.0;
const PAD_X: f64 = 16.0;
const PAD_TOP: f64 = 42.0;
const PAD_BOT: f64 = 14.0;

fn main() -> anyhow::Result<()> {
    let out_dir = Path::new("screenshots");
    fs::create_dir_all(out_dir)?;

    let mut app = App::new(TelemetrySource::new(true), ThemeId::Tenstorrent, 500, 0);
    // Warm up ring buffers so Braille charts, sparklines, and Tensix histories are rich & full
    for _ in 0..45 {
        app.refresh();
    }

    type ShotSpec = (
        &'static str,
        &'static str,
        ThemeId,
        ActiveTab,
        usize,
        Box<dyn Fn(&mut App)>,
    );
    let shots: Vec<ShotSpec> = vec![
        (
            "01-overview-tenstorrent.svg",
            "tt-top --theme tenstorrent  (Tab 1: Overview)",
            ThemeId::Tenstorrent,
            ActiveTab::Overview,
            0,
            Box::new(|a| {
                a.modal = Modal::None;
                a.compare_fleet = false;
            }),
        ),
        (
            "02-tensix-cyberpunk.svg",
            "tt-top --theme cyberpunk  (Tab 3: Tensix Filling Core Squares + Locked Core Inspector)",
            ThemeId::Cyberpunk,
            ActiveTab::Tensix,
            0,
            Box::new(|a| {
                a.modal = Modal::None;
                a.tensix_show_pct = false;
                a.tensix_compact = false;
                a.selected_core = Some((2, 5));
            }),
        ),
        (
            "03-telemetry-dracula.svg",
            "tt-top --theme dracula  (Tab 2: Telemetry — 4-Panel Braille Fleet Overlay)",
            ThemeId::Dracula,
            ActiveTab::Telemetry,
            2,
            Box::new(|a| {
                a.modal = Modal::None;
                a.compare_fleet = true;
            }),
        ),
        (
            "04-pcie-amber.svg",
            "tt-top --theme amber  (Tab 5: PCIe Link Health + Live Bus Topology Tree — TT1 Gen3 x4)",
            ThemeId::Amber,
            ActiveTab::Pcie,
            1,
            Box::new(|a| {
                a.modal = Modal::None;
            }),
        ),
        (
            "05-netsys-phosphor.svg",
            "tt-top --theme phosphor  (Tab 6: Net/Sys — NICs, RX/TX Scope, Sockets, Host CPU & Thermals)",
            ThemeId::Phosphor,
            ActiveTab::NetSys,
            0,
            Box::new(|a| {
                a.modal = Modal::None;
            }),
        ),
        (
            "06-silicon-nord.svg",
            "tt-top --theme nord  (Tab 4: Silicon & FW — Wormhole n300 Die Floorplan & Firmware)",
            ThemeId::Nord,
            ActiveTab::Silicon,
            2,
            Box::new(|a| {
                a.modal = Modal::None;
            }),
        ),
        (
            "07-theme-picker-gruvbox.svg",
            "tt-top --theme gruvbox  (Interactive Live-Preview Theme Picker Modal)",
            ThemeId::Gruvbox,
            ActiveTab::Overview,
            0,
            Box::new(|a| {
                a.modal = Modal::ThemePicker {
                    cursor: ThemeId::Gruvbox.index(),
                    original: ThemeId::Tenstorrent,
                };
            }),
        ),
        (
            "08-procs-high-contrast.svg",
            "tt-top --theme high-contrast  (Tab 7: Procs/KMD — Client Workloads, tt-damned-fw & tt-kmd 1.33-p2p)",
            ThemeId::HighContrast,
            ActiveTab::Processes,
            0,
            Box::new(|a| {
                a.modal = Modal::None;
            }),
        ),
        (
            "09-silicon-grayskull-damned.svg",
            "tt-top --bar0 --theme tenstorrent  (Tab 4: Grayskull e75 13x12 NoC, ARC2 Simplex & tt-damned-fw v50.0)",
            ThemeId::Tenstorrent,
            ActiveTab::Silicon,
            1,
            Box::new(|a| {
                a.modal = Modal::None;
            }),
        ),
    ];

    let backend = TestBackend::new(COLS, ROWS);
    let mut terminal = Terminal::new(backend)?;

    for (filename, window_title, theme_id, tab, card_idx, configure) in shots {
        app.theme_id = theme_id;
        app.active_tab = tab;
        app.selected_card = card_idx;
        configure(&mut app);

        terminal.draw(|f| ui::render(f, &app))?;
        let svg = buffer_to_svg(terminal.backend().buffer(), window_title, theme_id);
        let path = out_dir.join(filename);
        fs::write(&path, svg)?;
        println!("Generated {}", path.display());
    }

    Ok(())
}

fn buffer_to_svg(buf: &Buffer, title: &str, theme_id: ThemeId) -> String {
    let pal = theme_id.palette();
    let root_bg = color_to_hex(pal.bg, "#0b1016");
    let chrome_bg = color_to_hex(pal.header_bg, "#14222b");
    let border_col = color_to_hex(pal.border_focused, "#00d4c8");
    let title_col = color_to_hex(pal.text, "#e2ecf2");

    let width = (COLS as f64 * CELL_W + PAD_X * 2.0).ceil();
    let height = (ROWS as f64 * CELL_H + PAD_TOP + PAD_BOT).ceil();

    let mut svg = String::with_capacity(96_000);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xml:space=\"preserve\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\">"
    );
    let _ = writeln!(
        svg,
        "<defs><style>text {{ font-family: 'JetBrains Mono', 'Fira Code', 'DejaVu Sans Mono', 'Liberation Mono', monospace; font-size: 13.4px; white-space: pre; }}</style></defs>"
    );

    // Outer terminal window frame
    let _ = writeln!(
        svg,
        "<rect x=\"1\" y=\"1\" width=\"{}\" height=\"{}\" rx=\"12\" fill=\"{root_bg}\" stroke=\"{border_col}\" stroke-width=\"1.6\"/>",
        width - 2.0,
        height - 2.0
    );
    // Titlebar chrome
    let _ = writeln!(
        svg,
        "<path d=\"M 13 1 H {} Q {} 1 {} 13 V 32 H 1 V 13 Q 1 1 13 1 Z\" fill=\"{chrome_bg}\"/>",
        width - 13.0,
        width - 1.0,
        width - 1.0
    );
    let _ = writeln!(
        svg,
        "<circle cx=\"20\" cy=\"17\" r=\"5.5\" fill=\"#ff5f56\"/><circle cx=\"38\" cy=\"17\" r=\"5.5\" fill=\"#ffbd2e\"/><circle cx=\"56\" cy=\"17\" r=\"5.5\" fill=\"#27c93f\"/>"
    );
    let _ = writeln!(
        svg,
        "<text x=\"{}\" y=\"21\" text-anchor=\"middle\" fill=\"{title_col}\" font-size=\"12\" font-weight=\"700\">{}</text>",
        width / 2.0,
        xml_escape(title)
    );

    // Render merged background rectangles per row
    for y in 0..ROWS {
        let mut x = 0u16;
        while x < COLS {
            let cell = &buf[(x, y)];
            let bg = color_to_hex(cell.bg, &root_bg);
            let mut run = 1u16;
            while x + run < COLS && color_to_hex(buf[(x + run, y)].bg, &root_bg) == bg {
                run += 1;
            }
            if bg != root_bg {
                let rx = PAD_X + x as f64 * CELL_W;
                let ry = PAD_TOP + y as f64 * CELL_H;
                let rw = run as f64 * CELL_W + 0.35;
                let _ = writeln!(
                    svg,
                    "<rect x=\"{rx:.1}\" y=\"{ry:.1}\" width=\"{rw:.1}\" height=\"{CELL_H:.1}\" fill=\"{bg}\"/>"
                );
            }
            x += run;
        }
    }

    // Render crisp vector rects for vertical fill block glyphs (▁..█) so gauges & Tensix squares are pixel-perfect
    let default_fg = color_to_hex(pal.text, "#e2ecf2");
    for y in 0..ROWS {
        let mut x = 0u16;
        while x < COLS {
            let cell = &buf[(x, y)];
            if let Some(frac) = block_fill_fraction(cell.symbol()) {
                let fg = color_to_hex(cell.fg, &default_fg);
                let mut run = 1u16;
                while x + run < COLS {
                    let next = &buf[(x + run, y)];
                    if block_fill_fraction(next.symbol()) == Some(frac)
                        && color_to_hex(next.fg, &default_fg) == fg
                    {
                        run += 1;
                    } else {
                        break;
                    }
                }
                let rx = PAD_X + x as f64 * CELL_W;
                let rh = CELL_H * frac;
                let ry = PAD_TOP + (y as f64 + 1.0) * CELL_H - rh;
                let rw = run as f64 * CELL_W + 0.3;
                let _ = writeln!(
                    svg,
                    "<rect x=\"{rx:.1}\" y=\"{ry:.1}\" width=\"{rw:.1}\" height=\"{rh:.1}\" fill=\"{fg}\"/>"
                );
                x += run;
            } else {
                x += 1;
            }
        }
    }

    // Render merged foreground text runs per row (splitting on style change, block glyphs, or 2+ spaces for exact column alignment)
    for y in 0..ROWS {
        let baseline = PAD_TOP + y as f64 * CELL_H + 13.2;
        let mut x = 0u16;
        while x < COLS {
            let cell = &buf[(x, y)];
            let sym = cell.symbol();
            if sym.is_empty() || sym == " " || block_fill_fraction(sym).is_some() {
                x += 1;
                continue;
            }
            let fg = color_to_hex(cell.fg, &default_fg);
            let bold = cell.modifier.contains(Modifier::BOLD);
            let mut text = String::from(sym);
            let start_x = x;
            let mut space_streak = 0usize;
            x += 1;
            while x < COLS {
                let next = &buf[(x, y)];
                let nsym = next.symbol();
                if nsym.is_empty() {
                    x += 1;
                    continue;
                }
                if block_fill_fraction(nsym).is_some() {
                    break;
                }
                if nsym == " " {
                    space_streak += 1;
                    if space_streak >= 2 {
                        break;
                    }
                    text.push(' ');
                    x += 1;
                    continue;
                }
                let nfg = color_to_hex(next.fg, &default_fg);
                let nbold = next.modifier.contains(Modifier::BOLD);
                if nfg == fg && nbold == bold {
                    space_streak = 0;
                    text.push_str(nsym);
                    x += 1;
                } else {
                    break;
                }
            }
            let trimmed = text.trim_end_matches(' ');
            if trimmed.is_empty() {
                continue;
            }
            let tx = PAD_X + start_x as f64 * CELL_W;
            let weight = if bold { " font-weight=\"700\"" } else { "" };
            let _ = writeln!(
                svg,
                "<text x=\"{tx:.1}\" y=\"{baseline:.1}\" fill=\"{fg}\"{weight}>{}</text>",
                xml_escape(trimmed)
            );
        }
    }

    svg.push_str("</svg>\n");
    svg
}

fn block_fill_fraction(sym: &str) -> Option<f64> {
    match sym {
        "▁" => Some(0.125),
        "▂" => Some(0.25),
        "▃" => Some(0.375),
        "▄" => Some(0.50),
        "▅" => Some(0.625),
        "▆" => Some(0.75),
        "▇" => Some(0.875),
        "█" => Some(1.0),
        _ => None,
    }
}

fn color_to_hex(c: Color, fallback: &str) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Black => "#000000".into(),
        Color::Red => "#ff5555".into(),
        Color::Green => "#50fa7b".into(),
        Color::Yellow => "#f1fa8c".into(),
        Color::Blue => "#6272a4".into(),
        Color::Magenta => "#ff79c6".into(),
        Color::Cyan => "#8be9fd".into(),
        Color::Gray => "#a0a0a0".into(),
        Color::DarkGray => "#555555".into(),
        Color::White => "#ffffff".into(),
        _ => fallback.to_string(),
    }
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}
