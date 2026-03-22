// Клиентская библиотека blog: общие типы, транспорт, HTTP/gRPC, ошибки.
// tonic::Status в варианте ошибки крупный — предупреждение clippy о размере Result избыточно здесь.
#![allow(clippy::result_large_err)]

pub mod error;
pub mod grpc_client;
pub mod http_client;
pub mod types;

pub use error::{BlogClientError, Result};
pub use grpc_client::GrpcClientImpl;
pub use http_client::{HttpClient, ListPostsResponse};
pub use types::{AuthResponse, Post, User};

use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

use tonic::transport::Channel;

/// Таймауты подключения и вызовов gRPC (секунды), согласованы по порядку величины с HTTP-клиентом.
const GRPC_CONNECT_TIMEOUT_SECS: u64 = 10;
const GRPC_REQUEST_TIMEOUT_SECS: u64 = 30;

/// Выбор транспорта: HTTP (base URL) или gRPC (endpoint URL).
#[derive(Clone, Debug)]
pub enum Transport {
    Http(String),
    Grpc(String),
}

/// Единый клиент: работает через HTTP или gRPC, хранит токен.
pub struct BlogClient {
    #[allow(dead_code)]
    transport: Transport,
    http_client: Option<Arc<HttpClient>>,
    grpc_client: Option<Arc<Mutex<GrpcClientImpl>>>,
    token: Option<String>,
}

impl BlogClient {
    /// Создаёт клиент по выбранному транспорту. Для gRPC выполняет подключение к endpoint.
    pub async fn new(transport: Transport) -> Result<Self> {
        let (http_client, grpc_client) = match &transport {
            Transport::Http(base_url) => {
                let http = HttpClient::new(base_url.as_str())?;
                (Some(Arc::new(http)), None)
            }
            Transport::Grpc(endpoint) => {
                let channel = Channel::from_shared(endpoint.clone())
                    .map_err(|e| BlogClientError::InvalidRequest(e.to_string()))?
                    .connect_timeout(Duration::from_secs(GRPC_CONNECT_TIMEOUT_SECS))
                    .timeout(Duration::from_secs(GRPC_REQUEST_TIMEOUT_SECS))
                    .connect()
                    .await
                    .map_err(BlogClientError::Transport)?;
                let grpc = GrpcClientImpl::new(channel);
                (None, Some(Arc::new(Mutex::new(grpc))))
            }
        };
        Ok(Self {
            transport,
            http_client,
            grpc_client,
            token: None,
        })
    }

    pub fn set_token(&mut self, token: Option<String>) {
        self.token = token;
    }

    pub fn get_token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    /// Регистрация; токен сохраняется в клиенте.
    pub async fn register(
        &mut self,
        username: &str,
        email: &str,
        password: &str,
    ) -> Result<AuthResponse> {
        let auth = match (&self.http_client, &self.grpc_client) {
            (Some(http), _) => http.register(username, email, password).await?,
            (_, Some(grpc)) => {
                let mut g = grpc.lock().await;
                g.register(username, email, password).await?
            }
            _ => return Err(BlogClientError::InvalidRequest("no transport".into())),
        };
        self.token = Some(auth.token.clone());
        Ok(auth)
    }

    /// Вход; токен сохраняется в клиенте.
    pub async fn login(&mut self, username: &str, password: &str) -> Result<AuthResponse> {
        let auth = match (&self.http_client, &self.grpc_client) {
            (Some(http), _) => http.login(username, password).await?,
            (_, Some(grpc)) => {
                let mut g = grpc.lock().await;
                g.login(username, password).await?
            }
            _ => return Err(BlogClientError::InvalidRequest("no transport".into())),
        };
        self.token = Some(auth.token.clone());
        Ok(auth)
    }

    /// Создание поста (требует токен).
    pub async fn create_post(&self, title: &str, content: &str) -> Result<Post> {
        let token = self
            .get_token()
            .ok_or(BlogClientError::Unauthorized)?;
        match (&self.http_client, &self.grpc_client) {
            (Some(http), _) => http.create_post(token, title, content).await,
            (_, Some(grpc)) => {
                let mut g = grpc.lock().await;
                g.create_post(token, title, content).await
            }
            _ => Err(BlogClientError::InvalidRequest("no transport".into())),
        }
    }

    /// Получение поста по id.
    pub async fn get_post(&self, id: i64) -> Result<Post> {
        match (&self.http_client, &self.grpc_client) {
            (Some(http), _) => http.get_post(id).await,
            (_, Some(grpc)) => {
                let mut g = grpc.lock().await;
                g.get_post(id).await
            }
            _ => Err(BlogClientError::InvalidRequest("no transport".into())),
        }
    }

    /// Обновление поста (требует токен).
    pub async fn update_post(
        &self,
        id: i64,
        title: Option<&str>,
        content: Option<&str>,
    ) -> Result<Post> {
        let token = self
            .get_token()
            .ok_or(BlogClientError::Unauthorized)?;
        match (&self.http_client, &self.grpc_client) {
            (Some(http), _) => http.update_post(token, id, title, content).await,
            (_, Some(grpc)) => {
                let mut g = grpc.lock().await;
                g.update_post(token, id, title, content).await
            }
            _ => Err(BlogClientError::InvalidRequest("no transport".into())),
        }
    }

    /// Удаление поста (требует токен).
    pub async fn delete_post(&self, id: i64) -> Result<()> {
        let token = self
            .get_token()
            .ok_or(BlogClientError::Unauthorized)?;
        match (&self.http_client, &self.grpc_client) {
            (Some(http), _) => http.delete_post(token, id).await,
            (_, Some(grpc)) => {
                let mut g = grpc.lock().await;
                g.delete_post(token, id).await
            }
            _ => Err(BlogClientError::InvalidRequest("no transport".into())),
        }
    }

    /// Список постов с пагинацией (limit, offset).
    pub async fn list_posts(&self, limit: u32, offset: u32) -> Result<Vec<Post>> {
        match (&self.http_client, &self.grpc_client) {
            (Some(http), _) => {
                let res = http.list_posts(limit, offset).await?;
                Ok(res.posts)
            }
            (_, Some(grpc)) => {
                let mut g = grpc.lock().await;
                g.list_posts(limit, offset).await
            }
            _ => Err(BlogClientError::InvalidRequest("no transport".into())),
        }
    }
}
