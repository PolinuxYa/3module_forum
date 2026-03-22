# Blog Project

Монорепозиторий на **Rust**: бэкенд с REST и gRPC, общая клиентская библиотека, CLI и фронтенд на **WebAssembly**, работающий в браузере поверх HTTP API.

---

## Содержание

1. [Архитектура и крейты](#архитектура-и-крейты)
2. [Требования](#требования)
3. [Установка зависимостей и окружение](#установка-зависимостей-и-окружение)
4. [Сборка и запуск компонентов](#сборка-и-запуск-компонентов)
5. [HTTP API (кратко)](#http-api-кратко)
6. [Сценарии для проверки](#сценарии-для-проверки)

---

## Архитектура и крейты

Рабочее пространство Cargo (`Cargo.toml` в корне) объединяет четыре крейта:

| Крейт | Назначение |
|--------|------------|
| **blog-server** | Бинарный сервис: HTTP (actix-web) и gRPC (tonic) на одном процессе, PostgreSQL через sqlx, JWT (jsonwebtoken), хеширование паролей (Argon2). |
| **blog-client** | Библиотека: единый `BlogClient` с транспортом **HTTP** (reqwest) или **gRPC** (tonic); код protobuf генерируется из `proto/blog.proto` при сборке. |
| **blog-cli** | Исполняемый `blog-cli`: обёртка над `blog-client` (clap), сохранение JWT в файл `.blog_token` в текущей директории. |
| **blog-wasm** | Библиотека `cdylib` для WASM: `wasm-bindgen`, запросы к HTTP API из браузера, JWT в `localStorage`. Статическая страница `index.html` подключает собранный `pkg/blog_wasm.js`. |

### Связи между крейтами

```mermaid
flowchart LR
  subgraph server [blog-server]
    HTTP[HTTP :8080]
    GRPC[gRPC :50051]
    DB[(PostgreSQL)]
    HTTP --> DB
    GRPC --> DB
  end
  blog-cli --> blog-client
  blog-wasm -->|fetch CORS| HTTP
  blog-client -->|HTTP или gRPC| server
```

- **blog-server** не зависит от остальных крейтов; это источник правды по API и схеме БД (`migrations/`).
- **blog-client** зависит только от общих зависимостей workspace и `tonic-build` для генерации Rust-кода из proto (копия `proto/` в `blog-server` и `blog-client`).
- **blog-cli** зависит от `blog-client` по пути `path = "../blog-client"`.
- **blog-wasm** автономен: вызывает те же HTTP-маршруты, что и `blog-client` по HTTP, но реализован через `web_sys` fetch.

### Внутренняя структура blog-server

Слои (упрощённо):

- **domain** — сущности (пользователь, пост) и доменные ошибки.
- **application** — `AuthService`, `BlogService` (бизнес-логика).
- **data** — репозитории (SQL).
- **infrastructure** — пул БД, миграции, `JwtService`, логирование.
- **presentation** — HTTP (`/api/...`), gRPC-сервисы, JWT middleware для защищённых маршрутов.

Миграции применяются **при старте** сервера (`sqlx::migrate!`).

---

## Требования

- **Rust** (stable), **Cargo**, **rustup**.
- **PostgreSQL** — локально или в Docker, доступ по `DATABASE_URL`.
- **Protocol Buffers compiler** — `protoc`, для генерации gRPC-кода в `blog-server` и `blog-client`.
- Для **blog-wasm**: цель `wasm32-unknown-unknown` и **wasm-pack** (`cargo install wasm-pack`).

Проверка:

```bash
rustc --version
cargo --version
protoc --version
psql --version
rustup target list --installed | grep wasm32-unknown-unknown || rustup target add wasm32-unknown-unknown
wasm-pack --version
```

---

## Установка зависимостей и окружение

### 1. PostgreSQL

Создайте пользователя и базу (пример под строку из `.env.example`):

```sql
CREATE USER bloguser WITH PASSWORD 'yourpassword';
CREATE DATABASE blog OWNER bloguser;
GRANT ALL PRIVILEGES ON DATABASE blog TO bloguser;
```

Или минимально:

```bash
createdb blog
```

Тогда в `.env` используйте строку вида `postgres://localhost/blog` или с пользователем/паролем.

### 2. Переменные окружения

Скопируйте пример и отредактируйте:

```bash
cp blog-server/.env.example blog-server/.env
```

Файл `blog-server/.env` подхватывается при запуске `blog-server` и `blog-cli` (через `dotenvy`).

| Переменная | Описание |
|------------|----------|
| `DATABASE_URL` | Строка подключения PostgreSQL (обязательно для реальной БД). |
| `JWT_SECRET` | Секрет для **симметричного** JWT (HMAC); должен совпадать между перезапусками, иначе старые токены недействительны. |
| `JWT_EXP_HOURS` | Срок жизни токена в часах (по умолчанию 24). |
| `HTTP_PORT` | Порт HTTP (по умолчанию **8080**). |
| `GRPC_PORT` | Порт gRPC (по умолчанию **50051**). |
| `RUST_LOG` | Уровень логов, например `info` или `debug`. |

Значения по умолчанию в коде (`blog-server/src/infrastructure/database.rs`): если `JWT_SECRET` не задан, используется `dev-secret-change-in-production` — только для локальной разработки.

### 3. Генерация секрета для JWT

В проекте используется **строковый секрет** (не отдельный PEM/RSA-файл): ключи кодирования/декодирования строятся из `JWT_SECRET` через `EncodingKey::from_secret` / `DecodingKey::from_secret`.

Сгенерируйте случайную строку и вставьте в `JWT_SECRET`:

```bash
openssl rand -base64 32
```

или:

```bash
python3 -c "import secrets; print(secrets.token_urlsafe(32))"
```

---

## Сборка и запуск компонентов

Корень репозитория: `blog-project` (где лежит корневой `Cargo.toml`).

### Весь workspace

```bash
cd /path/to/blog-project
cargo build
cargo test
```

### blog-server

Из корня workspace:

```bash
cargo run -p blog-server
```

Ожидаемо: подключение к БД, миграции, затем параллельно HTTP на `0.0.0.0:$HTTP_PORT` и gRPC на `$GRPC_PORT`.

Убедиться, что порты свободны; при необходимости задайте `HTTP_PORT` / `GRPC_PORT` в `blog-server/.env`.

### blog-client

Это **библиотека**, отдельного бинарника нет:

```bash
cargo build -p blog-client
cargo test -p blog-client
```

Используется как зависимость в `blog-cli` или в других проектах через `path`.

### blog-cli

По умолчанию и сервер HTTP, и CLI используют **`http://localhost:8080`** (если не заданы `HTTP_PORT` и `--server`). Пример с явным URL:

```bash
cargo run -p blog-cli -- --server http://localhost:8080 register --username alice --email alice@example.com --password secret123
```

Глобальные флаги:

- `--server <URL>` — базовый URL для HTTP (например `http://localhost:8080`) или для gRPC endpoint в формате `http://host:port` (например `http://localhost:50051`).
- `--grpc` — использовать gRPC вместо HTTP.

Примеры:

```bash
# HTTP: список постов
cargo run -p blog-cli -- --server http://localhost:8080 list --limit 10 --offset 0

# gRPC: вход (после регистрации токен в .blog_token)
cargo run -p blog-cli -- --grpc --server http://localhost:50051 login --username alice --password secret123
```

Файл **`.blog_token`** в текущей директории хранит JWT после `register` / `login`.

### blog-wasm

```bash
cd blog-wasm
wasm-pack build --target web
```

Если установлены и Homebrew Rust, и rustup, для сборки WASM убедитесь, что в `PATH` используется toolchain rustup:

```bash
PATH="$HOME/.cargo/bin:$PATH" wasm-pack build --target web
```

Раздача статики (страница `index.html` импортирует `./pkg/blog_wasm.js` — отдавать каталог **`blog-wasm`**, не только `pkg/`):

```bash
cd /path/to/blog-project/blog-wasm
python3 -m http.server 8000
```

Откройте в браузере: `http://localhost:8000`. В `index.html` задан `SERVER_URL = 'http://localhost:8080'` — API должен быть доступен с CORS (на сервере включён `allow_any_origin` для разработки).

---

## HTTP API (кратко)

Базовый путь: **`/api`**.

| Метод | Путь | Авторизация |
|-------|------|-------------|
| POST | `/api/auth/register` | Нет |
| POST | `/api/auth/login` | Нет |
| GET | `/api/posts` | Нет; query `limit`, `offset` |
| GET | `/api/posts/{id}` | Нет |
| POST | `/api/posts` | Bearer JWT |
| PUT | `/api/posts/{id}` | Bearer JWT |
| DELETE | `/api/posts/{id}` | Bearer JWT |

Тело запросов — JSON; успешные ответы — JSON (список постов включает `posts`, `total`, `limit`, `offset`).

---

## Сценарии для проверки

Ниже предполагается: PostgreSQL настроен, `blog-server/.env` заполнен, сервер запущен на **HTTP 8080** и **gRPC 50051**.

### A. Проверка через curl (HTTP)

**1. Регистрация**

```bash
curl -s -X POST http://localhost:8080/api/auth/register \
  -H "Content-Type: application/json" \
  -d '{"username":"reviewer","email":"r@example.com","password":"pass12345"}'
```

Сохраните `token` из ответа (или используйте `jq`):

```bash
TOKEN=$(curl -s -X POST http://localhost:8080/api/auth/register \
  -H "Content-Type: application/json" \
  -d '{"username":"u1","email":"u1@example.com","password":"pass12345"}' | jq -r .token)
```

**2. Вход (альтернатива)**

```bash
curl -s -X POST http://localhost:8080/api/auth/login \
  -H "Content-Type: application/json" \
  -d '{"username":"reviewer","password":"pass12345"}'
```

**3. Список постов (публично)**

```bash
curl -s "http://localhost:8080/api/posts?limit=5&offset=0"
```

**4. Создание поста**

```bash
curl -s -X POST http://localhost:8080/api/posts \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer $TOKEN" \
  -d '{"title":"Hello","content":"First post body"}'
```

Запомните `id` из ответа как `POST_ID`.

**5. Получение поста**

```bash
curl -s "http://localhost:8080/api/posts/$POST_ID"
```

**6. Обновление**

```bash
curl -s -X PUT "http://localhost:8080/api/posts/$POST_ID" \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer $TOKEN" \
  -d '{"title":"Hello (edited)","content":"Updated"}'
```

**7. Удаление**

```bash
curl -s -X DELETE "http://localhost:8080/api/posts/$POST_ID" \
  -H "Authorization: Bearer $TOKEN"
```

---

### B. Проверка через blog-cli

Выполняйте из каталога, где удобно хранить `.blog_token` (например корень проекта).

**Регистрация и сохранение токена**

```bash
cargo run -p blog-cli -- --server http://localhost:8080 register \
  --username cli_user --email cli@example.com --password secret
```

**Список постов**

```bash
cargo run -p blog-cli -- --server http://localhost:8080 list --limit 20 --offset 0
```

**Вход (если регистрация была ранее)**

```bash
cargo run -p blog-cli -- --server http://localhost:8080 login --username cli_user --password secret
```

**Создать пост** (нужен токен в `.blog_token`)

```bash
cargo run -p blog-cli -- --server http://localhost:8080 create --title "CLI post" --content "Text"
```

**Получить / обновить / удалить**

```bash
cargo run -p blog-cli -- --server http://localhost:8080 get --id 1
cargo run -p blog-cli -- --server http://localhost:8080 update --id 1 --title "New title" --content "New body"
cargo run -p blog-cli -- --server http://localhost:8080 delete --id 1
```

**Тот же сценарий по gRPC**

```bash
cargo run -p blog-cli -- --grpc --server http://localhost:50051 register \
  --username guser --email g@example.com --password secret
cargo run -p blog-cli -- --grpc --server http://localhost:50051 list --limit 10 --offset 0
cargo run -p blog-cli -- --grpc --server http://localhost:50051 create --title "gRPC" --content "via CLI"
```

Метаданные для gRPC на стороне сервера ожидают заголовок `authorization: Bearer <token>`; клиент в `blog-client` передаёт токен при вызовах.

---

### C. Проверка в браузере (WASM)

1. Запустите `blog-server` (`cargo run -p blog-server`).
2. Соберите и отдайте фронтенд:

   ```bash
   cd blog-wasm && wasm-pack build --target web && python3 -m http.server 8000
   ```

3. Откройте `http://localhost:8000`.
4. В блоке **Регистрация** введите имя пользователя, email и пароль, нажмите «Зарегистрироваться» — статус должен смениться на «Вы вошли в систему», форма нового поста появится.
5. Либо используйте **Вход** для существующего пользователя.
6. В **Новый пост** введите заголовок и текст, нажмите «Опубликовать» — пост появится в списке ниже.
7. Нажмите «Редактировать» у поста, измените текст, «Сохранить».
8. «Удалить» — подтверждение и удаление поста.
9. «Выйти» — токен очищается из `localStorage`, форма создания поста скрывается.

Если API на другом хосте/порту, измените константу `SERVER_URL` в `blog-wasm/index.html` и перезагрузите страницу.

---

## Разработка

```bash
cargo check
cargo test
cargo clippy --all-targets
```

Корректность путей API и портов проверяйте по коду: `blog-server/src/presentation/http_handlers.rs`, `blog-server/src/infrastructure/database.rs` (`HTTP_PORT`), `blog-cli/src/main.rs` (`--server`).
