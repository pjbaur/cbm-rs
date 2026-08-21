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

/// Restore cooked mode and the primary screen. Called on every exit
/// path so a crash never leaves the terminal broken.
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
