use crate::api::{ApiClient, AuthPayload};
use color_eyre::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use domain::agent::{AgentConfig, AgentStatus, AgentsSettings};
use domain::log::Log;
use domain::user::UserRole;
use ratatui::widgets::TableState;
use tokio::sync::mpsc;
use std::fs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Dashboard,
    Logs,
    Agents,
    Alerts,
}

impl Tab {
    pub fn all(role: UserRole) -> Vec<Tab> {
        match role {
            UserRole::Admin => vec![Tab::Dashboard, Tab::Logs, Tab::Agents, Tab::Alerts],
            UserRole::User => vec![Tab::Dashboard, Tab::Logs, Tab::Alerts],
        }
    }

    pub fn next(&self, role: UserRole) -> Tab {
        let all = Self::all(role);
        let pos = all.iter().position(|t| t == self).unwrap_or(0);
        all[(pos + 1) % all.len()]
    }

    pub fn prev(&self, role: UserRole) -> Tab {
        let all = Self::all(role);
        let pos = all.iter().position(|t| t == self).unwrap_or(0);
        all[(pos + all.len() - 1) % all.len()]
    }
}

pub enum AppMode {
    Login {
        login: String,
        password: String,
        is_password_focused: bool,
        error: Option<String>,
        is_loading: bool,
        is_register_mode: bool,
    },
    Running,
    EditAgent {
        index: Option<usize>,
        name: String,
        interval: String,
        url: String,
        protocol_type: String,
        focused_field: usize,
        error: Option<String>,
    },
}

pub struct App {
    pub mode: AppMode,
    pub should_quit: bool,
    pub api: ApiClient,
    pub user_role: UserRole,
    pub active_tab: Tab,
    pub logs: Vec<Log>,
    pub log_stats: Vec<domain::log::LogStat>,
    pub agents: Vec<AgentConfig>,
    pub agent_statuses: Vec<AgentStatus>,
    pub selected_log_payload: Option<String>,
    pub filter_query: String,
    pub filter_level: Option<String>,
    pub is_filtering: bool,
    pub search_results: Option<Vec<Log>>,
    pub alerts: Vec<domain::alert::Alert>,
    pub logs_comp: crate::components::logs::LogsComponent,
    pub dashboard_comp: crate::components::dashboard::DashboardComponent,
    pub agents_comp: crate::components::agents::AgentsComponent,
    pub alerts_comp: crate::components::alerts::AlertsComponent,
}

const SESSION_FILE: &str = ".session_token";

impl App {
    pub fn new(api_url: String) -> Self {
        Self {
            mode: AppMode::Login {
                login: String::new(),
                password: String::new(),
                is_password_focused: false,
                error: None,
                is_loading: false,
                is_register_mode: false,
            },
            should_quit: false,
            api: ApiClient::new(api_url),
            user_role: UserRole::User, // Default to standard user
            active_tab: Tab::Dashboard,
            logs: Vec::new(),
            log_stats: Vec::new(),
            agents: Vec::new(),
            agent_statuses: Vec::new(),
            selected_log_payload: None,
            filter_query: String::new(),
            filter_level: None,
            is_filtering: false,
            search_results: None,
            alerts: Vec::new(),
            logs_comp: crate::components::logs::LogsComponent::new(),
            dashboard_comp: crate::components::dashboard::DashboardComponent,
            agents_comp: crate::components::agents::AgentsComponent::new(),
            alerts_comp: crate::components::alerts::AlertsComponent::new(),
        }
    }

