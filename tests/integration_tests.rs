use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

use tt_top::app::{ActiveTab, App, Modal, POLL_INTERVALS_MS};
use tt_top::cli::format_once_report;
use tt_top::config::UserConfig;
use tt_top::health::{HealthGateOptions, evaluate_health_gate};
use tt_top::prometheus::render_prometheus_metrics;
use tt_top::telemetry::TelemetrySource;
use tt_top::telemetry::bar0::{
    ARC_TELEM_OFF_AICLK, ARC_TELEM_OFF_ASIC_TEMP, ARC_TELEM_OFF_POWER_W, ARC2_DAMNED_MAGIC,
    is_valid_csm_telem_addr, parse_arc0_csm_telem_words, parse_arc2_shared_block,
};
use tt_top::telemetry::firmware::{
    inspect_damned_fw_dir, parse_damned_fw_abi_version, parse_proc_locks,
};
use tt_top::telemetry::live_fw::parse_damned_live_json;
use tt_top::telemetry::replay::{parse_csv_row, parse_replay_csv};
use tt_top::telemetry::sysfs::{
    classify_runtime_stack, detect_kmd_active_overrides, parse_aer_counters,
    parse_pci_resource_bars, parse_proc_net_tcp, parse_tenstorrent_ordinal, sanitize_display,
};
use tt_top::telemetry::types::{
    Arc2ProbeStatus, MetricStats, RuntimeStack, SensorTelemetry, SiliconArch, SimplexBoardProfile,
    SimplexVetoFlags, TensixCoreGrid, arc2_eval_simplex_step, arc2_q12_4_to_mc,
    decode_grayskull_harvesting_mask, pcie_speed_to_gen_and_gbs_per_lane, safe_unit_ratio,
};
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

#[test]
fn test_adversarial_tiny_and_various_terminal_sizes() {
    let source = TelemetrySource::new(true);
    let mut app = App::new(source, ThemeId::Cyberpunk, 500, 0);
    for _ in 0..5 {
        app.refresh();
    }

    for (w, h) in [(10, 5), (30, 10), (42, 14), (60, 18), (80, 24), (160, 48)] {
        let backend = TestBackend::new(w, h);
        let mut terminal = Terminal::new(backend).unwrap();

        for tab in ActiveTab::ALL {
            app.active_tab = tab;
            app.modal = Modal::None;
            terminal.draw(|f| ui::render(f, &app)).unwrap();
        }
        app.modal = Modal::ThemePicker {
            cursor: 3,
            original: ThemeId::Cyberpunk,
        };
        terminal.draw(|f| ui::render(f, &app)).unwrap();

        app.modal = Modal::Help;
        terminal.draw(|f| ui::render(f, &app)).unwrap();
    }
}

#[test]
fn test_adversarial_nan_inf_negative_and_empty_fleet() {
    assert_eq!(safe_unit_ratio(f64::NAN), 0.0);
    assert_eq!(safe_unit_ratio(f64::INFINITY), 0.0);
    assert_eq!(safe_unit_ratio(f64::NEG_INFINITY), 0.0);
    assert_eq!(safe_unit_ratio(-5.0), 0.0);
    assert_eq!(safe_unit_ratio(2.5), 1.0);

    let mut stats = MetricStats::default();
    stats.push(f64::NAN);
    stats.push(f64::INFINITY);
    assert_eq!(stats.count, 0);
    stats.push(42.0);
    assert_eq!(stats.count, 1);
    assert_eq!(stats.avg(), 42.0);

    let poisoned = SensorTelemetry {
        asic_temp_c: Some(f64::NAN),
        asic_temp_max_c: Some(75.0),
        power_w: Some(f64::INFINITY),
        power_max_w: Some(170.0),
        current_a: Some(-10.0),
        current_max_a: Some(0.0),
        vcore_v: Some(f64::NAN),
        vcore_max_v: Some(0.93),
        ..Default::default()
    };
    assert_eq!(poisoned.temp_ratio(), 0.0);
    assert_eq!(poisoned.power_ratio(), 0.0);
    assert_eq!(poisoned.current_ratio(), 0.0);
    assert_eq!(poisoned.vcore_ratio(), 0.0);

    // Render with poisoned card + empty fleet without panicking
    let source = TelemetrySource::new(true);
    let mut app = App::new(source, ThemeId::Tenstorrent, 500, 0);
    app.snapshot.cards[0].sensors = poisoned;
    let backend = TestBackend::new(120, 36);
    let mut terminal = Terminal::new(backend).unwrap();
    for tab in ActiveTab::ALL {
        app.active_tab = tab;
        terminal.draw(|f| ui::render(f, &app)).unwrap();
    }

    // Empty fleet (0 cards, 0 processes) across all 8 tabs
    app.snapshot.cards.clear();
    app.snapshot.processes.clear();
    for tab in ActiveTab::ALL {
        app.active_tab = tab;
        terminal.draw(|f| ui::render(f, &app)).unwrap();
    }
}

