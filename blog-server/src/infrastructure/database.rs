use std::env;

use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

/// Параметры по умолчанию (согласованы с `blog-server/.env.example`).
const DEFAULT_JWT_EXP_HOURS: i64 = 24;
const DEFAULT_HTTP_PORT: u16 = 8080;
const DEFAULT_GRPC_PORT: u16 = 50051;
const DB_POOL_MAX_CONNECTIONS: u32 = 5;

#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    pub jwt_exp_hours: i64,
    pub http_port: u16,
    pub grpc_port: u16,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let database_url = env::var("DATABASE_URL")
            .unwrap_or_else(|_| "postgres://localhost/blog".to_string());
        let jwt_secret = env::var("JWT_SECRET")
            .unwrap_or_else(|_| "dev-secret-change-in-production".to_string());
        let jwt_exp_hours = env::var("JWT_EXP_HOURS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_JWT_EXP_HOURS);
        let http_port = env::var("HTTP_PORT")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_HTTP_PORT);
        let grpc_port = env::var("GRPC_PORT")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_GRPC_PORT);

        Ok(Config {
            database_url,
            jwt_secret,
            jwt_exp_hours,
            http_port,
            grpc_port,
        })
    }
}

/// Создаёт connection pool для PostgreSQL.
pub async fn create_pool(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(DB_POOL_MAX_CONNECTIONS)
        .connect(database_url)
        .await
}

/// Применяет миграции к пулу соединений через макрос sqlx::migrate!().
/// Путь к миграциям задаётся относительно корня крейта (./migrations).
pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    sqlx::migrate!("./migrations").run(pool).await
}
