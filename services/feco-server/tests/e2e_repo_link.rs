//! Kiểm thử đầu-cuối liên kết repo (thay đổi repo-linked-submission).
//!
//! Chỉ chạy khi đặt `FECO_E2E=1`, với Kratos, Hydra, Mailpit và Postgres của môi trường dev (như
//! `e2e_source_scan.rs`). veco-server chạy ngay trong test ở 127.0.0.1:8080; GitHub API, GitLab
//! (tự cài, trên loopback) và OSV.dev được thay bằng máy chủ giả.
//!
//! Đặt `FECO_E2E_AXE_DIR=<thư mục>` để lưu HTML của hộp thoại "Nộp app" (đang báo lỗi) cho bước
//! kiểm `axe` (`scripts/axe-check.mjs`).

use std::{
    collections::{HashMap, HashSet},
    io::Write,
    sync::{LazyLock, Mutex, OnceLock},
    time::{Duration, SystemTime},
};

use feco_config::Config;
use feco_server::{codesign::fixtures, router, scan, store, AppState};
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::{json, Value};

const BASE: &str = "http://127.0.0.1:8080";
const MAILPIT: &str = "http://127.0.0.1:8025";
const UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
const ADMIN_EMAIL: &str = "kiem-duyet-repo@f-eco.test";

static SERVER_VARS: OnceLock<HashMap<String, String>> = OnceLock::new();
/// Địa chỉ máy chủ repo giả (GitHub API và GitLab tự cài).
static FAKE: OnceLock<String> = OnceLock::new();

// ---------- Máy chủ repo giả ----------

/// Một repo trên máy chủ giả.
#[derive(Default, Clone)]
struct FakeRepo {
    /// Token bắt buộc (repo riêng tư): GitHub trả 404, GitLab 401 khi thiếu hay sai.
    token: Option<String>,
    /// Nhánh → commit đầu nhánh.
    branches: HashMap<String, String>,
    /// `commit:đường dẫn` → nội dung.
    files: HashMap<String, String>,
    /// Release theo dạng JSON của nhà cung cấp.
    releases: Vec<Value>,
    /// Tag → commit (GitHub `commits/{tag}`).
    tags: HashMap<String, String>,
    /// `commit@nhánh`: commit thuộc lịch sử nhánh.
    contains: HashSet<String>,
    /// Commit → zip mã nguồn.
    archives: HashMap<String, Vec<u8>>,
    /// Tên → nội dung tệp release (phục vụ ở `/assets/<khóa repo>/<tên>`).
    assets: HashMap<String, Vec<u8>>,
}

/// Khóa: `github/<chủ>/<repo>` hoặc `gitlab/<nhóm>/<repo>`.
static REPOS: LazyLock<Mutex<HashMap<String, FakeRepo>>> = LazyLock::new(Default::default);
/// Mọi yêu cầu tới máy chủ giả: (đường dẫn, header xác thực).
static SEEN: LazyLock<Mutex<Vec<(String, String)>>> = LazyLock::new(Default::default);

fn set_repo(key: &str, repo: FakeRepo) {
    REPOS.lock().unwrap().insert(key.to_owned(), repo);
}

fn seen_auth() -> Vec<String> {
    SEEN.lock()
        .unwrap()
        .iter()
        .map(|(_, a)| a.clone())
        .collect()
}

async fn fake_repos() -> String {
    use axum::{
        extract::Request,
        http::StatusCode as S,
        response::{IntoResponse, Response},
        Router,
    };
    async fn handle(req: Request) -> Response {
        let h = req.headers();
        let header = |k: &str| {
            h.get(k)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_owned()
        };
        let path = req.uri().path().to_owned();
        let query: HashMap<String, Vec<String>> = {
            let mut m: HashMap<String, Vec<String>> = HashMap::new();
            for (k, v) in form_urlencoded::parse(req.uri().query().unwrap_or_default().as_bytes()) {
                m.entry(k.into_owned()).or_default().push(v.into_owned());
            }
            m
        };
        let q = |k: &str| {
            query
                .get(k)
                .and_then(|v| v.first())
                .cloned()
                .unwrap_or_default()
        };
        SEEN.lock().unwrap().push((
            path.clone(),
            format!("{} {}", header("authorization"), header("private-token")),
        ));
        let json = |v: Value| axum::Json(v).into_response();
        let repos = REPOS.lock().unwrap().clone();

        // ---- Tệp release
        if let Some(rest) = path.strip_prefix("/assets/") {
            let (key, name) = rest.rsplit_once('/').unwrap_or_default();
            let Some(r) = repos.get(key) else {
                return S::NOT_FOUND.into_response();
            };
            if let Some(t) = &r.token {
                let ok = header("authorization") == format!("Bearer {t}")
                    || header("private-token") == *t;
                if !ok {
                    return S::NOT_FOUND.into_response();
                }
            }
            return match r.assets.get(name) {
                Some(b) => b.clone().into_response(),
                None => S::NOT_FOUND.into_response(),
            };
        }

        // ---- GitHub API: /repos/<chủ>/<repo>/...
        if let Some(rest) = path.strip_prefix("/repos/") {
            let mut parts = rest.splitn(3, '/');
            let (owner, name, rest) = (
                parts.next().unwrap_or_default(),
                parts.next().unwrap_or_default(),
                parts.next().unwrap_or_default(),
            );
            let Some(r) = repos.get(&format!("github/{owner}/{name}")) else {
                return S::NOT_FOUND.into_response();
            };
            if let Some(t) = &r.token {
                if header("authorization") != format!("Bearer {t}") {
                    return S::NOT_FOUND.into_response();
                }
            }
            if let Some(b) = rest.strip_prefix("branches/") {
                return match r.branches.get(b) {
                    Some(c) => json(json!({"name": b, "commit": {"sha": c}})),
                    None => S::NOT_FOUND.into_response(),
                };
            }
            if let Some(file) = rest.strip_prefix("contents/") {
                return match r.files.get(&format!("{}:{file}", q("ref"))) {
                    Some(t) => t.clone().into_response(),
                    None => S::NOT_FOUND.into_response(),
                };
            }
            if rest == "releases" {
                return json(Value::Array(r.releases.clone()));
            }
            if let Some(tag) = rest.strip_prefix("commits/") {
                return match r.tags.get(tag) {
                    Some(c) => json(json!({"sha": c})),
                    None => S::NOT_FOUND.into_response(),
                };
            }
            if let Some(cmp) = rest.strip_prefix("compare/") {
                let (commit, branch) = cmp.split_once("...").unwrap_or_default();
                let status = if r.contains.contains(&format!("{commit}@{branch}")) {
                    "ahead"
                } else {
                    "diverged"
                };
                return json(json!({"status": status}));
            }
            if let Some(commit) = rest.strip_prefix("zipball/") {
                return match r.archives.get(commit) {
                    Some(z) => z.clone().into_response(),
                    None => S::NOT_FOUND.into_response(),
                };
            }
            return S::NOT_FOUND.into_response();
        }

        // ---- GitLab: /api/v4/projects/<nhóm%2Frepo>/...
        if let Some(rest) = path.strip_prefix("/api/v4/projects/") {
            let (project, rest) = rest.split_once('/').unwrap_or((rest, ""));
            let project = project.replace("%2F", "/").replace("%2f", "/");
            let Some(r) = repos.get(&format!("gitlab/{project}")) else {
                return S::NOT_FOUND.into_response();
            };
            if let Some(t) = &r.token {
                if header("private-token") != *t {
                    return (
                        S::UNAUTHORIZED,
                        json!({"message": "401 Unauthorized"}).to_string(),
                    )
                        .into_response();
                }
            }
            if let Some(b) = rest.strip_prefix("repository/branches/") {
                return match r.branches.get(b) {
                    Some(c) => json(json!({"name": b, "commit": {"id": c}})),
                    None => S::NOT_FOUND.into_response(),
                };
            }
            if let Some(file) = rest
                .strip_prefix("repository/files/")
                .and_then(|f| f.strip_suffix("/raw"))
            {
                return match r.files.get(&format!("{}:{file}", q("ref"))) {
                    Some(t) => t.clone().into_response(),
                    None => S::NOT_FOUND.into_response(),
                };
            }
            if rest == "releases" {
                return json(Value::Array(r.releases.clone()));
            }
            if rest == "repository/merge_base" {
                let refs = query.get("refs[]").cloned().unwrap_or_default();
                let (commit, branch) = (
                    refs.first().cloned().unwrap_or_default(),
                    refs.get(1).cloned().unwrap_or_default(),
                );
                let id = if r.contains.contains(&format!("{commit}@{branch}")) {
                    commit
                } else {
                    "0".repeat(40)
                };
                return json(json!({"id": id}));
            }
            if rest == "repository/archive.zip" {
                return match r.archives.get(&q("sha")) {
                    Some(z) => z.clone().into_response(),
                    None => S::NOT_FOUND.into_response(),
                };
            }
            return S::NOT_FOUND.into_response();
        }

        // ---- Azure DevOps: /<tổ chức>/<dự án>/_apis/git/repositories/<repo>/...
        if let Some((org_proj, rest)) = path.split_once("/_apis/git/repositories/") {
            let (repo, rest) = rest.split_once('/').unwrap_or((rest, ""));
            let key = format!("azure/{}/{repo}", org_proj.trim_start_matches('/'));
            let Some(r) = repos.get(&key) else {
                return S::NOT_FOUND.into_response();
            };
            if let Some(t) = &r.token {
                use base64::Engine;
                let basic = base64::engine::general_purpose::STANDARD.encode(format!(":{t}"));
                if header("authorization") != format!("Basic {basic}") {
                    // Azure DevOps trả trang đăng nhập (203) khi token sai.
                    return (S::NON_AUTHORITATIVE_INFORMATION, "<html>Sign in</html>")
                        .into_response();
                }
            }
            if rest == "refs" {
                let filter = q("filter");
                let value: Vec<Value> = if let Some(b) = filter.strip_prefix("heads/") {
                    r.branches
                        .iter()
                        .filter(|(name, _)| name.starts_with(b))
                        .map(|(name, c)| json!({"name": format!("refs/heads/{name}"), "objectId": c}))
                        .collect()
                } else {
                    r.tags
                        .iter()
                        .map(|(tag, c)| json!({"name": format!("refs/tags/{tag}"), "objectId": c}))
                        .collect()
                };
                return json(json!({"count": value.len(), "value": value}));
            }
            if rest == "items" {
                let version = q("versionDescriptor.version");
                if q("$format") == "zip" {
                    return match r.archives.get(&version) {
                        Some(z) => z.clone().into_response(),
                        None => S::NOT_FOUND.into_response(),
                    };
                }
                let file = q("path").trim_start_matches('/').to_owned();
                return match r.files.get(&format!("{version}:{file}")) {
                    Some(t) => t.clone().into_response(),
                    None => S::NOT_FOUND.into_response(),
                };
            }
            if let Some(commit) = rest
                .strip_prefix("commits/")
                .and_then(|c| c.strip_suffix("/mergebases"))
            {
                let on_branch = r
                    .contains
                    .iter()
                    .any(|k| k.starts_with(&format!("{commit}@")));
                let value = if on_branch {
                    vec![json!({"commitId": commit})]
                } else {
                    Vec::new()
                };
                return json(json!({"value": value}));
            }
            return S::NOT_FOUND.into_response();
        }
        S::NOT_FOUND.into_response()
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(listener, Router::new().fallback(handle))
            .await
            .unwrap()
    });
    url
}

/// OSV.dev giả: không có lỗ hổng.
async fn fake_osv() -> String {
    use axum::{routing::post, Json, Router};
    let app = Router::new().route(
        "/v1/querybatch",
        post(|Json(body): Json<Value>| async move {
            let n = body["queries"].as_array().map_or(0, Vec::len);
            Json(json!({ "results": vec![json!({}); n] }))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

// ---------- Máy chủ veco-server trong test ----------

async fn e2e_database() -> String {
    use sqlx::Connection;
    let url = std::env::var("FECO_E2E_DATABASE_URL").unwrap_or_else(|_| {
        "postgres://feco:feco-dev-only@127.0.0.1:5432/feco_repo_e2e".to_owned()
    });
    let parsed = url::Url::parse(&url).expect("FECO_E2E_DATABASE_URL hợp lệ");
    let name = parsed.path().trim_start_matches('/').to_owned();
    assert!(
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
        "tên CSDL E2E không hợp lệ: {name:?}"
    );
    let mut admin_url = parsed.clone();
    admin_url.set_path("/postgres");
    let mut conn = sqlx::PgConnection::connect(admin_url.as_str())
        .await
        .expect("kết nối Postgres dev (CSDL postgres)");
    let exists: Option<i32> = sqlx::query_scalar("SELECT 1 FROM pg_database WHERE datname = $1")
        .bind(&name)
        .fetch_optional(&mut conn)
        .await
        .unwrap();
    if exists.is_none() {
        sqlx::query(&format!("CREATE DATABASE \"{name}\""))
            .execute(&mut conn)
            .await
            .unwrap_or_else(|e| panic!("không tạo được CSDL E2E {name}: {e}"));
    }
    url
}

fn e2e_ready() -> bool {
    if std::env::var("FECO_E2E").is_err() {
        eprintln!("bỏ qua: đặt FECO_E2E=1 và chạy hạ tầng dev để kiểm thử đầu-cuối");
        return false;
    }
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| "warn".into()),
            )
            .with_ansi(false)
            .try_init();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async move {
                let work =
                    std::env::temp_dir().join(format!("feco-e2e-repo-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&work);
                let clamd = scan::testing::serve_clamd("127.0.0.1:0").await.unwrap();
                let fake = fake_repos().await;
                let _ = FAKE.set(fake.clone());
                let vars: HashMap<String, String> = [
                    ("FECO_ENV", "dev".to_owned()),
                    (
                        "FECO_PACKAGE_DIR",
                        work.join("packages").to_string_lossy().into_owned(),
                    ),
                    ("FECO_CLAMD_ADDR", clamd.to_string()),
                    ("FECO_ADMIN_EMAILS", ADMIN_EMAIL.to_owned()),
                    ("FECO_ADMIN_PASSKEY_OPTIONAL", "true".to_owned()),
                    ("FECO_OSV_URL", fake_osv().await),
                    // `github_live_end_to_end`: GitHub thật thay cho máy chủ giả.
                    (
                        "FECO_GITHUB_API_URL",
                        if std::env::var("FECO_GITHUB_LIVE_REPO").is_ok() {
                            "https://api.github.com".to_owned()
                        } else {
                            fake.clone()
                        },
                    ),
                    ("FECO_AZURE_DEVOPS_URL", fake.clone()),
                    // Azure DevOps mặc định tắt (disable-azure-devops-repos); kiểm thử Azure bật lại.
                    ("FECO_REPO_AZURE_DEVOPS", "true".to_owned()),
                    ("FECO_REPO_ALLOW_LOOPBACK", "true".to_owned()),
                    ("FECO_DATABASE_URL", e2e_database().await),
                ]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect();
                let _ = SERVER_VARS.set(vars.clone());
                let config = Config::from_vars(&vars).unwrap();
                let state = std::sync::Arc::new(AppState::from_config(&config).unwrap());
                store::MIGRATOR
                    .run(&state.db)
                    .await
                    .expect("chạy migration");
                // Liên kết của các lần chạy trước trỏ tới máy repo giả đã tắt: không hỏi nữa.
                sqlx::query("UPDATE repo_links SET state = 'paused' WHERE state = 'active'")
                    .execute(&state.db)
                    .await
                    .unwrap();
                let listener = tokio::net::TcpListener::bind("127.0.0.1:8080")
                    .await
                    .expect("cổng 8080 phải trống cho kiểm thử E2E");
                tx.send(()).unwrap();
                axum::serve(
                    listener,
                    router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
                )
                .await
                .unwrap();
            });
        });
        rx.recv().unwrap();
    });
    true
}

fn local_state() -> AppState {
    let vars = SERVER_VARS.get().cloned().unwrap();
    AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap()
}

// ---------- Trình duyệt và biểu mẫu (như e2e_source_scan.rs) ----------

fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}

fn unique(prefix: &str) -> (String, String) {
    let s = stamp();
    (
        format!("{prefix}-{s}@example.com"),
        format!("Tra-sua-tran-chau-{:x}-Q", s.wrapping_mul(7919)),
    )
}

fn browser() -> reqwest::Client {
    reqwest::Client::builder()
        .cookie_store(true)
        .user_agent(UA)
        .timeout(Duration::from_secs(60))
        .build()
        .unwrap()
}

struct Form {
    action: String,
    fields: Vec<(String, String)>,
}

fn parse_form_where(html: &str, selector: &str) -> Form {
    let doc = Html::parse_document(html);
    let form = doc
        .select(&Selector::parse(selector).unwrap())
        .next()
        .unwrap_or_else(|| panic!("trang không có biểu mẫu {selector}:\n{html}"));
    let action = form.value().attr("action").unwrap().to_owned();
    let fields = form
        .select(&Selector::parse("input[type=hidden]").unwrap())
        .map(|i| {
            (
                i.value().attr("name").unwrap().to_owned(),
                i.value().attr("value").unwrap_or_default().to_owned(),
            )
        })
        .collect();
    Form { action, fields }
}

