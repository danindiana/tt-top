use ratatui::Terminal;
use ratatui::backend::TestBackend;

use tt_top::app::{ActiveTab, App, Modal};
use tt_top::cli::format_once_report;
use tt_top::telemetry::TelemetrySource;
use tt_top::telemetry::sysfs::{
    parse_aer_counters, parse_pci_resource_bars, parse_tenstorrent_ordinal,
};
use tt_top::telemetry::types::{SiliconArch, pcie_speed_to_gen_and_gbs_per_lane};
use tt_top::theme::ThemeId;
use tt_top::ui;
use tt_top::ui::tensix::{compact_fill_glyph, square_fill_rows};

#[test]
fn test_parse_tenstorrent_ordinal() {
    assert_eq!(parse_tenstorrent_ordinal("tenstorrent!0"), Some(0));
    assert_eq!(parse_tenstorrent_ordinal("tenstorrent!12"), Some(12));
    assert_eq!(parse_tenstorrent_ordinal("tenstorrent0"), Some(0));
    assert_eq!(parse_tenstorrent_ordinal("unrelated"), None);
}

#[test]
fn test_parse_pci_resource_bars() {
    let sample = "\
0x000000fcc0000000 0x000000fcdfffffff 0x000000000014220c
0x0000000000000000 0x0000000000000000 0x0000000000000000
0x000000fc80000000 0x000000fc800fffff 0x0000000000040200
";
    let bars = parse_pci_resource_bars(sample);
    assert_eq!(bars.len(), 2);
    assert_eq!(bars[0].index, 0);
    assert_eq!(bars[0].size_bytes, 512 * 1024 * 1024);
    assert!(bars[0].is_64bit);
    assert!(bars[0].is_prefetchable);
    assert!(!bars[0].is_io);
    assert_eq!(bars[0].size_human(), "512 MiB");

    assert_eq!(bars[1].index, 2);
    assert_eq!(bars[1].size_bytes, 1024 * 1024);
    assert!(!bars[1].is_64bit);
}

#[test]
fn test_parse_aer_counters() {
    let sample = "\
RxErr 3
BadTLP 0
BadDLLP 1
TOTAL_ERR_COR 4
";
    let (total, nonzero) = parse_aer_counters(sample, "TOTAL_ERR_COR");
    assert_eq!(total, 4);
    assert_eq!(nonzero.len(), 2);
    assert_eq!(nonzero[0], ("RxErr".to_string(), 3));
    assert_eq!(nonzero[1], ("BadDLLP".to_string(), 1));
}

#[test]
fn test_pcie_gen_and_arch_detection() {
    assert_eq!(pcie_speed_to_gen_and_gbs_per_lane("16.0 GT/s PCIe").0, 4);
    assert_eq!(pcie_speed_to_gen_and_gbs_per_lane("32.0 GT/s PCIe").0, 5);
    assert_eq!(pcie_speed_to_gen_and_gbs_per_lane("8.0 GT/s PCIe").0, 3);

    assert_eq!(
        SiliconArch::from_pci_device_id("0xfaca"),
        SiliconArch::Grayskull
    );
    assert_eq!(
        SiliconArch::from_pci_device_id("0x401e"),
        SiliconArch::Wormhole
    );
    assert_eq!(
        SiliconArch::from_pci_device_id("0xb140"),
        SiliconArch::Blackhole
    );
    assert_eq!(
        SiliconArch::Grayskull.specs("e150").active_tensix_cores,
        120
    );
    assert_eq!(SiliconArch::Grayskull.specs("e75").active_tensix_cores, 96);
    assert_eq!(SiliconArch::Wormhole.specs("n300").dram_gb, 24);
    assert_eq!(
        SiliconArch::Blackhole.specs("p150").active_tensix_cores,
        140
    );
}

#[test]
fn test_all_themes_cycle_and_distinct() {
    let mut current = ThemeId::Tenstorrent;
    for _ in 0..ThemeId::ALL.len() {
        let pal = current.palette();
        assert!(!current.slug().is_empty());
        assert!(!current.display_name().is_empty());
        assert!(!current.description().is_empty());
        assert_eq!(pal.swatch_colors().len(), 6);
        current = current.next();
    }
    assert_eq!(current, ThemeId::Tenstorrent);
    assert_eq!(current.prev().next(), current);
}

