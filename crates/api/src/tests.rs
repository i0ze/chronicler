pub mod mocks {
    use async_trait::async_trait;
    use domain::user::{User, UserRepo, SessionRepo, UserSession};
    use domain::log::{Log, LogRepo};
    use domain::error::Result;
    use tokio::sync::Mutex;
    use std::collections::HashMap;
    use uuid::Uuid;

    pub struct MockUserRepo {
        pub users: Mutex<HashMap<i64, User>>,
        pub next_id: Mutex<i64>,
    }

    impl MockUserRepo {
        pub fn new() -> Self {
            Self {
                users: Mutex::new(HashMap::new()),
                next_id: Mutex::new(1),
            }
        }
    }

    #[async_trait]
    impl UserRepo for MockUserRepo {
        async fn find_by_id(&self, id: i64) -> Result<Option<User>> {
            Ok(self.users.lock().await.get(&id).cloned())
        }

        async fn find_by_login(&self, login: &str) -> Result<Option<User>> {
            Ok(self.users.lock().await.values().find(|u| u.login == login).cloned())
        }

        async fn save(&self, user: &User) -> Result<i64> {
            let mut users = self.users.lock().await;
            let mut id_gen = self.next_id.lock().await;
            let mut user = user.clone();
            if user.id == 0 {
                user.id = *id_gen;
                *id_gen += 1;
            }
            users.insert(user.id, user.clone());
            Ok(user.id)
        }
    }

    pub struct MockSessionRepo {
        pub sessions: Mutex<HashMap<Uuid, UserSession>>,
    }

    impl MockSessionRepo {
        pub fn new() -> Self {
            Self {
                sessions: Mutex::new(HashMap::new()),
            }
        }
    }

    #[async_trait]
    impl SessionRepo for MockSessionRepo {
        async fn find_by_id(&self, id: Uuid) -> Result<Option<UserSession>> {
            Ok(self.sessions.lock().await.get(&id).cloned())
        }

        async fn find_by_user_id(&self, user_id: i64) -> Result<Vec<UserSession>> {
            let sessions = self.sessions.lock().await;
            Ok(sessions.values()
                .filter(|s| s.user_id == user_id)
                .cloned()
                .collect())
        }

        async fn save(&self, session: &UserSession) -> Result<()> {
            self.sessions.lock().await.insert(session.id, session.clone());
            Ok(())
        }

        async fn delete(&self, id: Uuid) -> Result<()> {
            self.sessions.lock().await.remove(&id);
            Ok(())
        }

        async fn delete_for_user(&self, user_id: i64) -> Result<()> {
            self.sessions.lock().await.retain(|_, s| s.user_id != user_id);
            Ok(())
        }

        async fn delete_expired(&self) -> Result<()> {
            let now = jiff::Timestamp::now();
            self.sessions.lock().await.retain(|_, s| s.expires_at > now);
            Ok(())
        }
    }

    pub struct MockLogRepo {
        pub logs: Mutex<Vec<Log>>,
    }

    impl MockLogRepo {
        pub fn new() -> Self {
            Self {
                logs: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl LogRepo for MockLogRepo {
        async fn save(&self, log: &Log) -> Result<()> {
            self.logs.lock().await.push(log.clone());
            Ok(())
        }

        async fn get_latest(&self, limit: i64) -> Result<Vec<Log>> {
            let logs = self.logs.lock().await;
            let start = logs.len().saturating_sub(limit as usize);
            Ok(logs[start..].to_vec())
        }

        async fn search(&self, query: &str, limit: i64) -> Result<Vec<Log>> {
            let logs = self.logs.lock().await;
            let query = query.to_lowercase();
            let mut results: Vec<_> = logs.iter()
                .filter(|l| l.message.to_lowercase().contains(&query) || l.source.to_lowercase().contains(&query))
                .cloned()
                .collect();
            results.truncate(limit as usize);
            Ok(results)
        }

        async fn get_stats(&self) -> Result<Vec<domain::log::LogStat>> {
            Ok(vec![])
        }
    }

    pub struct MockAlertRepo {
        pub alerts: Mutex<Vec<domain::alert::Alert>>,
    }

    impl MockAlertRepo {
        pub fn new() -> Self {
            Self {
                alerts: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl domain::alert::AlertRepo for MockAlertRepo {
        async fn save(&self, alert: &domain::alert::Alert) -> Result<()> {
            self.alerts.lock().await.push(alert.clone());
            Ok(())
        }
        async fn find_all_unacknowledged(&self) -> Result<Vec<domain::alert::Alert>> {
            let alerts = self.alerts.lock().await;
            Ok(alerts.iter().filter(|a| !a.acknowledged).cloned().collect())
        }
        async fn acknowledge(&self, id: uuid::Uuid) -> Result<()> {
            let mut alerts = self.alerts.lock().await;
            if let Some(a) = alerts.iter_mut().find(|a| a.id == id) {
                a.acknowledged = true;
            }
            Ok(())
        }
        async fn delete_old(&self, _older_than: jiff::Timestamp) -> Result<()> {
            Ok(())
        }
    }

    pub struct MockAgentRepo {
        pub agents: Mutex<HashMap<String, domain::agent::AgentConfig>>,
    }

    impl MockAgentRepo {
        pub fn new() -> Self {
            Self {
                agents: Mutex::new(HashMap::new()),
            }
        }
    }

    #[async_trait]
    impl domain::agent::AgentRepo for MockAgentRepo {
        async fn find_all(&self) -> Result<Vec<domain::agent::AgentConfig>> {
            Ok(self.agents.lock().await.values().cloned().collect())
        }

        async fn find_by_id(&self, id: &str) -> Result<Option<domain::agent::AgentConfig>> {
            Ok(self.agents.lock().await.get(id).cloned())
        }

        async fn save(&self, config: &domain::agent::AgentConfig) -> Result<()> {
            self.agents.lock().await.insert(config.id.clone(), config.clone());
            Ok(())
        }

        async fn delete(&self, id: &str) -> Result<()> {
            self.agents.lock().await.remove(id);
            Ok(())
        }
    }
}
