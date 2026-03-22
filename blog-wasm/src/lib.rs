// WASM-фронтенд для blog API: прямые HTTP-запросы (fetch), без crate blog-client —
// у blog-client зависимости tokio/reqwest не подходят для wasm32 в этом проекте.

use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::future_to_promise;

// --- localStorage ---
/// Ключ JWT (совпадает с ожиданиями UI).
const STORAGE_TOKEN_KEY: &str = "blog_token";
/// ID пользователя после успешного register/login — для кнопок «только автор поста».
const STORAGE_USER_ID_KEY: &str = "blog_user_id";

// --- API (согласовано с blog-server по умолчанию) ---
/// Базовый URL API, если в `BlogApp::new` не передан свой.
const DEFAULT_SERVER_URL: &str = "http://localhost:8080";

#[derive(serde::Serialize, serde::Deserialize)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub email: String,
    pub created_at: i64,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct AuthResponse {
    pub token: String,
    pub user: User,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Post {
    pub id: String,
    pub title: String,
    pub content: String,
    pub author_id: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct ListPostsResponse {
    pub posts: Vec<Post>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

fn window() -> web_sys::Window {
    web_sys::window().expect("no global window")
}

fn storage() -> web_sys::Storage {
    window().local_storage().expect("local_storage").expect("local_storage available")
}

/// Сохранение JWT в localStorage.
#[wasm_bindgen(js_name = saveTokenToStorage)]
pub fn save_token_to_storage(token: &str) -> Result<(), JsValue> {
    storage()
        .set_item(STORAGE_TOKEN_KEY, token)
}

/// Загрузка токена из localStorage.
#[wasm_bindgen(js_name = getTokenFromStorage)]
pub fn get_token_from_storage() -> Result<Option<String>, JsValue> {
    storage()
        .get_item(STORAGE_TOKEN_KEY)
}

/// Сохранение id пользователя (после register/login) для сопоставления с `author_id` постов.
fn save_user_id_to_storage(user_id: i64) -> Result<(), JsValue> {
    storage()
        .set_item(STORAGE_USER_ID_KEY, &user_id.to_string())
}

/// ID текущего пользователя из localStorage (если был login/register в этой версии UI).
#[wasm_bindgen(js_name = getUserIdFromStorage)]
pub fn get_user_id_from_storage() -> Option<i64> {
    storage()
        .get_item(STORAGE_USER_ID_KEY)
        .ok()
        .flatten()?
        .parse()
        .ok()
}

fn clear_auth_storage() {
    let _ = storage().remove_item(STORAGE_TOKEN_KEY);
    let _ = storage().remove_item(STORAGE_USER_ID_KEY);
}

/// Логирование в консоль браузера (вместо println!/tracing в wasm).
fn log_warn_two(a: &str, b: &str) {
    web_sys::console::warn_2(&JsValue::from_str(a), &JsValue::from_str(b));
}

/// JSON fetch с CORS: универсальный разбор ответа и ошибок HTTP.
async fn fetch_json<T: serde::de::DeserializeOwned>(
    url: &str,
    method: &str,
    body: Option<String>,
    token: Option<&str>,
) -> Result<T, JsValue> {
    let opts = web_sys::RequestInit::new();
    opts.set_method(method);
    opts.set_mode(web_sys::RequestMode::Cors);

    if let Some(ref b) = body {
        let body_js = JsValue::from_str(b);
        opts.set_body(&body_js);
    }

    let request = web_sys::Request::new_with_str_and_init(url, &opts)?;
    request
        .headers()
        .set("Content-Type", "application/json")?;
    if let Some(t) = token {
        request
            .headers()
            .set("Authorization", &format!("Bearer {}", t))?;
    }

    let window = window();
    let resp_value = wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&request))
        .await?;
    let resp: web_sys::Response = resp_value.dyn_into()?;

    if !resp.ok() {
        let status = resp.status();
        let text = wasm_bindgen_futures::JsFuture::from(resp.text()?)
            .await?;
        let detail = if text.is_string() {
            js_sys::JsString::from(text)
                .as_string()
                .unwrap_or_default()
        } else {
            format!("HTTP {}", status)
        };
        log_warn_two(&format!("[blog-wasm] {} {}", method, url), &detail);
        return Err(JsValue::from_str(&detail));
    }

    let json_promise = resp.json()?;
    let json_value = wasm_bindgen_futures::JsFuture::from(json_promise)
        .await?;
    serde_wasm_bindgen::from_value(json_value).map_err(JsValue::from)
}

fn api_base(base: &str) -> String {
    let b = base.trim_end_matches('/');
    format!("{}/api", b)
}

async fn fetch_no_body(url: &str, method: &str, token: Option<&str>) -> Result<(), JsValue> {
    let opts = web_sys::RequestInit::new();
    opts.set_method(method);
    opts.set_mode(web_sys::RequestMode::Cors);

    let request = web_sys::Request::new_with_str_and_init(url, &opts)?;
    request
        .headers()
        .set("Content-Type", "application/json")?;
    if let Some(t) = token {
        request
            .headers()
            .set("Authorization", &format!("Bearer {}", t))?;
    }

    let window = window();
    let resp_value = wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&request))
        .await?;
    let resp: web_sys::Response = resp_value.dyn_into()?;
    if !resp.ok() {
        let status = resp.status();
        log_warn_two(
            &format!("[blog-wasm] {} {}", method, url),
            &format!("HTTP {}", status),
        );
        return Err(JsValue::from_str(&format!("HTTP {}", status)));
    }
    Ok(())
}