    pub async fn try_restore_session(&mut self, log_tx: mpsc::Sender<Log>, alert_tx: mpsc::Sender<domain::alert::Alert>) -> Result<()> {
        if let Ok(token) = fs::read_to_string(SESSION_FILE) {
            self.api.set_token(token.trim());
            
            // 1. Get user role first
            match self.api.get_me().await {
                Ok(user) => {
                    self.user_role = user.role;
                    
                    // 2. If admin, try to fetch agents
                    if self.user_role == UserRole::Admin {
                        if let Ok(agents_res) = self.api.get_agents().await {
                            self.agents = agents_res.settings.agents;
                            self.agent_statuses = agents_res.statuses;
                        }
                    }

                    // 3. Fetch log stats
                    let _ = self.refresh_stats().await;

                    self.mode = AppMode::Running;
                    
                    // Fetch initial unacknowledged alerts
                    if let Ok(alerts) = self.api.get_alerts().await {
                        self.alerts = alerts;
                    }

                    self.api.start_sse(log_tx);
                    self.api.start_alert_sse(alert_tx);
                    return Ok(());
                }
                Err(_) => {
                    let _ = fs::remove_file(SESSION_FILE);
                }
            }
        }
        Ok(())
    }

    pub async fn handle_key(&mut self, key: KeyEvent, log_tx: mpsc::Sender<Log>, alert_tx: mpsc::Sender<domain::alert::Alert>) -> Result<()> {
        if key.kind != KeyEventKind::Press {
            return Ok(());
        }

        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('q') {
            self.should_quit = true;
            return Ok(());
        }

        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('l') {
            if let AppMode::Running = self.mode {
                self.attempt_logout().await?;
                return Ok(());
            }
        }

        match &mut self.mode {
            AppMode::Login { login, password, is_password_focused, error: _, is_loading, is_register_mode } => {
                if *is_loading { return Ok(()); }
                match key.code {
                    KeyCode::Char('r') if !*is_password_focused && login.is_empty() => *is_register_mode = !*is_register_mode,
                    KeyCode::BackTab => *is_password_focused = !*is_password_focused,
                    KeyCode::Tab | KeyCode::Up | KeyCode::Down => *is_password_focused = !*is_password_focused,
                    KeyCode::Char(c) => {
                        if *is_password_focused { password.push(c); } else { login.push(c); }
                    }
                    KeyCode::Backspace => {
                        if *is_password_focused { password.pop(); } else { login.pop(); }
                    }
                    KeyCode::Enter => {
                        *is_loading = true;
                        if *is_register_mode {
                            self.attempt_register().await?;
                        } else {
                            self.attempt_login(log_tx, alert_tx).await?;
                        }
                    }
                    _ => {}
                }
            }
            AppMode::Running => {
                if self.selected_log_payload.is_some() {
                    if let KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') = key.code {
                        self.selected_log_payload = None;
                    }
                    return Ok(());
                }

                if self.is_filtering {
                    match key.code {
                        KeyCode::Enter => {
                            self.is_filtering = false;
                            if !self.filter_query.is_empty() {
                                let query = self.filter_query.clone();
                                if let Ok(results) = self.api.search_logs(&query, 100).await {
                                    self.search_results = Some(results);
                                    self.logs_comp.state.select(Some(0));
                                }
                            } else {
                                self.search_results = None;
                            }
                        }
                        KeyCode::Esc => { 
                            self.is_filtering = false;
                            self.search_results = None;
                            self.filter_query.clear();
                        }
                        KeyCode::Char(c) => self.filter_query.push(c),
                        KeyCode::Backspace => { self.filter_query.pop(); }
                        _ => {}
                    }
                    return Ok(());
                }

                match key.code {
                    KeyCode::Char('q') => self.should_quit = true,
                    KeyCode::Char('/') => {
                        if self.active_tab == Tab::Logs {
                            self.is_filtering = true;
                        }
                    }
                    KeyCode::F(1) => { self.filter_level = None; self.clamp_logs_selection(); }
                    KeyCode::F(2) => { self.filter_level = Some("error".into()); self.clamp_logs_selection(); }
                    KeyCode::F(3) => { self.filter_level = Some("warn".into()); self.clamp_logs_selection(); }
                    KeyCode::F(4) => { self.filter_level = Some("info".into()); self.clamp_logs_selection(); }
                    KeyCode::Char('c') if self.active_tab == Tab::Logs => {
                        self.filter_query.clear();
                        self.filter_level = None;
                        self.clamp_logs_selection();
                    }
                    KeyCode::Tab | KeyCode::Right => self.active_tab = self.active_tab.next(self.user_role),
                    KeyCode::BackTab | KeyCode::Left => self.active_tab = self.active_tab.prev(self.user_role),
                    KeyCode::Up => {
                        if self.active_tab == Tab::Logs {
                            let len = self.get_filtered_logs_count();
                            move_list_selection(&mut self.logs_comp.state, len, -1);
                        } else if self.active_tab == Tab::Agents {
                            move_list_selection(&mut self.agents_comp.state, self.agents.len(), -1);
                        } else if self.active_tab == Tab::Alerts {
                            move_list_selection(&mut self.alerts_comp.state, self.alerts.len(), -1);
                        }
                    }
                    KeyCode::Down => {
                        if self.active_tab == Tab::Logs {
                            let len = self.get_filtered_logs_count();
                            move_list_selection(&mut self.logs_comp.state, len, 1);
                        } else if self.active_tab == Tab::Agents {
                            move_list_selection(&mut self.agents_comp.state, self.agents.len(), 1);
                        } else if self.active_tab == Tab::Alerts {
                            move_list_selection(&mut self.alerts_comp.state, self.alerts.len(), 1);
                        }
                    }
                    KeyCode::Enter => {
                        if self.active_tab == Tab::Logs {
                            if let Some(idx) = self.logs_comp.state.selected() {
                                let log = if let Some(results) = &self.search_results {
                                    results.get(idx).cloned()
                                } else {
                                    let filtered_logs: Vec<_> = self.logs.iter()
                                        .filter(|l| {
                                            if let Some(lf) = &self.filter_level {
                                                if l.level.to_lowercase() != lf.to_lowercase() { return false; }
                                            }
                                            let q = self.filter_query.to_lowercase();
                                            if q.is_empty() { return true; }
                                            l.message.to_lowercase().contains(&q) || l.source.to_lowercase().contains(&q)
                                        })
                                        .collect();
                                    filtered_logs.get(idx).map(|l| (*l).clone())
                                };

                                if let Some(log) = log {
                                    self.selected_log_payload = log.payload.clone().or_else(|| Some("No additional payload".into()));
                                }
                            }
                        } else if self.active_tab == Tab::Alerts {
                            if let Some(idx) = self.alerts_comp.state.selected() {
                                if let Some(alert) = self.alerts.get(idx) {
                                    let id = alert.id;
                                    let _ = self.api.acknowledge_alert(id).await;
                                    self.alerts.remove(idx);
                                    if self.alerts_comp.state.selected().unwrap_or(0) >= self.alerts.len() {
                                        self.alerts_comp.state.select(self.alerts.len().checked_sub(1));
                                    }
                                }
                            }
                        } else if self.active_tab == Tab::Agents && self.user_role == UserRole::Admin {
                            if let Some(idx) = self.agents_comp.state.selected() {
                                if let Some(agent) = self.agents.get(idx) {
                                    let (url, proto) = match &agent.protocol {
                                        domain::agent::ProtocolConfig::Http { url, .. } => (url.clone(), "http"),
                                        domain::agent::ProtocolConfig::Rss { url } => (url.clone(), "rss"),
                                    };
                                    self.mode = AppMode::EditAgent {
                                        index: Some(idx),
                                        name: agent.name.clone(),
                                        interval: agent.interval_secs.to_string(),
                                        url,
                                        protocol_type: proto.to_string(),
                                        focused_field: 0,
                                        error: None,
                                    };
                                }
                            }
                        }
                    }
                    KeyCode::Char('a') if self.active_tab == Tab::Agents && self.user_role == UserRole::Admin => {
                        self.mode = AppMode::EditAgent {
                            index: None,
                            name: String::new(),
                            interval: "60".into(),
                            url: "http://".into(),
                            protocol_type: "http".into(),
                            focused_field: 0,
                            error: None,
                        };
                    }
                    KeyCode::Char('d') if self.active_tab == Tab::Agents && self.user_role == UserRole::Admin => {
                        if let Some(idx) = self.agents_comp.state.selected() {
                            self.agents.remove(idx);
                            let settings = AgentsSettings { agents: self.agents.clone() };
                            let _ = self.api.update_agents(settings).await;
                        }
                    }
                    KeyCode::Char('e') | KeyCode::Char(' ') => {
                        if self.active_tab == Tab::Agents && self.user_role == UserRole::Admin {
                            if let Some(idx) = self.agents_comp.state.selected() {
                                if let Some(agent) = self.agents.get_mut(idx) {
                                    agent.enabled = !agent.enabled;
                                    let settings = AgentsSettings { agents: self.agents.clone() };
                                    let _ = self.api.update_agents(settings).await;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            AppMode::EditAgent { index, name, interval, url, protocol_type, focused_field, error } => {
                match key.code {
                    KeyCode::Esc => {
                        self.mode = AppMode::Running;
                        self.refresh_agents().await?;
                    }
                    KeyCode::Tab | KeyCode::Down => *focused_field = (*focused_field + 1) % 4,
                    KeyCode::BackTab | KeyCode::Up => *focused_field = (*focused_field + 3) % 4,
                    KeyCode::Char(' ') if *focused_field == 3 => {
                        *protocol_type = if *protocol_type == "http" { "rss".into() } else { "http".into() };
                    }
                    KeyCode::Char('h') | KeyCode::Char('H') if *focused_field == 3 => {
                        *protocol_type = "http".into();
                    }
                    KeyCode::Char('r') | KeyCode::Char('R') if *focused_field == 3 => {
                        *protocol_type = "rss".into();
                    }
                    KeyCode::Char(c) => {
                        match focused_field {
                            0 => name.push(c),
                            1 if c.is_digit(10) => interval.push(c),
                            2 => url.push(c),
                            _ => {}
                        }
                    }
                    KeyCode::Backspace => {
                        match focused_field {
                            0 => { name.pop(); }
                            1 => { interval.pop(); }
                            2 => { url.pop(); }
                            _ => {}
                        }
                    }
                    KeyCode::Enter => {
                        let res = match self.api.get_agents().await {
                            Ok(r) => r,
                            Err(e) => {
                                *error = Some(e);
                                return Ok(());
                            }
                        };
                        let mut settings = res.settings;
                        let inv = interval.parse::<u64>().unwrap_or(60);
                        let proto = if protocol_type == "rss" {
                            domain::agent::ProtocolConfig::Rss { url: url.clone() }
                        } else {
                            domain::agent::ProtocolConfig::Http { url: url.clone(), method: "GET".into() }
                        };

                        if let Some(idx) = index {
                            if let Some(agent) = settings.agents.get_mut(*idx) {
                                agent.name = name.clone();
                                agent.interval_secs = inv;
                                agent.protocol = proto;
                            }
                        } else {
                            settings.agents.push(domain::agent::AgentConfig {
                                id: uuid::Uuid::now_v7().to_string(),
                                name: name.clone(),
                                enabled: true,
                                interval_secs: inv,
                                protocol: proto,
                            });
                        }
                        match self.api.update_agents(settings).await {
                            Ok(_) => {
                                self.mode = AppMode::Running;
                                self.refresh_agents().await?;
                            }
                            Err(e) => {
                                *error = Some(e);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    pub async fn refresh_agents(&mut self) -> Result<()> {
        if self.user_role == UserRole::Admin {
            if let Ok(agents_res) = self.api.get_agents().await {
                self.agents = agents_res.settings.agents;
                self.agent_statuses = agents_res.statuses;
            }
        }
        Ok(())
    }

    pub async fn refresh_stats(&mut self) -> Result<()> {
        if let Ok(stats) = self.api.get_log_stats().await {
            self.log_stats = stats;
        }
        Ok(())
    }

    async fn attempt_login(&mut self, log_tx: mpsc::Sender<Log>, alert_tx: mpsc::Sender<domain::alert::Alert>) -> Result<()> {
        if let AppMode::Login { login, password, .. } = &self.mode {
            let res = self.api.login(AuthPayload {
                login: login.clone(),
                password: password.clone(),
            }).await;

            match res {
                Ok(resp) if resp.status().is_success() => {
                    // Extract cookie and save
                    if let Some(cookie) = resp.cookies().find(|c| c.name() == "session_token") {
                        let _ = fs::write(SESSION_FILE, cookie.value());
                    }

                    // 1. Get role
                    match self.api.get_me().await {
                        Ok(user) => {
                            self.user_role = user.role;
                            self.mode = AppMode::Running;
                            let _ = self.refresh_agents().await;
                            let _ = self.refresh_stats().await;
                            
                            if let Ok(alerts) = self.api.get_alerts().await {
                                self.alerts = alerts;
                            }
                            
                            self.api.start_sse(log_tx);
                            self.api.start_alert_sse(alert_tx);
                        }
                        Err(e) => {
                            if let AppMode::Login { ref mut error, ref mut is_loading, .. } = self.mode {
                                *error = Some(format!("Failed to get user info: {}", e));
                                *is_loading = false;
                            }
                        }
                    }
                }
                _ => {
                    if let AppMode::Login { ref mut error, ref mut is_loading, .. } = self.mode {
                        *error = Some("Login failed. Check credentials.".into());
                        *is_loading = false;
                    }
                }
            }
        }
        Ok(())
    }

    async fn attempt_register(&mut self) -> Result<()> {
        if let AppMode::Login { login, password, .. } = &self.mode {
            let res = self.api.register(AuthPayload {
                login: login.clone(),
                password: password.clone(),
            }).await;

            match res {
                Ok(resp) if resp.status().is_success() => {
                    if let AppMode::Login { ref mut error, ref mut is_loading, ref mut is_register_mode, .. } = self.mode {
                        *error = Some("Registration successful! Now login.".into());
                        *is_loading = false;
                        *is_register_mode = false;
                    }
                }
                _ => {
                    if let AppMode::Login { ref mut error, ref mut is_loading, .. } = self.mode {
                        *error = Some("Registration failed. Login might be taken.".into());
                        *is_loading = false;
                    }
                }
            }
        }
        Ok(())
    }

    async fn attempt_logout(&mut self) -> Result<()> {
        let _ = self.api.logout().await;
        let _ = fs::remove_file(SESSION_FILE);
        
        // Reset state
        self.logs.clear();
        self.agents.clear();
        self.active_tab = Tab::Dashboard;
        self.user_role = UserRole::User;
        self.mode = AppMode::Login {
            login: String::new(),
            password: String::new(),
            is_password_focused: false,
            error: Some("Logged out successfully".into()),
            is_loading: false,
            is_register_mode: false,
        };
        Ok(())
    }

    pub fn get_filtered_logs_count(&self) -> usize {
        if let Some(results) = &self.search_results {
            results.len()
        } else {
            let query = self.filter_query.to_lowercase();
            self.logs.iter()
                .filter(|l| {
                    if let Some(lf) = &self.filter_level {
                        if l.level.to_lowercase() != lf.to_lowercase() { return false; }
                    }
                    if query.is_empty() { return true; }
                    l.message.to_lowercase().contains(&query) || l.source.to_lowercase().contains(&query)
                })
                .count()
        }
    }

    pub fn clamp_logs_selection(&mut self) {
        let count = self.get_filtered_logs_count();
        if count == 0 {
            self.logs_comp.state.select(None);
        } else if let Some(selected) = self.logs_comp.state.selected() {
            if selected >= count {
                self.logs_comp.state.select(Some(count - 1));
            }
        } else {
            self.logs_comp.state.select(Some(0));
        }
    }
}

fn move_list_selection(state: &mut TableState, len: usize, delta: i32) {
    if len == 0 { return; }
    let i = match state.selected() {
        Some(i) => {
            if delta > 0 {
                if i >= len - 1 { 0 } else { i + 1 }
            } else {
                if i == 0 { len - 1 } else { i - 1 }
            }
        }
        None => 0,
    };
    state.select(Some(i));
}
