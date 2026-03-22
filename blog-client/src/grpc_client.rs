// gRPC-клиент для blog API (tonic)

pub mod blog {
    tonic::include_proto!("blog");
}

use tonic::metadata::AsciiMetadataValue;
use tonic::transport::Channel;
use tonic::Request;

use crate::error::{BlogClientError, Result};
use crate::types::{AuthResponse, Post, User};

use blog::auth_client::AuthClient;
use blog::blog_client::BlogClient as TonicBlogClient;
use blog::{LoginRequest, LoginResponse, RegisterRequest};

fn bearer_metadata(token: &str) -> Result<AsciiMetadataValue> {
    let value = format!("Bearer {}", token);
    AsciiMetadataValue::try_from(value)
        .map_err(|e| BlogClientError::InvalidRequest(format!("invalid Authorization header: {}", e)))
}

/// gRPC-обёртка: Auth + Blog с общим каналом.
pub struct GrpcClientImpl {
    auth: AuthClient<Channel>,
    blog: TonicBlogClient<Channel>,
}

fn post_proto_to_post(p: blog::Post) -> Post {
    Post {
        id: p.id,
        title: p.title,
        content: p.content,
        author_id: p.author_id,
        created_at: p.created_at,
        updated_at: p.updated_at,
    }
}

impl GrpcClientImpl {
    pub fn new(channel: Channel) -> Self {
        Self {
            auth: AuthClient::new(channel.clone()),
            blog: TonicBlogClient::new(channel),
        }
    }

    /// Register → AuthResponse (поля пользователя из ответа сервера).
    pub async fn register(
        &mut self,
        username: &str,
        email: &str,
        password: &str,
    ) -> Result<AuthResponse> {
        let req = RegisterRequest {
            username: username.to_string(),
            password: password.to_string(),
            email: email.to_string(),
        };
        let res = self.auth.register(req).await.map_err(BlogClientError::Grpc)?;
        let r = res.into_inner();
        let user_id: i64 = r
            .user_id
            .parse()
            .map_err(|_| BlogClientError::InvalidRequest("invalid user_id in RegisterResponse".into()))?;
        Ok(AuthResponse {
            token: r.token,
            user: User {
                id: user_id,
                username: r.username,
                email: r.email,
                created_at: r.created_at,
            },
        })
    }

    /// Login → AuthResponse
    pub async fn login(&mut self, username: &str, password: &str) -> Result<AuthResponse> {
        let req = LoginRequest {
            username: username.to_string(),
            password: password.to_string(),
        };
        let res = self.auth.login(req).await.map_err(BlogClientError::Grpc)?;
        let r: LoginResponse = res.into_inner();
        let user_id: i64 = r
            .user_id
            .parse()
            .map_err(|_| BlogClientError::InvalidRequest("invalid user_id in LoginResponse".into()))?;
        Ok(AuthResponse {
            token: r.token,
            user: User {
                id: user_id,
                username: r.username,
                email: r.email,
                created_at: r.created_at,
            },
        })
    }

    /// ListPosts
    pub async fn list_posts(&mut self, limit: u32, offset: u32) -> Result<Vec<Post>> {
        let req = blog::ListPostsRequest { limit, offset };
        let res = self.blog.list_posts(req).await.map_err(BlogClientError::Grpc)?;
        let list = res.into_inner();
        Ok(list.posts.into_iter().map(post_proto_to_post).collect())
    }

    /// GetPost(id) — id в proto строка.
    pub async fn get_post(&mut self, id: i64) -> Result<Post> {
        let req = blog::GetPostRequest {
            id: id.to_string(),
        };
        let res = self.blog.get_post(req).await;
        match res {
            Err(e) if e.code() == tonic::Code::NotFound => Err(BlogClientError::NotFound),
            Err(e) if e.code() == tonic::Code::Unauthenticated => Err(BlogClientError::Unauthorized),
            Err(e) => Err(BlogClientError::Grpc(e)),
            Ok(r) => Ok(post_proto_to_post(r.into_inner())),
        }
    }

    /// CreatePost (требует токен в metadata).
    pub async fn create_post(
        &mut self,
        token: &str,
        title: &str,
        content: &str,
    ) -> Result<Post> {
        let req = blog::CreatePostRequest {
            title: title.to_string(),
            content: content.to_string(),
            author_id: String::new(), // сервер берёт из JWT
        };
        let mut req = Request::new(req);
        req.metadata_mut()
            .insert("authorization", bearer_metadata(token)?);
        let res = self.blog.create_post(req).await;
        match res {
            Err(e) if e.code() == tonic::Code::Unauthenticated => Err(BlogClientError::Unauthorized),
            Err(e) if e.code() == tonic::Code::PermissionDenied => Err(BlogClientError::Forbidden),
            Err(e) => Err(BlogClientError::Grpc(e)),
            Ok(r) => Ok(post_proto_to_post(r.into_inner())),
        }
    }

    /// UpdatePost (требует токен).
    pub async fn update_post(
        &mut self,
        token: &str,
        id: i64,
        title: Option<&str>,
        content: Option<&str>,
    ) -> Result<Post> {
        let req = blog::UpdatePostRequest {
            id: id.to_string(),
            title: title.map(String::from),
            content: content.map(String::from),
        };
        let mut req = Request::new(req);
        req.metadata_mut()
            .insert("authorization", bearer_metadata(token)?);
        let res = self.blog.update_post(req).await;
        match res {
            Err(e) if e.code() == tonic::Code::NotFound => Err(BlogClientError::NotFound),
            Err(e) if e.code() == tonic::Code::Unauthenticated => Err(BlogClientError::Unauthorized),
            Err(e) if e.code() == tonic::Code::PermissionDenied => Err(BlogClientError::Forbidden),
            Err(e) => Err(BlogClientError::Grpc(e)),
            Ok(r) => Ok(post_proto_to_post(r.into_inner())),
        }
    }

    /// DeletePost (требует токен).
    pub async fn delete_post(&mut self, token: &str, id: i64) -> Result<()> {
        let req = blog::DeletePostRequest {
            id: id.to_string(),
        };
        let mut req = Request::new(req);
        req.metadata_mut()
            .insert("authorization", bearer_metadata(token)?);
        let res = self.blog.delete_post(req).await;
        match res {
            Err(e) if e.code() == tonic::Code::NotFound => Err(BlogClientError::NotFound),
            Err(e) if e.code() == tonic::Code::Unauthenticated => Err(BlogClientError::Unauthorized),
            Err(e) if e.code() == tonic::Code::PermissionDenied => Err(BlogClientError::Forbidden),
            Err(e) => Err(BlogClientError::Grpc(e)),
            Ok(_) => Ok(()),
        }
    }
}