#[wasm_bindgen]
pub struct BlogApp {
    base_url: String,
    token: Option<String>,
}

#[wasm_bindgen]
impl BlogApp {
    #[wasm_bindgen(constructor)]
    pub fn new(server_url: Option<String>) -> Self {
        let base_url = server_url.unwrap_or_else(|| DEFAULT_SERVER_URL.to_string());
        let token = get_token_from_storage().ok().and_then(|t| t);
        Self { base_url, token }
    }

    /// Есть ли непустой JWT (в памяти или в localStorage).
    #[wasm_bindgen(js_name = isAuthenticated)]
    pub fn is_authenticated(&self) -> bool {
        if self.token.as_deref().filter(|s| !s.is_empty()).is_some() {
            return true;
        }
        get_token_from_storage()
            .ok()
            .flatten()
            .filter(|s| !s.is_empty())
            .is_some()
    }

    #[wasm_bindgen(js_name = register)]
    pub fn register(
        &mut self,
        username: String,
        email: String,
        password: String,
    ) -> js_sys::Promise {
        let base = api_base(&self.base_url);
        let url = format!("{}/auth/register", base);

        future_to_promise(async move {
            let body = serde_json::json!({
                "username": username,
                "email": email,
                "password": password,
            });
            let body_str = serde_json::to_string(&body)
                .map_err(|e| JsValue::from_str(&format!("JSON: {}", e)))?;
            let auth: AuthResponse =
                fetch_json::<AuthResponse>(&url, "POST", Some(body_str), None).await?;
            save_token_to_storage(&auth.token)?;
            save_user_id_to_storage(auth.user.id)?;
            serde_wasm_bindgen::to_value(&auth).map_err(JsValue::from)
        })
    }

    #[wasm_bindgen(js_name = login)]
    pub fn login(&mut self, username: String, password: String) -> js_sys::Promise {
        let base = api_base(&self.base_url);
        let url = format!("{}/auth/login", base);

        future_to_promise(async move {
            let body = serde_json::json!({
                "username": username,
                "password": password,
            });
            let body_str = serde_json::to_string(&body)
                .map_err(|e| JsValue::from_str(&format!("JSON: {}", e)))?;
            let auth: AuthResponse =
                fetch_json::<AuthResponse>(&url, "POST", Some(body_str), None).await?;
            save_token_to_storage(&auth.token)?;
            save_user_id_to_storage(auth.user.id)?;
            serde_wasm_bindgen::to_value(&auth).map_err(JsValue::from)
        })
    }

    #[wasm_bindgen(js_name = loadPosts)]
    pub fn load_posts(&self, limit: u32, offset: u32) -> js_sys::Promise {
        let base = api_base(&self.base_url);
        let url = format!("{}/posts?limit={}&offset={}", base, limit, offset);

        future_to_promise(async move {
            let list: ListPostsResponse =
                fetch_json::<ListPostsResponse>(&url, "GET", None, None).await?;
            serde_wasm_bindgen::to_value(&list).map_err(JsValue::from)
        })
    }

    #[wasm_bindgen(js_name = createPost)]
    pub fn create_post(&self, title: String, content: String) -> js_sys::Promise {
        let base = api_base(&self.base_url);
        let url = format!("{}/posts", base);
        let token = self
            .token
            .clone()
            .or_else(|| get_token_from_storage().ok().flatten());

        future_to_promise(async move {
            let body = serde_json::json!({ "title": title, "content": content });
            let body_str = serde_json::to_string(&body)
                .map_err(|e| JsValue::from_str(&format!("JSON: {}", e)))?;
            let t = token.ok_or_else(|| JsValue::from_str("Требуется авторизация"))?;
            let post: Post =
                fetch_json::<Post>(&url, "POST", Some(body_str), Some(&t)).await?;
            serde_wasm_bindgen::to_value(&post).map_err(JsValue::from)
        })
    }

    #[wasm_bindgen(js_name = updatePost)]
    pub fn update_post(&self, id: String, title: String, content: String) -> js_sys::Promise {
        let base = api_base(&self.base_url);
        let url = format!("{}/posts/{}", base, id);
        let token = self
            .token
            .clone()
            .or_else(|| get_token_from_storage().ok().flatten());

        future_to_promise(async move {
            let body = serde_json::json!({ "title": title, "content": content });
            let body_str = serde_json::to_string(&body)
                .map_err(|e| JsValue::from_str(&format!("JSON: {}", e)))?;
            let t = token.ok_or_else(|| JsValue::from_str("Требуется авторизация"))?;
            let post: Post =
                fetch_json::<Post>(&url, "PUT", Some(body_str), Some(&t)).await?;
            serde_wasm_bindgen::to_value(&post).map_err(JsValue::from)
        })
    }

    #[wasm_bindgen(js_name = deletePost)]
    pub fn delete_post(&self, id: String) -> js_sys::Promise {
        let base = api_base(&self.base_url);
        let url = format!("{}/posts/{}", base, id);
        let token = self
            .token
            .clone()
            .or_else(|| get_token_from_storage().ok().flatten());

        future_to_promise(async move {
            let t = token.ok_or_else(|| JsValue::from_str("Требуется авторизация"))?;
            fetch_no_body(&url, "DELETE", Some(&t)).await?;
            Ok(JsValue::UNDEFINED)
        })
    }

    #[wasm_bindgen(js_name = logout)]
    pub fn logout(&mut self) {
        self.token = None;
        clear_auth_storage();
    }
}

#[wasm_bindgen]
pub fn init() {}
