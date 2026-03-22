// Запуск HTTP (actix-web) и gRPC (tonic) серверов параллельно.
// Логирование, загрузка .env, подключение к БД, миграции, инициализация сервисов.

mod application;
mod data;
mod domain;
mod generated;
mod infrastructure;
mod presentation;

use actix_cors::Cors;
use actix_web::{middleware, web, App, HttpServer};
use std::io;
use std::sync::Arc;
use tracing_actix_web::TracingLogger;

use application::{AuthService, BlogService};
use infrastructure::{create_pool, run_migrations, Config, JwtService};
use presentation::{configure, run_grpc};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Переменные окружения из .env
    dotenvy::dotenv().ok();

    // Логирование через tracing-subscriber
    infrastructure::init();

    let config = Config::from_env().map_err(|e| e.to_string())?;

    // Подключение к БД: DATABASE_URL, connection pool, миграции
    tracing::info!("connecting to database");
    let pool = create_pool(&config.database_url).await.map_err(|e| {
        tracing::error!("database connection failed: {}", e);
        e
    })?;
    tracing::info!("running migrations");
    run_migrations(&pool).await?;

    // JwtService из JWT_SECRET
    let jwt = JwtService::with_exp_hours(&config.jwt_secret, config.jwt_exp_hours);

    // AuthService и BlogService (те же, что для HTTP и gRPC)
    let auth_service = Arc::new(AuthService::new(pool.clone(), jwt.clone()));
    let blog_service = Arc::new(BlogService::new(pool.clone()));

    let http_port = config.http_port;
    let grpc_port = config.grpc_port;
    let jwt_data = jwt.clone();
    let auth_data = auth_service.clone();
    let blog_data = blog_service.clone();

    let http_server = HttpServer::new(move || {
        // CORS для WASM-фронтенда. В продакшене заменить на .allowed_origin("https://...")
        let cors = Cors::default()
            .allow_any_origin()
            .allowed_methods(["GET", "POST", "PUT", "DELETE", "OPTIONS"])
            .allow_any_header()
            .max_age(3600);

        App::new()
            .app_data(web::Data::new(jwt_data.clone()))
            .app_data(web::Data::new(auth_data.clone()))
            .app_data(web::Data::new(blog_data.clone()))
            .wrap(TracingLogger::default())
            .wrap(middleware::NormalizePath::trim())
            .wrap(cors)
            .configure(configure)
    })
    .bind(("0.0.0.0", http_port))
    .map_err(|e| {
        tracing::error!("bind failed: {}", e);
        e
    })?;

    let http_fut = http_server.run();
    let grpc_fut = run_grpc(auth_service, blog_service, jwt, grpc_port);

    // Оба сервера параллельно: завершение одного завершает процесс
    tokio::select! {
        r = http_fut => {
            r.map_err(|e: io::Error| -> Box<dyn std::error::Error + Send + Sync> {
                Box::new(e)
            })?;
        }
        r = grpc_fut => {
            r?;
        }
    }

    Ok(())
}
