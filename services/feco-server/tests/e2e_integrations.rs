//! Kiểm thử đầu-cuối đề xuất tích hợp app (thay đổi integration-proposals, tasks.md 5.1).
//!
//! Chỉ chạy khi đặt `FECO_E2E=1`, với Kratos, Hydra, Mailpit và Postgres của môi trường dev (như
//! `e2e_source_scan.rs`). veco-server chạy ngay trong test ở 127.0.0.1:8080; OSV.dev,
//! codeload.github.com và gitlab.com được thay bằng máy chủ giả trên loopback. Worker quét được
//! gọi thẳng (`integrations::process_due`).

use std::{
    collections::HashMap,
    io::Write,
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
    time::{Duration, SystemTime},
};

use feco_config::Config;
use feco_server::{admin::Role, integrations, router, scan, store, AppState};
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::{json, Value};
use uuid::Uuid;

const BASE: &str = "http://127.0.0.1:8080";
const MAILPIT: &str = "http://127.0.0.1:8025";
const APP_CALLBACK: &str = "http://127.0.0.1:9999/cb";
const UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
/// Thư viện mà OSV giả báo lỗ hổng mức HIGH.
const VULN_PKG: (&str, &str) = ("left-pad-e2e", "1.0.0");
const COMMIT: &str = "0a3b8b708cf435f730a77453b8203fbff280d198";
const MIT: &str = "MIT License\n\nPermission is hereby granted, free of charge, to any person";
const GPL: &str = "GNU GENERAL PUBLIC LICENSE\nVersion 3, 29 June 2007\n";

static SERVER_VARS: OnceLock<HashMap<String, String>> = OnceLock::new();
/// `gitlab.com/acme/busy` trả 503 cho tới khi cờ này bật.
static BUSY_UP: AtomicBool = AtomicBool::new(false);

fn token() -> String {
    ["ghp_", "Zq3Lm9Xc2Vb7Nn1Kk5Hh8Gg4Ff6Dd0Ss2Aa9"].concat()
}

fn vulnerable_lock() -> String {
    let (name, version) = VULN_PKG;
    format!(
        "{{\n  \"name\": \"app\",\n  \"lockfileVersion\": 3,\n  \"packages\": {{\n    \"\": {{ \"name\": \"app\", \"version\": \"1.0.0\" }},\n    \"node_modules/{name}\": {{ \"version\": \"{version}\" }}\n  }}\n}}"
    )
}

fn zip_bytes(files: &[(&str, String)]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let o = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, text) in files {
            z.start_file(*name, o).unwrap();
            z.write_all(text.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }
    buf.into_inner()
}

async fn serve(app: axum::Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

/// OSV.dev giả: chỉ [`VULN_PKG`] có lỗ hổng mức HIGH.
async fn fake_osv() -> String {
    use axum::{extract::Path, routing::get, routing::post, Json, Router};
    serve(
        Router::new()
            .route(
                "/v1/querybatch",
                post(|Json(body): Json<Value>| async move {
                    let results: Vec<Value> = body["queries"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|q| {
                            if q["package"]["name"] == VULN_PKG.0 && q["version"] == VULN_PKG.1 {
                                json!({"vulns": [{"id": "GHSA-e2e0-high-0001"}]})
                            } else {
                                json!({})
                            }
                        })
                        .collect();
                    Json(json!({ "results": results }))
                }),
            )
            .route(
                "/v1/vulns/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({"id": id, "summary": "Prototype pollution (giả)", "database_specific": {"severity": "HIGH"}}))
                }),
            ),
    )
    .await
}

/// codeload.github.com giả: `e2e-ok/*` sạch (MIT), `e2e-gpl/*` có `COPYING` GPL-3.0; chủ repo
/// khác trả 404.
async fn fake_codeload() -> String {
    use axum::{extract::Path, http::StatusCode, routing::get, Router};
    serve(Router::new().route(
        "/{owner}/{repo}/zip/{commit}",
        get(
            |Path((owner, repo, commit)): Path<(String, String, String)>| async move {
                let prefix = format!("{repo}-{commit}");
                let files = match owner.as_str() {
                    "e2e-ok" => vec![
                        (format!("{prefix}/LICENSE"), MIT.to_owned()),
                        (
                            format!("{prefix}/src/main.js"),
                            "console.log('xin chào');\n".to_owned(),
                        ),
                    ],
                    "e2e-gpl" => vec![
                        (format!("{prefix}/COPYING"), GPL.to_owned()),
                        (
                            format!("{prefix}/src/main.c"),
                            "int main(void) { return 0; }\n".to_owned(),
                        ),
                    ],
                    _ => return Err(StatusCode::NOT_FOUND),
                };
                let refs: Vec<(&str, String)> =
                    files.iter().map(|(n, t)| (n.as_str(), t.clone())).collect();
                Ok(zip_bytes(&refs))
            },
        ),
    ))
    .await
}

