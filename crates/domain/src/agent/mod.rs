use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use validator::Validate;
use crate::log::Log;
use crate::error::Result;

/// Trait for entities capable of gathering information from external sources.
#[async_trait]
pub trait Agent: Send + Sync {
    /// Returns the unique name of the agent.
    fn name(&self) -> &str;
    /// Executes the agent's logic and returns a list of logs.
    /// `is_initial` is true if this is the first run in the current session.
    async fn run(&self, is_initial: bool) -> Result<Vec<Log>>;
}

/// Interface for agent configuration persistence.
#[async_trait]
pub trait AgentRepo: Send + Sync {
    /// Returns all configured agents.
    async fn find_all(&self) -> Result<Vec<AgentConfig>>;
    /// Finds a specific agent by its ID.
    async fn find_by_id(&self, id: &str) -> Result<Option<AgentConfig>>;
    /// Persists or updates an agent configuration.
    async fn save(&self, config: &AgentConfig) -> Result<()>;
    /// Deletes an agent configuration.
    async fn delete(&self, id: &str) -> Result<()>;
}

/// Configuration for a specific agent.
#[derive(Debug, Serialize, Deserialize, Clone, Validate)]
pub struct AgentConfig {
    /// Unique identifier for the agent.
    #[validate(length(min = 1))]
    pub id: String,
    /// Human-readable name.
    #[validate(length(min = 1))]
    pub name: String,
    /// Whether the agent should be active.
    pub enabled: bool,
    /// Execution frequency in seconds.
    #[validate(range(min = 1, max = 86400))]
    pub interval_secs: u64,
    /// Protocol-specific settings.
    #[validate(nested)]
    pub protocol: ProtocolConfig,
}

/// Supported protocols and their specific configurations.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProtocolConfig {
    /// Standard HTTP(S) request.
    Http {
        /// Target URL.
        url: String,
        /// HTTP Method (GET, POST, etc.).
        method: String,
    },
    /// RSS Feed monitoring.
    Rss {
        /// Feed URL.
        url: String,
    },
}

impl validator::Validate for ProtocolConfig {
    fn validate(&self) -> std::result::Result<(), validator::ValidationErrors> {
        let mut errors = validator::ValidationErrors::new();
        match self {
            ProtocolConfig::Http { url, method } => {
                if url::Url::parse(url).is_err() {
                    let mut err = validator::ValidationError::new("url");
                    err.message = Some(std::borrow::Cow::Borrowed("Invalid URL"));
                    errors.add("url", err);
                }
                if method.len() < 3 {
                    let mut err = validator::ValidationError::new("method");
                    err.message = Some(std::borrow::Cow::Borrowed("Method too short"));
                    errors.add("method", err);
                }
            }
            ProtocolConfig::Rss { url } => {
                if url::Url::parse(url).is_err() {
                    let mut err = validator::ValidationError::new("url");
                    err.message = Some(std::borrow::Cow::Borrowed("Invalid URL"));
                    errors.add("url", err);
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Default, Clone, Validate)]
pub struct AgentsSettings {
    #[validate(nested)]
    pub agents: Vec<AgentConfig>,
}

/// Real-time status of an agent.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AgentStatus {
    /// ID of the agent.
    pub id: String,
    /// When the agent last ran.
    pub last_run: Option<jiff::Timestamp>,
    /// Whether the last run was successful.
    pub last_success: bool,
    /// Error message if the last run failed.
    pub last_error: Option<String>,
    /// Total logs collected in the last run.
    pub last_log_count: usize,
}
