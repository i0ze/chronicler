mod app;
mod ui;
mod api;
mod components;

use std::time::Duration;
use color_eyre::Result;
use crossterm::event::{self, Event};
use domain::log::Log;
use tokio::sync::mpsc;

use crate::app::App;

#[tokio::main]
async fn main() -> Result<()> {
    color_eyre::install()?;
    let terminal = ratatui::init();
    
    let mut app = App::new("http://127.0.0.1:3000".into());
    let (log_tx, mut log_rx) = mpsc::channel::<Log>(100);
    let (alert_tx, mut alert_rx) = mpsc::channel::<domain::alert::Alert>(50);

    // Try to restore session before starting main loop
    let _ = app.try_restore_session(log_tx.clone(), alert_tx.clone()).await;

    let res = run_app(&mut app, terminal, log_tx, &mut log_rx, alert_tx, &mut alert_rx).await;
    
    ratatui::restore();
    res
}

async fn run_app(
    app: &mut App,
    mut terminal: ratatui::DefaultTerminal,
    log_tx: mpsc::Sender<Log>,
    log_rx: &mut mpsc::Receiver<Log>,
    alert_tx: mpsc::Sender<domain::alert::Alert>,
    alert_rx: &mut mpsc::Receiver<domain::alert::Alert>,
) -> Result<()> {
    let mut refresh_interval = tokio::time::interval(Duration::from_secs(10));

    loop {
        if app.should_quit {
            break;
        }

        terminal.draw(|frame| ui::draw(app, frame))?;

        tokio::select! {
            _ = refresh_interval.tick() => {
                let _ = app.refresh_agents().await;
                let _ = app.refresh_stats().await;
            }
            Some(log) = log_rx.recv() => {
                app.logs.push(log);
                if app.logs.len() > 1000 {
                    app.logs.remove(0);
                }
            }
            Some(alert) = alert_rx.recv() => {
                app.alerts.push(alert);
            }
            _ = tokio::time::sleep(Duration::from_millis(50)) => {
                if event::poll(Duration::from_millis(0))? {
                    if let Event::Key(key) = event::read()? {
                        app.handle_key(key, log_tx.clone(), alert_tx.clone()).await?;
                    }
                }
            }
        }
    }

    Ok(())
}

