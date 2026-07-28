use std::time::Duration;
use tokio::net::TcpListener;
use domain::error::Result;
use api::{AppState, create_router};
use std::str::FromStr;

use pasetors::keys::SymmetricKey;
use pasetors::version4::V4;
use std::sync::Arc;
use infrastructure::{SqliteUserRepo, SqliteLogRepo, SqliteSessionRepo, SqliteAgentRepo, SqliteAlertRepo};

use tokio::sync::broadcast;
use tracing::{info, error};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

use infrastructure::agents::{load_settings, create_agent};
use moka::future::Cache;
use domain::agent::{AgentStatus, AgentRepo, AgentConfig};
use domain::error::AppError;
use seahash::SeaHasher;
use dashmap::DashMap;
use std::hash::{Hash, Hasher};

/// Individual loop for a single agent.
async fn run_agent_loop(config: AgentConfig, state: AppState) {
    let client = reqwest::Client::builder()
        .user_agent("Chronicler/0.1.0")
        .build()
        .expect("failed to create reqwest client");

    info!("Agent loop started for: {}", config.id);

    let mut interval = tokio::time::interval(Duration::from_secs(config.interval_secs));
    let mut is_initial = true;
    
    // We don't tick immediately because we want to start fetching soon,
    // but the loop itself handles the first tick.
    
    loop {
        interval.tick().await;

        // Check if agent is still enabled or exists in DB
        match state.agent_repo.find_by_id(&config.id).await {
            Ok(Some(cfg)) => {
                if !cfg.enabled {
                    break;
                }
                // If interval changed, we'd need to recreate the interval, 
                // but for simplicity we just continue with the old one 
                // until the next loop restart (managed by watcher).
            }
            Ok(None) => break,
            Err(e) => {
                error!("Failed to fetch agent config for {}: {}", config.id, e);
                // Continue with old config for now
            }
        }

        let agent = create_agent(&config, client.clone());
        let mut status = AgentStatus {
            id: config.id.clone(),
            last_run: Some(jiff::Timestamp::now()),
            last_success: false,
            last_error: None,
            last_log_count: 0,
        };

        match agent.run(is_initial).await {
            Ok(logs) => {
                is_initial = false;
                status.last_success = true;
                status.last_log_count = logs.len();

                for log in logs {
                    // Deduplication check: using stable SeaHash
                    let mut hasher = SeaHasher::new();
                    log.source.hash(&mut hasher);
                    log.message.hash(&mut hasher);
                    log.payload.hash(&mut hasher);
                    let hash = hasher.finish();
                    let dedup_key = hash; // Use u64 directly in Cache

                    if state.dedup_cache.get(&dedup_key).await.is_none() {
                        state.dedup_cache.insert(dedup_key, ()).await;

                        if let Err(e) = state.log_repo.save(&log).await {
                            error!("Failed to save log from {}: {}", config.name, e);
                        }
                        
                        state.log_cache.insert(log.id, log.clone()).await;
                        let _ = state.log_broadcast.send(log.clone());

                        // Trigger alert for ERROR level logs
                        if log.level.to_lowercase() == "error" || log.level.to_lowercase() == "critical" {
                            state.trigger_alert(
                                domain::alert::AlertSeverity::Warning,
                                format!("Critical log from {}: {}", log.source, log.message),
                                format!("log:{}", log.id)
                            ).await;
                        }
                    }
                }
            }
            Err(e) => {
                status.last_success = false;
                status.last_error = Some(e.to_string());
                error!("Agent {} failed: {}", config.name, e);

                // Trigger alert for agent failure
                state.trigger_alert(
                    domain::alert::AlertSeverity::Critical,
                    format!("Agent '{}' failed: {}", config.name, e),
                    format!("agent:{}", config.id)
                ).await;
            }
        }
        state.agent_statuses.insert(config.id.clone(), status);
    }
    state.active_agents.remove(&config.id);
    info!("Agent loop terminated for: {}", config.id);
}