#[test]
fn test_adversarial_bar_parsing_and_sanitization() {
    let malformed = "\
0X000000fc00000000 0X000000fbffffffff 0x14220c
not hex at all
0x0000000000000000 0x0000000000000000 0x0
0X000000fc80000000 0X000000fc80ffffff 0x14220c
";
    let bars = parse_pci_resource_bars(malformed);
    assert_eq!(bars.len(), 1);
    assert_eq!(bars[0].index, 3);
    assert_eq!(bars[0].size_bytes, 16 * 1024 * 1024);

    assert_eq!(
        sanitize_display("hello\x1b[31m\nworld\r\t"),
        "hello [31m world"
    );
}

#[test]
fn test_all_sku_tensix_grid_arithmetic_exact() {
    let cases = [
        (SiliconArch::Grayskull, "e150"),
        (SiliconArch::Grayskull, "e75"),
        (SiliconArch::Grayskull, "other"),
        (SiliconArch::Wormhole, "n150"),
        (SiliconArch::Wormhole, "n300"),
        (SiliconArch::Blackhole, "p100"),
        (SiliconArch::Blackhole, "p150"),
        (SiliconArch::Unknown, "unknown"),
    ];
    for (arch, sku) in cases {
        let s = arch.specs(sku);
        assert_eq!(
            (s.tensix_rows - s.harvested_rows) * s.tensix_cols,
            s.active_tensix_cores,
            "Grid mismatch for {:?} {}",
            arch,
            sku
        );
        assert!(s.nominal_tdp_w > 0.0);
        assert!(s.nominal_temp_max_c > 0.0);
    }
}

#[test]
fn test_keyboard_state_machine_and_modals() {
    let source = TelemetrySource::new(true);
    let mut app = App::new(source, ThemeId::Tenstorrent, 500, 0);
    let press = |code| KeyEvent::new(code, KeyModifiers::NONE);

    // Direct tab switching 1..7
    app.handle_key(press(KeyCode::Char('3')));
    assert_eq!(app.active_tab, ActiveTab::Tensix);
    app.handle_key(press(KeyCode::Char('v')));
    assert!(app.tensix_show_pct);
    app.handle_key(press(KeyCode::Char('g')));
    assert!(app.tensix_compact);

    // Theme picker live preview + Esc revert
    app.handle_key(press(KeyCode::Char('c')));
    assert!(matches!(app.modal, Modal::ThemePicker { .. }));
    app.handle_key(press(KeyCode::Down));
    assert_eq!(app.theme_id, ThemeId::Cyberpunk);
    app.handle_key(press(KeyCode::Esc));
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.theme_id, ThemeId::Tenstorrent);

    // Theme picker quick-key '4' (Amber)
    app.handle_key(press(KeyCode::Char('c')));
    app.handle_key(press(KeyCode::Char('4')));
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.theme_id, ThemeId::Amber);

    // Pause / poll rate (+ increases Hz, - decreases Hz) / Ctrl+C
    app.handle_key(press(KeyCode::Char(' ')));
    assert!(app.paused);
    app.handle_key(press(KeyCode::Char('+')));
    assert_eq!(app.poll_interval_ms, 250);
    assert!((app.refresh_hz() - 4.0).abs() < 0.01);
    app.handle_key(press(KeyCode::Char('+')));
    assert_eq!(app.poll_interval_ms, 200);
    app.handle_key(press(KeyCode::Char('-')));
    assert_eq!(app.poll_interval_ms, 250);
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(app.should_quit);
}

#[test]
fn test_refresh_rate_bounds_and_hz_labels() {
    let source = TelemetrySource::new(true);
    let mut app = App::new(source, ThemeId::Tenstorrent, 500, 0);
    for _ in 0..20 {
        app.increase_refresh_rate();
    }
    assert_eq!(app.poll_interval_ms, POLL_INTERVALS_MS[0]); // 50ms = 20Hz
    assert!(app.refresh_rate_label().contains("20Hz"));

    for _ in 0..20 {
        app.decrease_refresh_rate();
    }
    assert_eq!(app.poll_interval_ms, *POLL_INTERVALS_MS.last().unwrap()); // 5000ms = 0.2Hz
    assert!(app.refresh_rate_label().contains("0.2Hz"));
}

#[test]
fn test_mouse_click_tabs_cards_and_tensix_core_inspector() {
    let source = TelemetrySource::new(true);
    let mut app = App::new(source, ThemeId::Tenstorrent, 500, 0);
    let backend = TestBackend::new(150, 44);
    let mut terminal = Terminal::new(backend).unwrap();

    // Render Overview to populate tab + card hit boxes
    terminal.draw(|f| ui::render(f, &app)).unwrap();

    // Click Tab 3 (Tensix)
    let tensix_rect = app
        .hit_regions
        .borrow()
        .tab_rects
        .iter()
        .find(|(_, tab)| *tab == ActiveTab::Tensix)
        .unwrap()
        .0;
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: tensix_rect.x + 1,
        row: tensix_rect.y,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(app.active_tab, ActiveTab::Tensix);

    // Render Tensix tab to populate core square hit boxes
    terminal.draw(|f| ui::render(f, &app)).unwrap();
    let core_hit = app
        .hit_regions
        .borrow()
        .tensix_core_cells
        .iter()
        .find(|(_, r, c)| *r == 2 && *c == 5)
        .copied()
        .expect("core (2,5) hit box exists");

    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: core_hit.0.x + 1,
        row: core_hit.0.y,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(app.selected_core, Some((2, 5)));

    // Render locked Core Inspector and step with w/a/x/d + Esc clear
    terminal.draw(|f| ui::render(f, &app)).unwrap();
    let rendered: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(rendered.contains("Core Inspector (X05, Y02)"));

    app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    assert_eq!(app.selected_core, Some((2, 6)));
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(app.selected_core, None);
}

