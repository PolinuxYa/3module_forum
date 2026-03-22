// Обработка ошибок клиента (thiserror)

use thiserror::Error;

#[derive(Error, Debug)]
pub enum BlogClientError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("gRPC call failed: {0}")]
    Grpc(#[from] tonic::Status),

    #[error("gRPC connection failed: {0}")]
    Transport(#[from] tonic::transport::Error),

    #[error("resource not found")]
    NotFound,

    #[error("authentication required or token invalid/expired")]
    Unauthorized,

    #[error("access forbidden (e.g. not the author of this post)")]
    Forbidden,

    #[error("invalid request: {0}")]
    InvalidRequest(String),
}

pub type Result<T> = std::result::Result<T, BlogClientError>;