#[test]
fn test_demo_fleet_snapshot_and_once_report() {
    let mut src = TelemetrySource::new(true);
    let snap = src.collect();
    assert!(snap.demo_mode);
    assert_eq!(snap.cards.len(), 4);
    assert_eq!(snap.processes.len(), 3);
    assert!(snap.total_power_w > 100.0);
    assert!(snap.cards[1].pcie.link_degraded);

    let report = format_once_report(&snap);
    assert!(report.contains("TT-TOP"));
    assert!(report.contains("Grayskull"));
    assert!(report.contains("Wormhole"));
    assert!(report.contains("Blackhole"));

    let json = serde_json::to_string(&snap).expect("snapshot serializes cleanly");
    assert!(json.contains("010000361171A0FE"));
}

#[test]
fn test_render_all_tabs_all_themes_and_modals() {
    let source = TelemetrySource::new(true);
    let mut app = App::new(source, ThemeId::Tenstorrent, 500, 0);
    for _ in 0..10 {
        app.refresh();
    }

    let backend = TestBackend::new(140, 42);
    let mut terminal = Terminal::new(backend).unwrap();

    for theme_id in ThemeId::ALL {
        app.theme_id = theme_id;
        for tab in ActiveTab::ALL {
            app.active_tab = tab;
            terminal.draw(|f| ui::render(f, &app)).unwrap();
            let buf = terminal.backend().buffer();
            let content: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(
                content.contains("TT-TOP"),
                "Header missing for tab {:?} theme {:?}",
                tab,
                theme_id
            );
        }
    }

    // Test Tensix tab modes (Pure 16-level fill, % overlay, compact)
    app.active_tab = ActiveTab::Tensix;
    for (show_pct, compact) in [(false, false), (true, false), (false, true)] {
        app.tensix_show_pct = show_pct;
        app.tensix_compact = compact;
        terminal.draw(|f| ui::render(f, &app)).unwrap();
        let rendered: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(rendered.contains("Tensix Core Squares"));
        assert!(rendered.contains("Core Load Distribution"));
    }

    // Test Fleet Overlay mode in Telemetry tab
    app.active_tab = ActiveTab::Telemetry;
    app.compare_fleet = true;
    terminal.draw(|f| ui::render(f, &app)).unwrap();

    // Test Theme Picker Modal
    app.modal = Modal::ThemePicker {
        cursor: 2,
        original: ThemeId::Tenstorrent,
    };
    terminal.draw(|f| ui::render(f, &app)).unwrap();
    let content: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(content.contains("Color Scheme Selector"));

    // Test Help Modal
    app.modal = Modal::Help;
    terminal.draw(|f| ui::render(f, &app)).unwrap();
    let help_content: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(help_content.contains("TT-TOP Keybindings"));
}

#[test]
fn test_tensix_core_squares_fill_levels_and_grid_dynamics() {
    let theme = ThemeId::Tenstorrent.palette();

    // 0% -> empty top, dotted bottom recess
    let (top0, bot0, _) = square_fill_rows(0.0, 4, false, theme.die_active, &theme);
    assert_eq!(top0, "    ");
    assert_eq!(bot0, "····");

    // 50% -> empty top, solid full bottom half
    let (top50, bot50, _) = square_fill_rows(0.50, 4, false, theme.die_active, &theme);
    assert_eq!(top50, "    ");
    assert_eq!(bot50, "████");

    // 100% -> solid full square (both halves filled)
    let (top100, bot100, _) = square_fill_rows(1.0, 4, false, theme.die_active, &theme);
    assert_eq!(top100, "████");
    assert_eq!(bot100, "████");

    // % overlay mode displays numeric readout
    let (_, bot_pct, _) = square_fill_rows(0.78, 4, true, theme.die_warm, &theme);
    assert_eq!(bot_pct, " 78%");

    // Compact glyph levels
    assert_eq!(compact_fill_glyph(0.0), "··");
    assert_eq!(compact_fill_glyph(1.0), "██");

    // Verify grid respects e150 (120 active) vs e75 (96 active + 24 harvested) and updates over time
    let source = TelemetrySource::new(true);
    let mut app = App::new(source, ThemeId::Tenstorrent, 500, 0);
    let grid0_initial = app.tensix_grids.get(&0).unwrap().cores.clone();
    assert_eq!(app.tensix_grids.get(&0).unwrap().active_count(), 120);
    assert_eq!(app.tensix_grids.get(&1).unwrap().active_count(), 96);

    for _ in 0..8 {
        app.refresh();
    }
    let grid0_after = app.tensix_grids.get(&0).unwrap();
    assert_ne!(grid0_initial, grid0_after.cores);
    let (rising, falling) = grid0_after.rising_and_falling();
    assert!(rising + falling > 0);
    let buckets = grid0_after.histogram_4buckets();
    assert_eq!(buckets.iter().sum::<usize>(), 120);
}