#[test]
fn test_prometheus_http_endpoint_and_flight_recorder_and_config() {
    // Config TOML round-trip
    let cfg = UserConfig {
        theme: "cyberpunk".into(),
        poll_interval_ms: 250,
        tensix_show_pct: true,
        tensix_compact: false,
        kwh_rate_usd: 0.18,
        warn_temp_margin_c: 6.0,
        warn_power_pct: 88.0,
    };
    let toml_str = toml::to_string(&cfg).unwrap();
    let parsed: UserConfig = toml::from_str(&toml_str).unwrap();
    assert_eq!(parsed.theme_id(), ThemeId::Cyberpunk);
    assert_eq!(parsed.poll_interval_ms, 250);

    // Flight Recorder CSV export
    let source = TelemetrySource::new(true);
    let mut app = App::new(source, ThemeId::Tenstorrent, 500, 0);
    let tmp_csv =
        std::env::temp_dir().join(format!("tt-top-test-trace-{}.csv", std::process::id()));
    let _ = std::fs::remove_file(&tmp_csv);
    app.attach_recorder(Some(tmp_csv.clone())).unwrap();
    app.refresh();
    app.refresh();
    let rows = app.recorder.as_ref().unwrap().rows_written;
    assert_eq!(rows, 8); // 2 refreshes * 4 demo cards
    app.toggle_recording();
    assert!(app.recorder.is_none());
    let csv_body = std::fs::read_to_string(&tmp_csv).unwrap();
    assert!(csv_body.starts_with("timestamp,ordinal,card_type"));
    assert!(csv_body.contains("Grayskull"));
    let _ = std::fs::remove_file(&tmp_csv);

    // Live Prometheus HTTP /metrics endpoint on ephemeral port
    let bound = app.attach_prometheus("127.0.0.1:0").unwrap();
    let mut stream = TcpStream::connect(&bound).unwrap();
    stream
        .write_all(b"GET /metrics HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    assert!(resp.contains("200 OK"));
    assert!(resp.contains("tt_asic_temperature_celsius"));
    assert!(resp.contains("tt_tensix_utilization_ratio"));
    assert!(resp.contains("tt_session_energy_wh"));
    assert!(resp.contains("tt_net_rx_bytes_per_sec"));

    let rendered = render_prometheus_metrics(&app.snapshot, &app.tensix_grids, &app.energy_wh);
    assert!(rendered.contains("tt_fleet_cards_total 4"));
}

#[test]
fn test_parse_proc_net_tcp_listening_sockets() {
    let sample = "\
  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000:1F40 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 55511 1 0 100 0 0 10 0
   1: 0100007F:2394 00000000:0000 01 00000000:00000000 00:00000000 00000000  1000        0 55512 1 0 100 0 0 10 0
";
    let mut owners = HashMap::new();
    owners.insert(55511, (42305, "vllm-tt".to_string(), true));
    let sockets = parse_proc_net_tcp(sample, "tcp", &owners);
    assert_eq!(sockets.len(), 1);
    assert_eq!(sockets[0].local_addr, "0.0.0.0");
    assert_eq!(sockets[0].port, 8000);
    assert_eq!(sockets[0].owner_comm.as_deref(), Some("vllm-tt"));
    assert!(sockets[0].is_tt_process);

    // IPv6 loopback decoding
    let sample6 = "\
  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000000000000000000001000000:2394 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 55520 1 0 100 0 0 10 0
";
    let sockets6 = parse_proc_net_tcp(sample6, "tcp6", &owners);
    assert_eq!(sockets6.len(), 1);
    assert_eq!(sockets6[0].local_addr, "::1");
    assert_eq!(sockets6[0].port, 9108);
}

#[test]
fn test_adversarial_prometheus_strict_grouping_and_http_methods_and_config_sanitize() {
    let mut cfg = UserConfig {
        theme: "unknown-theme".into(),
        poll_interval_ms: 1,
        tensix_show_pct: false,
        tensix_compact: false,
        kwh_rate_usd: f64::NAN,
        warn_temp_margin_c: -10.0,
        warn_power_pct: 999.0,
    };
    cfg.sanitize();
    assert_eq!(cfg.poll_interval_ms, 50);
    assert!((cfg.kwh_rate_usd - 0.15).abs() < 1e-6);
    assert_eq!(cfg.warn_temp_margin_c, 1.0);
    assert_eq!(cfg.warn_power_pct, 100.0);
    assert_eq!(cfg.theme_id(), ThemeId::Tenstorrent);

    // Verify Prometheus metric families are strictly grouped (never interleaved)
    let source = TelemetrySource::new(true);
    let mut app = App::new(source, ThemeId::Tenstorrent, 500, 0);
    let body = render_prometheus_metrics(&app.snapshot, &app.tensix_grids, &app.energy_wh);
    let mut seen_families: Vec<String> = Vec::new();
    let mut current_family = String::new();
    for line in body.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let metric_name = line.split(['{', ' ']).next().unwrap_or("").to_string();
        if metric_name != current_family {
            assert!(
                !seen_families.contains(&metric_name),
                "Prometheus metric family '{}' was interleaved!",
                metric_name
            );
            seen_families.push(metric_name.clone());
            current_family = metric_name;
        }
    }

    // Verify HEAD, query string, /healthz, and 405 Method Not Allowed
    let bound = app.attach_prometheus("127.0.0.1:0").unwrap();
    for (req, expected) in [
        (
            "GET /metrics?format=prom HTTP/1.1\r\nHost: localhost\r\n\r\n",
            "200 OK",
        ),
        (
            "HEAD /metrics HTTP/1.1\r\nHost: localhost\r\n\r\n",
            "200 OK",
        ),
        ("GET /healthz HTTP/1.1\r\nHost: localhost\r\n\r\n", "ok\n"),
        (
            "POST /metrics HTTP/1.1\r\nHost: localhost\r\n\r\n",
            "405 Method Not Allowed",
        ),
    ] {
        let mut s = TcpStream::connect(&bound).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        assert!(out.contains(expected), "req `{req}` got `{out}`");
    }

    assert!(body.contains("tt_active_tensix_cores"));
    assert!(body.contains("tt_active_rv32_cores"));
    assert!(body.contains("tt_simplex_veto_flags"));
    assert!(body.contains("tt_arc2_supervisor_active"));
    assert!(body.contains("tt_arc2_heartbeat_total"));
    assert!(body.contains("tt_damned_waves_per_sec"));
    assert!(body.contains("tt_damned_chip_p50_us"));
    assert!(body.contains("tt_damned_ooo_errors_total"));
}

