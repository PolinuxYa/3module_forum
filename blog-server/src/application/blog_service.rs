use sqlx::PgPool;

use crate::data;
use crate::domain::{AppError, AppResult, Post};

/// Сервис блога (CRUD постов).
#[derive(Clone)]
pub struct BlogService {
    pub pool: PgPool,
}

impl BlogService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn create_post(
        &self,
        title: &str,
        content: &str,
        author_id: i64,
    ) -> AppResult<Post> {
        if title.is_empty() {
            return Err(AppError::BadRequest("title required".into()));
        }
        data::create_post(&self.pool, title, content, author_id).await
    }

    pub async fn get_post(&self, id: i64) -> AppResult<Post> {
        data::get_post_by_id(&self.pool, id)
            .await?
            .ok_or_else(|| AppError::PostNotFound(format!("post {} not found", id)))
    }

    /// Список постов с общим количеством для пагинации.
    pub async fn list_posts(
        &self,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<Post>, i64)> {
        let posts = data::list_posts(&self.pool, limit, offset).await?;
        let total = data::count_posts(&self.pool).await?;
        Ok((posts, total))
    }

    pub async fn update_post(
        &self,
        id: i64,
        author_id: i64,
        title: Option<&str>,
        content: Option<&str>,
    ) -> AppResult<Post> {
        data::update_post(&self.pool, id, author_id, title, content).await
    }

    pub async fn delete_post(&self, id: i64, author_id: i64) -> AppResult<()> {
        data::delete_post(&self.pool, id, author_id).await
    }
}
