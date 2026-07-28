use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::SaltString;
use async_trait::async_trait;
use jiff::ToSpan;
use serde::{Deserialize, Serialize};
use validator::Validate;
use crate::error::Result;
use uuid::Uuid;

/// Represents a registered system user.
#[derive(Serialize, Deserialize, Validate, Debug, Clone)]
pub struct User {
    /// Unique database identifier.
    pub id: i64,
    /// Login name (4-20 characters).
    #[validate(length(min = 4, max = 20))]
    pub login: String,
    /// Argon2 password hash.
    pub password_hash: String,
    /// User permissions role.
    pub role: UserRole,
}

/// Available authorization roles.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum UserRole {
    /// Access to all admin features.
    Admin,
    /// Standard user access.
    User,
}

impl User {
    /// Updates the user's password with a new hash.
    pub fn change_password(&mut self, new_password: &str) -> Result<&str> {
        self.password_hash = Self::hash_password(new_password)?;
        Ok(&self.password_hash)
    }
    /// Verifies if the provided password matches the stored hash.
    pub fn verify_password(&self, password: &str) -> Result<bool> {
        match Argon2::default().verify_password(
            password.as_bytes(),
            &PasswordHash::new(self.password_hash.as_str())?
        ) {
            Ok(_) => Ok(true),
            Err(_) => Ok(false),
        }
    }
    /// Creates a new user with a hashed password.
    pub fn new(login: String, password: String) -> Result<Self> {
        Ok(Self { id: 0, login, password_hash: Self::hash_password(&password)?, role: UserRole::User })
    }

    /// Placeholder for fetching profile picture.
    pub fn get_profile_picture(&self) -> Result<String> {
        Ok("".to_string())
    }

    /// Internal helper to hash passwords using Argon2.
    fn hash_password(password: &str) -> Result<String> {
        let salt = SaltString::generate(&mut OsRng);
        let argon2 = Argon2::default();
        Ok(argon2.hash_password(password.as_bytes(), &salt)?.to_string())
    }
}

/// Represents an active authenticated session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSession {
    /// Unique session identifier (UUID v7).
    pub id: Uuid,
    /// ID of the user owning the session.
    pub user_id: i64,
    /// Client's User-Agent string.
    pub user_agent: Option<String>,
    /// Client's IP address.
    pub ip_address: Option<String>,
    /// Moment when the session expires.
    pub expires_at: jiff::Timestamp,
}

impl UserSession {
    /// Creates a new session valid for 30 days.
    pub fn new(user_id: i64, user_agent: Option<String>, ip_address: Option<String>) -> Self {
        UserSession {
            id: Uuid::now_v7(),
            user_id,
            user_agent,
            ip_address,
            expires_at: jiff::Timestamp::now().checked_add((30 * 24).hours()).expect("valid timestamp"),
        }
    }

    /// Checks if the session is past its expiration date.
    pub fn is_expired(&self) -> bool {
        self.expires_at < jiff::Timestamp::now()
    }
}

/// Interface for user data persistence.
#[async_trait]
pub trait UserRepo {
    /// Finds a user by their unique ID.
    async fn find_by_id(&self, id: i64) -> Result<Option<User>>;
    /// Finds a user by their login name.
    async fn find_by_login(&self, login: &str) -> Result<Option<User>>;
    /// Persists a user and returns their ID.
    async fn save(&self, user: &User) -> Result<i64>;
}

/// Interface for session management.
#[async_trait]
pub trait SessionRepo {
    /// Finds a session by its unique UUID.
    async fn find_by_id(&self, id: Uuid) -> Result<Option<UserSession>>;
    /// Finds all sessions for a specific user.
    async fn find_by_user_id(&self, user_id: i64) -> Result<Vec<UserSession>>;
    /// Persists a session.
    async fn save(&self, session: &UserSession) -> Result<()>;
    /// Deletes a specific session.
    async fn delete(&self, id: Uuid) -> Result<()>;
    /// Deletes all sessions for a specific user.
    async fn delete_for_user(&self, user_id: i64) -> Result<()>;
    /// Removes all sessions that are past their expiration date.
    async fn delete_expired(&self) -> Result<()>;
}
