use sqlx::PgPool;

use crate::data::{create_user, get_user_by_username};
use crate::domain::{AppError, AppResult, User};
use crate::infrastructure::{hash_password, verify_password, JwtService};

/// Сервис аутентификации (регистрация, вход, выдача JWT).
#[derive(Clone)]
pub struct AuthService {
    pub pool: PgPool,
    pub jwt: JwtService,
}

impl AuthService {
    pub fn new(pool: PgPool, jwt: JwtService) -> Self {
        Self { pool, jwt }
    }

    /// Регистрация: хеширует пароль (Argon2), сохраняет через UserRepository, возвращает пользователя и JWT.
    pub async fn register(
        &self,
        username: &str,
        email: &str,
        password: &str,
    ) -> AppResult<(User, String)> {
        if username.is_empty() || email.is_empty() || password.is_empty() {
            return Err(AppError::BadRequest(
                "username, email and password required".into(),
            ));
        }
        let password_hash = hash_password(password).map_err(|e| AppError::Internal(e.to_string()))?;
        let user = create_user(&self.pool, username, email, &password_hash).await?;
        let token = self
            .jwt
            .generate_token(user.id, &user.username)
            .map_err(AppError::Jwt)?;
        Ok((user, token))
    }

    /// Вход: проверяет пароль, возвращает пользователя и JWT.
    /// Неизвестный пользователь и неверный пароль дают `InvalidCredentials` (единый ответ для HTTP 401 и gRPC UNAUTHENTICATED).
    pub async fn login(&self, username: &str, password: &str) -> AppResult<(User, String)> {
        let user = get_user_by_username(&self.pool, username)
            .await?
            .ok_or(AppError::InvalidCredentials)?;
        let valid =
            verify_password(password, &user.password_hash).map_err(|e| AppError::Internal(e.to_string()))?;
        if !valid {
            return Err(AppError::InvalidCredentials);
        }
        let token = self
            .jwt
            .generate_token(user.id, &user.username)
            .map_err(AppError::Jwt)?;
        Ok((user, token))
    }
}