/// gitlab.com giả: `acme/tools/notes` có thư viện lỗ hổng mức HIGH; `acme/busy` lỗi 503 khi
/// chưa bật [`BUSY_UP`]; còn lại 404.
async fn fake_gitlab() -> String {
    use axum::{extract::Path, http::StatusCode, routing::get, Router};
    serve(Router::new().route(
        "/{*path}",
        get(|Path(path): Path<String>| async move {
            let notes = format!("acme/tools/notes/-/archive/{COMMIT}/notes-{COMMIT}.zip");
            let busy = format!("acme/busy/-/archive/{COMMIT}/busy-{COMMIT}.zip");
            let name = if path == notes {
                "notes"
            } else if path == busy {
                if !BUSY_UP.load(Ordering::SeqCst) {
                    return Err(StatusCode::SERVICE_UNAVAILABLE);
                }
                "busy"
            } else {
                return Err(StatusCode::NOT_FOUND);
            };
            let prefix = format!("{name}-{COMMIT}-{COMMIT}");
            Ok(zip_bytes(&[
                (&format!("{prefix}/LICENSE"), MIT.to_owned()),
                (&format!("{prefix}/package-lock.json"), vulnerable_lock()),
            ]))
        }),
    ))
    .await
}

/// CSDL riêng của bộ E2E này (`FECO_E2E_INTEGRATIONS_DATABASE_URL`, mặc định
/// `feco_integrations_e2e` trên Postgres dev); tạo nếu chưa có.
async fn e2e_database() -> String {
    use sqlx::Connection;
    let url = std::env::var("FECO_E2E_INTEGRATIONS_DATABASE_URL").unwrap_or_else(|_| {
        "postgres://feco:feco-dev-only@127.0.0.1:5432/feco_integrations_e2e".to_owned()
    });
    let parsed = url::Url::parse(&url).expect("URL CSDL E2E hợp lệ");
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
                    std::env::temp_dir().join(format!("feco-e2e-int-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&work);
                let clamd = scan::testing::serve_clamd("127.0.0.1:0").await.unwrap();
                let vars: HashMap<String, String> = [
                    ("FECO_ENV", "dev".to_owned()),
                    (
                        "FECO_PACKAGE_DIR",
                        work.join("packages").to_string_lossy().into_owned(),
                    ),
                    ("FECO_CLAMD_ADDR", clamd.to_string()),
                    ("FECO_ADMIN_PASSKEY_OPTIONAL", "true".to_owned()),
                    ("FECO_OSV_URL", fake_osv().await),
                    ("FECO_SOURCE_FETCH_URL", fake_codeload().await),
                    ("FECO_GITLAB_URL", fake_gitlab().await),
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

async fn get_status(c: &reqwest::Client, path: &str) -> (u16, String) {
    let res = c.get(format!("{BASE}{path}")).send().await.unwrap();
    (res.status().as_u16(), res.text().await.unwrap())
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

async fn register_in(user: &reqwest::Client, email: &str, password: &str, name: &str) {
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
    assert!(login(user, email, password).await.contains(email));
}

/// Chờ email tới `to` có tiêu đề chứa `subject`; trả nội dung chữ.
async fn wait_mail(to: &str, subject: &str) -> String {
    let http = reqwest::Client::new();
    for _ in 0..60 {
        let list: Value = http
            .get(format!("{MAILPIT}/api/v1/messages?limit=500"))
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

fn text_of(html: &str, selector: &str) -> String {
    Html::parse_document(html)
        .select(&Selector::parse(selector).unwrap())
        .next()
        .unwrap_or_else(|| panic!("không thấy {selector}:\n{html}"))
        .text()
        .collect::<String>()
        .trim()
        .to_owned()
}

fn attr_of(html: &str, selector: &str, attr: &str) -> String {
    Html::parse_document(html)
        .select(&Selector::parse(selector).unwrap())
        .next()
        .unwrap_or_else(|| panic!("không thấy {selector}:\n{html}"))
        .value()
        .attr(attr)
        .unwrap_or_default()
        .to_owned()
}

fn has(html: &str, selector: &str) -> bool {
    Html::parse_document(html)
        .select(&Selector::parse(selector).unwrap())
        .next()
        .is_some()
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

async fn subject_of(email: &str) -> Uuid {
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

/// Người dùng có vai trò Lập trình viên, email đã xác minh, TOTP; chưa vào tài khoản nhà phát
/// triển nào. Trả trình duyệt, email và token CSRF (lấy ở trang `/developer`).
async fn developer_user(prefix: &str, display: &str) -> (reqwest::Client, String, String) {
    let (email, password) = unique(prefix);
    let c = browser();
    register_in(&c, &email, &password, display).await;
    feco_server::roles::set_role(
        &local_state().db,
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
    verify_email(&c, &email).await;
    enable_totp(&c).await;
    let csrf = csrf_of(&get(&c, "/developer").await);
    (c, email, csrf)
}

/// Nhà phát triển có tài khoản (cá nhân) đã chấp nhận thỏa thuận.
async fn developer_account(prefix: &str, display: &str) -> (reqwest::Client, String, String) {
    let (c, email, _) = developer_user(prefix, display).await;
    let page = get(&c, "/developer").await;
    let form = parse_form_where(&page, "#register-form");
    let page = submit(
        &c,
        &form,
        &[
            ("kind", "individual"),
            ("display_name", display),
            ("accept_agreement", "on"),
        ],
    )
    .await;
    let csrf = csrf_of(&page);
    (c, email, csrf)
}

/// Gửi biểu mẫu đề xuất (multipart). Trả mã HTTP, đường dẫn cuối (sau chuyển hướng) và trang.
async fn propose(
    c: &reqwest::Client,
    path: &str,
    csrf: &str,
    fields: &[(&str, &str)],
    zip: Option<Vec<u8>>,
) -> (u16, String, String) {
    let mut form = reqwest::multipart::Form::new().text("feco_csrf", csrf.to_owned());
    for (k, v) in fields {
        form = form.text(k.to_string(), v.to_string());
    }
    if let Some(bytes) = zip {
        form = form.part(
            "file",
            reqwest::multipart::Part::bytes(bytes).file_name("source.zip"),
        );
    }
    let res = c
        .post(format!("{BASE}{path}"))
        .multipart(form)
        .send()
        .await
        .unwrap();
    let status = res.status().as_u16();
    let url = res.url().path().to_owned();
    (status, url, res.text().await.unwrap())
}

/// Các trường thông tin app của biểu mẫu đề xuất.
fn app_fields<'a>(app_id: &'a str, name: &'a str, license: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
        ("app_id", app_id),
        ("name", name),
        ("summary", "Ghi chú nhanh cho nhóm"),
        ("description", "App ghi chú dùng đăng nhập V-Eco."),
        ("website", ""),
        ("license", license),
        ("kind", "desktop"),
        ("redirects", APP_CALLBACK),
    ]
}

fn id_from(path: &str) -> Uuid {
    path.trim_start_matches("/developer/integrations/")
        .parse()
        .unwrap_or_else(|_| panic!("không phải trang đề xuất: {path}"))
}

/// Mức của từng mục kiểm tra vi phạm trên trang: nhãn → `ok`/`review`/`block`.
fn levels(page: &str) -> HashMap<String, String> {
    let doc = Html::parse_document(page);
    doc.select(&Selector::parse("#int-checks tr[data-level]").unwrap())
        .map(|tr| {
            let label = tr
                .select(&Selector::parse("th").unwrap())
                .next()
                .unwrap()
                .text()
                .collect::<String>()
                .trim()
                .to_owned();
            (label, tr.value().attr("data-level").unwrap().to_owned())
        })
        .collect()
}

fn state_of(page: &str) -> (String, String) {
    (
        attr_of(page, "#integration-facts", "data-status"),
        attr_of(page, "#integration-facts", "data-scan"),
    )
}

async fn scan_all(st: &AppState) -> usize {
    integrations::process_due(st).await.unwrap()
}

#[tokio::test]
async fn integration_proposals_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let st = local_state();
    let s = (stamp() % 1_000_000_000).to_string();
    let (dev, dev_email, csrf) = developer_account("int-dev", &format!("Acme {s}")).await;

    // Developer Portal có liên kết và biểu mẫu.
    assert!(has(&get(&dev, "/developer").await, "#integrations-link"));
    let list = get(&dev, "/developer/integrations").await;
    assert!(has(&list, "#integration-form"), "{list}");

    // --- Scenario "Repo ở máy chủ khác".
    let app_bb = format!("bb-{s}");
    let mut f = app_fields(&app_bb, "Bitbucket app", "MIT");
    f.extend([
        ("source_kind", "git"),
        ("repository", "https://bitbucket.org/acme/notes"),
        ("commit", COMMIT),
    ]);
    let (status, _, page) = propose(&dev, "/developer/integrations", &csrf, &f, None).await;
    assert_eq!(status, 400, "{page}");
    assert!(
        page.contains("Chỉ nhận repo công khai trên github.com hoặc gitlab.com"),
        "{page}"
    );
    assert!(
        has(&page, "#integrations-none"),
        "không tạo đề xuất: {page}"
    );

    // --- Scenario "Gửi bằng repo GitLab" (P1: có thư viện lỗ hổng mức HIGH).
    let app1 = format!("notes-{s}");
    let name1 = format!("Ghi chú {s}");
    let mut f = app_fields(&app1, &name1, "MIT");
    f.extend([
        ("source_kind", "git"),
        ("repository", "https://gitlab.com/acme/tools/notes"),
        ("commit", COMMIT),
    ]);
    let (status, path, page) = propose(&dev, "/developer/integrations", &csrf, &f, None).await;
    assert_eq!(status, 200, "{page}");
    let p1 = id_from(&path);
    assert!(page.contains("Đã gửi đề xuất"), "{page}");
    assert_eq!(state_of(&page), ("submitted".into(), "pending".into()));
    assert_eq!(
        text_of(&page, "#int-source-value"),
        format!("https://gitlab.com/acme/tools/notes @ {}", &COMMIT[..12])
    );

    // P2: zip có token GitHub thật.
    let leak = zip_bytes(&[
        ("LICENSE", MIT.to_owned()),
        (
            "src/config.ts",
            format!("export const token = \"{}\";\n", token()),
        ),
    ]);
    let app2 = format!("notebook-{s}");
    let mut f = app_fields(&app2, "Sổ tay", "MIT");
    f.push(("source_kind", "zip"));
    let (_, path, page) = propose(&dev, "/developer/integrations", &csrf, &f, Some(leak)).await;
    let p2 = id_from(&path);
    assert_eq!(
        text_of(&page, "#int-source-value").split(' ').next(),
        Some("source.zip")
    );

    // P3: repo GitHub khai MIT nhưng có COPYING GPL-3.0.
    let app3 = format!("tool-{s}");
    let name3 = format!("Công cụ {s}");
    let mut f = app_fields(&app3, &name3, "MIT");
    f.extend([
        ("source_kind", "git"),
        ("repository", "https://github.com/e2e-gpl/tool.git"),
        ("commit", COMMIT),
    ]);
    let (_, path, _) = propose(&dev, "/developer/integrations", &csrf, &f, None).await;
    let p3 = id_from(&path);

    // P4: tên dùng thương hiệu V-Eco.
    let clean = zip_bytes(&[
        ("LICENSE", MIT.to_owned()),
        ("src/main.js", "console.log('sạch');\n".to_owned()),
    ]);
    let app4 = format!("vstore-pro-{s}");
    let name4 = format!("V-Store Pro {s}");
    let mut f = app_fields(&app4, &name4, "MIT");
    f.push(("source_kind", "zip"));
    let (_, path, _) = propose(
        &dev,
        "/developer/integrations",
        &csrf,
        &f,
        Some(clean.clone()),
    )
    .await;
    let p4 = id_from(&path);
    // Zip nằm trong nơi lưu tệp riêng tư (Blob khi triển khai), không phải đường dẫn trên đĩa.
    let saved: Option<String> =
        sqlx::query_scalar("SELECT storage_path FROM integration_proposals WHERE id = $1::uuid")
            .bind(p4.to_string())
            .fetch_one(&st.db)
            .await
            .unwrap();
    assert_eq!(saved, Some(format!("integrations/{p4}/source.zip")));

    // P5: máy chủ GitLab tạm lỗi.
    let app5 = format!("busy-{s}");
    let name5 = format!("Bận {s}");
    let mut f = app_fields(&app5, &name5, "MIT");
    f.extend([
        ("source_kind", "git"),
        ("repository", "https://gitlab.com/acme/busy"),
        ("commit", COMMIT),
    ]);
    let (_, path, _) = propose(&dev, "/developer/integrations", &csrf, &f, None).await;
    let p5 = id_from(&path);

    // --- Scenario "Quá 5 đề xuất mở".
    let app6 = format!("sixth-{s}");
    let mut f = app_fields(&app6, "Thứ sáu", "MIT");
    f.push(("source_kind", "zip"));
    let (status, _, page) = propose(
        &dev,
        "/developer/integrations",
        &csrf,
        &f,
        Some(clean.clone()),
    )
    .await;
    assert_eq!(status, 400, "{page}");
    assert!(page.contains("Tài khoản đã có 5 đề xuất đang mở"), "{page}");

    // --- Worker quét.
    assert!(scan_all(&st).await >= 5);
    let page = get(&dev, &format!("/developer/integrations/{p1}")).await;
    assert_eq!(state_of(&page), ("in_review".into(), "scanned".into()));
    let l = levels(&page);
    assert_eq!(l["Lỗ hổng thư viện"], "review", "{page}");
    for ok in ["Bí mật lộ", "Mã đáng ngờ", "Giấy phép", "Mã app", "Tên app"] {
        assert_eq!(l[ok], "ok", "{ok}: {page}");
    }
    assert!(page.contains("vulnerability.osv"), "{page}");

    // Scenario "Token lộ bị chặn": chỉ hiện 4 ký tự đầu.
    let page = get(&dev, &format!("/developer/integrations/{p2}")).await;
    assert_eq!(levels(&page)["Bí mật lộ"], "block", "{page}");
    assert!(
        page.contains("secret.github_token (src/config.ts:1)"),
        "{page}"
    );
    assert!(!page.contains(&token()), "không chép token: {page}");
    assert!(page.contains("ghp_****"), "{page}");

    // Scenario "Giấy phép GPL bị chặn".
    let page = get(&dev, &format!("/developer/integrations/{p3}")).await;
    let lic = levels(&page);
    assert_eq!(lic["Giấy phép"], "block", "{page}");
    assert!(page.contains("GPL-3.0 (COPYING)"), "{page}");

    // Scenario "Giả mạo thương hiệu".
    let page = get(&dev, &format!("/developer/integrations/{p4}")).await;
    assert_eq!(levels(&page)["Tên app"], "block", "{page}");

    // Scenario "Máy chủ GitLab tạm lỗi": vẫn chờ quét, thử lại sau 10 phút.
    let page = get(&dev, &format!("/developer/integrations/{p5}")).await;
    assert_eq!(state_of(&page), ("submitted".into(), "pending".into()));
    let wait: f64 = sqlx::query_scalar(
        "SELECT EXTRACT(EPOCH FROM scan_not_before - now())::float8 FROM integration_proposals WHERE id = $1",
    )
    .bind(p5)
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert!(
        (500.0..=600.0).contains(&wait),
        "thử lại sau ~10 phút: {wait}"
    );
    BUSY_UP.store(true, Ordering::SeqCst);
    sqlx::query("UPDATE integration_proposals SET scan_not_before = now() WHERE id = $1")
        .bind(p5)
        .execute(&st.db)
        .await
        .unwrap();
    scan_all(&st).await;
    let page = get(&dev, &format!("/developer/integrations/{p5}")).await;
    assert_eq!(state_of(&page), ("in_review".into(), "scanned".into()));

    // --- Rút đề xuất; scenario "Repo riêng tư" rồi gửi lại nguồn mới.
    let (_, page) = post(
        &dev,
        &format!("/developer/integrations/{p4}/withdraw"),
        &csrf,
        &[],
    )
    .await;
    assert!(page.contains("Đã rút đề xuất"), "{page}");
    assert_eq!(state_of(&page).0, "withdrawn");
    let app7 = format!("private-{s}");
    let name7 = format!("Riêng tư {s}");
    let mut f = app_fields(&app7, &name7, "MIT");
    f.extend([
        ("source_kind", "git"),
        ("repository", "https://github.com/e2e-private/secret"),
        ("commit", COMMIT),
    ]);
    let (_, path, _) = propose(&dev, "/developer/integrations", &csrf, &f, None).await;
    let p7 = id_from(&path);
    scan_all(&st).await;
    let page = get(&dev, &format!("/developer/integrations/{p7}")).await;
    assert_eq!(state_of(&page).1, "failed", "{page}");
    assert!(
        text_of(&page, "#int-scan-error").contains("repo phải công khai và commit phải tồn tại"),
        "{page}"
    );
    assert!(wait_mail(&dev_email, "Không quét được đề xuất tích hợp")
        .await
        .contains("repo phải công khai"));
    assert!(has(&page, "#resubmit-form"), "{page}");
    let mut f = app_fields(&app7, &name7, "MIT");
    f.extend([
        ("source_kind", "git"),
        ("repository", "https://github.com/e2e-ok/notes"),
        ("commit", COMMIT),
    ]);
    let (_, _, page) = propose(
        &dev,
        &format!("/developer/integrations/{p7}/resubmit"),
        &csrf,
        &f,
        None,
    )
    .await;
    assert!(page.contains("Đã gửi lại đề xuất"), "{page}");
    assert_eq!(state_of(&page), ("submitted".into(), "pending".into()));
    scan_all(&st).await;
    let page = get(&dev, &format!("/developer/integrations/{p7}")).await;
    assert_eq!(state_of(&page), ("in_review".into(), "scanned".into()));
    assert!(levels(&page).values().all(|l| l == "ok"), "{page}");

    // --- Scenario "Viewer không gửi được" (thành viên Chỉ xem của tài khoản).
    let (viewer, viewer_email, viewer_csrf) = developer_user("int-viewer", "Viewer").await;
    let account: Uuid =
        sqlx::query_scalar("SELECT account_id FROM integration_proposals WHERE id = $1")
            .bind(p1)
            .fetch_one(&st.db)
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO developer_members (account_id, email, subject, role, status, joined_at)
         VALUES ($1, $2, $3, 'viewer', 'active', now())",
    )
    .bind(account)
    .bind(&viewer_email)
    .bind(subject_of(&viewer_email).await)
    .execute(&st.db)
    .await
    .unwrap();
    let page = get(&viewer, "/developer/integrations").await;
    assert!(!has(&page, "#integration-form"), "{page}");
    assert!(page.contains(&name1), "viewer xem được: {page}");
    let before: i64 =
        sqlx::query_scalar("SELECT count(*) FROM integration_proposals WHERE account_id = $1")
            .bind(account)
            .fetch_one(&st.db)
            .await
            .unwrap();
    let app8 = format!("viewer-{s}");
    let mut f = app_fields(&app8, "Không được", "MIT");
    f.push(("source_kind", "zip"));
    let (status, _, page) = propose(
        &viewer,
        "/developer/integrations",
        &viewer_csrf,
        &f,
        Some(clean.clone()),
    )
    .await;
    assert_eq!(status, 403, "{page}");
    let after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM integration_proposals WHERE account_id = $1")
            .bind(account)
            .fetch_one(&st.db)
            .await
            .unwrap();
    assert_eq!(before, after);

    // --- Scenario "Tài khoản khác": 404.
    let (other, _, _) = developer_account("int-other", &format!("Khác {s}")).await;
    let (status, _) = get_status(&other, &format!("/developer/integrations/{p1}")).await;
    assert_eq!(status, 404);

    // --- Scenario "Người không có vai trò".
    let (fin_email, fin_password) = unique("int-finance");
    let finance = browser();
    register_in(&finance, &fin_email, &fin_password, "Tài chính").await;
    verify_email(&finance, &fin_email).await;
    feco_server::admin::set_member(&st, "e2e", &fin_email, &[Role::Finance])
        .await
        .unwrap();
    let (status, _) = get_status(&finance, "/admin/integrations").await;
    assert_eq!(status, 403);
    let forbidden: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'admin.forbidden' AND actor_id = $1
           AND target = '/admin/integrations'",
    )
    .bind(&fin_email)
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert_eq!(forbidden, 1);

    // --- Hàng chờ của người duyệt tích hợp.
    let (rev_email, rev_password) = unique("int-reviewer");
    let reviewer = browser();
    register_in(&reviewer, &rev_email, &rev_password, "Người duyệt tích hợp").await;
    verify_email(&reviewer, &rev_email).await;
    feco_server::admin::set_member(&st, "e2e", &rev_email, &[Role::IntegrationReviewer])
        .await
        .unwrap();
    let queue = get(&reviewer, "/admin/integrations").await;
    for id in [p1, p2, p3, p5, p7] {
        assert!(queue.contains(&id.to_string()), "{id}: {queue}");
    }
    assert!(
        !queue.contains(&p4.to_string()),
        "đề xuất đã rút bị ẩn mặc định"
    );
    assert!(get(&reviewer, "/admin/integrations?status=all")
        .await
        .contains(&p4.to_string()));
    let rcsrf = csrf_of(&get(&reviewer, &format!("/admin/integrations/{p2}")).await);

    // Quét lại: đề xuất về "đã gửi, chờ quét", worker quét lại và đưa vào hàng duyệt.
    let (_, page) = post(
        &reviewer,
        &format!("/admin/integrations/{p7}/rescan"),
        &rcsrf,
        &[],
    )
    .await;
    assert_eq!(
        state_of(&page),
        ("submitted".into(), "pending".into()),
        "{page}"
    );
    scan_all(&st).await;
    let page = get(&reviewer, &format!("/admin/integrations/{p7}")).await;
    assert_eq!(
        state_of(&page),
        ("in_review".into(), "scanned".into()),
        "{page}"
    );

    // Scenario "Còn vi phạm chặn".
    let page = get(&reviewer, &format!("/admin/integrations/{p2}")).await;
    assert!(
        has(&page, "#int-blocked") && !has(&page, "#approve-form"),
        "{page}"
    );
    let all_manual = [
        ("manual_content", "on"),
        ("manual_matches", "on"),
        ("manual_privacy", "on"),
        ("manual_branding", "on"),
    ];
    let (status, page) = post(
        &reviewer,
        &format!("/admin/integrations/{p2}/approve"),
        &rcsrf,
        &all_manual,
    )
    .await;
    assert_eq!(status, 400, "{page}");
    assert!(page.contains("Còn vi phạm chặn: secrets"), "{page}");
    assert_eq!(state_of(&page).0, "in_review");

    // Ghi chú nội bộ không hiện cho người đề xuất.
    let (_, page) = post(
        &reviewer,
        &format!("/admin/integrations/{p2}/note"),
        &rcsrf,
        &[("note", "Kiểm tra lại khóa nội bộ XYZ")],
    )
    .await;
    assert!(page.contains("Kiểm tra lại khóa nội bộ XYZ"), "{page}");
    assert!(!get(&dev, &format!("/developer/integrations/{p2}"))
        .await
        .contains("Kiểm tra lại khóa nội bộ XYZ"));

    // Scenario "Yêu cầu sửa rồi gửi lại".
    let (_, page) = post(
        &reviewer,
        &format!("/admin/integrations/{p2}/request_changes"),
        &rcsrf,
        &[("note", "Xóa khóa trong config.ts")],
    )
    .await;
    assert_eq!(state_of(&page).0, "changes_requested", "{page}");
    assert!(wait_mail(&dev_email, "cần sửa")
        .await
        .contains("Xóa khóa trong config.ts"));
    let page = get(&dev, &format!("/developer/integrations/{p2}")).await;
    assert!(
        text_of(&page, "#int-decision-note").contains("Xóa khóa trong config.ts"),
        "{page}"
    );
    assert!(
        !page.contains(&rev_email),
        "người đề xuất không thấy email người duyệt"
    );
    let mut f = app_fields(&app2, "Sổ tay", "MIT");
    f.push(("source_kind", "zip"));
    let (_, _, page) = propose(
        &dev,
        &format!("/developer/integrations/{p2}/resubmit"),
        &csrf,
        &f,
        Some(clean.clone()),
    )
    .await;
    assert_eq!(state_of(&page), ("submitted".into(), "pending".into()));
    let (manual, acked): (Value, Value) = sqlx::query_as(
        "SELECT manual_checks, acknowledged FROM integration_proposals WHERE id = $1",
    )
    .bind(p2)
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert_eq!((manual, acked), (json!([]), json!({})));
    scan_all(&st).await;
    let page = get(&dev, &format!("/developer/integrations/{p2}")).await;
    assert_eq!(levels(&page)["Bí mật lộ"], "ok", "{page}");

    // --- Điều kiện duyệt và scenario "Duyệt tạo app" (P1).
    let page = get(&reviewer, &format!("/admin/integrations/{p1}")).await;
    let ack_field = attr_of(&page, "#int-acks input[type=text]", "name");
    assert!(
        ack_field.starts_with("ack:vulnerability.osv:package-lock.json:"),
        "{ack_field}"
    );
    let (status, page) = post(
        &reviewer,
        &format!("/admin/integrations/{p1}/approve"),
        &rcsrf,
        &all_manual,
    )
    .await;
    assert_eq!(status, 400);
    assert!(
        page.contains("Cần xác nhận kèm lý do cho 1 phát hiện mức high"),
        "{page}"
    );
    let (status, page) = post(
        &reviewer,
        &format!("/admin/integrations/{p1}/approve"),
        &rcsrf,
        &[
            (ack_field.as_str(), "Thư viện chỉ dùng khi dựng"),
            ("manual_content", "on"),
        ],
    )
    .await;
    assert_eq!(status, 400);
    assert!(
        page.contains("Cần đánh dấu đủ bốn mục kiểm tra tay"),
        "{page}"
    );
    let mut fields = all_manual.to_vec();
    fields.push((ack_field.as_str(), "Thư viện chỉ dùng khi dựng"));
    fields.push(("note", "Chào mừng tới V-Eco"));
    let (status, page) = post(
        &reviewer,
        &format!("/admin/integrations/{p1}/approve"),
        &rcsrf,
        &fields,
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("Đã duyệt"), "{page}");
    assert_eq!(state_of(&page).0, "approved");
    assert_eq!(text_of(&page, "#int-created-app"), app1);
    let owner: Uuid = sqlx::query_scalar("SELECT account_id FROM developer_apps WHERE app_id = $1")
        .bind(&app1)
        .fetch_one(&st.db)
        .await
        .unwrap();
    assert_eq!(owner, account);
    let dev_home = get(&dev, "/developer").await;
    assert!(
        dev_home.contains(&format!("/developer/apps/{app1}")),
        "{dev_home}"
    );
    assert!(wait_mail(&dev_email, "Đề xuất tích hợp đã được duyệt")
        .await
        .contains(&app1));
    let approved: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'integration.approve' AND target = $1",
    )
    .bind(p1.to_string())
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert_eq!(approved, 1);

    // --- Từ chối (P3) với lý do.
    let (status, page) = post(
        &reviewer,
        &format!("/admin/integrations/{p3}/reject"),
        &rcsrf,
        &[("note", "")],
    )
    .await;
    assert_eq!(status, 400, "lý do bắt buộc: {page}");
    let (_, page) = post(
        &reviewer,
        &format!("/admin/integrations/{p3}/reject"),
        &rcsrf,
        &[("note", "Giấy phép GPL không phân phối được")],
    )
    .await;
    assert_eq!(state_of(&page).0, "rejected", "{page}");
    assert!(wait_mail(&dev_email, "bị từ chối")
        .await
        .contains("Giấy phép GPL"));

    // --- Xung đột lợi ích: người duyệt là thành viên tài khoản đề xuất.
    sqlx::query(
        "INSERT INTO developer_members (account_id, email, subject, role, status, joined_at)
         VALUES ($1, $2, $3, 'viewer', 'active', now())",
    )
    .bind(account)
    .bind(&rev_email)
    .bind(subject_of(&rev_email).await)
    .execute(&st.db)
    .await
    .unwrap();
    let page = get(&reviewer, &format!("/admin/integrations/{p5}")).await;
    assert!(
        has(&page, "#int-conflict") && !has(&page, "#approve-form"),
        "{page}"
    );
    let (status, page) = post(
        &reviewer,
        &format!("/admin/integrations/{p5}/reject"),
        &rcsrf,
        &[("note", "Không được")],
    )
    .await;
    assert_eq!(status, 403, "{page}");
    assert_eq!(state_of(&page).0, "in_review");
}
