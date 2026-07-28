pub mod extractor;
pub mod auth;
pub mod admin;
pub mod tests;
pub mod error;

use axum::{Router, response::{Sse, sse::{Event, KeepAlive}}, routing::{get, post, delete}, Json};
use axum::extract::State;
use futures_util::Stream;
use crate::error::{ApiResult, ApiError};
use domain::error::AppError;
use domain::agent::{AgentRepo, AgentStatus};
use domain::alert::{Alert, AlertRepo, AlertSeverity};
use std::str::FromStr;

use pasetors::keys::SymmetricKey;
use pasetors::version4::V4;
use std::sync::Arc;
use domain::user::{UserRepo, SessionRepo};
use domain::log::{Log, LogRepo};

use tokio::sync::broadcast;
use moka::future::Cache;
use dashmap::DashMap;
use uuid::Uuid;

/// Shared application state accessible to all request handlers.
#[derive(Clone)]
pub struct AppState {
    /// Thread-safe pointer to the user repository.
    pub user_repo: Arc<dyn UserRepo + Send + Sync>,
    /// Thread-safe pointer to the session repository.
    pub session_repo: Arc<dyn SessionRepo + Send + Sync>,
    /// Thread-safe pointer to the log repository.
    pub log_repo: Arc<dyn LogRepo + Send + Sync>,
    /// Thread-safe pointer to the agent repository.
    pub agent_repo: Arc<dyn AgentRepo + Send + Sync>,
    /// Thread-safe pointer to the alert repository.
    pub alert_repo: Arc<dyn AlertRepo + Send + Sync>,
    /// Secret key used for PASETO token encryption/decryption.
    pub secret: SymmetricKey<V4>,
    /// Broadcast channel for real-time log updates (SSE).
    pub log_broadcast: broadcast::Sender<Log>,
    /// Broadcast channel for real-time alerts.
    pub alert_broadcast: broadcast::Sender<Alert>,
    /// In-memory cache for recent logs (TTL based).
    pub log_cache: Cache<uuid::Uuid, Log>,
    /// In-memory cache for log deduplication (SeaHash based).
    pub dedup_cache: Cache<u64, ()>,
    /// Real-time health tracking for agents.
    pub agent_statuses: Arc<DashMap<String, AgentStatus>>,
    /// Active agent tasks (for orchestration).
    pub active_agents: Arc<DashMap<String, tokio::task::JoinHandle<()>>>,
}

impl AppState {
    pub async fn trigger_alert(&self, severity: AlertSeverity, message: String, source: String) {
        let alert = Alert {
            id: uuid::Uuid::now_v7(),
            timestamp: jiff::Timestamp::now(),
            severity,
            message,
            source,
            acknowledged: false,
        };
        
        if let Err(e) = self.alert_repo.save(&alert).await {
            tracing::error!("Failed to save alert: {}", e);
        }
        
        let _ = self.alert_broadcast.send(alert);
    }
}

pub fn create_router(state: AppState) -> Router {
    Router::new()
        .route("/hello", get(hello))
        .route("/sse", get(sse_render))
        .route("/login", post(auth::login))
        .route("/register", post(auth::register))
        .route("/logout", post(auth::logout))
        .route("/me", get(auth::me))
        .route("/sessions", get(auth::list_sessions).delete(auth::revoke_all_sessions))
        .route("/sessions/{id}", delete(auth::revoke_session))
        .route("/admin/agents", get(admin::get_agents).post(admin::update_agents))
        .route("/admin/agents/{id}", delete(admin::delete_agent))
        .route("/logs", get(get_logs))
        .route("/logs/stats", get(get_log_stats))
        .route("/alerts", get(get_alerts))
        .route("/alerts/{id}/ack", post(acknowledge_alert))
        .route("/alerts/sse", get(sse_alerts))
        .with_state(state)
}

async fn get_log_stats(State(state): State<AppState>) -> ApiResult<Json<Vec<domain::log::LogStat>>> {
    let stats = state.log_repo.get_stats().await.map_err(ApiError::from)?;
    Ok(Json(stats))
}

async fn hello() -> &'static str {
    "Hello, World!"
}

async fn sse_render(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Sse<impl Stream<Item = Result<Event, AppError>>> {
    let mut rx = state.log_broadcast.subscribe();
    
    // Check for Last-Event-ID header (standard SSE reconnection)
    let last_event_id = headers.get("Last-Event-ID")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| jiff::Timestamp::from_str(s).ok());

    // Get logs to send as initial batch
    let mut logs_to_send = if let Some(last_ts) = last_event_id {
        // Find logs newer than last_ts in cache
        state.log_cache.iter()
            .map(|(_, v)| v)
            .filter(|l| l.timestamp > last_ts)
            .collect::<Vec<Log>>()
    } else {
        // Send all cached logs if no ID provided
        state.log_cache.iter().map(|(_, v)| v).collect()
    };
    
    logs_to_send.sort_by_key(|l| l.timestamp);

    let stream = async_stream::stream!({
        // First, send the initial batch
        for log in logs_to_send {
            let data = serde_json::to_string(&log).unwrap_or_else(|_| "error".to_string());
            yield Ok(Event::default()
                .id(log.timestamp.to_string()) // Set the event ID for future reconnections
                .data(data));
        }

        // Then, continue with real-time updates
        while let Ok(log) = rx.recv().await {
            let data = serde_json::to_string(&log).unwrap_or_else(|_| "error".to_string());
            yield Ok(Event::default()
                .id(log.timestamp.to_string())
                .data(data));
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[derive(serde::Deserialize)]
pub struct LogQuery {
    pub q: Option<String>,
    pub limit: Option<i64>,
}

async fn get_logs(
    State(state): State<AppState>,
    axum::extract::Query(query): axum::extract::Query<LogQuery>,
) -> ApiResult<Json<Vec<Log>>> {
    let limit = query.limit.unwrap_or(100);
    
    let logs = if let Some(q) = query.q {
        if q.trim().is_empty() {
            state.log_repo.get_latest(limit).await?
        } else {
            state.log_repo.search(&q, limit).await?
        }
    } else {
        state.log_repo.get_latest(limit).await?
    };
    
    Ok(Json(logs))
}

async fn get_alerts(State(state): State<AppState>) -> ApiResult<Json<Vec<Alert>>> {
    let alerts = state.alert_repo.find_all_unacknowledged().await?;
    Ok(Json(alerts))
}

async fn acknowledge_alert(
    State(state): State<AppState>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> ApiResult<()> {
    state.alert_repo.acknowledge(id).await?;
    Ok(())
}

async fn sse_alerts(State(state): State<AppState>) -> Sse<impl Stream<Item = Result<Event, AppError>>> {
    let mut rx = state.alert_broadcast.subscribe();
    
    let stream = async_stream::stream!({
        while let Ok(alert) = rx.recv().await {
            let data = serde_json::to_string(&alert).unwrap_or_else(|_| "error".to_string());
            yield Ok(Event::default().data(data));
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}
