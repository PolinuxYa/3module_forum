// gRPC-сервис: реализация всех методов из proto/blog.proto.
// Использует те же AuthService и BlogService из application, что и HTTP handlers.

use std::net::SocketAddr;
use std::sync::Arc;
use tonic::transport::Server;
use tonic::{Request, Response, Status};

use crate::application::{AuthService, BlogService};
use crate::domain::Post as DomainPost;
use crate::generated::blog::auth_server::Auth;
use crate::generated::blog::blog_server::Blog;
use crate::generated::blog::{
    CreatePostRequest, DeletePostRequest, DeletePostResponse, GetPostRequest,
    ListPostsRequest, ListPostsResponse, LoginRequest, LoginResponse, Post as ProtoPost,
    RegisterRequest, RegisterResponse, UpdatePostRequest,
};
use crate::infrastructure::JwtService;

/// Извлекает JWT из метаданных: request.metadata().get("authorization"),
/// убирает префикс "Bearer " и проверяет токен через JwtService.
/// Возвращает user_id из claims или Status::unauthenticated.
#[allow(clippy::result_large_err)] // `tonic::Status` в Err крупный — норма для gRPC
fn user_id_from_metadata<T>(req: &Request<T>, jwt: &JwtService) -> Result<i64, Status> {
    let auth = req
        .metadata()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| Status::unauthenticated("missing authorization metadata"))?;
    let token = auth
        .strip_prefix("Bearer ")
        .or_else(|| auth.strip_prefix("bearer "))
        .ok_or_else(|| Status::unauthenticated("expected Bearer token"))?;
    let claims = jwt
        .verify_token(token)
        .map_err(|_| Status::unauthenticated("invalid or expired token"))?;
    Ok(claims.user_id)
}

/// Преобразует доменную модель Post в protobuf-тип.
fn domain_to_proto(p: &DomainPost) -> ProtoPost {
    ProtoPost {
        id: p.id.to_string(),
        title: p.title.clone(),
        content: p.content.clone(),
        author_id: p.author_id.to_string(),
        created_at: p.created_at.timestamp(),
        updated_at: p.updated_at.timestamp(),
    }
}

/// gRPC-обёртка над AuthService из application слоя.
pub struct AuthGrpcService {
    pub auth_service: Arc<AuthService>,
}

#[tonic::async_trait]
impl Auth for AuthGrpcService {
    async fn register(
        &self,
        request: Request<RegisterRequest>,
    ) -> Result<Response<RegisterResponse>, Status> {
        let r = request.into_inner();
        let (user, token) = self
            .auth_service
            .register(&r.username, &r.email, &r.password)
            .await
            .map_err(Status::from)?;
        Ok(Response::new(RegisterResponse {
            user_id: user.id.to_string(),
            token,
            username: user.username.clone(),
            email: user.email.clone(),
            created_at: user.created_at.timestamp(),
        }))
    }

    async fn login(
        &self,
        request: Request<LoginRequest>,
    ) -> Result<Response<LoginResponse>, Status> {
        let r = request.into_inner();
        let (user, token) = self
            .auth_service
            .login(&r.username, &r.password)
            .await
            .map_err(Status::from)?;
        let expires_at = chrono::Utc::now().timestamp()
            + self.auth_service.jwt.exp_hours() * 3600;
        Ok(Response::new(LoginResponse {
            token,
            user_id: user.id.to_string(),
            expires_at,
            username: user.username.clone(),
            email: user.email.clone(),
            created_at: user.created_at.timestamp(),
        }))
    }
}

/// gRPC-обёртка над BlogService из application слоя.
/// Для защищённых методов (CreatePost, UpdatePost, DeletePost) проверяет JWT через JwtService.
pub struct BlogGrpcService {
    pub blog_service: Arc<BlogService>,
    pub jwt: JwtService,
}

#[tonic::async_trait]
impl Blog for BlogGrpcService {
    /// CreatePost — защищённый: JWT из metadata, user_id из claims.
    async fn create_post(
        &self,
        request: Request<CreatePostRequest>,
    ) -> Result<Response<ProtoPost>, Status> {
        let user_id = user_id_from_metadata(&request, &self.jwt)?;
        let r = request.into_inner();
        let post = self
            .blog_service
            .create_post(&r.title, &r.content, user_id)
            .await
            .map_err(Status::from)?;
        Ok(Response::new(domain_to_proto(&post)))
    }

    /// GetPost — публичный.
    async fn get_post(
        &self,
        request: Request<GetPostRequest>,
    ) -> Result<Response<ProtoPost>, Status> {
        let r = request.into_inner();
        let id: i64 = r
            .id
            .parse()
            .map_err(|_| Status::invalid_argument("invalid id"))?;
        let post = self.blog_service.get_post(id).await.map_err(Status::from)?;
        Ok(Response::new(domain_to_proto(&post)))
    }

    /// UpdatePost — защищённый: JWT, проверка авторства в BlogService.
    async fn update_post(
        &self,
        request: Request<UpdatePostRequest>,
    ) -> Result<Response<ProtoPost>, Status> {
        let user_id = user_id_from_metadata(&request, &self.jwt)?;
        let r = request.into_inner();
        let id: i64 = r
            .id
            .parse()
            .map_err(|_| Status::invalid_argument("invalid id"))?;
        let post = self
            .blog_service
            .update_post(id, user_id, r.title.as_deref(), r.content.as_deref())
            .await
            .map_err(Status::from)?;
        Ok(Response::new(domain_to_proto(&post)))
    }

    /// DeletePost — защищённый: JWT, проверка авторства в BlogService.
    async fn delete_post(
        &self,
        request: Request<DeletePostRequest>,
    ) -> Result<Response<DeletePostResponse>, Status> {
        let user_id = user_id_from_metadata(&request, &self.jwt)?;
        let r = request.into_inner();
        let id: i64 = r
            .id
            .parse()
            .map_err(|_| Status::invalid_argument("invalid id"))?;
        self.blog_service
            .delete_post(id, user_id)
            .await
            .map_err(Status::from)?;
        Ok(Response::new(DeletePostResponse { success: true }))
    }

    /// ListPosts — публичный.
    async fn list_posts(
        &self,
        request: Request<ListPostsRequest>,
    ) -> Result<Response<ListPostsResponse>, Status> {
        let r = request.into_inner();
        let limit = r.limit as i64;
        let offset = r.offset as i64;
        let (posts, _) = self
            .blog_service
            .list_posts(limit, offset)
            .await
            .map_err(Status::from)?;
        Ok(Response::new(ListPostsResponse {
            posts: posts.iter().map(domain_to_proto).collect(),
        }))
    }
}

/// Запускает gRPC-сервер на 0.0.0.0:port.
/// Использует те же Arc<AuthService>, Arc<BlogService> и JwtService, что и HTTP.
pub async fn run_grpc(
    auth_service: Arc<AuthService>,
    blog_service: Arc<BlogService>,
    jwt: JwtService,
    port: u16,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    tracing::info!("gRPC server listening on {}", addr);
    let auth_svc = AuthGrpcService {
        auth_service: auth_service.clone(),
    };
    let blog_svc = BlogGrpcService {
        blog_service: blog_service.clone(),
        jwt: jwt.clone(),
    };
    Server::builder()
        .add_service(crate::generated::blog::auth_server::AuthServer::new(auth_svc))
        .add_service(crate::generated::blog::blog_server::BlogServer::new(blog_svc))
        .serve(addr)
        .await?;
    Ok(())
}