/// Orchestrator for all agent tasks.
async fn watch_agents(state: AppState) {
    info!("Starting agents watcher...");
    let mut running_intervals = std::collections::HashMap::new();

    loop {
        match state.agent_repo.find_all().await {
            Ok(agents) => {
                let mut db_agents = std::collections::HashMap::new();
                for config in agents {
                    db_agents.insert(config.id.clone(), config);
                }

                // 1. Terminate/remove active agents that are deleted, disabled, or have changed intervals
                let mut to_remove = Vec::new();
                for entry in state.active_agents.iter() {
                    let id = entry.key();
                    let handle = entry.value();
                    
                    match db_agents.get(id) {
                        Some(cfg) if cfg.enabled => {
                            if let Some(&running_interval) = running_intervals.get(id) {
                                if running_interval != cfg.interval_secs {
                                    info!("Interval changed for agent {} ({} -> {}). Restarting task.", id, running_interval, cfg.interval_secs);
                                    handle.abort();
                                    to_remove.push(id.clone());
                                }
                            }
                        }
                        _ => {
                            info!("Aborting agent task: {}", id);
                            handle.abort();
                            to_remove.push(id.clone());
                        }
                    }
                }
                for id in to_remove {
                    state.active_agents.remove(&id);
                    running_intervals.remove(&id);
                }

                // 2. Spawn new enabled agents
                for (id, config) in db_agents {
                    if config.enabled && !state.active_agents.contains_key(&id) {
                        info!("Spawning task for agent: {} ({}) with interval {}s", config.name, config.id, config.interval_secs);
                        
                        running_intervals.insert(id.clone(), config.interval_secs);
                        let config_clone = config.clone();
                        let state_clone = state.clone();
                        let handle = tokio::spawn(async move {
                            run_agent_loop(config_clone, state_clone).await;
                        });
                        state.active_agents.insert(id, handle);
                    }
                }
            }
            Err(e) => error!("Watcher failed to fetch agents: {}", e),
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

/// Background task that periodically cleans up expired user sessions.
async fn cleanup_sessions(state: AppState) {
    let mut interval = tokio::time::interval(Duration::from_secs(3600)); // Every hour
    loop {
        interval.tick().await;
        info!("Cleaning up expired sessions...");
        if let Err(e) = state.session_repo.delete_expired().await {
            error!("Failed to clean up expired sessions: {}", e);
        }
    }
}

/// Migrates agents from agents.toml to database if the database is empty.
async fn migrate_agents_if_needed(agent_repo: &dyn AgentRepo) -> Result<()> {
    let existing = agent_repo.find_all().await?;
    if !existing.is_empty() {
        return Ok(());
    }

    let settings_path = std::path::Path::new("agents.toml");
    if !settings_path.exists() {
        return Ok(());
    }

    info!("Importing agents from agents.toml...");
    let settings = load_settings(settings_path).await?;
    for agent in settings.agents {
        info!("Importing agent: {}", agent.name);
        agent_repo.save(&agent).await?;
    }
    
    // We don't delete the file automatically for safety, but we could rename it.
    // std::fs::rename(settings_path, "agents.toml.bak")?;

    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    // Initialize tracing
    tracing_subscriber::registry()
        .with(fmt::layer())
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| "api=info,infrastructure=info,domain=info".into()))
        .init();
    
    let paseto_secret = std::env::var("PASETO_SECRET")
        .expect("PASETO_SECRET must be set");
    let secret = SymmetricKey::<V4>::from(paseto_secret.as_bytes())
        .map_err(|e| AppError::TokenError(e))?;
    
    let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://data.db".to_string());
    let connection_options = sqlx::sqlite::SqliteConnectOptions::from_str(&database_url)
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?
        .create_if_missing(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .busy_timeout(std::time::Duration::from_secs(5));
    let pool = sqlx::SqlitePool::connect_with(connection_options).await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;
    sqlx::migrate!("../../migrations").run(&pool).await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

    let agent_repo = Arc::new(SqliteAgentRepo::new(pool.clone()));
    
    // Perform migration if needed
    if let Err(e) = migrate_agents_if_needed(agent_repo.as_ref()).await {
        error!("Migration from TOML failed: {}", e);
    }

    let (tx, _) = broadcast::channel(100);
    let (alert_tx, _) = broadcast::channel(50);

    // Initialize Moka caches
    let log_cache = Cache::builder()
        .max_capacity(1000)
        .time_to_live(Duration::from_secs(3600 * 24)) // 24 hours
        .build();

    let dedup_cache = Cache::builder()
        .max_capacity(10000)
        .time_to_idle(Duration::from_secs(3600 * 12)) // 12 hours
        .build();

    let state = AppState {
        user_repo: Arc::new(SqliteUserRepo::new(pool.clone())),
        session_repo: Arc::new(SqliteSessionRepo::new(pool.clone())),
        log_repo: Arc::new(SqliteLogRepo::new(pool.clone())),
        agent_repo,
        alert_repo: Arc::new(SqliteAlertRepo::new(pool.clone())),
        secret,
        log_broadcast: tx,
        alert_broadcast: alert_tx,
        log_cache,
        dedup_cache,
        agent_statuses: Arc::new(DashMap::new()),
        active_agents: Arc::new(DashMap::new()),
    };

    let state_for_agents = state.clone();
    tokio::spawn(async move {
        watch_agents(state_for_agents).await;
    });

    let state_for_cleanup = state.clone();
    tokio::spawn(async move {
        cleanup_sessions(state_for_cleanup).await;
    });

    let app = create_router(state);
    
    let host = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".to_string());
    let addr = format!("{}:{}", host, port);
    info!("Starting server on {}", addr);
    let listener = TcpListener::bind(addr).await?;
    
    axum::serve(listener, app).await?;

    Ok(())
}
