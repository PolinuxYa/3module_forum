use sqlx::PgPool;

use crate::domain::{AppError, AppResult, Post};

pub async fn create_post(
    pool: &PgPool,
    title: &str,
    content: &str,
    author_id: i64,
) -> AppResult<Post> {
    let row = sqlx::query_as::<_, Post>(
        r#"
        INSERT INTO posts (title, content, author_id)
        VALUES ($1, $2, $3)
        RETURNING id, title, content, author_id, created_at, updated_at
        "#,
    )
    .bind(title)
    .bind(content)
    .bind(author_id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

pub async fn get_post_by_id(pool: &PgPool, id: i64) -> AppResult<Option<Post>> {
    let row = sqlx::query_as::<_, Post>(
        "SELECT id, title, content, author_id, created_at, updated_at FROM posts WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn count_posts(pool: &PgPool) -> AppResult<i64> {
    let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM posts")
        .fetch_one(pool)
        .await?;
    Ok(row.0)
}

pub async fn list_posts(pool: &PgPool, limit: i64, offset: i64) -> AppResult<Vec<Post>> {
    let rows = sqlx::query_as::<_, Post>(
        r#"
        SELECT id, title, content, author_id, created_at, updated_at
        FROM posts
        ORDER BY created_at DESC
        LIMIT $1 OFFSET $2
        "#,
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn update_post(
    pool: &PgPool,
    id: i64,
    author_id: i64,
    title: Option<&str>,
    content: Option<&str>,
) -> AppResult<Post> {
    let existing = get_post_by_id(pool, id).await?
        .ok_or_else(|| AppError::PostNotFound(format!("post {} not found", id)))?;
    if existing.author_id != author_id {
        return Err(AppError::Forbidden("not the author".to_string()));
    }
    let title = title.unwrap_or(&existing.title);
    let content = content.unwrap_or(&existing.content);
    let row = sqlx::query_as::<_, Post>(
        r#"
        UPDATE posts SET title = $1, content = $2, updated_at = NOW()
        WHERE id = $3
        RETURNING id, title, content, author_id, created_at, updated_at
        "#,
    )
    .bind(title)
    .bind(content)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

pub async fn delete_post(pool: &PgPool, id: i64, author_id: i64) -> AppResult<()> {
    let existing = get_post_by_id(pool, id).await?
        .ok_or_else(|| AppError::PostNotFound(format!("post {} not found", id)))?;
    if existing.author_id != author_id {
        return Err(AppError::Forbidden("not the author".to_string()));
    }
    sqlx::query("DELETE FROM posts WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}