#[test]
fn test_grayskull_harvesting_fuse_decoding_exhaustive() {
    // e150: 0 harvested rows -> 120 active tiles, 600 RV32 cores
    let h0 = decode_grayskull_harvesting_mask(0x0000_0000);
    assert_eq!(h0.active_tiles, 120);
    assert_eq!(h0.active_rv32_cores, 600);
    assert!(h0.harvested_noc_y.is_empty());
    assert_eq!(h0.harvested_row_flags, [false; 10]);

    // Live e75 fuse 0x300: fuse bits 8 & 9 -> NoC Y=1 & Y=11 harvested -> 96 active tiles, 480 RV32
    let h_e75 = decode_grayskull_harvesting_mask(0x0000_0300);
    assert_eq!(h_e75.active_tiles, 96);
    assert_eq!(h_e75.active_rv32_cores, 480);
    assert_eq!(h_e75.harvested_noc_y, vec![1, 11]);
    assert!(h_e75.harvested_row_flags[0]); // Y=1
    assert!(h_e75.harvested_row_flags[9]); // Y=11
    assert!(!h_e75.harvested_row_flags[1]); // Y=2

    // Upper-bit mirroring: bit 10 maps to fuse bit 0 -> NoC Y=5 (index 4)
    let h_hi = decode_grayskull_harvesting_mask(1u32 << 10);
    assert_eq!(h_hi.harvested_noc_y, vec![5]);
    assert_eq!(h_hi.active_tiles, 108);
    assert!(h_hi.harvested_row_flags[4]);

    // Adversarial all-rows-harvested mask (0x3FF -> 0 active tiles)
    let h_all = decode_grayskull_harvesting_mask(0x0000_03FF);
    assert_eq!(h_all.active_tiles, 0);
    assert_eq!(h_all.active_rv32_cores, 0);
    assert_eq!(h_all.harvested_noc_y.len(), 10);
}

