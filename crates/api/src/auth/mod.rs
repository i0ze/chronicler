use axum_extra::extract::CookieJar;
use axum::extract::State;
use axum::Json;
use axum::response::{IntoResponse, Response};
use axum::http::{HeaderMap, StatusCode};
use axum_extra::extract::cookie::{Cookie, SameSite};
use pasetors::claims::Claims;
use pasetors::local::encrypt;
use domain::error::AppError;
use domain::user::{User, UserSession};
use crate::AppState;
use crate::extractor::CurrentSession;
use crate::error::{ApiResult, ApiError};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Request payload for login and registration.
#[derive(Deserialize, Serialize)]
pub struct AuthPayload {
    /// User's login name.
    pub login: String,
    /// User's plain-text password.
    pub password: String,
}

/// Handler for user registration.
pub async fn register(
    State(state): State<AppState>,
    Json(payload): Json<AuthPayload>
) -> ApiResult<Response> {
    let user = User::new(payload.login, payload.password)?;
    state.user_repo.save(&user).await?;
    Ok(StatusCode::CREATED.into_response())
}

/// Handler for user login.
///
/// Verifies credentials, creates a session, and returns a PASETO token in a cookie.
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(payload): Json<AuthPayload>
) -> ApiResult<Response> {
    let user = state.user_repo.find_by_login(&payload.login).await?
        .ok_or(AppError::Unauthorized)?;
    
    if user.verify_password(&payload.password)? {
        let user_agent = headers.get(axum::http::header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        
        let ip_address = headers.get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        let session = UserSession::new(user.id, user_agent, ip_address);
        state.session_repo.save(&session).await?;

        let mut claims = Claims::new().map_err(AppError::TokenError)?;
        claims.add_additional("session_id", session.id.to_string()).map_err(AppError::TokenError)?;
        
        let token = encrypt(
            &state.secret,
            &claims,
            None,
            None
        ).map_err(AppError::TokenError)?;

        let cookie = Cookie::build(("session_token", token))
            .path("/")
            .http_only(true)
            .same_site(SameSite::Lax)
            .permanent()
            .build();

        Ok((StatusCode::OK, jar.add(cookie)).into_response())
    } else {
        Err(ApiError(AppError::Unauthorized))
    }
}

/// Handler for user logout.
///
/// Invalidates the session in the database and clears the session cookie.
pub async fn logout(
    State(state): State<AppState>,
    jar: CookieJar
) -> ApiResult<Response> {
    if let Some(cookie) = jar.get("session_token")
        && let Ok(untrusted) = pasetors::token::UntrustedToken::<pasetors::Local, pasetors::version4::V4>::try_from(cookie.value())
        && let Ok(token_data) = pasetors::local::decrypt(&state.secret, &untrusted, &pasetors::claims::ClaimsValidationRules::default(), None, None)
        && let Some(claims) = token_data.payload_claims()
        && let Some(session_id_str) = claims.get_claim("session_id").and_then(|c| c.as_str())
        && let Ok(id) = uuid::Uuid::parse_str(session_id_str)
    {
        state.session_repo.delete(id).await?;
    }
    let cookie = Cookie::build(("session_token", ""))
        .path("/")
        .http_only(true)
        .max_age(time::Duration::ZERO)
        .build();
    Ok((StatusCode::OK, jar.add(cookie)).into_response())
}

/// Handler to get current user profile.
///
/// Protected by authentication extractor.
pub async fn me(user: User) -> Response {
    Json(user).into_response()
}

/// Response for listing sessions.
#[derive(Serialize)]
pub struct SessionsResponse {
    /// List of all active sessions.
    pub sessions: Vec<UserSession>,
    /// ID of the session making the request.
    pub current_session_id: Uuid,
}

/// Handler to list all active sessions for the current user.
pub async fn list_sessions(
    State(state): State<AppState>,
    user: User,
    CurrentSession(current): CurrentSession
) -> ApiResult<Response> {
    let sessions = state.session_repo.find_by_user_id(user.id).await?;
    Ok(Json(SessionsResponse {
        sessions,
        current_session_id: current.id,
    }).into_response())
}

/// Handler to revoke a specific session.
pub async fn revoke_session(
    State(state): State<AppState>,
    user: User,
    axum::extract::Path(session_id): axum::extract::Path<Uuid>
) -> ApiResult<Response> {
    let session = state.session_repo.find_by_id(session_id).await?;
    
    if let Some(s) = session {
        if s.user_id == user.id {
            state.session_repo.delete(session_id).await?;
            return Ok(StatusCode::NO_CONTENT.into_response());
        }
    }
    
    Err(ApiError(AppError::Unauthorized))
}

/// Handler to revoke all sessions for the current user.
pub async fn revoke_all_sessions(
    State(state): State<AppState>,
    user: User
) -> ApiResult<Response> {
    state.session_repo.delete_for_user(user.id).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
