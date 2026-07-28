use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;
use crate::error::Result;

use serde::{Deserialize, Serialize};

/// Represents a single event recorded by an agent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Log {
    /// Unique identifier (UUID v7).
    pub id: Uuid,
    /// Moment when the event occurred.
    pub timestamp: Timestamp,
    /// Source agent name.
    pub source: String,
    /// Severity level (info, warn, error).
    pub level: String,
    /// Human-readable message.
    pub message: String,
    /// Optional structured data or content.
    pub payload: Option<String>,
}

impl Log {
    /// Creates a new log entry with a fresh UUID v7.
    pub fn new(
        timestamp: Timestamp,
        source: String,
        level: String,
        message: String,
        payload: Option<String>
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            timestamp,
            source,
            level,
            message,
            payload
        }
    }
}

/// Interface for persisting and retrieving log entries.
#[async_trait]
pub trait LogRepo {
    /// Saves a log entry to the persistent storage.
    async fn save(&self, log: &Log) -> Result<()>;
    /// Returns the latest logs up to the specified limit.
    async fn get_latest(&self, limit: i64) -> Result<Vec<Log>>;
    /// Searches logs using full-text search.
    async fn search(&self, query: &str, limit: i64) -> Result<Vec<Log>>;
    /// Returns hourly statistics for logs ingested in the last 24 hours.
    async fn get_stats(&self) -> Result<Vec<LogStat>>;
}

/// Statistics about log collection over time.
#[derive(Debug, Serialize, Deserialize)]
pub struct LogStat {
    pub bucket: Timestamp,
    pub count: i64,
}