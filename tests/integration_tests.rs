use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

use tt_top::app::{ActiveTab, App, Modal, POLL_INTERVALS_MS};
use tt_top::cli::format_once_report;
use tt_top::config::UserConfig;
use tt_top::prometheus::render_prometheus_metrics;
use tt_top::telemetry::TelemetrySource;
use tt_top::telemetry::sysfs::{
    parse_aer_counters, parse_pci_resource_bars, parse_proc_net_tcp, parse_tenstorrent_ordinal,
    sanitize_display,
};
use tt_top::telemetry::types::{
    MetricStats, SensorTelemetry, SiliconArch, pcie_speed_to_gen_and_gbs_per_lane, safe_unit_ratio,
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

    // Empty fleet (0 cards, 0 processes) across all 7 tabs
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
}