#[test]
fn test_arc2_q12_4_and_simplex_hysteresis_exact() {
    // Exact Q12.4 (62.5 mC/LSB) conversion & overflow safety
    assert_eq!(arc2_q12_4_to_mc(0), 0);
    assert_eq!(arc2_q12_4_to_mc(1), 62);
    assert_eq!(arc2_q12_4_to_mc(16), 1_000);
    assert_eq!(arc2_q12_4_to_mc(400), 25_000); // 25.000 C
    assert_eq!(arc2_q12_4_to_mc(0xFFFF), 4_095_937);
    assert_eq!(arc2_q12_4_to_mc(u32::MAX), 4_095_937);

    // Passive e75 Simplex profile: 68 C warn, 74 C crit, 50 W cap (2 C / 3 W hysteresis)
    let mut flags = arc2_eval_simplex_step(67 * 16 + 15, 49, 68, 74, 50, 0);
    assert_eq!(flags, SimplexVetoFlags::NONE);

    // Cross warn threshold (68 C)
    flags = arc2_eval_simplex_step(68 * 16, 49, 68, 74, 50, flags);
    assert_eq!(flags, SimplexVetoFlags::THERMAL_WARN);

    // Drop to 67 C -> stays latched inside 2 C hysteresis band!
    flags = arc2_eval_simplex_step(67 * 16, 49, 68, 74, 50, flags);
    assert_eq!(flags, SimplexVetoFlags::THERMAL_WARN);

    // Drop to 66 C (limit - 2 C) -> clears!
    flags = arc2_eval_simplex_step(66 * 16, 49, 68, 74, 50, flags);
    assert_eq!(flags, SimplexVetoFlags::NONE);

    // Cross crit (74 C) + power cap (50 W)
    flags = arc2_eval_simplex_step(74 * 16, 50, 68, 74, 50, flags);
    assert_eq!(
        flags,
        SimplexVetoFlags::THERMAL_WARN
            | SimplexVetoFlags::THERMAL_CRIT
            | SimplexVetoFlags::POWER_CAP
    );

    // Drop to 72 C / 48 W -> crit clears, warn + power_cap stay latched (48 > 50 - 3)
    flags = arc2_eval_simplex_step(72 * 16, 48, 68, 74, 50, flags);
    assert_eq!(
        flags,
        SimplexVetoFlags::THERMAL_WARN | SimplexVetoFlags::POWER_CAP
    );

    // Drop to 65 C / 47 W -> all cleared!
    flags = arc2_eval_simplex_step(65 * 16, 47, 68, 74, 50, flags);
    assert_eq!(flags, SimplexVetoFlags::NONE);

    // Zero limits must never underflow
    let z = arc2_eval_simplex_step(0, 0, 0, 0, 0, 0x0F);
    assert_eq!(
        z,
        SimplexVetoFlags::THERMAL_WARN
            | SimplexVetoFlags::THERMAL_CRIT
            | SimplexVetoFlags::POWER_CAP
    );
}

#[test]
fn test_bar0_arc2_and_arc0_csm_parsing_adversarial() {
    // Link-down 0xFFFFFFFF readback
    let dead = parse_arc2_shared_block(&[0xFFFF_FFFF; 16]);
    assert_eq!(dead.probe_status, Arc2ProbeStatus::ReadError);
    assert!(!dead.active);

    // Unused/zeroed CSM block
    let standby = parse_arc2_shared_block(&[0u32; 16]);
    assert_eq!(standby.probe_status, Arc2ProbeStatus::StandbyUnused);
    assert!(!standby.active);

    // Valid ARC2 e75 active block
    let mut words = [0u32; 16];
    words[0] = ARC2_DAMNED_MAGIC;
    words[1] = 12_345; // heartbeat
    words[2] = 0x1007_8B9C; // valid aligned telemetry CSM addr
    words[3] = (2u32 << 6) | 1u32; // Pr0 at (1, 2)
    words[4] = 68;
    words[5] = 74;
    words[6] = 50;
    words[8] = 33_750; // 33.75 C
    words[9] = 24; // 24 W
    words[10] = 760; // 760 mV
    words[11] = 1000; // 1000 MHz
    words[12] = SimplexVetoFlags::THERMAL_WARN;
    words[13] = 2;
    words[15] = 1; // e75 profile
    let st = parse_arc2_shared_block(&words);
    assert_eq!(st.probe_status, Arc2ProbeStatus::Active);
    assert!(st.active);
    assert_eq!(st.heartbeat, 12_345);
    assert_eq!(st.telemetry_csm_addr, Some(0x1007_8B9C));
    assert_eq!(st.pr0_noc0_xy, Some((1, 2)));
    assert_eq!(st.board_profile, SimplexBoardProfile::GrayskullE75);
    assert!((st.live_temp_c.unwrap() - 33.75).abs() < 1e-6);
    assert!(st.veto_flags.has_thermal_warn());

    // Adversarial unaligned/out-of-bounds CSM addr + garbage sensor words
    assert!(!is_valid_csm_telem_addr(0x1007_8B9D));
    assert!(!is_valid_csm_telem_addr(0x1007_FF80));
    assert!(!is_valid_csm_telem_addr(0x0FFF_FFFF));
    assert!(is_valid_csm_telem_addr(0x1000_0000));
    words[2] = 0x1007_8B9D;
    words[3] = 0xFFFF;
    words[8] = 999_999;
    words[9] = 99_999;
    words[10] = 99_999;
    words[11] = 99_999;
    let bad = parse_arc2_shared_block(&words);
    assert_eq!(bad.telemetry_csm_addr, None);
    assert_eq!(bad.pr0_noc0_xy, None);
    assert_eq!(bad.live_temp_c, None);
    assert_eq!(bad.live_power_w, None);
    assert_eq!(bad.live_vcore_mv, None);
    assert_eq!(bad.live_aiclk_mhz, None);

    // ARC0 CSM telemetry table parsing
    let mut twords = [0u32; 32];
    twords[ARC_TELEM_OFF_AICLK / 4] = 1202;
    twords[ARC_TELEM_OFF_ASIC_TEMP / 4] = 400; // 25.0 C
    twords[ARC_TELEM_OFF_POWER_W / 4] = (170u32 << 16) | 42u32;
    let (tc, pw, clk) = parse_arc0_csm_telem_words(&twords);
    assert!((tc.unwrap() - 25.0).abs() < 1e-6);
    assert_eq!(pw, Some(42));
    assert_eq!(clk, Some(1202));

    let (tc2, pw2, clk2) = parse_arc0_csm_telem_words(&[0xFFFF_FFFF; 32]);
    assert!(tc2.is_none() && pw2.is_none() && clk2.is_none());
}

