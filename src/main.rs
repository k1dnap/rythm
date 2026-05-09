mod app;
mod audio_engine;
mod error;
mod player;
mod playlist;
mod ui;

use std::time::Duration;

use app::{App, PlayerCommand};
use clap::Parser;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::DefaultTerminal;
use tokio::sync::mpsc;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

const EVENT_POLL_INTERVAL: Duration = Duration::from_millis(20);
const RENDER_INTERVAL: Duration = Duration::from_millis(16);

#[derive(Parser, Debug)]
#[command(name = "rythm", version, about = "A high-performance TUI music player")]
struct Cli {
    /// Optional directory or file to load on startup
    #[arg(default_value = ".")]
    path: String,
}

fn key_to_command(code: KeyCode) -> Option<PlayerCommand> {
    match code {
        KeyCode::Char('q') => Some(PlayerCommand::Quit),
        KeyCode::Char(' ') | KeyCode::Char('p') => Some(PlayerCommand::PlayPause),
        KeyCode::Char('s') => Some(PlayerCommand::Stop),
        KeyCode::Char('+') | KeyCode::Char('=') => Some(PlayerCommand::VolumeUp),
        KeyCode::Char('-') => Some(PlayerCommand::VolumeDown),
        KeyCode::Up | KeyCode::Char('k') => Some(PlayerCommand::NavigateUp),
        KeyCode::Down | KeyCode::Char('j') => Some(PlayerCommand::NavigateDown),
        KeyCode::Enter => Some(PlayerCommand::PlaySelected),
        KeyCode::Char('h') => Some(PlayerCommand::ToggleHelp),
        KeyCode::Char('m') => Some(PlayerCommand::TogglePlayMode),
        KeyCode::Left | KeyCode::Char(',') => Some(PlayerCommand::PreviousTrack),
        KeyCode::Right | KeyCode::Char('.') => Some(PlayerCommand::NextTrack),
        _ => None,
    }
}

async fn run_event_loop(app: &mut App, terminal: &mut DefaultTerminal) -> anyhow::Result<()> {
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<PlayerCommand>();

    tokio::task::spawn_blocking(move || {
        loop {
            if !event::poll(EVENT_POLL_INTERVAL).unwrap_or(false) {
                continue;
            }

            let ev = match event::read() {
                Ok(ev) => ev,
                Err(_) => break,
            };

            match ev {
                Event::Key(key) if key.kind != KeyEventKind::Release => {
                    if let Some(cmd) = key_to_command(key.code) {
                        if cmd_tx.send(cmd).is_err() {
                            break;
                        }
                    }
                }
                Event::Resize(_, _) => {}
                _ => {}
            }
        }
    });

    let mut render_tick = tokio::time::interval(RENDER_INTERVAL);

    loop {
        tokio::select! {
            biased;

            Some(cmd) = cmd_rx.recv() => {
                if !app.handle_command(cmd).await {
                    break;
                }
            }

            _ = render_tick.tick() => {
                app.drain_progress();
                let state = app.state();
                terminal
                    .draw(|frame| ui::render(frame, &state))
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
            }
        }
    }

    Ok(())
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cli = Cli::parse();
    let rt = tokio::runtime::Runtime::new()?;

    rt.block_on(async {
        let mut app = App::new(cli.path).await.map_err(|e| anyhow::anyhow!(e))?;
        let mut terminal = ratatui::init();
        let result = run_event_loop(&mut app, &mut terminal).await;
        ratatui::restore();
        result
    })
}