async fn get(c: &reqwest::Client, path: &str) -> String {
    let url = if path.starts_with("http") {
        path.to_owned()
    } else {
        format!("{BASE}{path}")
    };
    c.get(url).send().await.unwrap().text().await.unwrap()
}

async fn submit(c: &reqwest::Client, form: &Form, extra: &[(&str, &str)]) -> String {
    let mut pairs: Vec<(String, String)> = form.fields.clone();
    pairs.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    let body = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .finish();
    c.post(format!("{BASE}{}", form.action))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap()
}

fn csrf_of(page: &str) -> String {
    Regex::new(r#"name="feco_csrf" value="([^"]+)""#)
        .unwrap()
        .captures(page)
        .unwrap_or_else(|| panic!("trang không có token CSRF:\n{page}"))[1]
        .to_owned()
}

#[allow(dead_code)] // dùng ở các nhóm task sau (quản lý liên kết, phát hành)
async fn post(
    c: &reqwest::Client,
    path: &str,
    csrf: &str,
    fields: &[(&str, &str)],
) -> (u16, String) {
    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair("feco_csrf", csrf)
        .extend_pairs(fields.iter().copied())
        .finish();
    let res = c
        .post(format!("{BASE}{path}"))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .unwrap();
    (res.status().as_u16(), res.text().await.unwrap())
}

async fn login(c: &reqwest::Client, email: &str, password: &str) -> String {
    let form = parse_form_where(&get(c, "/login").await, "form");
    submit(
        c,
        &form,
        &[
            ("identifier", email),
            ("password", password),
            ("method", "password"),
        ],
    )
    .await
}

async fn register_in(user: &reqwest::Client, email: &str, password: &str, name: &str) -> bool {
    let form = parse_form_where(&get(user, "/registration").await, "form");
    submit(
        user,
        &form,
        &[
            ("traits.email", email),
            ("traits.name", name),
            ("password", password),
            ("method", "password"),
        ],
    )
    .await;
    login(user, email, password).await.contains(email)
}

async fn wait_mail(to: &str, subject: &str) -> String {
    let http = reqwest::Client::new();
    for _ in 0..60 {
        let list: Value = http
            .get(format!("{MAILPIT}/api/v1/messages"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let found = list["messages"].as_array().into_iter().flatten().find(|m| {
            m["To"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|t| t["Address"] == to)
                && m["Subject"].as_str().is_some_and(|s| s.contains(subject))
        });
        if let Some(m) = found {
            let id = m["ID"].as_str().unwrap();
            let msg: Value = http
                .get(format!("{MAILPIT}/api/v1/message/{id}"))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            return msg["Text"].as_str().unwrap_or_default().to_owned();
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    panic!("không thấy email tới {to} với tiêu đề chứa {subject:?}");
}

async fn verify_email(c: &reqwest::Client, email: &str) {
    let mail = wait_mail(email, "Xác minh email").await;
    let link = Regex::new(r"https?://\S+/self-service/verification\?\S+")
        .unwrap()
        .find(&mail)
        .expect("email có liên kết xác minh")
        .as_str()
        .to_owned();
    let page = get(c, &link).await;
    assert!(page.contains("Bạn đã xác minh email thành công"), "{page}");
}

fn select_text(html: &str, selector: &str) -> Option<String> {
    Html::parse_document(html)
        .select(&Selector::parse(selector).unwrap())
        .next()
        .map(|e| e.text().collect::<String>().trim().to_owned())
}

fn text_of(html: &str, selector: &str) -> String {
    select_text(html, selector).unwrap_or_else(|| panic!("không thấy {selector}:\n{html}"))
}

fn totp_now(secret_b32: &str) -> String {
    let secret = totp_rs::Secret::Encoded(secret_b32.to_owned())
        .to_bytes()
        .unwrap();
    totp_rs::TOTP::new_unchecked(totp_rs::Algorithm::SHA1, 6, 1, 30, secret)
        .generate_current()
        .unwrap()
}

async fn enable_totp(c: &reqwest::Client) {
    let settings = get(c, "/settings").await;
    let secret = text_of(&settings, "code#totp_secret_key");
    let form = parse_form_where(&settings, "form[data-group=\"totp\"]");
    let page = submit(
        c,
        &form,
        &[("totp_code", &totp_now(&secret)), ("method", "totp")],
    )
    .await;
    assert!(page.contains("Đã lưu thay đổi."), "{page}");
}

async fn subject_of(email: &str) -> uuid::Uuid {
    feco_server::kratos::KratosClient::new(
        url::Url::parse("http://127.0.0.1:4433/").unwrap(),
        url::Url::parse("http://127.0.0.1:4434/").unwrap(),
    )
    .list_identities()
    .await
    .unwrap()
    .into_iter()
    .find(|i| i["traits"]["email"] == email)
    .and_then(|i| i["id"].as_str().and_then(|s| s.parse().ok()))
    .expect("có danh tính")
}

/// Nhà phát triển đủ điều kiện (vai trò Lập trình viên, email đã xác minh, TOTP) đã đăng ký tài
/// khoản nhà phát triển, chưa có app.
/// Kratos dev dùng SQLite: đăng ký, xác minh email, bật TOTP song song bị "database table is
/// locked". Mọi bước ghi vào Kratos của các test chạy lần lượt.
static SIGNUP: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Đăng ký một người dùng mới (thử lại với email mới khi Kratos lỗi). Người gọi giữ `SIGNUP`.
async fn sign_up(prefix: &str, display: &str) -> (reqwest::Client, String) {
    let mut attempt = 0;
    loop {
        let (email, password) = unique(prefix);
        let c = browser();
        if register_in(&c, &email, &password, display).await {
            return (c, email);
        }
        attempt += 1;
        assert!(attempt < 3, "không đăng ký được tài khoản thử");
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

async fn developer(prefix: &str, display: &str) -> (reqwest::Client, String) {
    let _one_at_a_time = SIGNUP.lock().await;
    let (c, email) = sign_up(prefix, display).await;
    let st = local_state();
    feco_server::roles::set_role(
        &st.db,
        subject_of(&email).await,
        &email,
        feco_server::roles::PlatformRole::Developer,
        &[],
        &feco_server::roles::ChangedBy {
            subject: None,
            name: "e2e".into(),
        },
        "Kiểm thử E2E",
    )
    .await
    .unwrap();
    st.db.close().await;
    verify_email(&c, &email).await;
    enable_totp(&c).await;
    let page = get(&c, "/developer").await;
    let form = parse_form_where(&page, "#register-form");
    submit(
        &c,
        &form,
        &[
            ("kind", "individual"),
            ("display_name", display),
            ("accept_agreement", "on"),
        ],
    )
    .await;
    (c, email)
}

// ---------- Dữ liệu repo ----------

fn manifest(app_id: &str, name: &str, version: &str, platforms: &[&str]) -> String {
    let mut m = format!(
        r#"id = "{app_id}"
name = "{name}"
version = "{version}"
license = "MIT"
privacy_policy = "https://soundlab.example/privacy"
"#
    );
    for p in platforms {
        let (os, arch) = p.split_once('-').unwrap();
        let entry = match os {
            "windows" => "SoundLab.exe",
            "linux" => "bin/soundlab",
            _ => "SoundLab.app/Contents/MacOS/SoundLab",
        };
        m.push_str(&format!(
            "\n[[platforms]]\nos = \"{os}\"\narch = \"{arch}\"\nentry = \"{entry}\"\n"
        ));
    }
    m.push_str("\n[scopes.profile]\npurpose = \"Hiển thị trên bản nhạc bạn chia sẻ\"\n\n[permissions]\nnetwork = true\n");
    m
}

fn zip_of(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let o = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in files {
            z.start_file(*name, o).unwrap();
            z.write_all(bytes).unwrap();
        }
        z.finish().unwrap();
    }
    buf.into_inner()
}

/// Gói Windows hợp lệ (PE đã ký giả lập).
fn windows_package() -> Vec<u8> {
    zip_of(&[("SoundLab.exe", fixtures::pe(true))])
}

fn commit_hash(n: u32) -> String {
    format!("{n:040x}")
}

/// Repo có nhánh `releases` (đầu nhánh `head`) chứa `f-app.toml`, và nhánh `empty` không có
/// manifest.
fn repo_with(manifest_text: &str, head: &str, token: Option<&str>) -> FakeRepo {
    let mut r = FakeRepo {
        token: token.map(str::to_owned),
        ..FakeRepo::default()
    };
    r.branches.insert("releases".into(), head.to_owned());
    r.branches.insert("empty".into(), commit_hash(0xdead));
    r.files
        .insert(format!("{head}:f-app.toml"), manifest_text.to_owned());
    r.contains.insert(format!("{head}@releases"));
    r
}

// ---------- Hộp thoại "Nộp app" ----------

/// Gửi hộp thoại "Nộp app" (multipart). `packages`: (nền tảng, nội dung zip).
async fn submit_app(
    c: &reqwest::Client,
    csrf: &str,
    fields: &[(&str, &str)],
    packages: &[(&str, Vec<u8>)],
) -> (u16, String) {
    let mut form = reqwest::multipart::Form::new().text("feco_csrf", csrf.to_owned());
    for (k, v) in fields {
        form = form.text(k.to_string(), v.to_string());
    }
    for (platform, bytes) in packages {
        form = form.part(
            format!("package_{platform}"),
            reqwest::multipart::Part::bytes(bytes.clone())
                .file_name(format!("{platform}.zip"))
                .mime_str("application/zip")
                .unwrap(),
        );
    }
    let res = c
        .post(format!("{BASE}/developer/submit-app"))
        .multipart(form)
        .send()
        .await
        .unwrap();
    (res.status().as_u16(), res.text().await.unwrap())
}

fn input_value(page: &str, id: &str) -> String {
    let doc = Html::parse_document(page);
    let sel = Selector::parse(&format!("#{id}")).unwrap();
    let el = doc
        .select(&sel)
        .next()
        .unwrap_or_else(|| panic!("không thấy #{id}"));
    if el.value().name() == "textarea" {
        el.text().collect()
    } else {
        el.value().attr("value").unwrap_or_default().to_owned()
    }
}

async fn app_count(st: &AppState, app_id: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM developer_apps WHERE app_id = $1")
        .bind(app_id)
        .fetch_one(&st.db)
        .await
        .unwrap()
}

/// Client Hydra mang tên `name` (app nộp dở không được để lại client).
async fn hydra_clients_named(name: &str) -> usize {
    let list: Value = reqwest::Client::new()
        .get("http://127.0.0.1:4445/admin/clients?page_size=500")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    list.as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["client_name"] == name)
        .count()
}

/// Lưu trang (kèm `ui.css`) vào `FECO_E2E_AXE_DIR` để kiểm `axe` sau (`scripts/axe-check.mjs`).
async fn save_for_axe(name: &str, page: &str) {
    if let Ok(dir) = std::env::var("FECO_E2E_AXE_DIR") {
        let dir = std::path::Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        let css = get(&reqwest::Client::new(), "/ui.css").await;
        std::fs::write(dir.join("ui.css"), css).unwrap();
        let page = page.replace(r#"href="/ui.css""#, r#"href="ui.css""#);
        std::fs::write(dir.join(name), page).unwrap();
    }
}

/// Task 3.1–3.3: hộp thoại "Nộp app" (spec repo-linked-submission "Hộp thoại nộp app", "Nhà cung
/// cấp repo", "Token repo riêng tư").
#[tokio::test]
async fn submit_app_dialog() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let fake = FAKE.get().unwrap().clone();
    let s = stamp();
    let app_id = format!("repo-{s}");
    let name = format!("SoundLab {s}");
    let head = commit_hash(0x1000 + (s % 0xffff) as u32);

    // Repo GitHub công khai: manifest khai windows-x64 và macos-arm64 (scenario "Thiếu gói").
    let both = manifest(&app_id, &name, "1.0.0", &["windows-x64", "macos-arm64"]);
    set_repo(
        &format!("github/acme/{app_id}"),
        repo_with(&both, &head, None),
    );
    let repo_url = format!("https://github.com/acme/{app_id}");

    let (c, _) = developer("repo-dev", &format!("Repo Dev {s}")).await;
    let page = get(&c, "/developer").await;
    // Hộp thoại có trên trang, đóng sẵn.
    assert!(page.contains(r#"id="submit-app-open""#), "{page}");
    let dialog = Html::parse_document(&page)
        .select(&Selector::parse("dialog#submit-app").unwrap())
        .next()
        .map(|d| d.value().attr("open").is_some());
    assert_eq!(dialog, Some(false), "hộp thoại phải đóng khi mới mở trang");
    save_for_axe("developer.html", &page).await;
    // linux-app-packages, scenario "Hộp thoại có ô gói Linux".
    for p in ["windows-x64", "macos-arm64", "linux-x64", "linux-arm64"] {
        assert!(
            page.contains(&format!(r#"id="sub-package-{p}""#)),
            "thiếu ô gói {p}"
        );
    }
    let csrf = csrf_of(&page);
    let fields = |repo: &str, branch: &str, token: &str| -> Vec<(String, String)> {
        vec![
            ("repo_url".into(), repo.into()),
            ("token".into(), token.into()),
            ("branch".into(), branch.into()),
            (
                "asset_pattern".into(),
                "{app}-{version}-{platform}.zip".into(),
            ),
            ("name".into(), name.clone()),
            ("description".into(), "Ứng dụng thu âm cho ban nhạc.".into()),
        ]
    };
    let as_ref = |v: &[(String, String)]| -> Vec<(String, String)> { v.to_vec() };
    async fn send(
        c: &reqwest::Client,
        csrf: &str,
        f: &[(String, String)],
        packages: &[(&str, Vec<u8>)],
    ) -> (u16, String) {
        let f: Vec<(&str, &str)> = f.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        submit_app(c, csrf, &f, packages).await
    }

    // --- Scenario "URL SSH".
    let (status, page) = send(
        &c,
        &csrf,
        &as_ref(&fields(
            "git@github.com:acme/app.git",
            "releases",
            "ghp_secret_ssh",
        )),
        &[("windows-x64", windows_package())],
    )
    .await;
    assert_eq!(status, 422, "{page}");
    assert!(
        text_of(&page, "#err-repo_url").contains("Chỉ nhận URL HTTPS"),
        "{page}"
    );
    // Hộp thoại mở lại, giữ giá trị đã nhập trừ token.
    assert!(page.contains(r#"id="submit-app""#) && page.contains("data-reopen"));
    assert_eq!(
        input_value(&page, "sub-repo-url"),
        "git@github.com:acme/app.git"
    );
    assert_eq!(input_value(&page, "sub-branch"), "releases");
    assert_eq!(input_value(&page, "sub-name"), name);
    assert_eq!(
        input_value(&page, "sub-description"),
        "Ứng dụng thu âm cho ban nhạc."
    );
    assert!(
        !page.contains("ghp_secret_ssh"),
        "token không được hiện lại"
    );
    assert!(page.contains(r#"aria-invalid="true""#));
    save_for_axe("submit-error.html", &page).await;

    // --- Scenario "URL nội bộ bị chặn": máy GitLab ở địa chỉ nội bộ.
    let (status, page) = send(
        &c,
        &csrf,
        &as_ref(&fields("https://10.0.0.5/a/b", "releases", "")),
        &[("windows-x64", windows_package())],
    )
    .await;
    assert_eq!(status, 422, "{page}");
    assert!(
        text_of(&page, "#err-repo_url").contains("máy chủ công cộng"),
        "{page}"
    );

    // --- Scenario "Nhánh không tồn tại".
    let (status, page) = send(
        &c,
        &csrf,
        &as_ref(&fields(&repo_url, "release", "")),
        &[("windows-x64", windows_package())],
    )
    .await;
    assert_eq!(status, 422, "{page}");
    assert!(
        text_of(&page, "#err-branch").contains("Không tìm thấy nhánh release trong repo"),
        "{page}"
    );
    assert_eq!(app_count(&st, &app_id).await, 0);

    // --- Scenario "Thiếu manifest".
    let (status, page) = send(
        &c,
        &csrf,
        &as_ref(&fields(&repo_url, "empty", "")),
        &[("windows-x64", windows_package())],
    )
    .await;
    assert_eq!(status, 422, "{page}");
    assert!(
        text_of(&page, "#submit-error").contains("Không tìm thấy f-app.toml ở gốc nhánh empty"),
        "{page}"
    );
    assert_eq!(app_count(&st, &app_id).await, 0);

    // --- Scenario "Thiếu gói cho một nền tảng".
    let (status, page) = send(
        &c,
        &csrf,
        &as_ref(&fields(&repo_url, "releases", "")),
        &[("windows-x64", windows_package())],
    )
    .await;
    assert_eq!(status, 422, "{page}");
    assert!(
        text_of(&page, "#err-packages").contains("Thiếu gói cho nền tảng: macos-arm64"),
        "{page}"
    );
    assert_eq!(app_count(&st, &app_id).await, 0);

    // Lỗi sau khi đã tạo app (gói không hợp lệ): không để lại app hay client Hydra.
    let one = manifest(&app_id, &name, "1.0.0", &["windows-x64"]);
    set_repo(
        &format!("github/acme/{app_id}"),
        repo_with(&one, &head, None),
    );
    let (status, page) = send(
        &c,
        &csrf,
        &as_ref(&fields(&repo_url, "releases", "")),
        &[("windows-x64", zip_of(&[("readme.txt", b"no exe".to_vec())]))],
    )
    .await;
    assert!(status >= 400, "{status}: {page}");
    assert!(
        select_text(&page, "#err-packages").is_some_and(|t| !t.is_empty()),
        "{page}"
    );
    assert_eq!(app_count(&st, &app_id).await, 0);
    assert_eq!(
        hydra_clients_named(&name).await,
        0,
        "client Hydra của app nộp dở phải bị xóa"
    );

    // --- Scenario "Nộp lần đầu thành công" (sửa lỗi rồi gửi lại).
    let (status, page) = send(
        &c,
        &csrf,
        &as_ref(&fields(&repo_url, "releases", "")),
        &[("windows-x64", windows_package())],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert!(
        page.contains("Đã nộp app. Phiên bản đầu đang chờ duyệt."),
        "{page}"
    );
    let secret = text_of(&page, "#secret code");
    assert_eq!(secret.len(), 64, "khóa webhook hiện một lần");
    assert!(page.contains("/v1/repo-hooks/"), "{page}");
    let (version, status, origin): (String, String, Option<String>) =
        sqlx::query_as("SELECT version, status, origin_ref FROM app_versions WHERE app_id = $1")
            .bind(&app_id)
            .fetch_one(&st.db)
            .await
            .unwrap();
    assert_eq!(
        (version.as_str(), status.as_str(), origin.as_deref()),
        ("1.0.0", "pending_review", Some("upload"))
    );
    let (last_commit, branch, provider): (Option<String>, String, String) =
        sqlx::query_as("SELECT last_commit, branch, provider FROM repo_links WHERE app_id = $1")
            .bind(&app_id)
            .fetch_one(&st.db)
            .await
            .unwrap();
    assert_eq!(last_commit.as_deref(), Some(head.as_str()));
    assert_eq!((branch.as_str(), provider.as_str()), ("releases", "github"));
    let (origin, commit): (String, Option<String>) = sqlx::query_as(
        "SELECT s.origin, s.commit FROM source_submissions s JOIN app_versions v ON v.id = s.version_id
         WHERE v.app_id = $1",
    )
    .bind(&app_id)
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert_eq!(
        (origin.as_str(), commit.as_deref()),
        ("repo_link", Some(head.as_str()))
    );
    let store_name: (String, Option<String>) =
        sqlx::query_as("SELECT name, store_description FROM developer_apps WHERE app_id = $1")
            .bind(&app_id)
            .fetch_one(&st.db)
            .await
            .unwrap();
    assert_eq!(store_name.0, name);
    assert_eq!(
        store_name.1.as_deref(),
        Some("Ứng dụng thu âm cho ban nhạc.")
    );
    // Trang app: khóa webhook không hiện lần hai.
    let app_page = get(&c, &format!("/developer/apps/{app_id}")).await;
    assert!(!app_page.contains(&secret));
    assert_eq!(text_of(&app_page, "#repo-commit"), head);
    assert_eq!(text_of(&app_page, "#repo-token"), "Token: không có");

    // --- Scenario "Repo riêng tư": GitLab tự cài cần PRIVATE-TOKEN.
    let gl_id = format!("gl-{s}");
    let gl_name = format!("GitLab App {s}");
    let gl_head = commit_hash(0x2000 + (s % 0xffff) as u32);
    let token = format!("glpat-e2e-{s}");
    set_repo(
        &format!("gitlab/team/{gl_id}"),
        repo_with(
            &manifest(&gl_id, &gl_name, "1.0.0", &["windows-x64"]),
            &gl_head,
            Some(&token),
        ),
    );
    let gl_url = format!("{fake}/team/{gl_id}");
    let mut f = fields(&gl_url, "releases", "");
    f.iter_mut().find(|(k, _)| k == "name").unwrap().1 = gl_name.clone();
    // Thiếu token: lỗi xác thực ở ô token.
    let (status, page) = send(&c, &csrf, &f, &[("windows-x64", windows_package())]).await;
    assert_eq!(status, 422, "{page}");
    assert!(select_text(&page, "#err-token").is_some(), "{page}");
    assert_eq!(app_count(&st, &gl_id).await, 0);
    f.iter_mut().find(|(k, _)| k == "token").unwrap().1 = token.clone();
    let before = SEEN.lock().unwrap().len();
    let (status, page) = send(&c, &csrf, &f, &[("windows-x64", windows_package())]).await;
    assert_eq!(status, 200, "{page}");
    assert!(!page.contains(&token), "token không hiện trong HTML");
    let app_page = get(&c, &format!("/developer/apps/{gl_id}")).await;
    assert_eq!(text_of(&app_page, "#repo-token"), "Token: đã lưu");
    assert!(
        !app_page.contains(&token),
        "token không hiện trên trang app"
    );
    // Token chỉ gửi tới máy của repo, qua PRIVATE-TOKEN.
    let sent: Vec<String> = seen_auth().into_iter().skip(before).collect();
    assert!(sent.iter().any(|a| a.contains(&token)), "{sent:?}");
    // Token lưu dạng mã hóa.
    let enc: Option<String> =
        sqlx::query_scalar("SELECT token_enc FROM repo_links WHERE app_id = $1")
            .bind(&gl_id)
            .fetch_one(&st.db)
            .await
            .unwrap();
    assert!(enc.is_some_and(|e| !e.contains(&token)));
    // Nhật ký kiểm toán không chứa token.
    let audit: Vec<Value> = sqlx::query_scalar("SELECT details FROM audit_log WHERE target = $1")
        .bind(&gl_id)
        .fetch_all(&st.db)
        .await
        .unwrap_or_default();
    assert!(
        audit.iter().all(|d| !d.to_string().contains(&token)),
        "{audit:?}"
    );
}

// ---------- Theo dõi nhánh đích (nhóm 4) ----------

/// Nộp app qua hộp thoại; trả (mã liên kết, khóa webhook).
#[allow(clippy::too_many_arguments)]
async fn linked_app(
    c: &reqwest::Client,
    repo_url: &str,
    name: &str,
    token: &str,
    packages: &[(&str, Vec<u8>)],
) -> (uuid::Uuid, String) {
    let page = get(c, "/developer").await;
    let csrf = csrf_of(&page);
    let (status, page) = submit_app(
        c,
        &csrf,
        &[
            ("repo_url", repo_url),
            ("token", token),
            ("branch", "releases"),
            ("asset_pattern", "{app}-{version}-{platform}.zip"),
            ("name", name),
            ("description", "Ứng dụng thu âm cho ban nhạc."),
        ],
        packages,
    )
    .await;
    assert_eq!(status, 200, "{page}");
    let secret = text_of(&page, "#secret code");
    let hook = Regex::new(r"/v1/repo-hooks/([0-9a-f-]{36})")
        .unwrap()
        .captures(&page)
        .expect("trang có URL webhook")[1]
        .parse()
        .unwrap();
    (hook, secret)
}

/// Zip mã nguồn kiểu GitHub (`<repo>-<commit>/...`).
fn source_zip(commit: &str, files: &[(&str, &str)]) -> Vec<u8> {
    let owned: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|(n, c)| (format!("app-{commit}/{n}"), c.as_bytes().to_vec()))
        .collect();
    let refs: Vec<(&str, Vec<u8>)> = owned.iter().map(|(n, c)| (n.as_str(), c.clone())).collect();
    zip_of(&refs)
}

fn clean_source(commit: &str) -> Vec<u8> {
    source_zip(
        commit,
        &[
            ("src/main.rs", "fn main() { println!(\"xin chào\"); }\n"),
            (
                "LICENSE",
                "MIT License\n\nPermission is hereby granted, free of charge, to any person",
            ),
        ],
    )
}

fn update_repo(key: &str, f: impl FnOnce(&mut FakeRepo)) {
    f(REPOS.lock().unwrap().get_mut(key).expect("repo giả"));
}

/// Số yêu cầu tới máy giả có đường dẫn chứa `part`.
fn requests_to(part: &str) -> usize {
    SEEN.lock()
        .unwrap()
        .iter()
        .filter(|(p, _)| p.contains(part))
        .count()
}

/// Các test dùng chung hàng đợi toàn cục (`review::process_due`, `repo_link::poll_due`, hàng đợi ký
/// TUF) trên cùng CSDL: chạy song song thì test này xử lý việc của test kia. Chạy lần lượt.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Các test chạy song song cùng một CSDL: `poll_due` của test này xử lý cả liên kết đến hạn của
/// test khác. Một vòng hỏi chạy trọn trong khóa, để không còn yêu cầu nào tới repo giả "bay" sang
/// lúc test khác đang đếm.
static POLL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn poll(st: &AppState) -> usize {
    let _one_round = POLL.lock().await;
    feco_server::repo_link::poll_due(st).await.unwrap()
}

async fn make_due(st: &AppState, id: uuid::Uuid) {
    sqlx::query("UPDATE repo_links SET next_check_at = now() - interval '1 second' WHERE id = $1")
        .bind(id)
        .execute(&st.db)
        .await
        .unwrap();
}

type LinkRow = (String, Option<String>, Option<Value>, Option<String>, bool);

/// (trạng thái, commit đã xử lý, quét sớm, lỗi gần nhất, đã đến hạn hỏi).
async fn link_row(st: &AppState, id: uuid::Uuid) -> LinkRow {
    sqlx::query_as(
        "SELECT state, last_commit, commit_scan, last_error, next_check_at <= now()
         FROM repo_links WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&st.db)
    .await
    .unwrap()
}

async fn notes_titled(st: &AppState, subject: uuid::Uuid, title_part: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE subject = $1 AND category = 'developer'
           AND title LIKE '%' || $2 || '%'",
    )
    .bind(subject)
    .bind(title_part)
    .fetch_one(&st.db)
    .await
    .unwrap()
}

fn github_signature(secret: &str, body: &[u8]) -> String {
    use hmac::{Hmac, KeyInit, Mac};
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body);
    let sig: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("sha256={sig}")
}

async fn send_hook(id: uuid::Uuid, headers: &[(&str, &str)], body: &[u8]) -> u16 {
    let mut req = reqwest::Client::new()
        .post(format!("{BASE}/v1/repo-hooks/{id}"))
        .header("content-type", "application/json")
        .body(body.to_vec());
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    req.send().await.unwrap().status().as_u16()
}

/// Task 4.1–4.3: hỏi định kỳ, token hết hạn, webhook (spec "Theo dõi nhánh đích", "Token repo
/// riêng tư", "Quản lý liên kết repo" scenario "Tạm dừng theo dõi").
#[tokio::test]
async fn watch_target_branch() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let fake = FAKE.get().unwrap().clone();
    let s = stamp();
    let (c, email) = developer("repo-watch", &format!("Watch {s}")).await;
    let me = subject_of(&email).await;

    // --- 4.1 "Hỏi định kỳ phát hiện commit mới".
    let app_id = format!("watch-{s}");
    let name = format!("Watch {s}");
    let key = format!("github/acme/{app_id}");
    let a1 = commit_hash(0xa1_0000 + (s % 0xffff) as u32);
    let b2 = commit_hash(0xb2_0000 + (s % 0xffff) as u32);
    let text = manifest(&app_id, &name, "1.0.0", &["windows-x64"]);
    set_repo(&key, repo_with(&text, &a1, None));
    let (link, secret) = linked_app(
        &c,
        &format!("https://github.com/acme/{app_id}"),
        &name,
        "",
        &[("windows-x64", windows_package())],
    )
    .await;
    assert_eq!(link_row(&st, link).await.1.as_deref(), Some(a1.as_str()));
    // Chưa tới hạn: không hỏi.
    let before = requests_to(&format!("/repos/acme/{app_id}/"));
    poll(&st).await;
    assert_eq!(requests_to(&format!("/repos/acme/{app_id}/")), before);

    update_repo(&key, |r| {
        r.branches.insert("releases".into(), b2.clone());
        r.files.insert(format!("{b2}:f-app.toml"), text.clone());
        r.contains.insert(format!("{b2}@releases"));
        r.archives.insert(b2.clone(), clean_source(&b2));
    });
    make_due(&st, link).await;
    // Hai lần hỏi chạy song song (hai máy chủ): commit b2 chỉ được xử lý một lần.
    let st2 = local_state();
    let polling = POLL.lock().await;
    let (x, y) = tokio::join!(
        feco_server::repo_link::poll_due(&st),
        feco_server::repo_link::poll_due(&st2)
    );
    drop(polling);
    x.unwrap();
    y.unwrap();
    let zipball = format!("/repos/acme/{app_id}/zipball/{b2}");
    assert_eq!(requests_to(&zipball), 1, "quét sớm b2 đúng một lần");
    let (state, last, scan, err, due) = link_row(&st, link).await;
    assert_eq!(state, "active");
    assert_eq!(last.as_deref(), Some(b2.as_str()));
    assert_eq!(scan.as_ref().unwrap()["commit"], b2);
    assert_eq!(err, None);
    assert!(!due, "lần hỏi kế tiếp sau 15 phút");
    // Hỏi lại (tới hạn): b2 đã xử lý, không quét lại.
    make_due(&st, link).await;
    poll(&st).await;
    assert_eq!(requests_to(&zipball), 1);
    // `check_now` song song (webhook và lần hỏi định kỳ cùng lúc): khóa tư vấn, một bên bỏ qua.
    let (x, y) = tokio::join!(
        feco_server::repo_link::check_now(&st, link),
        feco_server::repo_link::check_now(&st2, link)
    );
    assert!(x.unwrap() || y.unwrap());

    // --- 4.3 "Webhook giả": sai chữ ký thì 401, không hỏi lại repo.
    let body = br#"{"ref":"refs/heads/releases"}"#;
    let before = requests_to(&format!("/repos/acme/{app_id}/"));
    let bad = github_signature("khoa-sai", body);
    assert_eq!(
        send_hook(
            link,
            &[("x-github-event", "push"), ("x-hub-signature-256", &bad)],
            body
        )
        .await,
        401
    );
    assert_eq!(
        send_hook(link, &[("x-github-event", "push")], body).await,
        401
    );
    assert!(
        !link_row(&st, link).await.4,
        "webhook giả không làm liên kết tới hạn"
    );
    poll(&st).await;
    assert_eq!(requests_to(&format!("/repos/acme/{app_id}/")), before);
    // Liên kết không có: 404.
    assert_eq!(
        send_hook(uuid::Uuid::new_v4(), &[("x-hub-signature-256", &bad)], body).await,
        404
    );

    // --- 4.3 "Webhook kích hoạt ngay": chữ ký đúng → liên kết tới hạn ngay, vòng hỏi (30 giây
    // một lần trong main.rs) xử lý nó.
    let good = github_signature(&secret, body);
    assert_eq!(
        send_hook(
            link,
            &[("x-github-event", "push"), ("x-hub-signature-256", &good)],
            body
        )
        .await,
        202
    );
    assert!(
        link_row(&st, link).await.4,
        "webhook đúng làm liên kết tới hạn ngay"
    );
    let checked_before: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT last_checked_at FROM repo_links WHERE id = $1")
            .bind(link)
            .fetch_one(&st.db)
            .await
            .unwrap();
    assert!(poll(&st).await >= 1);
    let checked_after: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT last_checked_at FROM repo_links WHERE id = $1")
            .bind(link)
            .fetch_one(&st.db)
            .await
            .unwrap();
    assert!(checked_after > checked_before);
    assert!(requests_to(&format!("/repos/acme/{app_id}/")) > before);
    // Webhook thứ hai trong 30 giây: nhận (202) nhưng không kích hoạt thêm.
    assert_eq!(
        send_hook(link, &[("x-hub-signature-256", &good)], body).await,
        202
    );
    assert!(
        !link_row(&st, link).await.4,
        "giới hạn 30 giây giữa hai lần kích hoạt"
    );

    // --- "Tạm dừng theo dõi" (Chủ sở hữu bấm trên trang app).
    let page = get(&c, &format!("/developer/apps/{app_id}")).await;
    assert_eq!(text_of(&page, "#repo-state"), "Đang theo dõi");
    let csrf = csrf_of(&page);
    let (status, _) = post(
        &c,
        &format!("/developer/apps/{app_id}/repo-pause"),
        &csrf,
        &[],
    )
    .await;
    assert!(status < 400);
    let page = get(&c, &format!("/developer/apps/{app_id}")).await;
    assert_eq!(text_of(&page, "#repo-state"), "Đã tạm dừng");
    let before = requests_to(&format!("/repos/acme/{app_id}/"));
    make_due(&st, link).await;
    poll(&st).await;
    sqlx::query("UPDATE repo_links SET last_hook_at = NULL WHERE id = $1")
        .bind(link)
        .execute(&st.db)
        .await
        .unwrap();
    assert_eq!(
        send_hook(link, &[("x-hub-signature-256", &good)], body).await,
        202
    );
    feco_server::repo_link::check_now(&st, link).await.unwrap();
    assert_eq!(
        requests_to(&format!("/repos/acme/{app_id}/")),
        before,
        "liên kết tạm dừng không được hỏi"
    );
    let (status, _) = post(
        &c,
        &format!("/developer/apps/{app_id}/repo-resume"),
        &csrf,
        &[],
    )
    .await;
    assert!(status < 400);
    assert_eq!(link_row(&st, link).await.0, "active");

    // --- 4.2 "Token hết hạn": repo GitLab riêng tư, token bị thu hồi.
    let gl_id = format!("tok-{s}");
    let gl_name = format!("Token App {s}");
    let gl_key = format!("gitlab/team/{gl_id}");
    let head = commit_hash(0xc3_0000 + (s % 0xffff) as u32);
    let token = format!("glpat-old-{s}");
    set_repo(
        &gl_key,
        repo_with(
            &manifest(&gl_id, &gl_name, "1.0.0", &["windows-x64"]),
            &head,
            Some(&token),
        ),
    );
    let (gl_link, gl_secret) = linked_app(
        &c,
        &format!("{fake}/team/{gl_id}"),
        &gl_name,
        &token,
        &[("windows-x64", windows_package())],
    )
    .await;
    // Webhook GitLab: X-Gitlab-Token.
    assert_eq!(
        send_hook(gl_link, &[("x-gitlab-token", "sai")], b"{}").await,
        401
    );
    assert_eq!(
        send_hook(gl_link, &[("x-gitlab-token", &gl_secret)], b"{}").await,
        202
    );
    let new_token = format!("glpat-new-{s}");
    update_repo(&gl_key, |r| r.token = Some(new_token.clone()));
    make_due(&st, gl_link).await;
    poll(&st).await;
    let (state, _, _, err, _) = link_row(&st, gl_link).await;
    assert_eq!(state, "token_invalid", "{err:?}");
    assert_eq!(
        notes_titled(&st, me, &format!("{gl_id}: cần cập nhật token repo")).await,
        1
    );
    let page = get(&c, &format!("/developer/apps/{gl_id}")).await;
    assert_eq!(text_of(&page, "#repo-state"), "Cần cập nhật token");
    // Không hỏi nữa cho tới khi token được thay; không báo lần hai.
    let path = format!("/api/v4/projects/team%2F{gl_id}/");
    let before = requests_to(&path);
    make_due(&st, gl_link).await;
    poll(&st).await;
    feco_server::repo_link::check_now(&st, gl_link)
        .await
        .unwrap();
    assert_eq!(requests_to(&path), before);
    assert_eq!(
        notes_titled(&st, me, &format!("{gl_id}: cần cập nhật token repo")).await,
        1
    );
    // Thay token ở trang app: theo dõi tiếp, lần hỏi kế tiếp thành công.
    let csrf = csrf_of(&page);
    let (status, page) = post(
        &c,
        &format!("/developer/apps/{gl_id}/repo-token"),
        &csrf,
        &[("token", &new_token)],
    )
    .await;
    assert!(status < 400, "{page}");
    assert!(!page.contains(&new_token));
    poll(&st).await;
    let (state, _, _, err, _) = link_row(&st, gl_link).await;
    assert_eq!((state.as_str(), err), ("active", None));
    assert!(requests_to(&path) > before);
    let audit: Vec<Value> = sqlx::query_scalar("SELECT details FROM audit_log WHERE target = $1")
        .bind(&gl_id)
        .fetch_all(&st.db)
        .await
        .unwrap();
    assert!(audit
        .iter()
        .all(|d| !d.to_string().contains(&token) && !d.to_string().contains(&new_token)));
}

// ---------- Bản mới từ release (nhóm 5) ----------

/// Thêm release GitHub `tag` trên commit `commit` (đầu nhánh `releases`), kèm manifest phiên bản
/// `version` và các tệp `assets`.
fn add_github_release(
    key: &str,
    fake: &str,
    tag: &str,
    commit: &str,
    manifest_text: &str,
    assets: &[(&str, Vec<u8>)],
) {
    update_repo(key, |r| {
        r.branches.insert("releases".into(), commit.to_owned());
        r.files
            .insert(format!("{commit}:f-app.toml"), manifest_text.to_owned());
        r.contains.insert(format!("{commit}@releases"));
        r.archives
            .entry(commit.to_owned())
            .or_insert_with(|| clean_source(commit));
        r.tags.insert(tag.to_owned(), commit.to_owned());
        let list: Vec<Value> = assets
            .iter()
            .map(|(name, bytes)| {
                r.assets.insert(name.to_string(), bytes.clone());
                json!({"name": name, "url": format!("{fake}/assets/{key}/{name}"), "size": bytes.len()})
            })
            .collect();
        r.releases
            .insert(0, json!({"tag_name": tag, "draft": false, "assets": list}));
    });
}

async fn versions_of(st: &AppState, app_id: &str) -> Vec<(String, String, Option<String>)> {
    sqlx::query_as(
        "SELECT version, status, origin_ref FROM app_versions WHERE app_id = $1 ORDER BY created_at",
    )
    .bind(app_id)
    .fetch_all(&st.db)
    .await
    .unwrap()
}

async fn version_id(st: &AppState, app_id: &str, version: &str) -> uuid::Uuid {
    sqlx::query_scalar("SELECT id FROM app_versions WHERE app_id = $1 AND version = $2")
        .bind(app_id)
        .bind(version)
        .fetch_one(&st.db)
        .await
        .unwrap()
}

async fn source_of(
    st: &AppState,
    version: uuid::Uuid,
) -> (String, Option<String>, String, Option<Value>) {
    sqlx::query_as(
        "SELECT origin, commit, status, report FROM source_submissions WHERE version_id = $1",
    )
    .bind(version)
    .fetch_one(&st.db)
    .await
    .unwrap()
}

async fn note_bodies(st: &AppState, subject: uuid::Uuid, title_part: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT body FROM notifications WHERE subject = $1 AND category = 'developer'
           AND title LIKE '%' || $2 || '%' ORDER BY id",
    )
    .bind(subject)
    .bind(title_part)
    .fetch_all(&st.db)
    .await
    .unwrap()
}

/// Task 5.1, 5.2 (GitHub), 5.4, 5.5: release thành phiên bản, quét sớm commit, bản mới bị từ chối.
#[tokio::test]
async fn releases_become_versions() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let fake = FAKE.get().unwrap().clone();
    let s = stamp();
    let (c, email) = developer("repo-rel", &format!("Rel {s}")).await;
    let me = subject_of(&email).await;
    let app_id = format!("soundlab-{s}");
    let name = format!("SoundLab {s}");
    let key = format!("github/acme/{app_id}");
    let h0 = commit_hash(0x10_0000 + (s % 0xffff) as u32);
    set_repo(
        &key,
        repo_with(
            &manifest(&app_id, &name, "1.2.0", &["windows-x64"]),
            &h0,
            None,
        ),
    );
    let (link, _) = linked_app(
        &c,
        &format!("https://github.com/acme/{app_id}"),
        &name,
        "",
        &[("windows-x64", windows_package())],
    )
    .await;
    let asset = |v: &str| format!("{app_id}-{v}-windows-x64.zip");

    // --- "Release mới qua kiểm tra": v1.3.0 trên commit đầu `releases`, đủ tệp.
    let h1 = commit_hash(0x13_0000 + (s % 0xffff) as u32);
    add_github_release(
        &key,
        &fake,
        "v1.3.0",
        &h1,
        &manifest(&app_id, &name, "1.3.0", &["windows-x64"]),
        &[(&asset("1.3.0"), windows_package())],
    );
    make_due(&st, link).await;
    poll(&st).await;
    let versions = versions_of(&st, &app_id).await;
    assert_eq!(
        versions.last().unwrap(),
        &(
            "1.3.0".to_owned(),
            "pending_review".to_owned(),
            Some("v1.3.0".to_owned())
        ),
        "{versions:?} {:?} {:?}",
        link_row(&st, link).await,
        note_bodies(&st, me, "").await
    );
    let v130 = version_id(&st, &app_id, "1.3.0").await;
    let platforms: Vec<String> =
        sqlx::query_scalar("SELECT platform FROM app_packages WHERE version_id = $1")
            .bind(v130)
            .fetch_all(&st.db)
            .await
            .unwrap();
    assert_eq!(platforms, ["windows-x64"]);
    let (origin, commit, status, _) = source_of(&st, v130).await;
    assert_eq!(
        (origin.as_str(), commit.as_deref(), status.as_str()),
        ("repo_link", Some(h1.as_str()), "pending")
    );
    // Commit của release không bị quét sớm riêng; `last_commit` là commit đó.
    assert_eq!(link_row(&st, link).await.1.as_deref(), Some(h1.as_str()));
    let zipball = format!("/repos/acme/{app_id}/zipball/{h1}");
    assert_eq!(requests_to(&zipball), 0);
    // Cùng luồng kiểm tra tự động như bản nộp tay (5.2, GitHub): mã nguồn tải tại commit của tag.
    feco_server::review::process_due(&st).await.unwrap();
    assert_eq!(requests_to(&zipball), 1);
    let (_, _, status, report) = source_of(&st, v130).await;
    assert_eq!(status, "scanned", "{report:?}");
    // Hỏi lại: release đã xử lý không tạo phiên bản lần hai.
    make_due(&st, link).await;
    poll(&st).await;
    assert_eq!(versions_of(&st, &app_id).await.len(), versions.len());

    // --- "Phiên bản không tăng": v1.2.9 sau 1.3.0.
    let h2 = commit_hash(0x12_9000 + (s % 0xffff) as u32);
    add_github_release(
        &key,
        &fake,
        "v1.2.9",
        &h2,
        &manifest(&app_id, &name, "1.2.9", &["windows-x64"]),
        &[(&asset("1.2.9"), windows_package())],
    );
    make_due(&st, link).await;
    poll(&st).await;
    assert_eq!(versions_of(&st, &app_id).await.len(), versions.len());
    let notes = note_bodies(&st, me, "release v1.2.9 không tạo được phiên bản").await;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains("phiên bản phải lớn hơn 1.3.0"),
        "{notes:?}"
    );

    // --- "Thiếu tệp release": v1.4.0 không có tệp khớp mẫu.
    let h3 = commit_hash(0x14_0000 + (s % 0xffff) as u32);
    add_github_release(
        &key,
        &fake,
        "v1.4.0",
        &h3,
        &manifest(&app_id, &name, "1.4.0", &["windows-x64"]),
        &[("SoundLab-Setup.zip", windows_package())],
    );
    make_due(&st, link).await;
    poll(&st).await;
    assert_eq!(versions_of(&st, &app_id).await.len(), versions.len());
    let notes = note_bodies(&st, me, "release v1.4.0 không tạo được phiên bản").await;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains(&format!("thiếu tệp {}", asset("1.4.0"))),
        "{notes:?}"
    );
    // Báo một lần: hỏi lại không báo thêm.
    make_due(&st, link).await;
    poll(&st).await;
    assert_eq!(
        note_bodies(&st, me, "release v1.4.0 không tạo được phiên bản")
            .await
            .len(),
        1
    );

    // --- 5.4 "Bí mật lộ trong commit": commit mới trên `releases` có khóa AWS, không có release.
    let leak = format!("c3d4e5f{:033x}", s % 0xffff_ffff);
    let aws = ["AKIA", "QX7RZ2M4LJ8KD3VA"].concat();
    update_repo(&key, |r| {
        r.branches.insert("releases".into(), leak.clone());
        r.contains.insert(format!("{leak}@releases"));
        r.archives.insert(
            leak.clone(),
            source_zip(
                &leak,
                &[("src/aws.toml", &format!("aws_access_key_id = {aws}\n"))],
            ),
        );
    });
    let app_alerts = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM admin_alerts WHERE details::text LIKE '%' || $1 || '%'",
        )
        .bind(&app_id)
        .fetch_one(&st.db)
        .await
        .unwrap()
    };
    let alerts_before = app_alerts().await;
    let count_before = versions_of(&st, &app_id).await.len();
    make_due(&st, link).await;
    poll(&st).await;
    assert_eq!(
        versions_of(&st, &app_id).await.len(),
        count_before,
        "không tạo phiên bản"
    );
    assert_eq!(app_alerts().await, alerts_before, "không báo quản trị");
    let short = &leak[..7];
    let notes = note_bodies(
        &st,
        me,
        &format!("Commit {short} trên releases có phát hiện nghiêm trọng"),
    )
    .await;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("secret.aws_access_key"), "{notes:?}");
    assert!(!notes[0].contains(&aws[4..]), "không chép bí mật");
    let (_, last, scan, _, _) = link_row(&st, link).await;
    assert_eq!(last.as_deref(), Some(leak.as_str()));
    assert_eq!(scan.as_ref().unwrap()["commit"], leak);
    assert_eq!(scan.as_ref().unwrap()["counts"]["critical"], 1);
    let page = get(&c, &format!("/developer/apps/{app_id}")).await;
    assert!(
        text_of(&page, "#repo-scan").contains(&leak),
        "kết quả quét sớm hiện ở trang app"
    );
    assert!(!page.contains(&aws[4..]));

    // --- 5.5 "Bản mới bị từ chối": release 1.5.0 có token GitHub thật trong mã nguồn.
    let h5 = commit_hash(0x15_0000 + (s % 0xffff) as u32);
    let gh = ["ghp_", "Zq3Lm9Xc2Vb7Nn1Kk5Hh8Gg4Ff6Dd0Ss2Aa9"].concat();
    update_repo(&key, |r| {
        r.archives.insert(
            h5.clone(),
            source_zip(
                &h5,
                &[(
                    "src/config.ts",
                    &format!("export const api = 1;\nexport const gh = \"{gh}\";\n"),
                )],
            ),
        );
        // Không quét sớm commit này (vừa quét trong 15 phút): kết quả đến từ duyệt tự động.
    });
    add_github_release(
        &key,
        &fake,
        "v1.5.0",
        &h5,
        &manifest(&app_id, &name, "1.5.0", &["windows-x64"]),
        &[(&asset("1.5.0"), windows_package())],
    );
    make_due(&st, link).await;
    poll(&st).await;
    let v150 = version_id(&st, &app_id, "1.5.0").await;
    feco_server::review::process_due(&st).await.unwrap();
    let (status, code): (String, Option<String>) =
        sqlx::query_as("SELECT status, reject_code FROM app_versions WHERE id = $1")
            .bind(v150)
            .fetch_one(&st.db)
            .await
            .unwrap();
    assert_eq!(
        (status.as_str(), code.as_deref()),
        ("rejected", Some("source_scan"))
    );
    let mail = wait_mail(&email, "1.5.0 bị từ chối").await;
    assert!(
        mail.contains("secret.github_token") && mail.contains("src/config.ts"),
        "{mail}"
    );
    assert!(!mail.contains(&gh[4..]), "email không chép token");
    let ready: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM admin_alerts WHERE kind = 'ready_to_release' AND details->>'app' = $1
           AND details->>'version' = '1.5.0'",
    )
    .bind(&app_id)
    .fetch_one(&st.db)
    .await
    .unwrap_or(0);
    assert_eq!(ready, 0, "quản trị không nhận thông báo chờ phát hành");
}

/// Task 5.2 (GitLab riêng tư, Azure DevOps) và 5.3: mã nguồn tải tại đúng commit, bằng token;
/// tag Azure DevOps tạo phiên bản nháp chờ tải tệp.
#[tokio::test]
async fn private_gitlab_and_azure_sources() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let fake = FAKE.get().unwrap().clone();
    let s = stamp();
    let (c, email) = developer("repo-src", &format!("Src {s}")).await;
    let me = subject_of(&email).await;

    // --- "Repo GitLab riêng tư": bản đầu nộp qua hộp thoại, duyệt tự động tải mã nguồn bằng token.
    let gl_id = format!("glsrc-{s}");
    let gl_key = format!("gitlab/team/{gl_id}");
    let head = commit_hash(0x60_0000 + (s % 0xffff) as u32);
    let token = format!("glpat-src-{s}");
    let mut repo = repo_with(
        &manifest(&gl_id, &format!("GL {s}"), "1.0.0", &["windows-x64"]),
        &head,
        Some(&token),
    );
    repo.archives.insert(head.clone(), clean_source(&head));
    set_repo(&gl_key, repo);
    // Đếm từ trước khi nộp: `process_due` của test khác chạy song song có thể quét bản này trước.
    let before = SEEN.lock().unwrap().len();
    linked_app(
        &c,
        &format!("{fake}/team/{gl_id}"),
        &format!("GL {s}"),
        &token,
        &[("windows-x64", windows_package())],
    )
    .await;
    let v = version_id(&st, &gl_id, "1.0.0").await;
    feco_server::review::process_due(&st).await.unwrap();
    let (origin, commit, status, report) = source_of(&st, v).await;
    assert_eq!(
        (origin.as_str(), commit.as_deref(), status.as_str()),
        ("repo_link", Some(head.as_str()), "scanned"),
        "{report:?}"
    );
    let archive: Vec<(String, String)> = SEEN.lock().unwrap()[before..]
        .iter()
        .filter(|(p, _)| p.ends_with(&format!("team%2F{gl_id}/repository/archive.zip")))
        .cloned()
        .collect();
    assert_eq!(archive.len(), 1, "tải đúng một lần");
    assert!(archive[0].1.contains(&token), "tải bằng token của liên kết");
    assert!(
        !report.unwrap().to_string().contains(&token),
        "báo cáo không chứa token"
    );
    let checks: Value = sqlx::query_scalar("SELECT checks FROM app_versions WHERE id = $1")
        .bind(v)
        .fetch_one(&st.db)
        .await
        .unwrap();
    assert!(!checks.to_string().contains(&token));

    // --- "Azure DevOps" và 5.3: tag mới trên nhánh đích tạo phiên bản nháp, báo tải tệp.
    let az_id = format!("azsrc-{s}");
    let az_name = format!("Azure {s}");
    let az_key = format!("azure/contoso/Studio/{az_id}");
    let a0 = commit_hash(0x70_0000 + (s % 0xffff) as u32);
    let pat = format!("azpat{s}");
    let mut repo = repo_with(
        &manifest(&az_id, &az_name, "1.0.0", &["windows-x64"]),
        &a0,
        Some(&pat),
    );
    repo.archives.insert(a0.clone(), clean_source(&a0));
    repo.tags.insert("v1.0.0".into(), a0.clone());
    set_repo(&az_key, repo);
    let (link, _) = linked_app(
        &c,
        &format!("https://dev.azure.com/contoso/Studio/_git/{az_id}"),
        &az_name,
        &pat,
        &[("windows-x64", windows_package())],
    )
    .await;
    let v100 = version_id(&st, &az_id, "1.0.0").await;
    feco_server::review::process_due(&st).await.unwrap();
    let (_, commit, status, _) = source_of(&st, v100).await;
    assert_eq!(
        (commit.as_deref(), status.as_str()),
        (Some(a0.as_str()), "scanned")
    );
    assert!(
        requests_to(&format!(
            "/contoso/Studio/_apis/git/repositories/{az_id}/items"
        )) >= 2
    );
    // Tag v1.1.0 trên đầu nhánh: phiên bản nháp, chưa gửi duyệt.
    let a1 = commit_hash(0x71_0000 + (s % 0xffff) as u32);
    update_repo(&az_key, |r| {
        r.branches.insert("releases".into(), a1.clone());
        r.files.insert(
            format!("{a1}:f-app.toml"),
            manifest(&az_id, &az_name, "1.1.0", &["windows-x64"]),
        );
        r.contains.insert(format!("{a1}@releases"));
        r.archives.insert(a1.clone(), clean_source(&a1));
        r.tags.insert("v1.1.0".into(), a1.clone());
    });
    make_due(&st, link).await;
    poll(&st).await;
    let versions = versions_of(&st, &az_id).await;
    assert_eq!(
        versions.last().unwrap(),
        &(
            "1.1.0".to_owned(),
            "draft".to_owned(),
            Some("v1.1.0".to_owned())
        ),
        "{versions:?}"
    );
    assert_eq!(
        versions.len(),
        2,
        "tag v1.0.0 có sẵn lúc nộp không tạo phiên bản"
    );
    let notes = note_bodies(&st, me, &format!("{az_id}: tải tệp app cho 1.1.0")).await;
    assert_eq!(notes.len(), 1, "{notes:?}");
    // Chưa đủ tệp thì không gửi duyệt được; tải tệp lên rồi gửi duyệt.
    let v110 = version_id(&st, &az_id, "1.1.0").await;
    let page = get(&c, &format!("/developer/apps/{az_id}")).await;
    let csrf = csrf_of(&page);
    let (_, page) = post(
        &c,
        &format!("/developer/versions/{v110}/submit"),
        &csrf,
        &[],
    )
    .await;
    assert_eq!(
        versions_of(&st, &az_id).await.last().unwrap().1,
        "draft",
        "{page}"
    );
    let form = reqwest::multipart::Form::new()
        .text("feco_csrf", csrf.clone())
        .text("platform", "windows-x64")
        .part(
            "file",
            reqwest::multipart::Part::bytes(windows_package())
                .file_name("app.zip")
                .mime_str("application/zip")
                .unwrap(),
        );
    let res = c
        .post(format!("{BASE}/developer/versions/{v110}/packages"))
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert!(res.status().is_success(), "{}", res.text().await.unwrap());
    let (status, page) = post(
        &c,
        &format!("/developer/versions/{v110}/submit"),
        &csrf,
        &[],
    )
    .await;
    assert!(status < 400, "{page}");
    assert_eq!(
        versions_of(&st, &az_id).await.last().unwrap().1,
        "pending_review"
    );
    feco_server::review::process_due(&st).await.unwrap();
    let (origin, commit, status, report) = source_of(&st, v110).await;
    assert_eq!(
        (origin.as_str(), commit.as_deref(), status.as_str()),
        ("repo_link", Some(a1.as_str()), "scanned"),
        "{report:?}"
    );
    assert!(!report.unwrap().to_string().contains(&pat));
}

/// disable-azure-devops-repos, scenario "Liên kết Azure DevOps có sẵn khi tắt": máy chủ tắt
/// Azure DevOps thì lần hỏi kế tiếp dừng liên kết, báo một lần, không gọi Azure DevOps; tiếp tục
/// theo dõi bị từ chối.
#[tokio::test]
async fn azure_link_paused_when_disabled() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let s = stamp();
    let (c, email) = developer("repo-azoff", &format!("AzOff {s}")).await;
    let me = subject_of(&email).await;
    let az_id = format!("azoff-{s}");
    let name = format!("Azure Off {s}");
    let head = commit_hash(0x72_0000 + (s % 0xffff) as u32);
    let pat = format!("azpat{s}");
    let repo = repo_with(
        &manifest(&az_id, &name, "1.0.0", &["windows-x64"]),
        &head,
        Some(&pat),
    );
    let repo_path = format!("/contoso/Studio/_apis/git/repositories/{az_id}/");
    set_repo(&format!("azure/contoso/Studio/{az_id}"), repo);
    // Liên kết có từ khi Azure DevOps còn bật (máy chủ kiểm thử bật).
    let (link, _) = linked_app(
        &c,
        &format!("https://dev.azure.com/contoso/Studio/_git/{az_id}"),
        &name,
        &pat,
        &[("windows-x64", windows_package())],
    )
    .await;

    // Máy chủ khởi động lại với Azure DevOps tắt.
    let mut vars = SERVER_VARS.get().cloned().unwrap();
    vars.insert("FECO_REPO_AZURE_DEVOPS".into(), "false".into());
    let off = AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap();
    let title = format!("{az_id}: tạm dừng theo dõi repo Azure DevOps");
    let before = requests_to(&repo_path);
    make_due(&off, link).await;
    {
        let _one_round = POLL.lock().await;
        assert!(feco_server::repo_link::check_now(&off, link).await.unwrap());
        // Liên kết đã dừng: lần hỏi sau không làm gì, không báo thêm.
        make_due(&off, link).await;
        assert!(feco_server::repo_link::check_now(&off, link).await.unwrap());
    }
    let (state, _, _, error, _) = link_row(&st, link).await;
    assert_eq!(state, "paused");
    assert_eq!(
        error.as_deref(),
        Some("Tạm chưa nhận repo Azure DevOps; dùng repo GitHub hoặc GitLab.")
    );
    assert_eq!(notes_titled(&st, me, &title).await, 1);
    assert_eq!(requests_to(&repo_path), before, "không gọi Azure DevOps");

    // "Tiếp tục theo dõi" bị từ chối.
    let m = feco_server::developer::membership(&off.db, me)
        .await
        .unwrap()
        .unwrap();
    let app = feco_server::developer::app(&off.db, &m, &az_id)
        .await
        .unwrap();
    let err = feco_server::repo_link::manage(&off, &m, &app, "resume", "", "", "")
        .await
        .expect_err("tiếp tục theo dõi bị từ chối");
    match err {
        feco_server::developer::DevError::Problem(p) => {
            assert_eq!((p.status.as_u16(), p.code), (409, "repo_provider_disabled"))
        }
        e => panic!("{e:?}"),
    }
    assert_eq!(link_row(&st, link).await.0, "paused");
}