#[test]
fn test_firmware_discovery_abi_parser_kmd_overrides_and_proc_locks() {
    // ABI version parser (normal, inline comment, malformed)
    assert_eq!(
        parse_damned_fw_abi_version("#define DAMNED_FW_VERSION 0x00320000u // v50"),
        Some("v50.0.0".into())
    );
    assert_eq!(
        parse_damned_fw_abi_version("#define DAMNED_FW_VERSION 0x002F0103U//inline"),
        Some("v47.1.3".into())
    );
    assert_eq!(parse_damned_fw_abi_version("#define OTHER 0x1234"), None);

    // Temp firmware directory inspection (within-budget, 0-byte, over-budget)
    let tmp_dir = std::env::temp_dir().join(format!("tt-top-fw-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(tmp_dir.join("build")).unwrap();
    std::fs::create_dir_all(tmp_dir.join("include")).unwrap();
    std::fs::write(
        tmp_dir.join("include/damned_fw_abi.h"),
        "#define DAMNED_FW_VERSION 0x00320000u\n",
    )
    .unwrap();
    std::fs::write(tmp_dir.join("build/damned_brisc_fw.bin"), vec![0xAA; 1024]).unwrap();
    std::fs::write(
        tmp_dir.join("build/damned_arc2_supervisor.bin"),
        vec![0xBB; 5000],
    )
    .unwrap(); // > 4KB!
    std::fs::write(tmp_dir.join("build/damned_ncrisc_fw.bin"), []).unwrap(); // 0 bytes!

    let info = inspect_damned_fw_dir(&tmp_dir);
    assert!(info.detected);
    assert_eq!(info.abi_version.as_deref(), Some("v50.0.0"));
    assert_eq!(info.artifacts.len(), 3);
    assert!(
        info.artifacts
            .iter()
            .find(|a| a.name == "BRISC")
            .unwrap()
            .within_budget
    );
    assert!(
        !info
            .artifacts
            .iter()
            .find(|a| a.name == "ARC2")
            .unwrap()
            .within_budget
    );
    assert!(
        !info
            .artifacts
            .iter()
            .find(|a| a.name == "NCRISC")
            .unwrap()
            .within_budget
    );
    let _ = std::fs::remove_dir_all(&tmp_dir);

    // /proc/locks parsing: active lock vs blocked waiter (`->`) + hex maj:min
    let locks_sample = "\
1: FLOCK  ADVISORY  WRITE 12345 00:2c:987654 0 EOF
2: -> FLOCK  ADVISORY  WRITE 99999 00:2c:987654 0 EOF
3: POSIX  ADVISORY  READ 4242 00:1b:31088 0 EOF
malformed line
";
    let parsed_locks = parse_proc_locks(locks_sample);
    assert_eq!(parsed_locks.get(&(0x00, 0x2c, 987_654)), Some(&12_345));
    assert_eq!(parsed_locks.get(&(0x00, 0x1b, 31_088)), Some(&4_242));
    assert_eq!(parsed_locks.len(), 2);

    // KMD override detection
    let stock = vec![
        ("arc_fw_override".into(), "N".into()),
        ("aiclk_fmax_override".into(), "0".into()),
        ("tensix_harvest_override".into(), "4294967295".into()),
        ("aiclk_ppm_en".into(), "Y".into()),
    ];
    assert!(detect_kmd_active_overrides(&stock).is_empty());

    let custom = vec![
        ("arc_fw_override".into(), "Y".into()),
        ("tensix_harvest_override".into(), "768".into()),
        ("aiclk_ppm_en".into(), "N".into()),
    ];
    assert_eq!(detect_kmd_active_overrides(&custom).len(), 3);

    // RuntimeStack classification
    assert_eq!(
        classify_runtime_stack("damned-loader", "./bin/damned-loader --dual-card", &[], &[]),
        RuntimeStack::DamnedFwNative
    );
    assert_eq!(
        classify_runtime_stack("python3", "python3 -m tt_metal.demos.run", &[], &[]),
        RuntimeStack::TtMetal
    );
    assert_eq!(
        classify_runtime_stack("tt-smi", "tt-smi -s", &[], &[]),
        RuntimeStack::TtSmiUmd
    );
    assert_eq!(
        classify_runtime_stack("my-bin", "./custom_ioctl_test", &[], &[]),
        RuntimeStack::Custom
    );
}

#[test]
fn test_render_grayskull_silicon_noncontiguous_and_all_harvested() {
    let source = TelemetrySource::new(true);
    let mut app = App::new(source, ThemeId::Tenstorrent, 500, 1); // Card 1 = e75 (fuse 0x300)
    app.refresh();

    // e75 harvested rows are Y=1 (row 0) and Y=11 (row 9), NOT rows 8 & 9!
    let e75_grid = app.tensix_grids.get(&1).unwrap();
    assert_eq!(e75_grid.active_count(), 96);
    assert!(e75_grid.get(0, 0).is_none());
    assert!(e75_grid.get(1, 0).is_some());
    assert!(e75_grid.get(8, 0).is_some());
    assert!(e75_grid.get(9, 0).is_none());
    assert_eq!(e75_grid.noc0_xy(1, 0), (1, 2));
    assert_eq!(e75_grid.grayskull_noc1_xy(1, 0), (11, 9));

    // Render Silicon & Tensix tabs for e75, then poison with all-harvested (0x3FF) & full Simplex veto
    let backend = TestBackend::new(140, 42);
    let mut terminal = Terminal::new(backend).unwrap();
    for tab in [ActiveTab::Tensix, ActiveTab::Silicon, ActiveTab::Events] {
        app.active_tab = tab;
        terminal.draw(|f| ui::render(f, &app)).unwrap();
    }

    app.snapshot.cards[1].harvesting = Some(decode_grayskull_harvesting_mask(0x0000_03FF));
    app.snapshot.cards[1].simplex.veto_flags = SimplexVetoFlags::from_bits(0x0F);
    let zero_grid = TensixCoreGrid::from_card(&app.snapshot.cards[1]);
    assert_eq!(zero_grid.active_count(), 0);
    assert_eq!(zero_grid.avg_util(), 0.0);
    assert_eq!(zero_grid.min_active_util(), 0.0);
    app.tensix_grids.insert(1, zero_grid);

    for tab in ActiveTab::ALL {
        app.active_tab = tab;
        terminal.draw(|f| ui::render(f, &app)).unwrap();
    }
}

#[test]
fn test_health_gate_pass_fail_and_adversarial_inputs() {
    let mut src = TelemetrySource::new(true);
    let mut snap = src.collect();

    // Demo TT1 e75 has degraded Gen3 x4 link -> default strict gate must FAIL
    let strict = evaluate_health_gate(&snap, &HealthGateOptions::default());
    assert!(!strict.passed);
    assert!(strict.failures >= 1);
    assert!(strict.format_human().contains("FAIL"));

    // Allowing degraded link -> PASS!
    let relaxed = evaluate_health_gate(
        &snap,
        &HealthGateOptions {
            max_temp_c: None,
            allow_degraded_link: true,
        },
    );
    assert!(relaxed.passed, "{}", relaxed.format_human());
    assert!(relaxed.format_human().contains("PASS"));

    // Tight max_temp ceiling -> FAIL
    let tight = evaluate_health_gate(
        &snap,
        &HealthGateOptions {
            max_temp_c: Some(40.0),
            allow_degraded_link: true,
        },
    );
    assert!(!tight.passed);

    // Adversarial failures: OOO error, Simplex veto, negative sensor temp, over-budget binary, KMD unloaded
    snap.cards[0].live_fw.as_mut().unwrap().ooo_errors = 3;
    snap.cards[0].simplex.veto_flags = SimplexVetoFlags::from_bits(SimplexVetoFlags::THERMAL_CRIT);
    snap.cards[1].sensors.asic_temp_c = Some(-100.0);
    snap.damned_fw.artifacts[0].within_budget = false;
    snap.kmd.loaded = false;
    let failed = evaluate_health_gate(
        &snap,
        &HealthGateOptions {
            max_temp_c: None,
            allow_degraded_link: true,
        },
    );
    assert!(!failed.passed);
    assert!(failed.failures >= 5);
    let json = serde_json::to_string(&failed).unwrap();
    assert!(json.contains("\"passed\":false"));
}

#[test]
fn test_flight_recorder_csv_roundtrip_and_replay_scrubbing() {
    // Record 3 frames from demo fleet to a temp CSV
    let source = TelemetrySource::new(true);
    let mut rec_app = App::new(source, ThemeId::Tenstorrent, 500, 0);
    let tmp_csv =
        std::env::temp_dir().join(format!("tt-top-replay-test-{}.csv", std::process::id()));
    let _ = std::fs::remove_file(&tmp_csv);
    rec_app.attach_recorder(Some(tmp_csv.clone())).unwrap();
    for _ in 0..3 {
        rec_app.refresh();
    }
    rec_app.toggle_recording();

    // Load back into ReplayCollector and step forward/backward
    let replay_src = TelemetrySource::from_replay_csv(&tmp_csv).unwrap();
    assert!(replay_src.is_replay());
    assert_eq!(replay_src.replay_progress(), Some((1, 3)));
    let mut app = App::new(replay_src, ThemeId::Tenstorrent, 500, 0);
    assert_eq!(app.snapshot.cards.len(), 4);
    assert_eq!(app.source.replay_progress(), Some((1, 3)));

    let press = |code| KeyEvent::new(code, KeyModifiers::NONE);
    app.handle_key(press(KeyCode::Char(']')));
    assert_eq!(app.source.replay_progress(), Some((2, 3)));
    app.handle_key(press(KeyCode::Char(']')));
    assert_eq!(app.source.replay_progress(), Some((3, 3)));
    app.handle_key(press(KeyCode::Char(']')));
    assert_eq!(app.source.replay_progress(), Some((1, 3))); // wraps around
    app.handle_key(press(KeyCode::Char('[')));
    assert_eq!(app.source.replay_progress(), Some((3, 3))); // wraps backward

    // Render all tabs in replay mode and verify REPLAY header badge
    let backend = TestBackend::new(140, 40);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|f| ui::render(f, &app)).unwrap();
    let rendered: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(rendered.contains("REPLAY 3/3"));
    let _ = std::fs::remove_file(&tmp_csv);

    // Adversarial CSV tests: RFC 4180 quotes, header-only, invalid header, huge pcie_width
    assert_eq!(
        parse_csv_row("\"a,b\",\"c\"\"d\",plain"),
        vec!["a,b", "c\"d", "plain"]
    );
    assert!(parse_replay_csv("not,a,valid,header").is_err());
    let huge_lane_csv = "\
timestamp,ordinal,card_type,arch,status,asic_temp_c,power_w,power_max_w,current_a,vcore_v,aiclk_mhz,pcie_gen,pcie_width,pcie_degraded,aer_errors,tensix_avg_pct,session_wh,host_cpu_pct,net_rx_mbps,net_tx_mbps
2026-12-28T17:00:00-06:00,0,e150,Grayskull,ACTIVE,45.0,80.0,170.0,95.0,0.85,1202,99,999999,false,0,50.0,1.0,12.0,10.0,5.0
";
    let frames = parse_replay_csv(huge_lane_csv).unwrap();
    assert_eq!(frames.len(), 1);
    assert!(frames[0].cards[0].pcie.current_link_width <= 64);
    assert!(frames[0].cards[0].pcie.current_gen <= 7);

    // Render PCIe tab with clamped huge width without OOM/panic
    let src2 = TelemetrySource::from_replay_str(huge_lane_csv, "adversarial").unwrap();
    let mut app2 = App::new(src2, ThemeId::Amber, 500, 0);
    app2.active_tab = ActiveTab::Pcie;
    terminal.draw(|f| ui::render(f, &app2)).unwrap();
}

#[test]
fn test_live_fw_sidecar_json_parsing_and_per_tile_override() {
    // Reject empty/non-telemetry JSON and mismatched/negative dev_id
    assert!(parse_damned_live_json("{}", 0).is_none());
    assert!(parse_damned_live_json("not json", 0).is_none());
    assert!(
        parse_damned_live_json(r#"{"dev_id":1,"waves":100}"#, 0).is_none(),
        "dev_id mismatch must be rejected"
    );
    assert!(
        parse_damned_live_json(r#"{"dev_id":-1,"waves":100}"#, 0).is_none(),
        "negative dev_id must be rejected"
    );

    // Valid live sidecar with per_tile_util (mix of 0..1 and 0..100 percentages)
    let json = r#"{
        "dev_id": 0,
        "scenario": "S5-16\u001b[31m",
        "guard_mode": "2009L-opt",
        "active_tiles": 120,
        "waves_completed": 50000,
        "chip_p50_us": 5.92,
        "spikes_total": 782000,
        "noc0_pkts": 1200000,
        "noc1_pkts": 45000,
        "ooo_errors": 2,
        "per_tile_util": [0.9, 50.0, -1.0, 200.0]
    }"#;
    let parsed = parse_damned_live_json(json, 0).expect("valid sidecar");
    assert_eq!(parsed.scenario, "S5-16 [31m");
    assert_eq!(parsed.guard_mode, "2009L-opt");
    assert!((parsed.waves_per_sec - (1_000_000.0 / 5.92)).abs() < 1.0);
    assert_eq!(parsed.ooo_errors, 2);
    let tiles = parsed.per_tile_util.as_ref().unwrap();
    assert!((tiles[0] - 0.9).abs() < 1e-6);
    assert!((tiles[1] - 0.5).abs() < 1e-6);
    assert_eq!(tiles[2], 0.0);
    assert_eq!(tiles[3], 1.0);

    // Verify per_tile_util drives TensixCoreGrid directly on tick 1
    let mut src = TelemetrySource::new(true);
    let mut snap = src.collect();
    snap.cards[0].live_fw = Some(parsed);
    let grid = TensixCoreGrid::from_card(&snap.cards[0]);
    assert!((grid.get(0, 0).unwrap() - 0.9).abs() < 1e-6);
    assert!((grid.get(0, 1).unwrap() - 0.5).abs() < 1e-6);
}
