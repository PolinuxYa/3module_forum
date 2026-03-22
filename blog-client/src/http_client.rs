// HTTP-клиент для blog API (reqwest + json)

use std::time::Duration;

use reqwest::Client;
use serde::Deserialize;

use crate::error::{BlogClientError, Result};
use crate::types::{AuthResponse, Post};

/// Тайм-аут запроса по умолчанию (секунды).
const DEFAULT_REQUEST_TIMEOUT_SECS: u64 = 10;

/// HTTP-based blog API client.
pub struct HttpClient {
    base_url: String,
    client: Client,
}

impl HttpClient {
    pub fn new(base_url: impl Into<String>) -> Result<Self> {
        let base_url = base_url.into();
        let client = Client::builder()
            .timeout(Duration::from_secs(DEFAULT_REQUEST_TIMEOUT_SECS))
            .build()
            .map_err(BlogClientError::Http)?;
        Ok(Self { base_url, client })
    }

    /// Переопределяет тайм-аут HTTP-клиента (по умолчанию 10 с в [`new`](Self::new)).
    pub fn with_timeout(mut self, timeout: Duration) -> Result<Self> {
        self.client = Client::builder()
            .timeout(timeout)
            .build()
            .map_err(BlogClientError::Http)?;
        Ok(self)
    }

    fn url(&self, path: &str) -> String {
        let base = self.base_url.trim_end_matches('/');
        format!("{}{}", base, path)
    }

    fn map_status(&self, status: reqwest::StatusCode, body: Option<String>) -> BlogClientError {
        let detail = body.unwrap_or_else(|| status.to_string());
        match status.as_u16() {
            401 => BlogClientError::Unauthorized,
            403 => BlogClientError::Forbidden,
            404 => BlogClientError::NotFound,
            400 | 409 => BlogClientError::InvalidRequest(detail),
            _ => BlogClientError::InvalidRequest(detail),
        }
    }

    /// POST /api/auth/register
    pub async fn register(
        &self,
        username: &str,
        email: &str,
        password: &str,
    ) -> Result<AuthResponse> {
        let url = self.url("/api/auth/register");
        let body = serde_json::json!({
            "username": username,
            "email": email,
            "password": password,
        });
        let res = self
            .client
            .post(&url)
            .json(&body)
            .send()
            .await?;
        let status = res.status();
        let text = res.text().await.ok();
        if !status.is_success() {
            return Err(self.map_status(status, text));
        }
        let json: AuthResponse = serde_json::from_str(text.as_deref().unwrap_or("{}"))
            .map_err(|e| BlogClientError::InvalidRequest(e.to_string()))?;
        Ok(json)
    }

    /// POST /api/auth/login
    pub async fn login(&self, username: &str, password: &str) -> Result<AuthResponse> {
        let url = self.url("/api/auth/login");
        let body = serde_json::json!({
            "username": username,
            "password": password,
        });
        let res = self.client.post(&url).json(&body).send().await?;
        let status = res.status();
        let text = res.text().await.ok();
        if !status.is_success() {
            return Err(self.map_status(status, text));
        }
        let json: AuthResponse = serde_json::from_str(text.as_deref().unwrap_or("{}"))
            .map_err(|e| BlogClientError::InvalidRequest(e.to_string()))?;
        Ok(json)
    }

    /// GET /api/posts?limit=&offset=
    pub async fn list_posts(&self, limit: u32, offset: u32) -> Result<ListPostsResponse> {
        let url = self.url(&format!("/api/posts?limit={}&offset={}", limit, offset));
        let res = self.client.get(&url).send().await?;
        let status = res.status();
        let text = res.text().await.ok();
        if !status.is_success() {
            return Err(self.map_status(status, text));
        }
        let json: ListPostsResponse = serde_json::from_str(text.as_deref().unwrap_or("{}"))
            .map_err(|e| BlogClientError::InvalidRequest(e.to_string()))?;
        Ok(json)
    }

    /// GET /api/posts/{id}
    pub async fn get_post(&self, id: i64) -> Result<Post> {
        let url = self.url(&format!("/api/posts/{}", id));
        let res = self.client.get(&url).send().await?;
        let status = res.status();
        let text = res.text().await.ok();
        if status.as_u16() == 404 {
            return Err(BlogClientError::NotFound);
        }
        if !status.is_success() {
            return Err(self.map_status(status, text));
        }
        let json: Post = serde_json::from_str(text.as_deref().unwrap_or("{}"))
            .map_err(|e| BlogClientError::InvalidRequest(e.to_string()))?;
        Ok(json)
    }

    /// POST /api/posts (requires token)
    pub async fn create_post(&self, token: &str, title: &str, content: &str) -> Result<Post> {
        let url = self.url("/api/posts");
        let body = serde_json::json!({ "title": title, "content": content });
        let res = self
            .client
            .post(&url)
            .header("Authorization", format!("Bearer {}", token))
            .json(&body)
            .send()
            .await?;
        let status = res.status();
        let text = res.text().await.ok();
        if status.as_u16() == 401 {
            return Err(BlogClientError::Unauthorized);
        }
        if status.as_u16() == 403 {
            return Err(BlogClientError::Forbidden);
        }
        if !status.is_success() {
            return Err(self.map_status(status, text));
        }
        let json: Post = serde_json::from_str(text.as_deref().unwrap_or("{}"))
            .map_err(|e| BlogClientError::InvalidRequest(e.to_string()))?;
        Ok(json)
    }

    /// PUT /api/posts/{id} (requires token)
    pub async fn update_post(
        &self,
        token: &str,
        id: i64,
        title: Option<&str>,
        content: Option<&str>,
    ) -> Result<Post> {
        let url = self.url(&format!("/api/posts/{}", id));
        let body = serde_json::json!({
            "title": title,
            "content": content,
        });
        let res = self
            .client
            .put(&url)
            .header("Authorization", format!("Bearer {}", token))
            .json(&body)
            .send()
            .await?;
        let status = res.status();
        let text = res.text().await.ok();
        if status.as_u16() == 401 {
            return Err(BlogClientError::Unauthorized);
        }
        if status.as_u16() == 403 {
            return Err(BlogClientError::Forbidden);
        }
        if status.as_u16() == 404 {
            return Err(BlogClientError::NotFound);
        }
        if !status.is_success() {
            return Err(self.map_status(status, text));
        }
        let json: Post = serde_json::from_str(text.as_deref().unwrap_or("{}"))
            .map_err(|e| BlogClientError::InvalidRequest(e.to_string()))?;
        Ok(json)
    }

    /// DELETE /api/posts/{id} (requires token)
    pub async fn delete_post(&self, token: &str, id: i64) -> Result<()> {
        let url = self.url(&format!("/api/posts/{}", id));
        let res = self
            .client
            .delete(&url)
            .header("Authorization", format!("Bearer {}", token))
            .send()
            .await?;
        let status = res.status();
        if status.as_u16() == 401 {
            return Err(BlogClientError::Unauthorized);
        }
        if status.as_u16() == 403 {
            return Err(BlogClientError::Forbidden);
        }
        if status.as_u16() == 404 {
            return Err(BlogClientError::NotFound);
        }
        if !status.is_success() {
            let text = res.text().await.ok();
            return Err(self.map_status(status, text));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub struct ListPostsResponse {
    pub posts: Vec<Post>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}