// ---------- Nhóm 6: người duyệt phát hành ----------

/// Tài khoản quản trị có đúng các vai trò `roles` (không thuộc tài khoản nhà phát triển nào).
async fn staff(prefix: &str, roles: &[feco_server::admin::Role]) -> (reqwest::Client, String) {
    let _one_at_a_time = SIGNUP.lock().await;
    let (c, email) = sign_up(prefix, "Quản trị").await;
    verify_email(&c, &email).await;
    let st = local_state();
    feco_server::admin::set_member(&st, "khoi-tao", &email, roles)
        .await
        .unwrap();
    st.db.close().await;
    (c, email)
}

async fn alerts_for(st: &AppState, kind: &str, version: uuid::Uuid) -> Vec<(String, Value)> {
    sqlx::query_as(
        "SELECT message, details FROM admin_alerts WHERE kind = $1 AND details->>'version_id' = $2",
    )
    .bind(kind)
    .bind(version.to_string())
    .fetch_all(&st.db)
    .await
    .unwrap()
}

async fn update_version(app_id: &str, device: &str) -> String {
    let body: Value = reqwest::Client::new()
        .get(format!(
            "{BASE}/v1/catalog/{app_id}/update?platform=windows-x64&device={device}"
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["version"].as_str().unwrap_or_default().to_owned()
}

async fn status_of(st: &AppState, version: uuid::Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM app_versions WHERE id = $1")
        .bind(version)
        .fetch_one(&st.db)
        .await
        .unwrap()
}

/// Chạy hàng đợi ký kho phân phối tới khi hết việc (máy chủ kiểm thử không chạy bộ xử lý nền).
/// Test khác đang giữ hàng đợi (`busy`) thì đợi nó ký xong, kể cả việc của test này.
async fn sign_queue(st: &AppState) {
    for _ in 0..300 {
        let round = feco_server::tuf_queue::process(st).await.unwrap();
        assert_eq!((round.failed, round.retried), (0, 0), "{round:?}");
        if round.done == 0 && !round.busy {
            return;
        }
        if round.busy {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    panic!("hàng đợi ký không xong sau 30 giây");
}

/// Bấm nút Phát hành của một dòng trong hàng "Chờ phát hành".
async fn release_from_queue(c: &reqwest::Client, version: uuid::Uuid) -> (u16, String) {
    let page = get(c, "/admin/reviews").await;
    let form = parse_form_where(
        &page,
        &format!("form.release[action=\"/admin/reviews/{version}/release\"]"),
    );
    let res = c
        .post(format!("{BASE}{}", form.action))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .extend_pairs(form.fields.iter().map(|(k, v)| (k.as_str(), v.as_str())))
                .finish(),
        )
        .send()
        .await
        .unwrap();
    (res.status().as_u16(), res.text().await.unwrap())
}

/// Task 6.1–6.3: thông báo cho người duyệt, hàng "Chờ phát hành", phát hành bởi người duyệt,
/// nhà phát triển và vai trò khác không phát hành được.
#[tokio::test]
async fn reviewers_release_from_the_queue() {
    use feco_server::admin::Role;
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let fake = FAKE.get().unwrap().clone();
    let s = stamp();
    let (c, email) = developer("repo-pub", &format!("Pub {s}")).await;
    let app_id = format!("soundlab-pub-{s}");
    let name = format!("SoundLab {s}");
    let key = format!("github/acme/{app_id}");
    let h0 = commit_hash(0x20_0000 + (s % 0xffff) as u32);
    let mut repo = repo_with(
        &manifest(&app_id, &name, "1.2.0", &["windows-x64"]),
        &h0,
        None,
    );
    repo.archives.insert(h0.clone(), clean_source(&h0));
    set_repo(&key, repo);
    let (link, _) = linked_app(
        &c,
        &format!("https://github.com/acme/{app_id}"),
        &name,
        "",
        &[("windows-x64", windows_package())],
    )
    .await;
    let asset = |v: &str| format!("{app_id}-{v}-windows-x64.zip");
    let (reviewer, reviewer_email) = staff("pub-reviewer", &[Role::Reviewer]).await;

    // --- Bản đầu (nộp tay qua hộp thoại) luôn cần duyệt tay.
    let v120 = version_id(&st, &app_id, "1.2.0").await;
    feco_server::review::process_due(&st).await.unwrap();
    let manual = alerts_for(&st, "manual_review", v120).await;
    assert_eq!(manual.len(), 1, "{manual:?} {}", status_of(&st, v120).await);
    assert_eq!(manual[0].0, format!("{name} 1.2.0 cần duyệt tay"));
    assert_eq!(manual[0].1["source"], "nộp tay");
    feco_server::review::approve(&st, v120, &reviewer_email, "Bản đầu đạt yêu cầu")
        .await
        .unwrap();
    assert!(alerts_for(&st, "ready_to_release", v120).await.is_empty());
    let (status, _) = release_from_queue(&reviewer, v120).await;
    assert_eq!(status, 200);
    sign_queue(&st).await;
    assert_eq!(status_of(&st, v120).await, "released");

    // --- "Bản mới qua kiểm tra": release v1.3.0 được tự duyệt, người duyệt nhận "chờ phát hành".
    let h1 = commit_hash(0x21_3000 + (s % 0xffff) as u32);
    add_github_release(
        &key,
        &fake,
        "v1.3.0",
        &h1,
        &manifest(&app_id, &name, "1.3.0", &["windows-x64"]),
        &[(&asset("1.3.0"), windows_package())],
    );
    make_due(&st, link).await;
    poll(&st).await;
    let v130 = version_id(&st, &app_id, "1.3.0").await;
    feco_server::review::process_due(&st).await.unwrap();
    assert_eq!(status_of(&st, v130).await, "approved");
    let ready = alerts_for(&st, "ready_to_release", v130).await;
    assert_eq!(ready.len(), 1, "{ready:?}");
    assert_eq!(ready[0].0, format!("{name} 1.3.0 chờ phát hành"));
    assert!(ready[0].1["link"]
        .as_str()
        .unwrap()
        .ends_with("/admin/reviews"));
    assert_eq!(
        ready[0].1["source"],
        format!("release v1.3.0 (commit {})", &h1[..7])
    );
    assert!(alerts_for(&st, "manual_review", v130).await.is_empty());

    // Hàng "Chờ phát hành" hiện app, phiên bản, nhà phát triển, nguồn, kiểm tra và báo cáo quét.
    let page = get(&reviewer, "/admin/reviews").await;
    let row = format!("#ready-queue .ready-item[data-app=\"{app_id}\"][data-version=\"1.3.0\"]");
    let text = text_of(&page, &row);
    assert!(text.contains(&format!("Pub {s}")), "{text}");
    assert_eq!(text_of(&page, &format!("{row} .rq-release")), "v1.3.0");
    assert_eq!(text_of(&page, &format!("{row} .rq-commit")), &h1[..7]);
    assert_eq!(text_of(&page, &format!("{row} .rq-branch")), "releases");
    assert!(text.contains("1 gói đã kiểm tra"), "{text}");
    assert!(
        select_text(&page, &format!("{row} details.source-report")).is_some(),
        "đường dẫn tới báo cáo quét"
    );
    save_for_axe("admin-ready.html", &page).await;

    // --- "Nhà phát triển gọi API phát hành": 403 `release_by_admin`, cả tạm dừng.
    let dev_page = get(&c, &format!("/developer/apps/{app_id}")).await;
    assert!(
        dev_page.contains("chờ V-Eco phát hành"),
        "phiên bản đã duyệt chờ phát hành"
    );
    assert!(!dev_page.contains("name=\"percent\"") && !dev_page.contains("name=\"channel\""));
    let csrf = csrf_of(&dev_page);
    for action in ["release", "pause"] {
        let (status, body) = post(
            &c,
            &format!("/developer/versions/{v130}/{action}"),
            &csrf,
            &[],
        )
        .await;
        assert_eq!(status, 403, "{action}: {body}");
        assert!(body.contains("quản trị V-Eco"), "{body}");
    }
    assert_eq!(status_of(&st, v130).await, "approved");

    // --- "Vai trò Hỗ trợ": không thấy nút, gọi trực tiếp bị 403.
    let (support, _) = staff("pub-support", &[Role::Support]).await;
    let support_page = get(&support, "/admin").await;
    assert!(!support_page.contains("/release\""));
    let support_csrf = csrf_of(&get(&support, "/preferences").await);
    let (status, _) = post(
        &support,
        &format!("/admin/reviews/{v130}/release"),
        &support_csrf,
        &[],
    )
    .await;
    assert_eq!(status, 403);
    assert_eq!(status_of(&st, v130).await, "approved");

    // --- "Tự phát hành app của mình": người duyệt là thành viên tài khoản nhà phát triển.
    feco_server::admin::set_member(&st, "khoi-tao", &email, &[Role::Reviewer])
        .await
        .unwrap();
    let (status, body) = release_from_queue(&c, v130).await;
    assert_eq!(status, 403, "{body}");
    assert!(body.contains("người duyệt khác"), "{body}");
    assert_eq!(status_of(&st, v130).await, "approved");

    // --- "Phát hành từ hàng chờ".
    let devices: Vec<String> = (0..20).map(|i| format!("thiet-bi-{s}-{i:02}")).collect();
    for d in &devices {
        assert_eq!(update_version(&app_id, d).await, "1.2.0");
    }
    let (status, page) = release_from_queue(&reviewer, v130).await;
    assert_eq!(status, 200, "{page}");
    assert!(
        !page.contains(&format!("/admin/reviews/{v130}/release\"")),
        "không bấm Phát hành lần hai khi đang ký"
    );
    sign_queue(&st).await;
    assert_eq!(status_of(&st, v130).await, "released");
    let page = get(&reviewer, "/admin/reviews").await;
    assert!(
        select_text(&page, &row).is_none(),
        "1.3.0 rời khỏi hàng chờ"
    );
    let audit: Vec<(String, Value)> = sqlx::query_as(
        "SELECT actor_id, details FROM audit_log WHERE action = 'release' AND actor_type = 'admin' AND target = $1",
    )
    .bind(&app_id)
    .fetch_all(&st.db)
    .await
    .unwrap();
    assert!(
        audit
            .iter()
            .any(|(actor, d)| actor == &reviewer_email && d["version"] == "1.3.0"),
        "{audit:?}"
    );
    let mail = wait_mail(&email, &format!("{name} 1.3.0 đã được phát hành")).await;
    assert!(mail.contains("1.3.0"));
    for d in &devices {
        assert_eq!(update_version(&app_id, d).await, "1.3.0", "thiết bị {d}");
    }
    let store = get(&browser(), &format!("/store/{app_id}")).await;
    assert!(store.contains("1.3.0"), "Store hiện 1.3.0");

    // --- "Bản mới cần duyệt tay": 1.4.0 thêm scope `phone`.
    let h2 = commit_hash(0x21_4000 + (s % 0xffff) as u32);
    let with_phone = manifest(&app_id, &name, "1.4.0", &["windows-x64"])
        + "\n[scopes.phone]\npurpose = \"Gửi mã xác nhận\"\n";
    add_github_release(
        &key,
        &fake,
        "v1.4.0",
        &h2,
        &with_phone,
        &[(&asset("1.4.0"), windows_package())],
    );
    make_due(&st, link).await;
    poll(&st).await;
    let v140 = version_id(&st, &app_id, "1.4.0").await;
    feco_server::review::process_due(&st).await.unwrap();
    let manual = alerts_for(&st, "manual_review", v140).await;
    assert_eq!(manual.len(), 1, "{manual:?}");
    assert_eq!(manual[0].0, format!("{name} 1.4.0 cần duyệt tay"));
    feco_server::review::approve(&st, v140, &reviewer_email, "Cần số điện thoại để gửi mã")
        .await
        .unwrap();
    assert!(
        alerts_for(&st, "ready_to_release", v140).await.is_empty(),
        "không có thông báo thứ hai"
    );
    let page = get(&reviewer, "/admin/reviews").await;
    assert!(
        select_text(
            &page,
            &format!("#ready-queue .ready-item[data-app=\"{app_id}\"][data-version=\"1.4.0\"]")
        )
        .is_some(),
        "1.4.0 ở hàng Chờ phát hành"
    );
}

// ---------- Nhóm 7: quay lại phiên bản trước ----------

async fn update_json(app_id: &str, installed: Option<&str>) -> Value {
    let mut url =
        format!("{BASE}/v1/catalog/{app_id}/update?platform=windows-x64&device=thiet-bi-quay-lai");
    if let Some(i) = installed {
        url.push_str(&format!("&installed={i}"));
    }
    reqwest::Client::new()
        .get(url)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

async fn statuses(st: &AppState, app_id: &str) -> HashMap<String, String> {
    versions_of(st, app_id)
        .await
        .into_iter()
        .map(|(v, s, _)| (v, s))
        .collect()
}

/// Gửi biểu mẫu quay lại `form_id` trên trang app quản trị, rồi xác nhận trong hộp xác nhận.
/// Trả về trang hộp xác nhận và trang sau khi xác nhận.
async fn roll_back(
    c: &reqwest::Client,
    app_id: &str,
    form_id: &str,
    extra: &[(&str, &str)],
) -> (String, (u16, String)) {
    let page = get(c, &format!("/admin/apps/{app_id}")).await;
    let form = parse_form_where(&page, &format!("#{form_id}"));
    let confirm_page = submit(c, &form, extra).await;
    let form = parse_form_where(&confirm_page, "#rollback-confirm-form");
    let res = c
        .post(format!("{BASE}{}", form.action))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .extend_pairs(form.fields.iter().map(|(k, v)| (k.as_str(), v.as_str())))
                .finish(),
        )
        .send()
        .await
        .unwrap();
    (
        confirm_page,
        (res.status().as_u16(), res.text().await.unwrap()),
    )
}

/// Task 7.2–7.4: quay lại bản trước, quay lại một phiên bản cụ thể, không chọn được bản đã thu
/// hồi, bản mới sau khi quay lại, và `rollback` trong `/v1/catalog/{id}/update`.
#[tokio::test]
async fn reviewers_roll_back_versions() {
    use feco_server::admin::Role;
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let fake = FAKE.get().unwrap().clone();
    let s = stamp();
    let (c, email) = developer("repo-back", &format!("Back {s}")).await;
    let me = subject_of(&email).await;
    let app_id = format!("soundlab-back-{s}");
    let name = format!("SoundLab {s}");
    let key = format!("github/acme/{app_id}");
    let h0 = commit_hash(0x30_0000 + (s % 0xffff) as u32);
    let mut repo = repo_with(
        &manifest(&app_id, &name, "1.0.0", &["windows-x64"]),
        &h0,
        None,
    );
    repo.archives.insert(h0.clone(), clean_source(&h0));
    set_repo(&key, repo);
    let (link, _) = linked_app(
        &c,
        &format!("https://github.com/acme/{app_id}"),
        &name,
        "",
        &[("windows-x64", windows_package())],
    )
    .await;
    let (reviewer, reviewer_email) = staff("back-reviewer", &[Role::Reviewer]).await;
    let v100 = version_id(&st, &app_id, "1.0.0").await;
    feco_server::review::process_due(&st).await.unwrap();
    feco_server::review::approve(&st, v100, &reviewer_email, "Đạt")
        .await
        .unwrap();
    assert_eq!(release_from_queue(&reviewer, v100).await.0, 200);
    sign_queue(&st).await;
    // 1.1.0, 1.2.0, 1.3.0 từ release, tự duyệt, người duyệt phát hành.
    let commit = std::cell::Cell::new(0x31_0000 + (s % 0xffff) as u32);
    let publish = |version: &'static str| {
        commit.set(commit.get() + 1);
        let h = commit_hash(commit.get());
        add_github_release(
            &key,
            &fake,
            &format!("v{version}"),
            &h,
            &manifest(&app_id, &name, version, &["windows-x64"]),
            &[(
                &format!("{app_id}-{version}-windows-x64.zip"),
                windows_package(),
            )],
        );
    };
    for version in ["1.1.0", "1.2.0", "1.3.0"] {
        publish(version);
        make_due(&st, link).await;
        poll(&st).await;
        let id = version_id(&st, &app_id, version).await;
        feco_server::review::process_due(&st).await.unwrap();
        assert_eq!(release_from_queue(&reviewer, id).await.0, 200, "{version}");
        sign_queue(&st).await;
    }
    assert_eq!(update_json(&app_id, None).await["version"], "1.3.0");

    // Không ai ngoài người duyệt quay lại được; người duyệt là thành viên của nhà phát triển cũng không.
    let (support, _) = staff("back-support", &[Role::Support]).await;
    let support_csrf = csrf_of(&get(&support, "/preferences").await);
    let rollback_path = format!("/admin/apps/{app_id}/rollback");
    let fields = [("target", "1.1.0"), ("reason", "thử"), ("confirm", "1")];
    assert_eq!(
        post(&support, &rollback_path, &support_csrf, &fields)
            .await
            .0,
        403
    );
    assert_eq!(
        post(
            &c,
            &rollback_path,
            &csrf_of(&get(&c, "/preferences").await),
            &fields
        )
        .await
        .0,
        403
    );
    feco_server::admin::set_member(&st, "khoi-tao", &email, &[Role::Reviewer])
        .await
        .unwrap();
    let (status, body) = post(
        &c,
        &rollback_path,
        &csrf_of(&get(&c, "/preferences").await),
        &fields,
    )
    .await;
    assert_eq!(status, 403, "{body}");
    assert!(body.contains("người duyệt khác"), "{body}");
    // Thiếu lý do thì không quay lại.
    let csrf = csrf_of(&get(&reviewer, "/preferences").await);
    let (status, _) = post(
        &reviewer,
        &rollback_path,
        &csrf,
        &[("target", "1.1.0"), ("confirm", "1")],
    )
    .await;
    assert_eq!(status, 422);
    assert_eq!(statuses(&st, &app_id).await["1.3.0"], "released");

    // --- "Quay lại một phiên bản cụ thể": 1.1.0. Hộp xác nhận nêu các bản sẽ bị rút.
    let page = get(&reviewer, &format!("/admin/apps/{app_id}")).await;
    assert_eq!(text_of(&page, "#app-current"), "1.3.0");
    let options: Vec<String> = Html::parse_document(&page)
        .select(&Selector::parse("#rollback-target option").unwrap())
        .map(|o| o.value().attr("value").unwrap().to_owned())
        .collect();
    assert_eq!(options, ["1.2.0", "1.1.0", "1.0.0"]);
    save_for_axe("admin-app.html", &page).await;
    let (confirm, (status, page)) = roll_back(
        &reviewer,
        &app_id,
        "rollback-to",
        &[
            ("target", "1.1.0"),
            ("reason", "1.2.0 và 1.3.0 mất dữ liệu"),
        ],
    )
    .await;
    assert_eq!(text_of(&confirm, "#rollback-withdrawn"), "1.3.0, 1.2.0");
    save_for_axe("admin-rollback-confirm.html", &confirm).await;
    assert_eq!(status, 200, "{page}");
    let now = statuses(&st, &app_id).await;
    assert_eq!(
        (
            now["1.1.0"].as_str(),
            now["1.2.0"].as_str(),
            now["1.3.0"].as_str()
        ),
        ("released", "withdrawn", "withdrawn")
    );
    assert_eq!(text_of(&page, "#app-current"), "1.1.0");
    assert_eq!(update_json(&app_id, None).await["version"], "1.1.0");
    let detail: Value = reqwest::get(format!("{BASE}/v1/catalog/{app_id}"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(detail["latest_version"], "1.1.0", "Store hiện 1.1.0");
    assert!(
        !detail["versions"].to_string().contains("1.3.0"),
        "bản đã rút ẩn khỏi Store: {detail}"
    );

    // --- 7.4: launcher đang cài bản đã rút thì được báo hạ phiên bản; bản thường thì không.
    let up = update_json(&app_id, Some("1.3.0")).await;
    assert_eq!(
        (up["version"].as_str(), up["rollback"].as_bool()),
        (Some("1.1.0"), Some(true))
    );
    let up = update_json(&app_id, Some("1.1.0")).await;
    assert!(up.get("rollback").is_none(), "{up}");
    let up = update_json(&app_id, Some("1.0.0")).await;
    assert!(up.get("rollback").is_none(), "{up}");

    // --- 7.3 "Bản mới sau khi quay lại": release 1.3.0 lần nữa không tạo phiên bản.
    commit.set(commit.get() + 1);
    let again = commit_hash(commit.get());
    add_github_release(
        &key,
        &fake,
        "1.3.0",
        &again,
        &manifest(&app_id, &name, "1.3.0", &["windows-x64"]),
        &[(
            &format!("{app_id}-1.3.0-windows-x64.zip"),
            windows_package(),
        )],
    );
    let count = versions_of(&st, &app_id).await.len();
    make_due(&st, link).await;
    poll(&st).await;
    assert_eq!(versions_of(&st, &app_id).await.len(), count);
    let notes = note_bodies(&st, me, "release 1.3.0 không tạo được phiên bản").await;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains("phiên bản phải lớn hơn 1.3.0"),
        "{notes:?}"
    );
    // Bản đã rút không phát hành lại được.
    let v130 = version_id(&st, &app_id, "1.3.0").await;
    assert!(feco_server::developer::release(&st, v130, &reviewer_email)
        .await
        .is_err());

    // --- "Quay lại bản trước": 1.4.0 phát hành rồi lỗi khi mở.
    publish("1.4.0");
    make_due(&st, link).await;
    poll(&st).await;
    let v140 = version_id(&st, &app_id, "1.4.0").await;
    feco_server::review::process_due(&st).await.unwrap();
    assert_eq!(release_from_queue(&reviewer, v140).await.0, 200);
    sign_queue(&st).await;
    assert_eq!(update_json(&app_id, None).await["version"], "1.4.0");
    let (confirm, (status, page)) = roll_back(
        &reviewer,
        &app_id,
        "rollback-previous",
        &[("reason", "1.4.0 lỗi khi mở")],
    )
    .await;
    assert!(
        confirm.contains("1.1.0"),
        "bản trước của 1.4.0 là 1.1.0 (1.2.0, 1.3.0 đã rút)"
    );
    assert_eq!(text_of(&confirm, "#rollback-withdrawn"), "1.4.0");
    assert_eq!(status, 200, "{page}");
    assert_eq!(statuses(&st, &app_id).await["1.4.0"], "withdrawn");
    assert_eq!(update_json(&app_id, None).await["version"], "1.1.0");
    let mail = wait_mail(&email, &format!("{name}: quay về 1.1.0")).await;
    assert!(mail.contains("1.4.0 lỗi khi mở"), "{mail}");
    let audit: Vec<Value> = sqlx::query_scalar(
        "SELECT details FROM audit_log WHERE action = 'rollback' AND actor_id = $1 AND target = $2
         ORDER BY id",
    )
    .bind(&reviewer_email)
    .bind(&app_id)
    .fetch_all(&st.db)
    .await
    .unwrap();
    assert_eq!(audit.len(), 2, "{audit:?}");
    assert_eq!(
        (
            audit[1]["from"].as_str(),
            audit[1]["to"].as_str(),
            audit[1]["reason"].as_str()
        ),
        (Some("1.4.0"), Some("1.1.0"), Some("1.4.0 lỗi khi mở"))
    );

    // --- "Không chọn được bản đã thu hồi": 1.0.0 bị thu hồi khẩn cấp.
    feco_server::review::revoke(&st, &app_id, Some("1.0.0"), "e2e", "Lỗi bảo mật")
        .await
        .unwrap();
    let page = get(&reviewer, &format!("/admin/apps/{app_id}")).await;
    assert!(select_text(&page, "#rollback-target").is_none(), "{page}");
    assert!(select_text(&page, "#rollback-none").is_some());
    let (status, _) = post(
        &reviewer,
        &rollback_path,
        &csrf,
        &[("target", "1.0.0"), ("reason", "thử")],
    )
    .await;
    assert_eq!(status, 422);
}

// ---------- Nhóm 8: quản lý liên kết ----------

/// Thành viên `role` của tài khoản nhà phát triển sở hữu `app_id` (ghi thẳng vào CSDL: tài
/// khoản cá nhân không mời được thành viên).
async fn member_of(app_id: &str, role: &str) -> reqwest::Client {
    let _one_at_a_time = SIGNUP.lock().await;
    let (c, email) = sign_up(&format!("repo-{role}"), "Thành viên").await;
    let subject = subject_of(&email).await;
    let st = local_state();
    feco_server::roles::set_role(
        &st.db,
        subject,
        &email,
        feco_server::roles::PlatformRole::Developer,
        &[],
        &feco_server::roles::ChangedBy {
            subject: None,
            name: "e2e".into(),
        },
        "Kiểm thử E2E",
    )
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO developer_members (account_id, email, role, status, subject, joined_at)
         SELECT account_id, $2, $3, 'active', $4, now() FROM developer_apps WHERE app_id = $1",
    )
    .bind(app_id)
    .bind(&email)
    .bind(role)
    .bind(subject)
    .execute(&st.db)
    .await
    .unwrap();
    st.db.close().await;
    verify_email(&c, &email).await;
    enable_totp(&c).await;
    c
}

/// Task 8.1: mục "Repo" trên trang app. Phát triển viên chỉ xem; Chủ sở hữu sửa nhánh, mẫu,
/// token, tạm dừng, tiếp tục, tạo lại khóa webhook; khóa mới chỉ hiện một lần.
#[tokio::test]
async fn repo_section_owner_edits_developer_reads() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let s = stamp();
    let (c, _) = developer("repo-own", &format!("Own {s}")).await;
    let app_id = format!("soundlab-own-{s}");
    let name = format!("SoundLab {s}");
    let key = format!("github/acme/{app_id}");
    let h0 = commit_hash(0x40_0000 + (s % 0xffff) as u32);
    set_repo(
        &key,
        repo_with(
            &manifest(&app_id, &name, "1.0.0", &["windows-x64"]),
            &h0,
            None,
        ),
    );
    let (link, first_secret) = linked_app(
        &c,
        &format!("https://github.com/acme/{app_id}"),
        &name,
        "",
        &[("windows-x64", windows_package())],
    )
    .await;
    let path = format!("/developer/apps/{app_id}");

    // Trang hiện liên kết, nhánh, mẫu, trạng thái, commit, webhook.
    let page = get(&c, &path).await;
    assert_eq!(text_of(&page, "#repo-branch"), "releases");
    assert_eq!(
        text_of(&page, "#repo-pattern"),
        "{app}-{version}-{platform}.zip"
    );
    assert_eq!(text_of(&page, "#repo-state"), "Đang theo dõi");
    assert!(text_of(&page, "#repo-webhook").ends_with(&format!("/v1/repo-hooks/{link}")));
    assert!(page.contains(&format!("https://github.com/acme/{app_id}")));
    assert!(!page.contains(&first_secret), "khóa webhook không hiện lại");
    save_for_axe("developer-app-repo.html", &page).await;

    // Phát triển viên: thấy thông tin, không có nút sửa; gọi thẳng thì 403.
    let dev = member_of(&app_id, "developer").await;
    let dev_page = get(&dev, &path).await;
    assert_eq!(text_of(&dev_page, "#repo-branch"), "releases");
    for form in [
        "#repo-settings-form",
        "#repo-token-form",
        "#repo-pause-form",
        "#repo-secret-form",
    ] {
        assert!(select_text(&dev_page, form).is_none(), "{form}");
    }
    let dev_csrf = csrf_of(&get(&dev, "/preferences").await);
    for (action, fields) in [
        (
            "repo-settings",
            vec![("branch", "main"), ("asset_pattern", "{version}.zip")],
        ),
        ("repo-token", vec![("token", "ghp_thu")]),
        ("repo-pause", vec![]),
        ("repo-webhook-secret", vec![]),
    ] {
        let (status, _) = post(&dev, &format!("{path}/{action}"), &dev_csrf, &fields).await;
        assert_eq!(status, 403, "{action}");
    }
    assert_eq!(link_row(&st, link).await.0, "active", "không bị tạm dừng");
    assert_eq!(text_of(&get(&c, &path).await, "#repo-branch"), "releases");

    // Chủ sở hữu sửa nhánh và mẫu.
    let csrf = csrf_of(&page);
    let (status, page) = post(
        &c,
        &format!("{path}/repo-settings"),
        &csrf,
        &[
            ("branch", "main"),
            ("asset_pattern", "{app}_{version}_{platform}.zip"),
        ],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(text_of(&page, "#repo-branch"), "main");
    assert_eq!(
        text_of(&page, "#repo-pattern"),
        "{app}_{version}_{platform}.zip"
    );
    // Mẫu sai bị từ chối, giữ giá trị cũ.
    let (status, _) = post(
        &c,
        &format!("{path}/repo-settings"),
        &csrf,
        &[
            ("branch", "main"),
            ("asset_pattern", "khong-co-phien-ban.zip"),
        ],
    )
    .await;
    assert_eq!(status, 422);
    // Token: lưu, rồi xóa.
    let (status, page) = post(
        &c,
        &format!("{path}/repo-token"),
        &csrf,
        &[("token", "ghp_chi_doc_e2e")],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(text_of(&page, "#repo-token"), "Token: đã lưu");
    assert!(!page.contains("ghp_chi_doc_e2e"), "token không hiện lại");
    let (status, page) = post(&c, &format!("{path}/repo-remove-token"), &csrf, &[]).await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(text_of(&page, "#repo-token"), "Token: không có");
    // Tạm dừng, tiếp tục.
    let (_, page) = post(&c, &format!("{path}/repo-pause"), &csrf, &[]).await;
    assert_eq!(text_of(&page, "#repo-state"), "Đã tạm dừng");
    let (_, page) = post(&c, &format!("{path}/repo-resume"), &csrf, &[]).await;
    assert_eq!(text_of(&page, "#repo-state"), "Đang theo dõi");

    // Tạo lại khóa webhook: hiện một lần, khóa cũ hết hiệu lực.
    let (status, page) = post(&c, &format!("{path}/repo-webhook-secret"), &csrf, &[]).await;
    assert_eq!(status, 200, "{page}");
    let secret = text_of(&page, "#secret code");
    assert!(secret.len() >= 32 && secret != first_secret, "{secret}");
    assert!(
        !get(&c, &path).await.contains(&secret),
        "khóa không hiện lần hai"
    );
    let body = br#"{"ref":"refs/heads/main"}"#;
    let old = github_signature(&first_secret, body);
    let new = github_signature(&secret, body);
    assert_eq!(
        send_hook(
            link,
            &[("x-github-event", "push"), ("x-hub-signature-256", &old)],
            body
        )
        .await,
        401
    );
    assert_eq!(
        send_hook(
            link,
            &[("x-github-event", "push"), ("x-hub-signature-256", &new)],
            body
        )
        .await,
        202
    );

    // Không có chỗ đổi URL repo.
    let page = get(&c, &path).await;
    assert!(!page.contains("name=\"repo_url\""));
}

/// Task 9.1: tài liệu nhà phát triển có mục liên kết repo bằng tiếng Việt và tiếng Anh.
#[tokio::test]
async fn developer_docs_explain_repo_links() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let vi = get(&browser(), "/developer/docs").await;
    let repo = text_of(&vi, "#repo");
    for needle in [
        "Contents: Read-only",
        "read_api",
        "Code (Read)",
        "{app}-{version}-{platform}.zip",
        "tương thích ngược",
        "Chờ phát hành",
    ] {
        assert!(repo.contains(needle), "{needle}: {repo}");
    }
    assert!(
        repo.contains("veco"),
        "Azure DevOps dùng Basic với tên veco"
    );
    save_for_axe("developer-docs.html", &vi).await;
    let en: String = reqwest::Client::new()
        .get(format!("{BASE}/developer/docs"))
        .header("accept-language", "en")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let repo = text_of(&en, "#repo");
    assert!(
        repo.contains("backward compatible") && repo.contains("Ready to release"),
        "{repo}"
    );
}

/// Task 10.1: nút "Kiểm tra repo ngay" ở trang app quản trị.
#[tokio::test]
async fn admin_checks_repo_now() {
    use feco_server::admin::Role;
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let fake = FAKE.get().unwrap().clone();
    let s = stamp();
    let (c, _) = developer("repo-now", &format!("Now {s}")).await;
    let app_id = format!("soundlab-now-{s}");
    let name = format!("SoundLab {s}");
    let key = format!("github/acme/{app_id}");
    let h0 = commit_hash(0x50_0000 + (s % 0xffff) as u32);
    set_repo(
        &key,
        repo_with(
            &manifest(&app_id, &name, "1.0.0", &["windows-x64"]),
            &h0,
            None,
        ),
    );
    let (link, _) = linked_app(
        &c,
        &format!("https://github.com/acme/{app_id}"),
        &name,
        "",
        &[("windows-x64", windows_package())],
    )
    .await;
    let (reviewer, reviewer_email) = staff("now-reviewer", &[Role::Reviewer]).await;
    let path = format!("/admin/apps/{app_id}");
    let check = format!("{path}/repo-check");

    // Release v1.4.0 mới, lượt hỏi kế tiếp còn 15 phút.
    let h1 = commit_hash(0x51_4000 + (s % 0xffff) as u32);
    add_github_release(
        &key,
        &fake,
        "v1.4.0",
        &h1,
        &manifest(&app_id, &name, "1.4.0", &["windows-x64"]),
        &[(
            &format!("{app_id}-1.4.0-windows-x64.zip"),
            windows_package(),
        )],
    );
    sqlx::query("UPDATE repo_links SET next_check_at = now() + interval '15 minutes', last_hook_at = NULL WHERE id = $1")
        .bind(link)
        .execute(&st.db)
        .await
        .unwrap();
    let page = get(&reviewer, &path).await;
    assert_eq!(text_of(&page, "#admin-repo-branch"), "releases");
    assert_eq!(text_of(&page, "#admin-repo-state"), "Đang theo dõi");
    save_for_axe("admin-app-repo.html", &page).await;

    // --- "Không phải người duyệt": nhà phát triển và Hỗ trợ bị 403.
    let dev_csrf = csrf_of(&get(&c, "/preferences").await);
    assert_eq!(post(&c, &check, &dev_csrf, &[]).await.0, 403);
    let (support, _) = staff("now-support", &[Role::Support]).await;
    let support_csrf = csrf_of(&get(&support, "/preferences").await);
    assert_eq!(post(&support, &check, &support_csrf, &[]).await.0, 403);
    assert!(versions_of(&st, &app_id)
        .await
        .iter()
        .all(|v| v.0 != "1.4.0"));

    // --- "Kiểm tra repo ngay".
    let form = parse_form_where(&page, "#admin-repo-check");
    let page = submit(&reviewer, &form, &[]).await;
    assert!(page.contains("Đã kiểm tra repo."), "{page}");
    assert!(
        versions_of(&st, &app_id)
            .await
            .iter()
            .any(|v| v.0 == "1.4.0"),
        "1.4.0 được tạo ngay"
    );
    assert_eq!(text_of(&page, "#admin-repo-release"), "v1.4.0");
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'repo.check' AND actor_id = $1 AND target = $2",
    )
    .bind(&reviewer_email)
    .bind(&app_id)
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert_eq!(audited, 1);

    // --- "Bấm liên tiếp": lần hai trong 30 giây bị 429, repo không bị hỏi thêm.
    let before = requests_to(&format!("/repos/acme/{app_id}/"));
    let csrf = csrf_of(&get(&reviewer, "/preferences").await);
    let (status, _) = post(&reviewer, &check, &csrf, &[]).await;
    assert_eq!(status, 429);
    assert_eq!(requests_to(&format!("/repos/acme/{app_id}/")), before);

    // Liên kết tạm dừng: không có nút, gọi thẳng bị 409.
    sqlx::query("UPDATE repo_links SET state = 'paused', last_hook_at = NULL WHERE id = $1")
        .bind(link)
        .execute(&st.db)
        .await
        .unwrap();
    let page = get(&reviewer, &path).await;
    assert!(select_text(&page, "#admin-repo-check").is_none());
    assert_eq!(post(&reviewer, &check, &csrf, &[]).await.0, 409);
}

// ---------- GitHub thật (chạy tay) ----------

/// Gọi API GitHub thật bằng token của người chạy kiểm thử.
async fn gh(method: reqwest::Method, url: &str, token: &str, body: Option<Value>) -> Value {
    let url = if url.starts_with("https://") {
        url.to_owned()
    } else {
        format!("https://api.github.com{url}")
    };
    let mut req = reqwest::Client::new()
        .request(method, &url)
        .bearer_auth(token)
        .header("accept", "application/vnd.github+json")
        .header("user-agent", "veco-e2e");
    if let Some(b) = body {
        req = req.json(&b);
    }
    let res = req.send().await.unwrap();
    let status = res.status();
    let v: Value = res.json().await.unwrap_or(Value::Null);
    assert!(status.is_success(), "{url}: {status} {v}");
    v
}

/// Ghi `f-app.toml` lên nhánh; trả commit mới.
async fn gh_put_manifest(repo: &str, branch: &str, token: &str, text: &str) -> String {
    use base64::Engine;
    let path = format!("/repos/{repo}/contents/f-app.toml");
    let res = reqwest::Client::new()
        .get(format!("https://api.github.com{path}?ref={branch}"))
        .bearer_auth(token)
        .header("user-agent", "veco-e2e")
        .send()
        .await
        .unwrap();
    let sha = if res.status().is_success() {
        res.json::<Value>().await.unwrap()["sha"]
            .as_str()
            .map(str::to_owned)
    } else {
        None
    };
    let mut body = json!({
        "message": "f-app.toml: kiểm thử V-Eco",
        "branch": branch,
        "content": base64::engine::general_purpose::STANDARD.encode(text),
    });
    if let Some(sha) = sha {
        body["sha"] = json!(sha);
    }
    let v = gh(reqwest::Method::PUT, &path, token, Some(body)).await;
    v["commit"]["sha"].as_str().unwrap().to_owned()
}

/// Kiểm thử đầu-cuối với GitHub thật, chạy tay (ghi vào repo thử):
/// `FECO_E2E=1 FECO_GITHUB_LIVE_REPO=owner/repo FECO_GITHUB_LIVE_TOKEN=... cargo test -p
/// feco-server --test e2e_repo_link github_live_end_to_end -- --ignored --nocapture`.
/// Token cần quyền Contents (đọc, ghi) trên repo đó. Chỉ chạy riêng: khi biến này được đặt, máy
/// chủ trong kiểm thử dùng GitHub thật thay cho máy chủ giả.
#[tokio::test]
#[ignore = "cần mạng, repo GitHub thử và token có quyền ghi"]
async fn github_live_end_to_end() {
    use feco_server::admin::Role;
    let repo = std::env::var("FECO_GITHUB_LIVE_REPO").expect("FECO_GITHUB_LIVE_REPO=owner/repo");
    let token = std::env::var("FECO_GITHUB_LIVE_TOKEN").expect("FECO_GITHUB_LIVE_TOKEN");
    let branch = std::env::var("FECO_GITHUB_LIVE_BRANCH").unwrap_or_else(|_| "main".into());
    assert!(e2e_ready(), "cần FECO_E2E=1");
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let s = stamp();
    let app_id = format!("veco-live-{s}");
    let name = format!("V-Eco Live {s}");

    // Lần chạy trước để lại release và tag v1.1.0: xóa trước khi liên kết, vì release có sẵn
    // lúc liên kết được coi là đã xử lý.
    let http = reqwest::Client::new();
    let old = http
        .get(format!(
            "https://api.github.com/repos/{repo}/releases/tags/v1.1.0"
        ))
        .bearer_auth(&token)
        .header("user-agent", "veco-e2e")
        .send()
        .await
        .unwrap();
    if old.status().is_success() {
        let id = old.json::<Value>().await.unwrap()["id"].as_u64().unwrap();
        for url in [
            format!("https://api.github.com/repos/{repo}/releases/{id}"),
            format!("https://api.github.com/repos/{repo}/git/refs/tags/v1.1.0"),
        ] {
            http.delete(url)
                .bearer_auth(&token)
                .header("user-agent", "veco-e2e")
                .send()
                .await
                .unwrap();
        }
    }

    // 1. Repo có f-app.toml 1.0.0 trên nhánh; nộp app kèm liên kết repo (token của nhà phát triển).
    let c0 = gh_put_manifest(
        &repo,
        &branch,
        &token,
        &manifest(&app_id, &name, "1.0.0", &["windows-x64"]),
    )
    .await;
    println!("f-app.toml 1.0.0 tại commit {c0}");
    let (c, _) = developer("gh-live", &format!("Live {s}")).await;
    let csrf = csrf_of(&get(&c, "/developer").await);
    let (status, page) = submit_app(
        &c,
        &csrf,
        &[
            ("repo_url", &format!("https://github.com/{repo}")),
            ("token", &token),
            ("branch", &branch),
            ("asset_pattern", "{app}-{version}-{platform}.zip"),
            ("name", &name),
            ("description", "Ứng dụng thử liên kết repo GitHub thật."),
        ],
        &[("windows-x64", windows_package())],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    let link: uuid::Uuid = sqlx::query_scalar("SELECT id FROM repo_links WHERE app_id = $1")
        .bind(&app_id)
        .fetch_one(&st.db)
        .await
        .unwrap();
    let v100 = version_id(&st, &app_id, "1.0.0").await;
    let (origin, commit, _, _) = source_of(&st, v100).await;
    println!("1.0.0: nguồn {origin}, commit {commit:?}");
    assert_eq!(
        commit.as_deref(),
        Some(c0.as_str()),
        "bản nộp đầu gắn commit đầu nhánh"
    );

    // 2. Release v1.1.0 trên GitHub, kèm gói Windows đúng mẫu tên.
    let c1 = gh_put_manifest(
        &repo,
        &branch,
        &token,
        &manifest(&app_id, &name, "1.1.0", &["windows-x64"]),
    )
    .await;
    let rel = gh(
        reqwest::Method::POST,
        &format!("/repos/{repo}/releases"),
        &token,
        Some(json!({"tag_name": "v1.1.0", "target_commitish": c1, "name": "v1.1.0"})),
    )
    .await;
    let rel_id = rel["id"].as_u64().unwrap();
    let asset = format!("{app_id}-1.1.0-windows-x64.zip");
    let up = reqwest::Client::new()
        .post(format!(
            "https://uploads.github.com/repos/{repo}/releases/{rel_id}/assets?name={asset}"
        ))
        .bearer_auth(&token)
        .header("user-agent", "veco-e2e")
        .header("content-type", "application/zip")
        .body(windows_package())
        .send()
        .await
        .unwrap();
    assert!(up.status().is_success(), "tải tệp release: {}", up.status());
    println!("release v1.1.0 tại commit {c1}, tệp {asset}");

    // 3. Quản trị viên bấm "Kiểm tra repo ngay".
    sqlx::query("UPDATE repo_links SET next_check_at = now() + interval '15 minutes', last_hook_at = NULL WHERE id = $1")
        .bind(link)
        .execute(&st.db)
        .await
        .unwrap();
    let (reviewer, _) = staff("gh-live-reviewer", &[Role::Reviewer]).await;
    let page = get(&reviewer, &format!("/admin/apps/{app_id}")).await;
    let form = parse_form_where(&page, "#admin-repo-check");
    let page = submit(&reviewer, &form, &[]).await;
    assert!(page.contains("Đã kiểm tra repo."), "{page}");
    println!(
        "trang quản trị: release {}, commit {}",
        text_of(&page, "#admin-repo-release"),
        text_of(&page, "#admin-repo-commit")
    );
    let versions = versions_of(&st, &app_id).await;
    println!("phiên bản: {versions:?}");
    assert!(
        versions
            .iter()
            .any(|v| v.0 == "1.1.0" && v.2.as_deref() == Some("v1.1.0")),
        "{versions:?} {:?}",
        sqlx::query_as::<_, (Option<String>, Option<String>)>(
            "SELECT last_error, state FROM repo_links WHERE id = $1"
        )
        .bind(link)
        .fetch_one(&st.db)
        .await
        .unwrap()
    );

    // 4. Quét mã nguồn: tải zip của GitHub tại commit của tag.
    let v110 = version_id(&st, &app_id, "1.1.0").await;
    feco_server::review::process_due(&st).await.unwrap();
    let (origin, commit, status, report) = source_of(&st, v110).await;
    println!("1.1.0: nguồn {origin}, commit {commit:?}, quét {status}");
    assert_eq!(commit.as_deref(), Some(c1.as_str()));
    assert_eq!(status, "scanned", "{report:?}");
}

// ---------- GitLab thật (chạy tay) ----------

/// Gọi API GitLab thật bằng token của người chạy kiểm thử; `None` khi 404 và `missing_ok`.
async fn gl(
    method: reqwest::Method,
    project: &str,
    path: &str,
    token: &str,
    body: Option<Value>,
    missing_ok: bool,
) -> Option<Value> {
    let url = format!(
        "https://gitlab.com/api/v4/projects/{}{path}",
        project.replace('/', "%2F")
    );
    let mut req = reqwest::Client::new()
        .request(method, &url)
        .header("PRIVATE-TOKEN", token);
    if let Some(b) = body {
        req = req.json(&b);
    }
    let res = req.send().await.unwrap();
    let status = res.status();
    if status.as_u16() == 404 && missing_ok {
        return None;
    }
    let v: Value = res.json().await.unwrap_or(Value::Null);
    assert!(status.is_success(), "{url}: {status} {v}");
    Some(v)
}

/// Ghi `f-app.toml` lên nhánh GitLab; trả commit đầu nhánh mới.
async fn gl_put_manifest(project: &str, branch: &str, token: &str, text: &str) -> String {
    let get = reqwest::Method::GET;
    let exists = gl(
        get.clone(),
        project,
        &format!("/repository/files/f-app.toml?ref={branch}"),
        token,
        None,
        true,
    )
    .await
    .is_some();
    let method = if exists {
        reqwest::Method::PUT
    } else {
        reqwest::Method::POST
    };
    let body =
        json!({"branch": branch, "content": text, "commit_message": "f-app.toml: kiểm thử V-Eco"});
    gl(
        method,
        project,
        "/repository/files/f-app.toml",
        token,
        Some(body),
        false,
    )
    .await;
    let b = gl(
        get,
        project,
        &format!("/repository/branches/{branch}"),
        token,
        None,
        false,
    )
    .await
    .unwrap();
    b["commit"]["id"].as_str().unwrap().to_owned()
}

/// Kiểm thử đầu-cuối với GitLab thật (gitlab.com), chạy tay (ghi vào project thử):
/// `FECO_E2E=1 FECO_GITLAB_LIVE_REPO=nhóm/project FECO_GITLAB_LIVE_TOKEN=... cargo test -p
/// feco-server --test e2e_repo_link gitlab_live_end_to_end -- --ignored --nocapture`.
/// Token cần scope `api` để ghi tệp, tải gói và tạo release; máy chủ chỉ dùng nó để đọc.
/// Gói của release nằm trong Generic Package Registry, liên kết release trỏ tới đó.
#[tokio::test]
#[ignore = "cần mạng, project GitLab thử và token scope api"]
async fn gitlab_live_end_to_end() {
    use feco_server::admin::Role;
    let project =
        std::env::var("FECO_GITLAB_LIVE_REPO").expect("FECO_GITLAB_LIVE_REPO=nhóm/project");
    let token = std::env::var("FECO_GITLAB_LIVE_TOKEN").expect("FECO_GITLAB_LIVE_TOKEN");
    let branch = std::env::var("FECO_GITLAB_LIVE_BRANCH").unwrap_or_else(|_| "main".into());
    assert!(e2e_ready(), "cần FECO_E2E=1");
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let s = stamp();
    let app_id = format!("veco-gl-{s}");
    let name = format!("V-Eco GitLab {s}");

    // Lần chạy trước để lại release và tag v1.1.0: xóa trước khi liên kết, vì release có sẵn lúc
    // liên kết được coi là đã xử lý. GitLab trả 403 (không phải 404) khi xóa release không có.
    let del = reqwest::Method::DELETE;
    if gl(
        reqwest::Method::GET,
        &project,
        "/releases/v1.1.0",
        &token,
        None,
        true,
    )
    .await
    .is_some()
    {
        gl(
            del.clone(),
            &project,
            "/releases/v1.1.0",
            &token,
            None,
            false,
        )
        .await;
    }
    gl(del, &project, "/repository/tags/v1.1.0", &token, None, true).await;

    // 1. Project có f-app.toml 1.0.0 trên nhánh; nộp app kèm liên kết repo.
    let c0 = gl_put_manifest(
        &project,
        &branch,
        &token,
        &manifest(&app_id, &name, "1.0.0", &["windows-x64"]),
    )
    .await;
    println!("f-app.toml 1.0.0 tại commit {c0}");
    let (c, _) = developer("gl-live", &format!("GitLab Live {s}")).await;
    let csrf = csrf_of(&get(&c, "/developer").await);
    let (status, page) = submit_app(
        &c,
        &csrf,
        &[
            ("repo_url", &format!("https://gitlab.com/{project}")),
            ("token", &token),
            ("branch", &branch),
            ("asset_pattern", "{app}-{version}-{platform}.zip"),
            ("name", &name),
            ("description", "Ứng dụng thử liên kết repo GitLab thật."),
        ],
        &[("windows-x64", windows_package())],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    let link: uuid::Uuid = sqlx::query_scalar("SELECT id FROM repo_links WHERE app_id = $1")
        .bind(&app_id)
        .fetch_one(&st.db)
        .await
        .unwrap();
    let v100 = version_id(&st, &app_id, "1.0.0").await;
    let (origin, commit, _, _) = source_of(&st, v100).await;
    println!("1.0.0: nguồn {origin}, commit {commit:?}");
    assert_eq!(
        commit.as_deref(),
        Some(c0.as_str()),
        "bản nộp đầu gắn commit đầu nhánh"
    );

    // 2. Release v1.1.0: gói Windows trong Generic Package Registry, liên kết release trỏ tới.
    let c1 = gl_put_manifest(
        &project,
        &branch,
        &token,
        &manifest(&app_id, &name, "1.1.0", &["windows-x64"]),
    )
    .await;
    let asset = format!("{app_id}-1.1.0-windows-x64.zip");
    let pkg = format!(
        "https://gitlab.com/api/v4/projects/{}/packages/generic/{app_id}/1.1.0/{asset}",
        project.replace('/', "%2F")
    );
    let up = reqwest::Client::new()
        .put(&pkg)
        .header("PRIVATE-TOKEN", &token)
        .body(windows_package())
        .send()
        .await
        .unwrap();
    assert!(up.status().is_success(), "tải gói: {}", up.status());
    let rel = gl(
        reqwest::Method::POST,
        &project,
        "/releases",
        &token,
        Some(json!({
            "tag_name": "v1.1.0",
            "ref": c1,
            "name": "v1.1.0",
            "assets": {"links": [{"name": asset, "url": pkg, "direct_asset_path": format!("/{asset}"), "link_type": "package"}]}
        })),
        false,
    )
    .await
    .unwrap();
    println!(
        "release v1.1.0 tại commit {c1}, tệp {asset}: {}",
        rel["assets"]["links"][0]["direct_asset_url"]
    );

    // 3. Quản trị viên bấm "Kiểm tra repo ngay".
    sqlx::query("UPDATE repo_links SET next_check_at = now() + interval '15 minutes', last_hook_at = NULL WHERE id = $1")
        .bind(link)
        .execute(&st.db)
        .await
        .unwrap();
    let (reviewer, _) = staff("gl-live-reviewer", &[Role::Reviewer]).await;
    let page = get(&reviewer, &format!("/admin/apps/{app_id}")).await;
    let form = parse_form_where(&page, "#admin-repo-check");
    let page = submit(&reviewer, &form, &[]).await;
    assert!(page.contains("Đã kiểm tra repo."), "{page}");
    println!(
        "trang quản trị: release {}, commit {}",
        text_of(&page, "#admin-repo-release"),
        text_of(&page, "#admin-repo-commit")
    );
    let versions = versions_of(&st, &app_id).await;
    println!("phiên bản: {versions:?}");
    assert!(
        versions
            .iter()
            .any(|v| v.0 == "1.1.0" && v.2.as_deref() == Some("v1.1.0")),
        "{versions:?} {:?}",
        sqlx::query_as::<_, (Option<String>, Option<String>)>(
            "SELECT last_error, state FROM repo_links WHERE id = $1"
        )
        .bind(link)
        .fetch_one(&st.db)
        .await
        .unwrap()
    );

    // 4. Quét mã nguồn: tải zip của GitLab tại commit của tag.
    let v110 = version_id(&st, &app_id, "1.1.0").await;
    feco_server::review::process_due(&st).await.unwrap();
    let (origin, commit, status, report) = source_of(&st, v110).await;
    println!("1.1.0: nguồn {origin}, commit {commit:?}, quét {status}");
    assert_eq!(commit.as_deref(), Some(c1.as_str()));
    assert_eq!(status, "scanned", "{report:?}");
}

/// linux-app-packages, scenario "Nộp gói Linux": gói ELF không ký được nhận, qua kiểm tra tự động
/// và vào hàng chờ duyệt.
#[tokio::test]
async fn linux_package_is_submitted() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let s = stamp();
    let app_id = format!("linux-{s}");
    let name = format!("SoundLab Linux {s}");
    let head = commit_hash(0x60_0000 + (s % 0xffff) as u32);
    let mut repo = repo_with(
        &manifest(&app_id, &name, "1.0.0", &["linux-x64"]),
        &head,
        None,
    );
    repo.archives.insert(head.clone(), clean_source(&head));
    set_repo(&format!("github/acme/{app_id}"), repo);
    let (c, _) = developer("linux-dev", &format!("Linux Dev {s}")).await;
    linked_app(
        &c,
        &format!("https://github.com/acme/{app_id}"),
        &name,
        "",
        &[(
            "linux-x64",
            zip_of(&[("bin/soundlab", fixtures::elf(0x3e))]),
        )],
    )
    .await;
    let versions = versions_of(&st, &app_id).await;
    assert_eq!(versions.len(), 1, "{versions:?}");
    assert_eq!(versions[0].1, "pending_review");
    let v = version_id(&st, &app_id, "1.0.0").await;
    let platforms: Vec<String> =
        sqlx::query_scalar("SELECT platform FROM app_packages WHERE version_id = $1")
            .bind(v)
            .fetch_all(&st.db)
            .await
            .unwrap();
    assert_eq!(platforms, ["linux-x64"]);
    feco_server::review::process_due(&st).await.unwrap();
    let (status, checks): (String, Value) =
        sqlx::query_as("SELECT status, checks FROM app_versions WHERE id = $1")
            .bind(v)
            .fetch_one(&st.db)
            .await
            .unwrap();
    assert_eq!(checks["packages"][0]["platform"], "linux-x64", "{checks}");
    assert_eq!(checks["packages"][0]["problems"], json!([]), "{checks}");
    assert_ne!(
        status, "rejected",
        "kiểm tra tự động không từ chối gói Linux: {checks}"
    );
}

/// developer-portal-start: trang bắt đầu của cổng nhà phát triển (scenario "Chưa có app", "Tạo app
/// desktop không nhập địa chỉ chuyển hướng", "App có máy chủ riêng vẫn cần địa chỉ chuyển hướng",
/// "Đã có app").
#[tokio::test]
async fn developer_portal_start() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let s = stamp();
    let (c, _) = developer("start-dev", &format!("Start {s}")).await;
    let page = get(&c, "/developer").await;
    save_for_axe("developer-start.html", &page).await;
    let doc = Html::parse_document(&page);
    let one = |sel: &str| doc.select(&Selector::parse(sel).unwrap()).count();

    // --- "Chưa có app": hai lựa chọn, hướng dẫn, không có trường đăng nhập hiện sẵn, không có v-dev.
    assert_eq!(one("#start #start-repo #submit-app-open"), 1, "{page}");
    assert_eq!(one("#start #start-upload #create-app-open"), 1);
    assert_eq!(
        text_of(&page, "#start-repo-title"),
        "Từ repo Git Khuyên dùng"
    );
    assert_eq!(text_of(&page, "#start-upload-title"), "Tự tải lên");
    assert_eq!(one(r#"#start a[href="/developer/docs"]"#), 1);
    // Biểu mẫu tạo app nằm trong hộp thoại đóng; loại app và địa chỉ chuyển hướng trong phần gập.
    assert_eq!(one("dialog#create-app:not([open]) form#app-form"), 1);
    assert_eq!(
        one("details#signin-settings:not([open]) #redirects:not([required])"),
        1
    );
    assert_eq!(one("#apps, #new-app, #cli-tools, #token-form"), 0);

    // --- "Tạo app desktop không nhập địa chỉ chuyển hướng".
    let app_id = format!("start-{s}");
    let csrf = csrf_of(&page);
    let (status, body) = post(
        &c,
        "/developer/apps",
        &csrf,
        &[
            ("app_id", &app_id),
            ("name", "Start App"),
            ("kind", "desktop"),
            ("redirects", ""),
        ],
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let app_page = get(&c, &format!("/developer/apps/{app_id}")).await;
    assert_eq!(
        text_of(&app_page, "#redirects-form #redirects"),
        "http://127.0.0.1/callback"
    );

    // --- "App có máy chủ riêng vẫn cần địa chỉ chuyển hướng".
    let server_id = format!("start-srv-{s}");
    let (_, body) = post(
        &c,
        "/developer/apps",
        &csrf,
        &[
            ("app_id", &server_id),
            ("name", "Server App"),
            ("kind", "server"),
            ("redirects", ""),
        ],
    )
    .await;
    assert!(
        body.contains("Cần từ 1 đến 10 địa chỉ chuyển hướng."),
        "{body}"
    );
    let st = local_state();
    assert_eq!(app_count(&st, &server_id).await, 0);

    // --- "Đã có app": danh sách trước dòng "App mới"; v-dev trong phần gập.
    let page = get(&c, "/developer").await;
    save_for_axe("developer-apps.html", &page).await;
    let doc = Html::parse_document(&page);
    let one = |sel: &str| doc.select(&Selector::parse(sel).unwrap()).count();
    assert_eq!(one("#start"), 0);
    assert_eq!(
        one(&format!(r#"#apps a[href="/developer/apps/{app_id}"]"#)),
        1
    );
    assert_eq!(one("#new-app #submit-app-open"), 1);
    assert_eq!(one("#new-app #create-app-open"), 1);
    assert!(page.find(r#"id="apps""#).unwrap() < page.find(r#"id="new-app""#).unwrap());
    assert_eq!(text_of(&page, "#new-app-title"), "App mới");
    assert_eq!(one("details#cli-tools:not([open]) form#token-form"), 1);
    assert_eq!(
        text_of(&page, "#cli-tools summary"),
        "Công cụ dòng lệnh (v-dev)"
    );
}
