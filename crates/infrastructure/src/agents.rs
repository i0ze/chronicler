use async_trait::async_trait;
use domain::agent::{Agent, AgentConfig, ProtocolConfig, AgentsSettings};
use domain::log::Log;
use domain::error::{Result, AppError};
use jiff::Timestamp;
use std::path::Path;
use std::sync::Arc;
use tokio::fs;

/// Agent that performs HTTP(S) requests.
pub struct HttpAgent {
    name: String,
    client: reqwest::Client,
    url: String,
    method: String,
}

impl HttpAgent {
    /// Creates a new HTTP agent.
    pub fn new(name: String, client: reqwest::Client, url: String, method: String) -> Self {
        Self { name, client, url, method }
    }
}

#[async_trait]
impl Agent for HttpAgent {
    fn name(&self) -> &str {
        &self.name
    }

    async fn run(&self, _is_initial: bool) -> Result<Vec<Log>> {
        let method = reqwest::Method::from_bytes(self.method.as_bytes())
            .map_err(|_| AppError::Internal("Invalid HTTP method".to_string()))?;
        
        let response = self.client.request(method, &self.url)
            .send()
            .await
            .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        let status = response.status();
        if !status.is_success() {
            return Err(AppError::InfrastructureError(format!("HTTP request failed with status: {}", status)));
        }

        let body = response.text().await.unwrap_or_default();

        Ok(vec![Log::new(
            Timestamp::now(),
            self.name.clone(),
            "info".to_string(),
            format!("HTTP {} {} returned {}", self.method, self.url, status),
            Some(body)
        )])
    }
}

/// Agent that monitors RSS feeds.
pub struct RssAgent {
    name: String,
    client: reqwest::Client,
    url: String,
}

impl RssAgent {
    /// Creates a new RSS agent.
    pub fn new(name: String, client: reqwest::Client, url: String) -> Self {
        Self { name, client, url }
    }
}

#[async_trait]
impl Agent for RssAgent {
    fn name(&self) -> &str {
        &self.name
    }

    async fn run(&self, _is_initial: bool) -> Result<Vec<Log>> {
        let response = self.client.get(&self.url)
            .send()
            .await
            .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        let status = response.status();
        if !status.is_success() {
            return Err(AppError::InfrastructureError(format!("RSS fetch failed with status: {}", status)));
        }

        let content = response.bytes()
            .await
            .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        let feed = feed_rs::parser::parse(&content[..])
            .map_err(|e| AppError::InfrastructureError(e.to_string()))?;

        let mut logs = Vec::new();

        for entry in feed.entries {
            let title = entry.title.as_ref().map(|t| t.content.clone()).unwrap_or_else(|| "No title".to_string());
            
            // Try to get the actual publication date
            let timestamp = if let Some(published) = entry.published {
                jiff::Timestamp::from_second(published.timestamp())
                    .unwrap_or_else(|_| jiff::Timestamp::now())
            } else if let Some(updated) = entry.updated {
                 jiff::Timestamp::from_second(updated.timestamp())
                    .unwrap_or_else(|_| jiff::Timestamp::now())
            } else {
                jiff::Timestamp::now()
            };

            logs.push(Log::new(
                timestamp,
                self.name.clone(),
                "info".to_string(),
                format!("New post: {}", title),
                entry.links.first().map(|l| l.href.clone())
            ));
        }

        Ok(logs)
    }
}

/// Loads agent settings from a TOML file.
pub async fn load_settings<P: AsRef<Path>>(path: P) -> Result<AgentsSettings> {
    if !path.as_ref().exists() {
        return Ok(AgentsSettings::default());
    }
    let content = fs::read_to_string(path).await.map_err(|e| AppError::InfrastructureError(e.to_string()))?;
    toml::from_str(&content).map_err(|e| AppError::InfrastructureError(e.to_string()))
}

/// Saves agent settings to a TOML file.
pub async fn save_settings<P: AsRef<Path>>(path: P, settings: &AgentsSettings) -> Result<()> {
    let content = toml::to_string_pretty(settings).map_err(|e| AppError::InfrastructureError(e.to_string()))?;
    fs::write(path, content).await.map_err(|e| AppError::InfrastructureError(e.to_string()))
}

/// Factory function to create an agent instance from its configuration.
pub fn create_agent(config: &AgentConfig, client: reqwest::Client) -> Arc<dyn Agent> {
    match &config.protocol {
        ProtocolConfig::Http { url, method } => {
            Arc::new(HttpAgent::new(config.name.clone(), client, url.clone(), method.clone()))
        }
        ProtocolConfig::Rss { url } => {
            Arc::new(RssAgent::new(config.name.clone(), client, url.clone()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::agent::{AgentConfig, ProtocolConfig};
    use tempfile::NamedTempFile;

    #[tokio::test]
    async fn test_settings_save_load() {
        let temp_file = NamedTempFile::new().unwrap();
        let path = temp_file.path();

        let settings = AgentsSettings {
            agents: vec![
                AgentConfig {
                    id: "test-http".to_string(),
                    name: "Test HTTP".to_string(),
                    enabled: true,
                    interval_secs: 60,
                    protocol: ProtocolConfig::Http {
                        url: "http://example.com".to_string(),
                        method: "GET".to_string(),
                    },
                },
                AgentConfig {
                    id: "test-rss".to_string(),
                    name: "Test RSS".to_string(),
                    enabled: false,
                    interval_secs: 300,
                    protocol: ProtocolConfig::Rss {
                        url: "http://example.com/rss".to_string(),
                    },
                },
            ],
        };

        save_settings(path, &settings).await.unwrap();
        let loaded = load_settings(path).await.unwrap();

        assert_eq!(loaded.agents.len(), 2);
        assert_eq!(loaded.agents[0].id, "test-http");
        assert!(loaded.agents[0].enabled);
        if let ProtocolConfig::Http { url, .. } = &loaded.agents[0].protocol {
            assert_eq!(url, "http://example.com");
        } else {
            panic!("Expected Http protocol");
        }

        assert_eq!(loaded.agents[1].id, "test-rss");
        assert!(!loaded.agents[1].enabled);
    }
}
