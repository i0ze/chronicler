use std::sync::Arc;
use reqwest::{Client, cookie::Jar};
use serde::{Deserialize, Serialize};
use domain::log::Log;
use domain::agent::{AgentsSettings, AgentStatus};
use tokio::sync::mpsc;
use futures_util::StreamExt;
use std::sync::Mutex;

#[derive(Clone)]
pub struct ApiClient {
    client: Client,
    pub api_url: String,
    cookie_store: Arc<Jar>,
    last_event_id: Arc<Mutex<Option<String>>>,
}

#[derive(Serialize)]
pub struct AuthPayload {
    pub login: String,
    pub password: String,
}

#[derive(Deserialize)]
pub struct AgentsResponse {
    pub settings: AgentsSettings,
    pub statuses: Vec<AgentStatus>,
}

impl ApiClient {
    pub fn new(api_url: String) -> Self {
        let cookie_store = Arc::new(Jar::default());
        let client = Client::builder()
            .cookie_provider(cookie_store.clone())
            .build()
            .unwrap();

        Self { 
            client, 
            api_url, 
            cookie_store,
            last_event_id: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn login(&self, payload: AuthPayload) -> reqwest::Result<reqwest::Response> {
        self.client.post(format!("{}/login", self.api_url))
            .json(&payload)
            .send()
            .await
    }

    pub async fn register(&self, payload: AuthPayload) -> reqwest::Result<reqwest::Response> {
        self.client.post(format!("{}/register", self.api_url))
            .json(&payload)
            .send()
            .await
    }

    pub async fn logout(&self) -> reqwest::Result<reqwest::Response> {
        self.client.post(format!("{}/logout", self.api_url))
            .send()
            .await
    }

    pub fn set_token(&self, token: &str) {
        let url = self.api_url.parse::<reqwest::Url>().unwrap();
        let cookie = format!("session_token={}; Path=/; HttpOnly; SameSite=Lax", token);
        self.cookie_store.add_cookie_str(&cookie, &url);
    }

    pub async fn get_me(&self) -> Result<domain::user::User, String> {
        let resp = self.client.get(format!("{}/me", self.api_url))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_else(|_| "Unknown error".into());
            return Err(format!("API Error ({}): {}", status, err_body));
        }

        resp.json::<domain::user::User>()
            .await
            .map_err(|e| format!("Failed to parse user info: {}", e))
    }

    pub async fn get_agents(&self) -> Result<AgentsResponse, String> {
        let resp = self.client.get(format!("{}/admin/agents", self.api_url))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_else(|_| "Unknown error".into());
            return Err(format!("API Error ({}): {}", status, err_body));
        }

        resp.json::<AgentsResponse>()
            .await
            .map_err(|e| format!("Failed to parse agents: {}", e))
    }

    pub async fn update_agents(&self, settings: AgentsSettings) -> Result<(), String> {
        let resp = self.client.post(format!("{}/admin/agents", self.api_url))
            .json(&settings)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_else(|_| "Unknown error".into());
            return Err(format!("API Error ({}): {}", status, err_body));
        }
        Ok(())
    }

    pub async fn get_log_stats(&self) -> Result<Vec<domain::log::LogStat>, String> {
        let resp = self.client.get(format!("{}/logs/stats", self.api_url))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_else(|_| "Unknown error".into());
            return Err(format!("API Error ({}): {}", status, err_body));
        }

        resp.json::<Vec<domain::log::LogStat>>()
            .await
            .map_err(|e| format!("Failed to parse stats: {}", e))
    }

    pub async fn search_logs(&self, query: &str, limit: i64) -> Result<Vec<Log>, String> {
        let mut url = reqwest::Url::parse(&format!("{}/logs", self.api_url)).unwrap();
        url.query_pairs_mut()
            .append_pair("q", query)
            .append_pair("limit", &limit.to_string());
            
        let resp = self.client.get(url)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_else(|_| "Unknown error".into());
            return Err(format!("API Error ({}): {}", status, err_body));
        }

        resp.json::<Vec<Log>>()
            .await
            .map_err(|e| format!("Failed to parse logs: {}", e))
    }

    pub fn start_sse(&self, log_tx: mpsc::Sender<Log>) {
        let client = self.client.clone();
        let api_url = self.api_url.clone();
        let last_id_ptr = self.last_event_id.clone();
        
        tokio::spawn(async move {
            loop {
                let mut request = client.get(format!("{}/sse", api_url));
                
                // Add Last-Event-ID if available
                if let Some(last_id) = last_id_ptr.lock().unwrap().as_ref() {
                    request = request.header("Last-Event-ID", last_id);
                }

                if let Ok(resp) = request.send().await {
                    let mut stream = resp.bytes_stream();
                    while let Some(Ok(bytes)) = stream.next().await {
                        let text = String::from_utf8_lossy(&bytes);
                        for line in text.lines() {
                            if line.starts_with("id: ") {
                                let id = line[4..].to_string();
                                *last_id_ptr.lock().unwrap() = Some(id);
                            } else if line.starts_with("data: ") {
                                let json_str = &line[6..];
                                if let Ok(log) = serde_json::from_str::<Log>(json_str) {
                                    let _ = log_tx.send(log).await;
                                }
                            }
                        }
                    }
                }
                // Reconnect after delay if SSE drops
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        });
    }

    pub async fn get_alerts(&self) -> Result<Vec<domain::alert::Alert>, String> {
        let resp = self.client.get(format!("{}/alerts", self.api_url))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_else(|_| "Unknown error".into());
            return Err(format!("API Error ({}): {}", status, err_body));
        }

        resp.json::<Vec<domain::alert::Alert>>()
            .await
            .map_err(|e| format!("Failed to parse alerts: {}", e))
    }

    pub async fn acknowledge_alert(&self, id: uuid::Uuid) -> Result<(), String> {
        let resp = self.client.post(format!("{}/alerts/{}/ack", self.api_url, id))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_else(|_| "Unknown error".into());
            return Err(format!("API Error ({}): {}", status, err_body));
        }
        Ok(())
    }

    pub fn start_alert_sse(&self, alert_tx: mpsc::Sender<domain::alert::Alert>) {
        let client = self.client.clone();
        let api_url = self.api_url.clone();
        
        tokio::spawn(async move {
            loop {
                if let Ok(resp) = client.get(format!("{}/alerts/sse", api_url)).send().await {
                    let mut stream = resp.bytes_stream();
                    while let Some(Ok(bytes)) = stream.next().await {
                        let text = String::from_utf8_lossy(&bytes);
                        for line in text.lines() {
                            if line.starts_with("data: ") {
                                let json_str = &line[6..];
                                if let Ok(alert) = serde_json::from_str::<domain::alert::Alert>(json_str) {
                                    let _ = alert_tx.send(alert).await;
                                }
                            }
                        }
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        });
    }
}
