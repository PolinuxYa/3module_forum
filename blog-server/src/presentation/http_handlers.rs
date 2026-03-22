use actix_web::{web, HttpResponse};
use actix_web_httpauth::middleware::HttpAuthentication;
use serde::Deserialize;
use std::sync::Arc;

use crate::application::{AuthService, BlogService};
use crate::domain::{AppError, Post, User};
use crate::presentation::middleware::{jwt_validator, AuthenticatedUser};

/// Значения по умолчанию для query `limit` / `offset` у GET /api/posts.
const DEFAULT_POST_LIST_LIMIT: i64 = 10;
const MAX_POST_LIST_LIMIT: i64 = 100;

pub fn configure(cfg: &mut web::ServiceConfig) {
    let bearer = HttpAuthentication::bearer(jwt_validator);
    cfg.service(
        web::scope("/api")
            .service(
                web::scope("/auth")
                    .route("/register", web::post().to(register_handler))
                    .route("/login", web::post().to(login_handler)),
            )
            .route("/posts", web::get().to(list_posts_handler))
            .route("/posts/{id}", web::get().to(get_post_handler))
            .service(
                web::scope("/posts")
                    .wrap(bearer)
                    .route("", web::post().to(create_post_handler))
                    .route("/{id}", web::put().to(update_post_handler))
                    .route("/{id}", web::delete().to(delete_post_handler)),
            ),
    );
}

#[derive(Deserialize)]
pub struct RegisterBody {
    username: String,
    email: String,
    password: String,
}

#[derive(Deserialize)]
pub struct LoginBody {
    username: String,
    password: String,
}

#[derive(Deserialize)]
pub struct CreatePostBody {
    title: String,
    content: String,
}

#[derive(Deserialize)]
pub struct UpdatePostBody {
    title: Option<String>,
    content: Option<String>,
}

#[derive(Deserialize)]
pub struct ListQuery {
    limit: Option<i64>,
    offset: Option<i64>,
}

/// POST /api/auth/register — регистрация. 201 Created с {"token", "user"}, 409 при UserAlreadyExists.
async fn register_handler(
    auth_service: web::Data<Arc<AuthService>>,
    body: web::Json<RegisterBody>,
) -> Result<HttpResponse, AppError> {
    let (user, token) = auth_service
        .register(&body.username, &body.email, &body.password)
        .await?;
    Ok(HttpResponse::Created().json(serde_json::json!({
        "token": token,
        "user": UserDto::from(&user),
    })))
}

/// POST /api/auth/login — вход. 200 OK с {"token", "user"}, 401 при неверных credentials.
async fn login_handler(
    auth_service: web::Data<Arc<AuthService>>,
    body: web::Json<LoginBody>,
) -> Result<HttpResponse, AppError> {
    let (user, token) = auth_service
        .login(&body.username, &body.password)
        .await?;
    Ok(HttpResponse::Ok().json(serde_json::json!({
        "token": token,
        "user": UserDto::from(&user),
    })))
}

/// GET /api/posts — список постов (публичный). limit=10, offset=0 по умолчанию.
async fn list_posts_handler(
    blog_service: web::Data<Arc<BlogService>>,
    query: web::Query<ListQuery>,
) -> Result<HttpResponse, AppError> {
    let limit = query
        .limit
        .unwrap_or(DEFAULT_POST_LIST_LIMIT)
        .min(MAX_POST_LIST_LIMIT);
    let offset = query.offset.unwrap_or(0);
    let (posts, total) = blog_service.list_posts(limit, offset).await?;
    let posts_dto: Vec<PostDto> = posts.into_iter().map(PostDto::from).collect();
    Ok(HttpResponse::Ok().json(serde_json::json!({
        "posts": posts_dto,
        "total": total,
        "limit": limit,
        "offset": offset,
    })))
}

/// GET /api/posts/{id} — получение поста (публичный). 200 OK или 404 Not Found.
async fn get_post_handler(
    blog_service: web::Data<Arc<BlogService>>,
    id: web::Path<i64>,
) -> Result<HttpResponse, AppError> {
    let post = blog_service.get_post(*id).await?;
    Ok(HttpResponse::Ok().json(PostDto::from(post)))
}

/// POST /api/posts — создание поста (требует аутентификации). 201 Created.
async fn create_post_handler(
    blog_service: web::Data<Arc<BlogService>>,
    auth: AuthenticatedUser,
    body: web::Json<CreatePostBody>,
) -> Result<HttpResponse, AppError> {
    let post = blog_service
        .create_post(&body.title, &body.content, auth.user_id)
        .await?;
    Ok(HttpResponse::Created().json(PostDto::from(post)))
}

/// PUT /api/posts/{id} — обновление поста (требует аутентификации). 200 OK или 404/403.
async fn update_post_handler(
    blog_service: web::Data<Arc<BlogService>>,
    auth: AuthenticatedUser,
    id: web::Path<i64>,
    body: web::Json<UpdatePostBody>,
) -> Result<HttpResponse, AppError> {
    let post = blog_service
        .update_post(
            *id,
            auth.user_id,
            body.title.as_deref(),
            body.content.as_deref(),
        )
        .await?;
    Ok(HttpResponse::Ok().json(PostDto::from(post)))
}

/// DELETE /api/posts/{id} — удаление поста (требует аутентификации). 204 No Content или 404/403.
async fn delete_post_handler(
    blog_service: web::Data<Arc<BlogService>>,
    auth: AuthenticatedUser,
    id: web::Path<i64>,
) -> Result<HttpResponse, AppError> {
    blog_service.delete_post(*id, auth.user_id).await?;
    Ok(HttpResponse::NoContent().finish())
}

#[derive(serde::Serialize)]
struct UserDto {
    id: i64,
    username: String,
    email: String,
    created_at: i64,
}

impl UserDto {
    fn from(u: &User) -> Self {
        Self {
            id: u.id,
            username: u.username.clone(),
            email: u.email.clone(),
            created_at: u.created_at.timestamp(),
        }
    }
}

#[derive(serde::Serialize)]
struct PostDto {
    id: String,
    title: String,
    content: String,
    author_id: String,
    created_at: i64,
    updated_at: i64,
}

impl From<Post> for PostDto {
    fn from(p: Post) -> Self {
        PostDto {
            id: p.id.to_string(),
            title: p.title,
            content: p.content,
            author_id: p.author_id.to_string(),
            created_at: p.created_at.timestamp(),
            updated_at: p.updated_at.timestamp(),
        }
    }
}
