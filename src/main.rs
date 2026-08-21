use std::io::{self, Stdout};
use std::time::Duration;

use cbm_rs::app::App;
use cbm_rs::stats::Reader;
use cbm_rs::ui;
use clap::Parser;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::Terminal;

/// Display the current traffic on all network devices
#[derive(Parser)]
#[command(name = "cbm-rs", version, about)]
struct Cli;

type Tui = Terminal<CrosstermBackend<Stdout>>;

fn main() -> std::process::ExitCode {
    Cli::parse();
    install_panic_hook();
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("cbm-rs: {err}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<()> {
    let mut terminal = setup_terminal()?;
    let result = app_loop(&mut terminal);
    restore_terminal(&mut terminal)?;
    result
}

fn setup_terminal() -> io::Result<Tui> {
    let mut stdout = io::stdout();
    ratatui::crossterm::terminal::enable_raw_mode()?;
    ratatui::crossterm::execute!(stdout, ratatui::crossterm::terminal::EnterAlternateScreen)?;
    Terminal::new(CrosstermBackend::new(stdout))
}

/// Restore cooked mode and the primary screen on panic, then hand off
/// to the previous hook so the panic message still prints. Best-effort:
/// a panic hook must not panic itself. Harmless when raw mode was never
/// enabled or the alternate screen was already left.
fn install_panic_hook() {
    let prior = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = ratatui::crossterm::terminal::disable_raw_mode();
        let _ = ratatui::crossterm::execute!(
            std::io::stdout(),
            ratatui::crossterm::terminal::LeaveAlternateScreen,
            ratatui::crossterm::cursor::Show
        );
        prior(info);
    }));
}

/// Restore cooked mode and the primary screen on normal and error
/// returns. Panics are covered by the hook `main` installs first.
fn restore_terminal(terminal: &mut Tui) -> io::Result<()> {
    ratatui::crossterm::terminal::disable_raw_mode()?;
    ratatui::crossterm::execute!(
        terminal.backend_mut(),
        ratatui::crossterm::terminal::LeaveAlternateScreen
    )?;
    terminal.show_cursor()
}

fn app_loop(terminal: &mut Tui) -> io::Result<()> {
    let mut app = App::new();
    let mut reader = Reader::new();

    loop {
        // Wait for a key press for at most one update interval, then
        // sample and redraw — same tick semantics as cbm's
        // timeout(interval) + getch() loop.
        if event::poll(Duration::from_millis(app.interval_ms))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    // Selection moves within the visible list.
                    let visible = app.visible_interfaces(reader.interfaces());
                    if !app.handle_key(key, &visible) {
                        return Ok(());
                    }
                }
            }
        }

        reader.update()?;
        let visible = app.visible_interfaces(reader.interfaces());
        terminal.draw(|f| ui::draw(f, &app, &reader, &visible))?;
    }
}
