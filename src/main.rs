use std::io::{self, IsTerminal, Stdout};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use clap::Parser;
use crossterm::event::{self, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use tt_top::app::App;
use tt_top::cli::{Cli, format_once_report, print_themes_list};
use tt_top::telemetry::TelemetrySource;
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

    if !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        bail!(
            "Interactive TUI requires a TTY. Use `tt-top --once` or `tt-top --json` for non-interactive/piped output."
        );
    }

    let mut app = App::new(source, cli.theme, interval, cli.card);
    run_tui(&mut app)
}

fn setup_terminal() -> Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    if let Err(err) = execute!(stdout, EnterAlternateScreen) {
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
            let _ = execute!(io::stdout(), LeaveAlternateScreen);
            Err(err.into())
        }
    }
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
            && matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat)
        {
            app.handle_key(key);
        }

        if last_tick.elapsed() >= tick_duration {
            app.refresh();
            last_tick = Instant::now();
        }
    }

    Ok(())
}
