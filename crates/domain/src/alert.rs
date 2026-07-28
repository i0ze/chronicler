use serde::{Deserialize, Serialize};
use jiff::Timestamp;
use uuid::Uuid;
use async_trait::async_trait;
use crate::error::Result;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum AlertSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Alert {
    pub id: Uuid,
    pub timestamp: Timestamp,
    pub severity: AlertSeverity,
    pub message: String,
    pub source: String, // e.g. "agent:123" or "log:uuid"
    pub acknowledged: bool,
}

#[async_trait]
pub trait AlertRepo: Send + Sync {
    async fn save(&self, alert: &Alert) -> Result<()>;
    async fn find_all_unacknowledged(&self) -> Result<Vec<Alert>>;
    async fn acknowledge(&self, id: Uuid) -> Result<()>;
    async fn delete_old(&self, older_than: Timestamp) -> Result<()>;
}
