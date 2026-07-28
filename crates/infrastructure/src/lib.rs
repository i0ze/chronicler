//! # Chronicler Infrastructure
//!
//! Concrete implementations of repository traits using SQLx and SQLite.

use async_trait::async_trait;
use domain::user::{User, UserRepo, UserRole, UserSession, SessionRepo};
use domain::log::{Log, LogRepo, LogStat};
use domain::error::{Result, AppError};
use sqlx::SqlitePool;
use jiff_sqlx::Timestamp;
use uuid::Uuid;
use std::str::FromStr;

use domain::agent::{AgentConfig, AgentRepo, ProtocolConfig};
use domain::alert::{Alert, AlertRepo, AlertSeverity};
pub mod agents;

/// SQLite-backed implementation of the `AgentRepo`.
pub struct SqliteAgentRepo {
    pool: SqlitePool,
}

impl SqliteAgentRepo {
    /// Creates a new agent repository with the provided SQLite pool.
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AgentRepo for SqliteAgentRepo {
    async fn find_all(&self) -> Result<Vec<AgentConfig>> {
        let rows = sqlx::query!(
            r#"SELECT id, name, enabled, interval_secs, protocol_type, url, method FROM agents"#
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        let mut agents = Vec::new();
        for r in rows {
            let protocol = if r.protocol_type == "http" {
                ProtocolConfig::Http {
                    url: r.url,
                    method: r.method.unwrap_or_else(|| "GET".to_string()),
                }
            } else {
                ProtocolConfig::Rss { url: r.url }
            };

            agents.push(AgentConfig {
                id: r.id,
                name: r.name,
                enabled: r.enabled,
                interval_secs: r.interval_secs as u64,
                protocol,
            });
        }
        Ok(agents)
    }

    async fn find_by_id(&self, id: &str) -> Result<Option<AgentConfig>> {
        let row = sqlx::query!(
            r#"SELECT id, name, enabled, interval_secs, protocol_type, url, method FROM agents WHERE id = ?"#,
            id
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        if let Some(r) = row {
            let protocol = if r.protocol_type == "http" {
                ProtocolConfig::Http {
                    url: r.url,
                    method: r.method.unwrap_or_else(|| "GET".to_string()),
                }
            } else {
                ProtocolConfig::Rss { url: r.url }
            };

            Ok(Some(AgentConfig {
                id: r.id,
                name: r.name,
                enabled: r.enabled,
                interval_secs: r.interval_secs as u64,
                protocol,
            }))
        } else {
            Ok(None)
        }
    }

    async fn save(&self, config: &AgentConfig) -> Result<()> {
        let (protocol_type, url, method) = match &config.protocol {
            ProtocolConfig::Http { url, method } => ("http", url.clone(), Some(method.clone())),
            ProtocolConfig::Rss { url } => ("rss", url.clone(), None),
        };

        let interval_secs = config.interval_secs as i64;
        sqlx::query!(
            r#"INSERT INTO agents (id, name, enabled, interval_secs, protocol_type, url, method) 
               VALUES (?, ?, ?, ?, ?, ?, ?)
               ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               enabled = excluded.enabled,
               interval_secs = excluded.interval_secs,
               protocol_type = excluded.protocol_type,
               url = excluded.url,
               method = excluded.method"#,
            config.id,
            config.name,
            config.enabled,
            interval_secs,
            protocol_type,
            url,
            method
        )
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        Ok(())
    }

    async fn delete(&self, id: &str) -> Result<()> {
        sqlx::query!("DELETE FROM agents WHERE id = ?", id)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::InfrastructureError(e.to_string()))?;
        Ok(())
    }
}

/// SQLite-backed implementation of the `AlertRepo`.
pub struct SqliteAlertRepo {
    pool: SqlitePool,
}

impl SqliteAlertRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AlertRepo for SqliteAlertRepo {
    async fn save(&self, alert: &Alert) -> Result<()> {
        let ts = jiff_sqlx::Timestamp::from(alert.timestamp);
        let severity = format!("{:?}", alert.severity);
        sqlx::query!(
            "INSERT INTO alerts (id, timestamp, severity, message, source, acknowledged) VALUES (?, ?, ?, ?, ?, ?)",
            alert.id,
            ts,
            severity,
            alert.message,
            alert.source,
            alert.acknowledged
        )
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;
        Ok(())
    }

    async fn find_all_unacknowledged(&self) -> Result<Vec<Alert>> {
        let rows = sqlx::query!(
            r#"SELECT id as "id: uuid::Uuid", timestamp as "timestamp: jiff_sqlx::Timestamp", severity, message, source, acknowledged FROM alerts WHERE acknowledged = 0 ORDER BY timestamp DESC"#
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        let alerts = rows.into_iter().map(|r| {
            let severity = match r.severity.as_str() {
                "Critical" => AlertSeverity::Critical,
                "Warning"  => AlertSeverity::Warning,
                _          => AlertSeverity::Info,
            };
            Alert {
                id: r.id,
                timestamp: r.timestamp.into(),
                severity,
                message: r.message,
                source: r.source,
                acknowledged: r.acknowledged,
            }
        }).collect();

        Ok(alerts)
    }

    async fn acknowledge(&self, id: Uuid) -> Result<()> {
        sqlx::query!("UPDATE alerts SET acknowledged = 1 WHERE id = ?", id)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::InfrastructureError(e.to_string()))?;
        Ok(())
    }

    async fn delete_old(&self, older_than: jiff::Timestamp) -> Result<()> {
        let ts = jiff_sqlx::Timestamp::from(older_than);
        sqlx::query!("DELETE FROM alerts WHERE timestamp < ?", ts)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::InfrastructureError(e.to_string()))?;
        Ok(())
    }
}

/// SQLite-backed implementation of the `UserRepo`.
pub struct SqliteUserRepo {
    pool: SqlitePool,
}

impl SqliteUserRepo {
    /// Creates a new user repository with the provided SQLite pool.
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn map_role(role: &str) -> UserRole {
    match role {
        "Admin" => UserRole::Admin,
        _ => UserRole::User,
    }
}

fn role_to_string(role: UserRole) -> &'static str {
    match role {
        UserRole::Admin => "Admin",
        UserRole::User => "User",
    }
}

#[async_trait]
impl UserRepo for SqliteUserRepo {
    async fn find_by_id(&self, id: i64) -> Result<Option<User>> {
        let row = sqlx::query!(
            r#"SELECT id as "id!", login as "login!", password_hash as "password_hash!", role as "role!" FROM user WHERE id = ?"#,
            id
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        Ok(row.map(|r| User {
            id: r.id,
            login: r.login,
            password_hash: r.password_hash,
            role: map_role(&r.role),
        }))
    }

    async fn find_by_login(&self, login: &str) -> Result<Option<User>> {
        let row = sqlx::query!(
            r#"SELECT id as "id!", login as "login!", password_hash as "password_hash!", role as "role!" FROM user WHERE login = ?"#,
            login
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        Ok(row.map(|r| User {
            id: r.id,
            login: r.login,
            password_hash: r.password_hash,
            role: map_role(&r.role),
        }))
    }

    async fn save(&self, user: &User) -> Result<i64> {
        let role_str = role_to_string(user.role);
        let id = sqlx::query!(
            "INSERT INTO user (login, password_hash, role) VALUES (?, ?, ?)",
            user.login,
            user.password_hash,
            role_str
        )
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?
        .last_insert_rowid();
        Ok(id)
    }
}

/// SQLite-backed implementation of the `LogRepo`.
pub struct SqliteLogRepo {
    pool: SqlitePool,
}

impl SqliteLogRepo {
    /// Creates a new log repository with the provided SQLite pool.
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl LogRepo for SqliteLogRepo {
    async fn save(&self, log: &Log) -> Result<()> {
        let ts = Timestamp::from(log.timestamp);
        sqlx::query!(
            "INSERT INTO logs (id, timestamp, source, level, message, payload) VALUES (?, ?, ?, ?, ?, ?)",
            log.id,
            ts,
            log.source,
            log.level,
            log.message,
            log.payload
        )
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;
        Ok(())
    }

    async fn get_latest(&self, limit: i64) -> Result<Vec<Log>> {
        let rows = sqlx::query!(
            r#"SELECT id as "id: uuid::Uuid", timestamp as "timestamp: Timestamp", source, level, message, payload FROM logs ORDER BY timestamp DESC LIMIT ?"#,
            limit
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        let logs = rows.into_iter().map(|row| {
            Log {
                id: row.id,
                timestamp: row.timestamp.into(),
                source: row.source,
                level: row.level,
                message: row.message,
                payload: row.payload,
            }
        }).collect();

        Ok(logs)
    }

    async fn search(&self, query: &str, limit: i64) -> Result<Vec<Log>> {
        let rows = sqlx::query!(
            r#"
            SELECT 
                l.id as "id: uuid::Uuid", 
                l.timestamp as "timestamp: Timestamp", 
                l.source, 
                l.level, 
                l.message, 
                l.payload 
            FROM logs l
            JOIN logs_fts f ON l.id = f.id
            WHERE logs_fts MATCH ?
            ORDER BY rank
            LIMIT ?
            "#,
            query,
            limit
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        let logs = rows.into_iter().map(|row| {
            Log {
                id: row.id,
                timestamp: row.timestamp.into(),
                source: row.source,
                level: row.level,
                message: row.message,
                payload: row.payload,
            }
        }).collect();

        Ok(logs)
    }

    async fn get_stats(&self) -> Result<Vec<LogStat>> {
        let rows = sqlx::query!(
            r#"SELECT bucket, count FROM log_stats WHERE bucket > strftime('%Y-%m-%dT%H:00:00Z', 'now', '-24 hours') ORDER BY bucket ASC"#
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        let mut stats = Vec::new();
        for r in rows {
            let bucket_str = r.bucket.unwrap_or_default();
            let bucket = jiff::Timestamp::from_str(&bucket_str).unwrap_or_else(|_| jiff::Timestamp::now());
            stats.push(LogStat {
                bucket,
                count: r.count as i64,
            });
        }

        Ok(stats)
    }
}

/// SQLite-backed implementation of the `SessionRepo`.
pub struct SqliteSessionRepo {
    pool: SqlitePool,
}

impl SqliteSessionRepo {
    /// Creates a new session repository with the provided SQLite pool.
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SessionRepo for SqliteSessionRepo {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<UserSession>> {
        let row = sqlx::query!(
            r#"SELECT id as "id: Uuid", user_id, user_agent, ip_address, expires_at as "expires_at: Timestamp" FROM user_sessions WHERE id = ?"#,
            id
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        Ok(row.map(|r| UserSession {
            id: r.id,
            user_id: r.user_id,
            user_agent: r.user_agent,
            ip_address: r.ip_address,
            expires_at: r.expires_at.into(),
        }))
    }

    async fn find_by_user_id(&self, user_id: i64) -> Result<Vec<UserSession>> {
        let rows = sqlx::query!(
            r#"SELECT id as "id: Uuid", user_id, user_agent, ip_address, expires_at as "expires_at: Timestamp" FROM user_sessions WHERE user_id = ? ORDER BY expires_at DESC"#,
            user_id
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        Ok(rows.into_iter().map(|r| UserSession {
            id: r.id,
            user_id: r.user_id,
            user_agent: r.user_agent,
            ip_address: r.ip_address,
            expires_at: r.expires_at.into(),
        }).collect())
    }

    async fn save(&self, session: &UserSession) -> Result<()> {
        let expires_at = Timestamp::from(session.expires_at);
        sqlx::query!(
            "INSERT INTO user_sessions (id, user_id, user_agent, ip_address, expires_at) VALUES (?, ?, ?, ?, ?)",
            session.id,
            session.user_id,
            session.user_agent,
            session.ip_address,
            expires_at
        )
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::InfrastructureError(e.to_string()))?;
        Ok(())
    }

    async fn delete(&self, id: Uuid) -> Result<()> {
        sqlx::query!("DELETE FROM user_sessions WHERE id = ?", id)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::InfrastructureError(e.to_string()))?;
        Ok(())
    }

    async fn delete_for_user(&self, user_id: i64) -> Result<()> {
        sqlx::query!("DELETE FROM user_sessions WHERE user_id = ?", user_id)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::InfrastructureError(e.to_string()))?;
        Ok(())
    }

    async fn delete_expired(&self) -> Result<()> {
        let now = Timestamp::from(jiff::Timestamp::now());
        sqlx::query!("DELETE FROM user_sessions WHERE expires_at < ?", now)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::InfrastructureError(e.to_string()))?;
        Ok(())
    }
}
