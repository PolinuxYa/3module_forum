// JWT Middleware: проверка Bearer-токена и извлечение AuthenticatedUser

use actix_web::dev::Payload;
use actix_web::{web, FromRequest, HttpRequest, HttpMessage};
use actix_web_httpauth::extractors::bearer::BearerAuth;
use actix_web_httpauth::extractors::AuthenticationError;
use std::future::Future;
use std::pin::Pin;

use crate::domain::AppError;
use crate::infrastructure::JwtService;

/// Пользователь, извлечённый из JWT (вставлен в extensions в jwt_validator).
#[derive(Debug, Clone)]
pub struct AuthenticatedUser {
    pub user_id: i64,
    #[allow(dead_code)]
    pub username: String,
}

/// Валидатор для HttpAuthentication::bearer: проверяет токен через JwtService
/// и вставляет AuthenticatedUser в req.extensions_mut().
pub async fn jwt_validator(
    req: actix_web::dev::ServiceRequest,
    credentials: BearerAuth,
) -> Result<actix_web::dev::ServiceRequest, (actix_web::Error, actix_web::dev::ServiceRequest)> {
    let jwt = match req.app_data::<web::Data<JwtService>>() {
        Some(j) => j,
        None => {
            return Err((
                actix_web::error::ErrorInternalServerError("JwtService not in app_data"),
                req,
            ));
        }
    };
    let claims = match jwt.verify_token(credentials.token()) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(error = %e, "invalid or expired JWT");
            let config = req
                .app_data::<actix_web_httpauth::extractors::bearer::Config>()
                .cloned()
                .unwrap_or_default();
            return Err((
                AuthenticationError::from(config).into(),
                req,
            ));
        }
    };
    let auth_user = AuthenticatedUser {
        user_id: claims.user_id,
        username: claims.username,
    };
    req.extensions_mut().insert(auth_user);
    Ok(req)
}

impl FromRequest for AuthenticatedUser {
    type Error = AppError;
    type Future = Pin<Box<dyn Future<Output = Result<Self, Self::Error>> + Send>>;

    fn from_request(req: &HttpRequest, _payload: &mut Payload) -> Self::Future {
        let user = req.extensions().get::<AuthenticatedUser>().cloned();
        Box::pin(async move { user.ok_or_else(|| AppError::InvalidCredentials) })
    }
}
