use std::io::{self, IsTerminal, Stdout};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use clap::Parser;
use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use tt_top::app::App;
use tt_top::cli::{Cli, format_once_report, print_themes_list};
use tt_top::config::UserConfig;
use tt_top::health::{HealthGateOptions, evaluate_health_gate};
use tt_top::telemetry::{CollectorOptions, TelemetrySource};
use tt_top::ui;

fn main() -> Result<()> {
    let cli = Cli::parse();

    if cli.list_themes {
        print_themes_list();
        return Ok(());
    }

    let mut cfg = if cli.no_config {
        UserConfig::default()
    } else {
        UserConfig::load()
    };

    if let Some(theme) = cli.theme {
        cfg.theme = theme.slug().to_string();
    }
    if let Some(interval) = cli.interval {
        cfg.poll_interval_ms = interval.clamp(50, 10_000);
    }
    if let Some(rate) = cli.kwh_rate
        && rate.is_finite()
        && rate >= 0.0
    {
        cfg.kwh_rate_usd = rate;
    }

    let mut source = if let Some(ref replay_path) = cli.replay {
        TelemetrySource::from_replay_csv(replay_path)?
    } else {
        TelemetrySource::with_options(
            cli.demo,
            CollectorOptions {
                bar0_probe: cli.bar0,
                fw_dir: cli.fw_dir,
                watch_metrics: cli.watch_metrics,
            },
        )
    };

    if cli.check {
        if let Some(mt) = cli.max_temp
            && (!mt.is_finite() || mt <= 0.0 || mt > 200.0)
        {
            bail!("--max-temp must be a finite temperature in (0, 200] °C");
        }
        let snap = source.collect();
        let report = evaluate_health_gate(
            &snap,
            &HealthGateOptions {
                max_temp_c: cli.max_temp,
                allow_degraded_link: cli.allow_degraded_link,
            },
        );
        if cli.json {
            println!("{}", serde_json::to_string_pretty(&report)?);
        } else {
            print!("{}", report.format_human());
        }
        if !report.passed {
            std::process::exit(2);
        }
        return Ok(());
    }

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

    let mut app = App::from_config(source, cfg, cli.card, !cli.no_config);

    if let Some(rec_path) = cli.record {
        app.attach_recorder(Some(rec_path))?;
    }

    if let Some(ref addr) = cli.prometheus {
        let bound = app.attach_prometheus(addr)?;
        if cli.prometheus_only {
            eprintln!(
                "tt-top v{} Prometheus exporter listening on http://{bound}/metrics (poll: {})",
                env!("CARGO_PKG_VERSION"),
                app.refresh_rate_label()
            );
            loop {
                thread::sleep(Duration::from_millis(app.poll_interval_ms));
                app.refresh();
            }
        }
    }

    if !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        bail!(
            "Interactive TUI requires a TTY. Use `tt-top --once`, `tt-top --json`, or `--prometheus <addr> --prometheus-only` for non-interactive mode."
        );
    }

    run_tui(&mut app)
}

fn setup_terminal() -> Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    if let Err(err) = execute!(stdout, EnterAlternateScreen, EnableMouseCapture) {
        let _ = disable_raw_mode();
        return Err(err.into());
    }
    let backend = CrosstermBackend::new(stdout);
    match Terminal::new(backend).and_then(|mut t| {
        t.clear()?;
        Ok(t)
    }) {
        Ok(terminal) => Ok(terminal),
        Err(err) => {
            let _ = disable_raw_mode();
            let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen);
            Err(err.into())
        }
    }
}

fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<Stdout>>) {
    let _ = disable_raw_mode();
    let _ = execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        LeaveAlternateScreen
    );
    let _ = terminal.show_cursor();
}

fn run_tui(app: &mut App) -> Result<()> {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen);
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
            .min(Duration::from_millis(40));

        if event::poll(timeout)? {
            match event::read()? {
                Event::Key(key)
                    if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) =>
                {
                    app.handle_key(key);
                }
                Event::Mouse(mouse) => {
                    app.handle_mouse(mouse);
                }
                _ => {}
            }
        }

        if last_tick.elapsed() >= tick_duration {
            app.refresh();
            last_tick = Instant::now();
        }
    }

    Ok(())
}
