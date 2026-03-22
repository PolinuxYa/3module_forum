// JWT (JwtService, Claims) и хеширование паролей (Argon2)

use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};

/// Claims JWT-токена: user_id, username, время истечения.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub user_id: i64,
    pub username: String,
    pub exp: i64,
    #[serde(default)]
    pub iat: i64,
}

/// Сервис для генерации и проверки JWT (encoding/decoding ключи из секрета).
#[derive(Clone)]
pub struct JwtService {
    encoding_key: EncodingKey,
    decoding_key: DecodingKey,
    /// Время жизни токена в часах (по умолчанию 24).
    exp_hours: i64,
}

impl JwtService {
    /// Создаёт сервис из секретного ключа (время жизни токена 24 часа).
    #[allow(dead_code)]
    pub fn new(secret: &str) -> Self {
        Self::with_exp_hours(secret, 24)
    }

    /// Создаёт сервис с заданным временем жизни токена в часах.
    pub fn with_exp_hours(secret: &str, exp_hours: i64) -> Self {
        Self {
            encoding_key: EncodingKey::from_secret(secret.as_ref()),
            decoding_key: DecodingKey::from_secret(secret.as_ref()),
            exp_hours,
        }
    }

    /// Время жизни токена в часах (как в JWT).
    pub fn exp_hours(&self) -> i64 {
        self.exp_hours
    }

    /// Генерирует JWT-токен (время жизни задаётся при создании сервиса, по умолчанию 24 часа).
    pub fn generate_token(
        &self,
        user_id: i64,
        username: &str,
    ) -> Result<String, jsonwebtoken::errors::Error> {
        let now = Utc::now();
        let exp = now + Duration::hours(self.exp_hours);
        let claims = Claims {
            user_id,
            username: username.to_string(),
            exp: exp.timestamp(),
            iat: now.timestamp(),
        };
        encode(&Header::default(), &claims, &self.encoding_key)
    }

    /// Проверяет и декодирует токен, возвращает Claims.
    pub fn verify_token(&self, token: &str) -> Result<Claims, jsonwebtoken::errors::Error> {
        decode::<Claims>(token, &self.decoding_key, &Validation::default()).map(|d| d.claims)
    }
}

// Обратная совместимость (для тестов или внешнего кода).
#[allow(dead_code)]
pub fn create_token(
    user_id: i64,
    secret: &str,
    exp_hours: i64,
) -> Result<String, jsonwebtoken::errors::Error> {
    let service = JwtService {
        encoding_key: EncodingKey::from_secret(secret.as_ref()),
        decoding_key: DecodingKey::from_secret(secret.as_ref()),
        exp_hours,
    };
    // username не передаётся — используем user_id как строку для совместимости
    let now = Utc::now();
    let exp = now + Duration::hours(exp_hours);
    let claims = Claims {
        user_id,
        username: user_id.to_string(),
        exp: exp.timestamp(),
        iat: now.timestamp(),
    };
    encode(&Header::default(), &claims, &service.encoding_key)
}

#[allow(dead_code)]
pub fn decode_token(
    token: &str,
    secret: &str,
) -> Result<Claims, jsonwebtoken::errors::Error> {
    JwtService::new(secret).verify_token(token)
}

pub fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    argon2
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
}

pub fn verify_password(
    password: &str,
    hash: &str,
) -> Result<bool, argon2::password_hash::Error> {
    let parsed = PasswordHash::new(hash)?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}
