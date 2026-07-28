use axum::extract::FromRequestParts;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use axum_extra::extract::CookieJar;
use pasetors::claims::ClaimsValidationRules;
use pasetors::Local;
use pasetors::local::decrypt;
use pasetors::token::UntrustedToken;
use pasetors::version4::V4;
use domain::user::{User, UserSession};
use crate::AppState;
use uuid::Uuid;

/// Error returned when authentication fails in an extractor.
pub struct AuthError;

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        (StatusCode::UNAUTHORIZED, "Invalid Session").into_response()
    }
}


impl FromRequestParts<AppState> for User {
    type Rejection = AuthError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_request_parts(parts, state)
            .await.map_err(|_| AuthError)?;

        let token = jar
            .get("session_token")
            .map(|cookie| cookie.value())
            .ok_or(AuthError)?;

        let untrusted = UntrustedToken::<Local, V4>::try_from(token)
            .map_err(|_| AuthError)?;

        let token_data = decrypt(
            &state.secret,
            &untrusted,
            &ClaimsValidationRules::default(),
            None,
            None
        ).map_err(|_| AuthError)?;

        let session_id_str = token_data
            .payload_claims()
            .ok_or(AuthError)?
            .get_claim("session_id")
            .ok_or(AuthError)?
            .as_str()
            .ok_or(AuthError)?;

        let id = Uuid::parse_str(session_id_str).map_err(|_| AuthError)?;

        let session = state.session_repo.find_by_id(id).await
            .map_err(|_| AuthError)?
            .ok_or(AuthError)?;

        if session.is_expired() {
            state.session_repo.delete(id).await.ok();
            return Err(AuthError);
        }

        let user = state.user_repo.find_by_id(session.user_id).await
            .map_err(|_| AuthError)?
            .ok_or(AuthError)?;

        Ok(user)
    }
}

/// Extractor that returns the current active session.
pub struct CurrentSession(pub UserSession);

impl FromRequestParts<AppState> for CurrentSession {
    type Rejection = AuthError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_request_parts(parts, state)
            .await.map_err(|_| AuthError)?;

        let token = jar
            .get("session_token")
            .map(|cookie| cookie.value())
            .ok_or(AuthError)?;

        let untrusted = UntrustedToken::<Local, V4>::try_from(token)
            .map_err(|_| AuthError)?;

        let token_data = decrypt(
            &state.secret,
            &untrusted,
            &ClaimsValidationRules::default(),
            None,
            None
        ).map_err(|_| AuthError)?;

        let session_id_str = token_data
            .payload_claims()
            .ok_or(AuthError)?
            .get_claim("session_id")
            .ok_or(AuthError)?
            .as_str()
            .ok_or(AuthError)?;

        let id = Uuid::parse_str(session_id_str).map_err(|_| AuthError)?;

        let session = state.session_repo.find_by_id(id).await
            .map_err(|_| AuthError)?
            .ok_or(AuthError)?;

        if session.is_expired() {
            state.session_repo.delete(id).await.ok();
            return Err(AuthError);
        }

        Ok(CurrentSession(session))
    }
}

/// Extractor that ensures the authenticated user has the `Admin` role.
pub struct AdminUser(pub User);

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = AuthError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let user = User::from_request_parts(parts, state).await?;
        if user.role == domain::user::UserRole::Admin {
            Ok(AdminUser(user))
        } else {
            Err(AuthError)
        }
    }
}
