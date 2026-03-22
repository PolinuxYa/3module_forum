// Доменные и прикладные ошибки (thiserror)

use actix_web::{http::StatusCode, HttpResponse, ResponseError};
use thiserror::Error;
use tonic::Status;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),

    #[error("user not found")]
    UserNotFound,

    #[error("user already exists: {0}")]
    UserAlreadyExists(String),

    #[error("invalid credentials")]
    InvalidCredentials,

    #[error("post not found: {0}")]
    PostNotFound(String),

    #[error("forbidden: {0}")]
    Forbidden(String),

    #[error("bad request: {0}")]
    BadRequest(String),

    #[error("jwt error: {0}")]
    Jwt(#[from] jsonwebtoken::errors::Error),

    #[error("internal error: {0}")]
    Internal(String),
}

impl ResponseError for AppError {
    fn error_response(&self) -> HttpResponse {
        let (status, message) = match self {
            AppError::Db(e) => {
                tracing::error!("database error: {}", e);
                (StatusCode::INTERNAL_SERVER_ERROR, "Database error".to_string())
            }
            AppError::UserNotFound => (StatusCode::NOT_FOUND, "User not found".to_string()),
            AppError::UserAlreadyExists(msg) => (StatusCode::CONFLICT, msg.clone()),
            AppError::InvalidCredentials => {
                (StatusCode::UNAUTHORIZED, "Invalid credentials".to_string())
            }
            AppError::PostNotFound(msg) => (StatusCode::NOT_FOUND, msg.clone()),
            AppError::Forbidden(msg) => (StatusCode::FORBIDDEN, msg.clone()),
            AppError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg.clone()),
            AppError::Jwt(_) => (StatusCode::UNAUTHORIZED, "Invalid token".to_string()),
            AppError::Internal(msg) => {
                tracing::error!("internal error: {}", msg);
                (StatusCode::INTERNAL_SERVER_ERROR, msg.clone())
            }
        };
        HttpResponse::build(status).json(serde_json::json!({ "error": message }))
    }
}

impl From<AppError> for Status {
    fn from(e: AppError) -> Status {
        match &e {
            AppError::UserNotFound | AppError::PostNotFound(_) => Status::not_found(e.to_string()),
            AppError::InvalidCredentials | AppError::Jwt(_) => {
                Status::unauthenticated(e.to_string())
            }
            AppError::Forbidden(_) => Status::permission_denied(e.to_string()),
            AppError::BadRequest(_) => Status::invalid_argument(e.to_string()),
            AppError::UserAlreadyExists(_) => Status::already_exists(e.to_string()),
            _ => Status::internal(e.to_string()),
        }
    }
}

pub type AppResult<T> = Result<T, AppError>;
