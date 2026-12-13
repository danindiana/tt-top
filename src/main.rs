use std::io::{self, Stdout};
use std::time::{Duration, Instant};

use anyhow::Result;
use clap::Parser;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use tt_top::app::{ActiveTab, App, Modal};
use tt_top::cli::{Cli, format_once_report, print_themes_list};
use tt_top::telemetry::TelemetrySource;
use tt_top::theme::ThemeId;
use tt_top::ui;

fn main() -> Result<()> {
    let cli = Cli::parse();

    if cli.list_themes {
        print_themes_list();
        return Ok(());
    }

    let interval = cli.interval.clamp(100, 10_000);
    let mut source = TelemetrySource::new(cli.demo);

    if cli.json {
        let snap = source.collect();
        println!("{}", serde_json::to_string_pretty(&snap)?);
        return Ok(());
    }

    if cli.once {
        let snap = source.collect();
        print!("{}", format_once_report(&snap));
        return Ok(());
    }

    let mut app = App::new(source, cli.theme, interval, cli.card);
    run_tui(&mut app)
}

fn setup_terminal() -> Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;
    Ok(terminal)
}

fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<Stdout>>) {
    let _ = disable_raw_mode();
    let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
    let _ = terminal.show_cursor();
}

fn run_tui(app: &mut App) -> Result<()> {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        prev_hook(info);
    }));

    let mut terminal = setup_terminal()?;
    let res = event_loop(&mut terminal, app);
    restore_terminal(&mut terminal);
    res
}

fn event_loop(terminal: &mut Terminal<CrosstermBackend<Stdout>>, app: &mut App) -> Result<()> {
    let mut last_tick = Instant::now();

    while !app.should_quit {
        terminal.draw(|frame| ui::render(frame, app))?;

        let tick_duration = Duration::from_millis(app.poll_interval_ms);
        let timeout = tick_duration
            .checked_sub(last_tick.elapsed())
            .unwrap_or(Duration::ZERO)
            .min(Duration::from_millis(50));

        if event::poll(timeout)?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            handle_key(app, key);
        }

        if last_tick.elapsed() >= tick_duration {
            app.refresh();
            last_tick = Instant::now();
        }
    }

    Ok(())
}

fn handle_key(app: &mut App, key: KeyEvent) {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    // Handle active modals first
    match app.modal {
        Modal::ThemePicker { cursor, original } => {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => {
                    app.theme_id = original;
                    app.modal = Modal::None;
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    let next = (cursor + ThemeId::ALL.len() - 1) % ThemeId::ALL.len();
                    app.theme_id = ThemeId::ALL[next];
                    app.modal = Modal::ThemePicker {
                        cursor: next,
                        original,
                    };
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    let next = (cursor + 1) % ThemeId::ALL.len();
                    app.theme_id = ThemeId::ALL[next];
                    app.modal = Modal::ThemePicker {
                        cursor: next,
                        original,
                    };
                }
                KeyCode::Enter | KeyCode::Char(' ') => {
                    let chosen = ThemeId::ALL[cursor];
                    app.theme_id = chosen;
                    app.modal = Modal::None;
                    app.set_toast(format!("Applied color scheme: {}", chosen.display_name()));
                }
                _ => {}
            }
            return;
        }
        Modal::Help => {
            match key.code {
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter => {
                    app.modal = Modal::None;
                }
                _ => {}
            }
            return;
        }
        Modal::None => {}
    }

    match key.code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Char('?') => app.toggle_help(),
        KeyCode::Char('c') => app.open_theme_picker(),
        KeyCode::Char('t') => app.cycle_theme_next(),
        KeyCode::Char('T') => app.cycle_theme_prev(),
        KeyCode::Char(' ') => app.toggle_pause(),
        KeyCode::Char('f') => app.force_refresh(),
        KeyCode::Char('r') => app.reset_history(),
        KeyCode::Char('a') => {
            app.compare_fleet = !app.compare_fleet;
            app.set_toast(if app.compare_fleet {
                "Telemetry charts: Fleet Overlay mode"
            } else {
                "Telemetry charts: Single Card mode"
            });
        }
        KeyCode::Char('v') => {
            app.tensix_show_pct = !app.tensix_show_pct;
            app.set_toast(if app.tensix_show_pct {
                "Tensix squares: % numeric overlay ON"
            } else {
                "Tensix squares: pure 16-level fill mode"
            });
        }
        KeyCode::Char('g') => {
            app.tensix_compact = !app.tensix_compact;
            app.set_toast(if app.tensix_compact {
                "Tensix grid: Compact 2×1 squares"
            } else {
                "Tensix grid: Full 4×2 geometric squares"
            });
        }
        KeyCode::Char('s') => match app.export_snapshot() {
            Ok(_) => {}
            Err(err) => app.set_toast(format!("Snapshot export failed: {err}")),
        },
        KeyCode::Char('+') | KeyCode::Char('=') => app.faster_poll(),
        KeyCode::Char('-') | KeyCode::Char('_') => app.slower_poll(),
        KeyCode::Char('1') => app.active_tab = ActiveTab::Overview,
        KeyCode::Char('2') => app.active_tab = ActiveTab::Telemetry,
        KeyCode::Char('3') => app.active_tab = ActiveTab::Tensix,
        KeyCode::Char('4') => app.active_tab = ActiveTab::Silicon,
        KeyCode::Char('5') => app.active_tab = ActiveTab::Pcie,
        KeyCode::Char('6') => app.active_tab = ActiveTab::Processes,
        KeyCode::Char('7') => app.active_tab = ActiveTab::Events,
        KeyCode::Tab => app.active_tab = app.active_tab.next(),
        KeyCode::BackTab => app.active_tab = app.active_tab.prev(),
        KeyCode::Left | KeyCode::Char('h') => app.prev_card(),
        KeyCode::Right | KeyCode::Char('l') => app.next_card(),
        KeyCode::Up | KeyCode::Char('k') => match app.active_tab {
            ActiveTab::Processes => {
                if !app.snapshot.processes.is_empty() {
                    app.selected_proc = (app.selected_proc + app.snapshot.processes.len() - 1)
                        % app.snapshot.processes.len();
                }
            }
            ActiveTab::Events => {
                app.event_scroll = app.event_scroll.saturating_sub(1);
            }
            _ => app.prev_card(),
        },
        KeyCode::Down | KeyCode::Char('j') => match app.active_tab {
            ActiveTab::Processes => {
                if !app.snapshot.processes.is_empty() {
                    app.selected_proc = (app.selected_proc + 1) % app.snapshot.processes.len();
                }
            }
            ActiveTab::Events => {
                if app.event_scroll + 1 < app.events.len() {
                    app.event_scroll += 1;
                }
            }
            _ => app.next_card(),
        },
        KeyCode::PageUp => {
            if app.active_tab == ActiveTab::Processes {
                app.kmd_scroll = app.kmd_scroll.saturating_sub(5);
            } else if app.active_tab == ActiveTab::Events {
                app.event_scroll = app.event_scroll.saturating_sub(5);
            }
        }
        KeyCode::PageDown => {
            if app.active_tab == ActiveTab::Processes {
                let max = app.snapshot.kmd.parameters.len().saturating_sub(1);
                app.kmd_scroll = (app.kmd_scroll + 5).min(max);
            } else if app.active_tab == ActiveTab::Events {
                let max = app.events.len().saturating_sub(1);
                app.event_scroll = (app.event_scroll + 5).min(max);
            }
        }
        _ => {}
    }
}
