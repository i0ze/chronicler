use thiserror::Error;

/// Main error type for the domain layer.
#[derive(Error, Debug)]
pub enum AppError {
    /// Returned when authentication or authorization fails.
    #[error("Unauthorized")]
    Unauthorized,
    /// Standard I/O error.
    #[error(transparent)]
    IoError(#[from] std::io::Error),
    /// Generic infrastructure error (DB, HTTP client, etc.)
    #[error("Infrastructure error: {0}")]
    InfrastructureError(String),
    /// Password hashing error from Argon2.
    #[error(transparent)]
    HashError(#[from] argon2::password_hash::Error),
    /// PASETO token encryption/decryption error.
    #[error(transparent)]
    TokenError(#[from] pasetors::errors::Error),
    /// Business logic validation error.
    #[error("Validation error: {0}")]
    ValidationError(String),
    /// General internal server error with a custom message.
    #[error("Internal error: {0}")]
    Internal(String),
}

/// A specialized Result type for the application.
pub type Result<T> = std::result::Result<T, AppError>;

impl From<validator::ValidationErrors> for AppError {
    fn from(err: validator::ValidationErrors) -> Self {
        AppError::ValidationError(err.to_string())
    }
}
