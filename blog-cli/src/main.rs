// CLI для blog API: регистрация, логин, CRUD постов через blog-client.

use std::path::PathBuf;

use blog_client::{BlogClient, BlogClientError, Post, Transport};
use clap::Parser;
use clap::Subcommand;

const TOKEN_FILE: &str = ".blog_token";

/// Глобальные опции (до подкоманды).
#[derive(Parser, Debug)]
#[command(name = "blog-cli", about = "CLI для взаимодействия с blog API")]
pub struct Cli {
    /// Использовать gRPC вместо HTTP
    #[arg(long, global = true)]
    pub grpc: bool,

    /// Адрес сервера (host:port). По умолчанию: localhost:8080 (HTTP) или localhost:50051 (gRPC)
    #[arg(long, global = true)]
    pub server: Option<String>,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Регистрация пользователя
    Register {
        #[arg(long)]
        username: String,
        #[arg(long)]
        email: String,
        #[arg(long)]
        password: String,
    },
    /// Вход в систему
    Login {
        #[arg(long)]
        username: String,
        #[arg(long)]
        password: String,
    },
    /// Создать пост (требует токен)
    Create {
        #[arg(long)]
        title: String,
        #[arg(long)]
        content: String,
    },
    /// Получить пост по id
    Get {
        #[arg(long)]
        id: i64,
    },
    /// Обновить пост (требует токен)
    Update {
        #[arg(long)]
        id: i64,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        content: Option<String>,
    },
    /// Удалить пост (требует токен)
    Delete {
        #[arg(long)]
        id: i64,
    },
    /// Список постов с пагинацией
    List {
        #[arg(long, default_value = "10")]
        limit: u32,
        #[arg(long, default_value = "0")]
        offset: u32,
    },
}

fn server_url(grpc: bool, server: Option<&str>) -> String {
    let host_port = server.unwrap_or(if grpc { "localhost:50051" } else { "localhost:8080" });
    if host_port.starts_with("http://") || host_port.starts_with("https://") {
        host_port.to_string()
    } else {
        format!("http://{}", host_port)
    }
}

fn token_file_path() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(TOKEN_FILE)
}

fn load_token() -> Option<String> {
    let path = token_file_path();
    std::fs::read_to_string(&path).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn save_token(token: &str) -> Result<(), std::io::Error> {
    std::fs::write(token_file_path(), token)
}

fn print_post(p: &Post) {
    println!("id: {}", p.id);
    println!("title: {}", p.title);
    println!("content: {}", p.content);
    println!("author_id: {}", p.author_id);
    println!("created_at: {}", p.created_at);
    println!("updated_at: {}", p.updated_at);
}

#[allow(clippy::result_large_err)] // BlogClientError включает крупный tonic::Status в зависимостях
fn require_token(client: &BlogClient) -> Result<(), BlogClientError> {
    if client.get_token().is_none() {
        return Err(BlogClientError::InvalidRequest(format!(
            "нет JWT: сначала выполните register или login (токен в {})",
            token_file_path().display()
        )));
    }
    Ok(())
}

fn print_error(e: &BlogClientError) {
    match e {
        BlogClientError::Unauthorized => eprintln!("Ошибка: требуется вход (login) или токен недействителен"),
        BlogClientError::Forbidden => eprintln!("Ошибка: доступ запрещён (нет прав на эту операцию)"),
        BlogClientError::NotFound => eprintln!("Ошибка: не найдено"),
        BlogClientError::InvalidRequest(msg) => eprintln!("Ошибка запроса: {}", msg),
        BlogClientError::Http(ref err) => eprintln!("Ошибка сети/HTTP: {}", err),
        BlogClientError::Transport(ref err) => eprintln!("Ошибка подключения (gRPC): {}", err),
        BlogClientError::Grpc(ref s) => eprintln!("Ошибка сервера (gRPC): {}", s.message()),
    }
}

async fn run_command(cli: &Cli, client: &mut BlogClient) -> Result<(), BlogClientError> {
    match &cli.command {
        Commands::Register { username, email, password } => {
            let auth = client.register(username, email, password).await?;
            save_token(&auth.token).ok();
            println!("Зарегистрирован: {} (id: {})", auth.user.username, auth.user.id);
            println!("Токен сохранён в {}", token_file_path().display());
            Ok(())
        }
        Commands::Login { username, password } => {
            let auth = client.login(username, password).await?;
            save_token(&auth.token).ok();
            println!("Вход выполнен: {} (id: {})", auth.user.username, auth.user.id);
            println!("Токен сохранён в {}", token_file_path().display());
            Ok(())
        }
        Commands::Create { title, content } => {
            require_token(client)?;
            let post = client.create_post(title, content).await?;
            println!("Пост создан:");
            print_post(&post);
            Ok(())
        }
        Commands::Get { id } => {
            let post = client.get_post(*id).await?;
            print_post(&post);
            Ok(())
        }
        Commands::Update { id, title, content } => {
            require_token(client)?;
            let post = client.update_post(*id, title.as_deref(), content.as_deref()).await?;
            println!("Пост обновлён:");
            print_post(&post);
            Ok(())
        }
        Commands::Delete { id } => {
            require_token(client)?;
            client.delete_post(*id).await?;
            println!("Пост {} удалён", id);
            Ok(())
        }
        Commands::List { limit, offset } => {
            let posts = client.list_posts(*limit, *offset).await?;
            println!("Постов: {}", posts.len());
            for p in &posts {
                println!("---");
                print_post(p);
            }
            Ok(())
        }
    }
}

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();

    let cli = Cli::parse();
    let url = server_url(cli.grpc, cli.server.as_deref());
    let transport = if cli.grpc {
        Transport::Grpc(url)
    } else {
        Transport::Http(url)
    };

    let mut client = match BlogClient::new(transport).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Не удалось подключиться к серверу: {}", e);
            std::process::exit(1);
        }
    };

    if let Some(token) = load_token() {
        client.set_token(Some(token));
    }

    let result = run_command(&cli, &mut client).await;

    if let Err(e) = result {
        print_error(&e);
        std::process::exit(1);
    }
}
