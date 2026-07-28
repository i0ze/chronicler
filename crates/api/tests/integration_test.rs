use axum_test::{TestServer, TestServerConfig};
use api::{AppState, create_router};
use api::tests::mocks::{MockUserRepo, MockSessionRepo, MockLogRepo, MockAgentRepo, MockAlertRepo};
use api::auth::AuthPayload;
use domain::user::{User, UserRole, UserRepo};
use pasetors::keys::SymmetricKey;
use pasetors::version4::V4;
use std::sync::Arc;
use tokio::sync::broadcast;
use moka::future::Cache;
use dashmap::DashMap;

async fn setup_test_app() -> TestServer {
    let user_repo = Arc::new(MockUserRepo::new());
    let session_repo = Arc::new(MockSessionRepo::new());
    let log_repo = Arc::new(MockLogRepo::new());
    let agent_repo = Arc::new(MockAgentRepo::new());
    
    let alert_repo = Arc::new(MockAlertRepo::new());
    
    let secret = SymmetricKey::<V4>::from(b"01234567890123456789012345678901").unwrap();
    let (tx, _) = broadcast::channel(100);
    let (alert_tx, _) = broadcast::channel(50);
    
    let log_cache = Cache::builder().max_capacity(100).build();
    let dedup_cache = Cache::builder().max_capacity(100).build();

    let state = AppState {
        user_repo,
        session_repo,
        log_repo,
        agent_repo,
        alert_repo,
        secret,
        log_broadcast: tx,
        alert_broadcast: alert_tx,
        log_cache,
        dedup_cache,
        agent_statuses: Arc::new(DashMap::new()),
        active_agents: Arc::new(DashMap::new()),
    };

    let router = create_router(state);
    let config = TestServerConfig {
        save_cookies: true,
        ..Default::default()
    };
    TestServer::new_with_config(router, config)
}

#[tokio::test]
async fn test_hello() {
    let server = setup_test_app().await;
    let response = server.get("/hello").await;
    response.assert_status_ok();
    response.assert_text("Hello, World!");
}

#[tokio::test]
async fn test_auth_flow() {
    let server = setup_test_app().await;

    // 1. Register
    let payload = AuthPayload {
        login: "testuser".to_string(),
        password: "password123".to_string(),
    };
    let response = server.post("/register").json(&payload).await;
    response.assert_status_success();

    // 2. Login
    let response = server.post("/login").json(&payload).await;
    response.assert_status_ok();
    
    // Check if cookie is set
    let cookie = response.cookie("session_token");
    assert!(!cookie.value().is_empty());

    // 3. Me (Authenticated)
    let response = server.get("/me").await;
    response.assert_status_ok();
    let user: User = response.json();
    assert_eq!(user.login, "testuser");
}

#[tokio::test]
async fn test_session_management() {
    let server = setup_test_app().await;

    let payload = AuthPayload {
        login: "testuser".to_string(),
        password: "password123".to_string(),
    };
    server.post("/register").json(&payload).await.assert_status_success();
    server.post("/login").json(&payload).await.assert_status_ok();

    // 1. List sessions
    let response = server.get("/sessions").await;
    response.assert_status_ok();
    let body: serde_json::Value = response.json();
    let sessions = body.get("sessions").unwrap().as_array().unwrap();
    assert_eq!(sessions.len(), 1);
    let session_id = sessions[0].get("id").unwrap().as_str().unwrap();
    let current_session_id = body.get("current_session_id").unwrap().as_str().unwrap();
    assert_eq!(session_id, current_session_id);

    // 2. Revoke session
    let response = server.delete(&format!("/sessions/{}", session_id)).await;
    response.assert_status(axum::http::StatusCode::NO_CONTENT);

    // 3. Verify session is gone
    let response = server.get("/sessions").await;
    // Since we revoked the session we were using, we should be unauthorized
    response.assert_status(axum::http::StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_admin_access() {
    let user_repo = Arc::new(MockUserRepo::new());
    let session_repo = Arc::new(MockSessionRepo::new());
    let log_repo = Arc::new(MockLogRepo::new());
    let agent_repo = Arc::new(MockAgentRepo::new());
    let alert_repo = Arc::new(MockAlertRepo::new());
    
    let secret = SymmetricKey::<V4>::from(b"01234567890123456789012345678901").unwrap();
    let (tx, _) = broadcast::channel(100);
    let (alert_tx, _) = broadcast::channel(50);
    
    // Pre-seed an admin user
    let mut admin = User::new("admin".to_string(), "admin".to_string()).unwrap();
    admin.role = UserRole::Admin;
    user_repo.save(&admin).await.unwrap();

    let log_cache = Cache::builder().max_capacity(100).build();
    let dedup_cache = Cache::builder().max_capacity(100).build();

    let state = AppState {
        user_repo,
        session_repo,
        log_repo,
        agent_repo,
        alert_repo,
        secret,
        log_broadcast: tx,
        alert_broadcast: alert_tx,
        log_cache,
        dedup_cache,
        agent_statuses: Arc::new(DashMap::new()),
        active_agents: Arc::new(DashMap::new()),
    };

    let router = create_router(state);
    let config = TestServerConfig {
        save_cookies: true,
        ..Default::default()
    };
    let server = TestServer::new_with_config(router, config);

    // Login as admin
    let payload = AuthPayload {
        login: "admin".to_string(),
        password: "admin".to_string(),
    };
    server.post("/login").json(&payload).await.assert_status_ok();

    // Access admin endpoint
    let response = server.get("/admin/agents").await;
    response.assert_status_ok();
}

#[tokio::test]
async fn test_unauthorized_admin() {
    let server = setup_test_app().await;

    // Register and login as regular user
    let payload = AuthPayload {
        login: "user".to_string(),
        password: "password".to_string(),
    };
    server.post("/register").json(&payload).await.assert_status_success();
    server.post("/login").json(&payload).await.assert_status_ok();

    // Attempt to access admin endpoint
    let response = server.get("/admin/agents").await;
    response.assert_status(axum::http::StatusCode::UNAUTHORIZED);
}
