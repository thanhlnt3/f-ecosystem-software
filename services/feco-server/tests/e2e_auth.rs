//! Kiểm thử đầu-cuối với Ory Kratos và Mailpit thật (tasks.md 2.1, 2.2).
//!
//! Chỉ chạy khi đặt `FECO_E2E=1`, với Kratos ở 127.0.0.1:4433/4434 và Mailpit ở
//! 127.0.0.1:1025/8025 (docker compose trong `infra/`, hoặc `scripts/dev-local.sh`).
//! veco-server được chạy ngay trong test ở 127.0.0.1:8080, vì Kratos chuyển hướng
//! trình duyệt về địa chỉ này.
//!
//! Mỗi bước ứng với một scenario trong specs/account-identity/spec.md.

use std::{
    collections::HashMap,
    sync::OnceLock,
    time::{Duration, SystemTime},
};

use feco_config::Config;
use feco_server::{account, kratos::KratosClient, router, store, AppState};
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;

#[path = "support/fake_oidc.rs"]
mod fake_oidc;

const BASE: &str = "http://127.0.0.1:8080";
const MAILPIT: &str = "http://127.0.0.1:8025";
const UA_WINDOWS_CHROME: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
const UA_LINUX_FIREFOX: &str =
    "Mozilla/5.0 (X11; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0";

/// Kratos dev dùng SQLite trong bộ nhớ (`DSN=memory`), vốn báo "database table is locked"
/// khi nhiều luồng cùng ghi. Các test E2E vì vậy chạy lần lượt qua khóa này.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Client ID của VietLauncher, tạo trong Hydra khi khởi động máy chủ kiểm thử.
static LAUNCHER: OnceLock<String> = OnceLock::new();
/// Client OAuth của VietLauncher di động (thay đổi mobile-launcher).
static MOBILE: OnceLock<String> = OnceLock::new();
/// Bản ghi của máy chủ DNS giả mà máy chủ kiểm thử dùng để xác minh tên miền.
static DNS: OnceLock<feco_server::dns::testing::Records> = OnceLock::new();
/// Kho TUF mà máy chủ kiểm thử ký target khi phát hành.
static TUF_REPO: OnceLock<std::path::PathBuf> = OnceLock::new();
/// Cấu hình của máy chủ kiểm thử, để `local_state` dùng cùng cấu hình.
static SERVER_VARS: OnceLock<HashMap<String, String>> = OnceLock::new();
/// Người nhận cảnh báo kiểm duyệt.
const ADMIN_EMAIL: &str = "kiem-duyet@f-eco.test";
/// Cổng ZaloPay giả của máy chủ kiểm thử (khóa chỉ dùng cho cổng giả này).
static ZALOPAY: OnceLock<feco_server::zalopay::testing::FakeZaloPay> = OnceLock::new();
const ZP_APP_ID: i64 = 2553;
const ZP_KEY1: &str = "e2e-fake-key1";
const ZP_KEY2: &str = "e2e-fake-key2";
/// Cổng VNPAY và MoMo giả (khóa chỉ dùng cho cổng giả).
static VNPAY: OnceLock<feco_server::vnpay::testing::FakeVnpay> = OnceLock::new();
static MOMO: OnceLock<feco_server::momo::testing::FakeMomo> = OnceLock::new();
/// Nhà cung cấp OIDC giả (Google, GitHub) ở 127.0.0.1:4499 (thay đổi oidc-login-and-token-reuse).
static FAKE_OIDC: OnceLock<fake_oidc::FakeOidc> = OnceLock::new();
const VNP_TMN: &str = "FECOTEST";
const VNP_SECRET: &str = "e2e-fake-vnpay-secret";
const MOMO_PARTNER: &str = "MOMOFECOTEST";
const MOMO_ACCESS: &str = "e2e-fake-access";
const MOMO_SECRET: &str = "e2e-fake-momo-secret";
/// Toàn bộ nhật ký của máy chủ kiểm thử.
static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

struct LogTee;

impl std::io::Write for LogTee {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        LOGS.lock().unwrap().extend_from_slice(buf);
        let line = String::from_utf8_lossy(buf);
        if line.contains(" WARN ") || line.contains(" ERROR ") {
            eprint!("{line}");
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Dựng kho TUF tạm; trả (thư mục kho, danh sách file khóa targets, snapshot, timestamp).
async fn init_tuf(work: &std::path::Path) -> (std::path::PathBuf, String) {
    use feco_tuf::{keys, Expiry, InitKeys, Repo};
    let mut paths = Vec::new();
    let mut public = Vec::new();
    for name in [
        "root-1",
        "root-2",
        "root-3",
        "targets",
        "snapshot",
        "timestamp",
    ] {
        let path = work.join("keys").join(format!("{name}.pk8"));
        keys::generate(&path).await.unwrap();
        public.push(
            keys::public_key(keys::source(&path).as_ref())
                .await
                .unwrap(),
        );
        paths.push(path);
    }
    let repo = Repo::open(work.join("tuf"));
    let signers: Vec<_> = [0, 1, 3, 4, 5]
        .iter()
        .map(|i| keys::source(&paths[*i]))
        .collect();
    repo.init(
        &InitKeys {
            root: public[..3].to_vec(),
            root_threshold: 2,
            targets: vec![public[3].clone()],
            snapshot: vec![public[4].clone()],
            timestamp: vec![public[5].clone()],
        },
        &signers,
        Expiry::default(),
        jiff::Timestamp::now(),
    )
    .await
    .unwrap();
    let keys = paths[3..]
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(",");
    (repo.dir().to_path_buf(), keys)
}

/// Tạo CSDL của `url` nếu chưa có (qua kết nối quản trị tới CSDL `postgres`).
async fn ensure_database(url: &str) {
    use sqlx::Connection;
    let parsed = url::Url::parse(url).expect("FECO_E2E_DATABASE_URL hợp lệ");
    let name = parsed.path().trim_start_matches('/').to_owned();
    assert!(
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
        "tên CSDL E2E không hợp lệ: {name:?}"
    );
    let mut admin_url = parsed.clone();
    admin_url.set_path("/postgres");
    let mut conn = sqlx::PgConnection::connect(admin_url.as_str())
        .await
        .expect("kết nối Postgres (CSDL postgres)");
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
}

/// Kiểm thử E2E chỉ chạy khi đặt FECO_E2E=1. Lần đầu gọi sẽ dựng veco-server ở cổng
/// 8080 trên một luồng riêng, dùng chung cho mọi test trong file.
fn e2e_ready() -> bool {
    if std::env::var("FECO_E2E").is_err() {
        eprintln!("bỏ qua: đặt FECO_E2E=1 và chạy Kratos + Mailpit để kiểm thử đầu-cuối");
        return false;
    }
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        // Nhật ký của veco-server (tới mức debug) được giữ lại để quét dữ liệu thẻ (tasks.md 13.6);
        // chỉ dòng cảnh báo và lỗi được in ra.
        let _ = tracing_subscriber::fmt()
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| "warn,feco_server=debug".into()),
            )
            .with_ansi(false)
            .with_writer(|| LogTee)
            .try_init();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async move {
                let launcher = create_launcher().await;
                LAUNCHER.set(launcher.clone()).unwrap();
                let mobile = create_mobile().await;
                MOBILE.set(mobile.clone()).unwrap();
                let records = feco_server::dns::testing::Records::default();
                let dns = feco_server::dns::testing::serve("127.0.0.1:0", records.clone())
                    .await
                    .unwrap();
                let _ = DNS.set(records);
                let work = std::env::temp_dir().join(format!("feco-e2e-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&work);
                let (tuf_repo, tuf_keys) = init_tuf(&work).await;
                let _ = TUF_REPO.set(tuf_repo.clone());
                let clamd = feco_server::scan::testing::serve_clamd("127.0.0.1:0")
                    .await
                    .unwrap();
                let zalopay =
                    feco_server::zalopay::testing::FakeZaloPay::serve(ZP_APP_ID, ZP_KEY1, ZP_KEY2)
                        .await
                        .unwrap();
                let zalopay_endpoint = zalopay.endpoint();
                let _ = ZALOPAY.set(zalopay);
                let vnpay = feco_server::vnpay::testing::FakeVnpay::serve(VNP_TMN, VNP_SECRET)
                    .await
                    .unwrap();
                let (vnpay_url, vnpay_api) = (vnpay.payment_url(), vnpay.api_url());
                let _ = VNPAY.set(vnpay);
                let momo = feco_server::momo::testing::FakeMomo::serve(
                    MOMO_PARTNER,
                    MOMO_ACCESS,
                    MOMO_SECRET,
                )
                .await
                .unwrap();
                let momo_endpoint = momo.endpoint();
                let _ = MOMO.set(momo);
                let _ = FAKE_OIDC.set(fake_oidc::FakeOidc::serve().await);
                let mut vars: HashMap<String, String> = [
                    ("FECO_ENV", "dev".to_owned()),
                    // Mọi test gửi từ 127.0.0.1 tới cùng một máy chủ: hạn mức theo IP (1.200/phút)
                    // làm bộ test chạy nhanh trên CI bị 429. Giới hạn theo IP có unit test riêng
                    // trong lib.rs; hạn mức theo người dùng và theo app giữ mặc định.
                    ("FECO_RATE_IP_PER_MIN", "100000".to_owned()),
                    ("FECO_LAUNCHER_CLIENT_ID", launcher.clone()),
                    ("FECO_MOBILE_CLIENT_ID", mobile.clone()),
                    ("FECO_DNS_SERVERS", dns.to_string()),
                    (
                        "FECO_PACKAGE_DIR",
                        work.join("packages").to_string_lossy().into_owned(),
                    ),
                    ("FECO_TUF_REPO", tuf_repo.to_string_lossy().into_owned()),
                    ("FECO_TUF_SIGN_KEYS", tuf_keys),
                    ("FECO_CLAMD_ADDR", clamd.to_string()),
                    ("FECO_ADMIN_EMAILS", ADMIN_EMAIL.to_owned()),
                    ("FECO_ZALOPAY_APP_ID", ZP_APP_ID.to_string()),
                    ("FECO_ZALOPAY_KEY1", ZP_KEY1.to_owned()),
                    ("FECO_ZALOPAY_KEY2", ZP_KEY2.to_owned()),
                    ("FECO_ZALOPAY_ENDPOINT", zalopay_endpoint),
                    ("FECO_VNPAY_TMN_CODE", VNP_TMN.to_owned()),
                    ("FECO_VNPAY_HASH_SECRET", VNP_SECRET.to_owned()),
                    ("FECO_VNPAY_PAYMENT_URL", vnpay_url),
                    ("FECO_VNPAY_API_URL", vnpay_api),
                    ("FECO_MOMO_PARTNER_CODE", MOMO_PARTNER.to_owned()),
                    ("FECO_MOMO_ACCESS_KEY", MOMO_ACCESS.to_owned()),
                    ("FECO_MOMO_SECRET_KEY", MOMO_SECRET.to_owned()),
                    ("FECO_MOMO_ENDPOINT", momo_endpoint),
                    ("FECO_FCOIN", "true".to_owned()),
                    ("FECO_LOCAL_AI", "true".to_owned()),
                    ("FECO_HIDDEN_APPS", "none".to_owned()),
                ]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect();
                // CSDL riêng cho máy chủ kiểm thử, để nhiều nhánh có migration khác nhau không dùng
                // chung một lược đồ; tạo CSDL nếu chưa có. Không đặt FECO_E2E_DATABASE_URL thì dùng
                // CSDL `feco_e2e` cạnh CSDL dev: test không bao giờ ghi vào dữ liệu dev (trước
                // đây ghi vào `feco` và để lại hàng trăm app thử trên Store dev).
                let url = std::env::var("FECO_E2E_DATABASE_URL").unwrap_or_else(|_| {
                    let base = std::env::var("FECO_DATABASE_URL").unwrap_or_else(|_| {
                        "postgres://feco:feco-dev-only@127.0.0.1:5432/feco".to_owned()
                    });
                    let mut u = url::Url::parse(&base).expect("FECO_DATABASE_URL hợp lệ");
                    u.set_path("/feco_e2e");
                    u.to_string()
                });
                ensure_database(&url).await;
                vars.insert("FECO_DATABASE_URL".into(), url);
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

/// Chạy hàng đợi ký kho phân phối tới khi hết yêu cầu đến hạn (máy chủ kiểm thử không chạy bộ xử
/// lý nền; thay đổi blob-storage-for-distribution).
async fn sign_queue(st: &AppState) {
    for _ in 0..10 {
        let round = feco_server::tuf_queue::process(st).await.unwrap();
        assert_eq!((round.failed, round.retried), (0, 0), "{round:?}");
        if round.done == 0 && !round.busy {
            return;
        }
    }
}

/// AppState riêng cho runtime của từng test (pool kết nối CSDL gắn với runtime tạo ra nó).
pub fn local_state() -> AppState {
    let vars: HashMap<String, String> = SERVER_VARS.get().cloned().unwrap_or_else(|| {
        [("FECO_ENV", "dev")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    });
    AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap()
}

fn kratos() -> KratosClient {
    KratosClient::new(
        url::Url::parse("http://127.0.0.1:4433/").unwrap(),
        url::Url::parse("http://127.0.0.1:4434/").unwrap(),
    )
}

fn browser() -> reqwest::Client {
    browser_with(UA_WINDOWS_CHROME, "vi-VN")
}

fn browser_with(user_agent: &str, accept_language: &str) -> reqwest::Client {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        "accept-language",
        reqwest::header::HeaderValue::from_str(accept_language).unwrap(),
    );
    reqwest::Client::builder()
        .cookie_store(true)
        .user_agent(user_agent)
        .default_headers(headers)
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap()
}

fn unique(prefix: &str) -> (String, String) {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    (
        format!("{prefix}-{stamp}@example.com"),
        // Khác hẳn email, vì Kratos từ chối mật khẩu quá giống định danh.
        format!("Tra-sua-tran-chau-{:x}-Q", stamp.wrapping_mul(7919)),
    )
}

/// Đăng ký rồi đăng nhập trong một trình duyệt mới.
async fn register_and_login(email: &str, password: &str, ua: &str) -> reqwest::Client {
    let c = browser_with(ua, "vi-VN");
    let form = parse_form(&get(&c, "/registration").await);
    let page = submit(
        &c,
        &form,
        &[
            ("traits.email", email),
            ("password", password),
            ("method", "password"),
        ],
    )
    .await;
    assert!(page.contains("Hãy kiểm tra email"), "{page}");
    let home = login(&c, email, password).await;
    assert!(home.contains(email), "{home}");
    c
}

async fn login(c: &reqwest::Client, email: &str, password: &str) -> String {
    let form = parse_form(&get(c, "/login").await);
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

/// Biểu mẫu đầu tiên trên trang: địa chỉ gửi và các trường ẩn.
struct Form {
    action: String,
    fields: Vec<(String, String)>,
}

fn parse_form(html: &str) -> Form {
    parse_form_where(html, "form")
}

/// Biểu mẫu của một nhóm phương thức (thuộc tính `data-group`).
fn parse_group_form(html: &str, group: &str) -> Form {
    parse_form_where(html, &format!("form[data-group=\"{group}\"]"))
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

/// Chờ email gửi tới `to` có tiêu đề chứa `subject`, trả về nội dung chữ.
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

#[tokio::test]
async fn registration_verification_login_and_throttling() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("e2e");

    // --- Scenario "Mật khẩu đã bị lộ"
    let lan = browser();
    let form = parse_form(&get(&lan, "/registration").await);
    let page = submit(
        &lan,
        &form,
        &[
            ("traits.email", &email),
            ("password", "Password123!"),
            ("method", "password"),
        ],
    )
    .await;
    assert!(
        page.contains("Mật khẩu này đã xuất hiện trong các vụ rò rỉ dữ liệu"),
        "{page}"
    );

    // --- Scenario "Đăng ký thành công"
    let form = parse_form(&page);
    let registered = submit(
        &lan,
        &form,
        &[
            ("traits.email", &email),
            ("traits.name", "Lan Nguyễn"),
            ("traits.locale", "vi"),
            ("password", &password),
            ("method", "password"),
        ],
    )
    .await;
    assert!(registered.contains("Hãy kiểm tra email"), "{registered}");
    let verification_mail = wait_mail(&email, "Xác minh email").await;

    // --- Scenario "Email đã được dùng": cùng thông báo, và chủ tài khoản nhận email.
    let attacker = browser();
    let form = parse_form(&get(&attacker, "/registration").await);
    let duplicate = submit(
        &attacker,
        &form,
        &[
            ("traits.email", &email),
            ("password", "mot-mat-khau-khac-2026-Z"),
            ("method", "password"),
        ],
    )
    .await;
    let message = |html: &str| {
        let doc = Html::parse_document(html);
        doc.select(&Selector::parse(".msg").unwrap())
            .map(|e| e.text().collect::<String>())
            .collect::<Vec<_>>()
    };
    assert_eq!(message(&duplicate), message(&registered));
    wait_mail(&email, "Có người thử đăng ký").await;

    // --- Đăng nhập khi chưa xác minh: được, nhưng trang tài khoản báo chưa xác minh.
    let form = parse_form(&get(&lan, "/login").await);
    submit(
        &lan,
        &form,
        &[
            ("identifier", &email),
            ("password", &password),
            ("method", "password"),
        ],
    )
    .await;
    // Trang chủ là trang chào; hồ sơ và trạng thái xác minh ở /account.
    let home = get(&lan, "/account").await;
    assert!(
        home.contains(&email) && home.contains("Email chưa xác minh"),
        "{home}"
    );

    // --- Mở liên kết xác minh trong email.
    let link = Regex::new(r"https?://\S+/self-service/verification\?\S+")
        .unwrap()
        .find(&verification_mail)
        .expect("email có liên kết xác minh")
        .as_str()
        .to_owned();
    let verified = get(&lan, &link).await;
    assert!(
        verified.contains("Bạn đã xác minh email thành công"),
        "{verified}"
    );
    let home = get(&lan, "/account").await;
    // Hồ sơ chỉ hiện nhãn "Đã xác minh" cạnh email, không thêm thông báo riêng.
    assert_eq!(text_of(&home, "#verified-badge"), "Đã xác minh", "{home}");
    assert!(!home.contains(r#"id="verify-status""#), "{home}");

    // --- Scenario "Sai nhiều lần" (từ một trình duyệt khác).
    let bot = browser();
    let mut page = get(&bot, "/login").await;
    for i in 1..=5 {
        let form = parse_form(&page);
        page = submit(
            &bot,
            &form,
            &[
                ("identifier", &email),
                ("password", "sai-mat-khau-hoan-toan"),
                ("method", "password"),
            ],
        )
        .await;
        assert!(
            page.contains("Email hoặc mật khẩu không đúng"),
            "lần {i}: {page}"
        );
        assert_eq!(
            page.contains("name=\"feco_challenge\""),
            i == 5,
            "thử thách phải xuất hiện từ lần sai thứ 5 (lần {i})"
        );
    }
    let alert = wait_mail(&email, "Cảnh báo đăng nhập sai").await;
    assert!(alert.contains("5 lần đăng nhập sai"), "{alert}");

    // Thiếu thử thách: không được chuyển tới Kratos, dù mật khẩu đúng.
    let form = parse_form(&page);
    page = submit(
        &bot,
        &form,
        &[
            ("identifier", &email),
            ("password", &password),
            ("method", "password"),
        ],
    )
    .await;
    assert!(page.contains("không phải robot"), "{page}");
    assert!(!page.contains("Xin chào"), "{page}");

    // Có thử thách và mật khẩu đúng: đăng nhập được (không khóa cứng tài khoản).
    let form = parse_form(&page);
    let home = submit(
        &bot,
        &form,
        &[
            ("identifier", &email),
            ("password", &password),
            ("method", "password"),
            ("feco_challenge", "pass"),
        ],
    )
    .await;
    assert!(!home.contains("không phải robot"), "{home}");
    let home = get(&bot, "/account").await;
    assert!(home.contains("Xin chào") && home.contains(&email), "{home}");
}

/// Spec platform-support, "Ngôn ngữ": giao diện theo trình duyệt và đổi được.
#[tokio::test]
async fn english_ui_and_language_switch() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let c = browser_with(UA_WINDOWS_CHROME, "en-US,en;q=0.9");
    let page = get(&c, "/registration").await;
    assert!(page.contains("Create your V-Eco account"), "{page}");
    assert!(
        page.contains(">Password<") && page.contains(">Sign up<"),
        "{page}"
    );
    assert!(get(&c, "/").await.contains("Welcome to V-Eco"));

    get(&c, "/lang/vi").await;
    let page = get(&c, "/registration").await;
    assert!(page.contains("Đăng ký tài khoản V-Eco"), "{page}");
    assert!(page.contains(">Mật khẩu<"), "{page}");
}

fn other_session_id(sessions_page: &str) -> String {
    let doc = Html::parse_document(sessions_page);
    doc.select(&Selector::parse("tr[data-session]:not([data-current])").unwrap())
        .next()
        .unwrap_or_else(|| panic!("không có thiết bị khác:\n{sessions_page}"))
        .value()
        .attr("data-session")
        .unwrap()
        .to_owned()
}

/// Spec account-identity, "Phiên đăng nhập": danh sách thiết bị, đăng xuất từ xa.
#[tokio::test]
async fn device_list_and_remote_logout() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("sess");
    let laptop = register_and_login(&email, &password, UA_WINDOWS_CHROME).await;
    let office = browser_with(UA_LINUX_FIREFOX, "vi-VN");
    assert!(login(&office, &email, &password).await.contains(&email));

    let page = get(&laptop, "/sessions").await;
    assert!(
        page.contains("Chrome · Windows") && page.contains("Thiết bị này"),
        "{page}"
    );
    assert!(page.contains("Firefox · Linux"), "{page}");

    // Scenario "Đăng xuất thiết bị khác".
    let office_id = other_session_id(&page);
    let form = Form {
        action: format!("/sessions/{office_id}/revoke"),
        fields: parse_form_where(&page, "tr[data-session] form").fields,
    };
    let page = submit(&laptop, &form, &[]).await;
    assert!(page.contains("Đã đăng xuất thiết bị."), "{page}");
    assert!(
        get(&office, "/")
            .await
            .contains(r#"data-feco-auth="guest""#),
        "máy văn phòng phải bị đăng xuất"
    );
    assert!(
        get(&laptop, "/account").await.contains(&email),
        "laptop vẫn đăng nhập"
    );

    // Đăng xuất mọi thiết bị khác.
    let phone = browser_with(UA_LINUX_FIREFOX, "vi-VN");
    assert!(login(&phone, &email, &password).await.contains(&email));
    let page = get(&laptop, "/sessions").await;
    let form = parse_form_where(&page, "form[action=\"/sessions/revoke-others\"]");
    let page = submit(&laptop, &form, &[]).await;
    assert!(page.contains("Đã đăng xuất mọi thiết bị khác."), "{page}");
    assert!(get(&phone, "/").await.contains(r#"data-feco-auth="guest""#));

    // Biểu mẫu thiếu token CSRF bị từ chối.
    let page = submit(
        &laptop,
        &Form {
            action: "/sessions/revoke-others".into(),
            fields: vec![],
        },
        &[],
    )
    .await;
    assert!(
        page.contains("Biểu mẫu đã hết hạn hoặc không hợp lệ"),
        "{page}"
    );
}

fn totp_now(secret_b32: &str) -> String {
    let secret = totp_rs::Secret::Encoded(secret_b32.to_owned())
        .to_bytes()
        .unwrap();
    totp_rs::TOTP::new_unchecked(totp_rs::Algorithm::SHA1, 6, 1, 30, secret)
        .generate_current()
        .unwrap()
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

/// Spec account-identity, "Xác thực hai lớp": bật TOTP, mã khôi phục, và đăng nhập
/// phải qua bước thứ hai.
#[tokio::test]
async fn totp_recovery_codes_and_second_factor_login() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("totp");
    let c = register_and_login(&email, &password, UA_WINDOWS_CHROME).await;

    // Bật TOTP.
    let settings = get(&c, "/settings").await;
    let secret = text_of(&settings, "code#totp_secret_key");
    let form = parse_group_form(&settings, "totp");
    let page = submit(
        &c,
        &form,
        &[("totp_code", &totp_now(&secret)), ("method", "totp")],
    )
    .await;
    assert!(page.contains("Đã lưu thay đổi."), "{page}");

    // Tạo và xác nhận mã khôi phục.
    let form = parse_group_form(&page, "lookup_secret");
    let page = submit(&c, &form, &[("lookup_secret_regenerate", "true")]).await;
    let codes: Vec<String> = Html::parse_document(&page)
        .select(&Selector::parse("ul#lookup_secret_codes li").unwrap())
        .map(|li| li.text().collect::<String>().trim().to_owned())
        .collect();
    assert!(
        codes.len() >= 10,
        "phải có ít nhất 10 mã khôi phục:\n{page}"
    );
    let form = parse_group_form(&page, "lookup_secret");
    let page = submit(&c, &form, &[("lookup_secret_confirm", "true")]).await;
    assert!(page.contains("Đã lưu thay đổi."), "{page}");

    // Trình duyệt mới: mật khẩu xong phải qua bước TOTP.
    let other = browser();
    let page = login(&other, &email, &password).await;
    assert!(page.contains("Xác thực hai lớp"), "{page}");
    assert!(
        !page.contains("<strong id=\"email\">"),
        "chưa được vào trang chủ"
    );
    let form = parse_group_form(&page, "totp");
    let home = submit(
        &other,
        &form,
        &[("totp_code", &totp_now(&secret)), ("method", "totp")],
    )
    .await;
    assert!(!home.contains("Xác thực hai lớp"), "{home}");
    let home = get(&other, "/account").await;
    assert!(home.contains(&email) && home.contains("Xin chào"), "{home}");

    // Trình duyệt khác: dùng mã khôi phục thay cho TOTP.
    let third = browser();
    let page = login(&third, &email, &password).await;
    let form = parse_group_form(&page, "lookup_secret");
    let home = submit(
        &third,
        &form,
        &[("lookup_secret", &codes[0]), ("method", "lookup_secret")],
    )
    .await;
    assert!(home.contains(&email), "{home}");

    // Mã khôi phục chỉ dùng được một lần.
    let fourth = browser();
    let page = login(&fourth, &email, &password).await;
    let form = parse_group_form(&page, "lookup_secret");
    let page = submit(
        &fourth,
        &form,
        &[("lookup_secret", &codes[0]), ("method", "lookup_secret")],
    )
    .await;
    assert!(
        !page.contains("Xin chào"),
        "mã khôi phục đã dùng không được chấp nhận:\n{page}"
    );
}

async fn deletion_mark(email: &str) -> Option<String> {
    kratos()
        .list_identities()
        .await
        .unwrap()
        .into_iter()
        .find(|i| i["traits"]["email"] == email)
        .and_then(|i| {
            i["metadata_admin"]["deletion_requested_at"]
                .as_str()
                .map(str::to_owned)
        })
}

async fn request_deletion(c: &reqwest::Client) -> String {
    let page = get(c, "/account/delete").await;
    let form = parse_form_where(&page, "form[action=\"/account/delete\"]");
    let rejected = submit(c, &form, &[]).await;
    assert!(rejected.contains("Hãy đánh dấu ô xác nhận."), "{rejected}");
    submit(c, &form, &[("confirm", "yes")]).await
}

/// Spec account-identity, "Xóa tài khoản": chờ 30 ngày, đăng nhập lại để hủy, rồi xóa hẳn.
#[tokio::test]
async fn account_deletion_cancel_and_purge() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("del");
    let c = register_and_login(&email, &password, UA_WINDOWS_CHROME).await;

    let page = request_deletion(&c).await;
    assert!(page.contains("đang chờ xóa"), "{page}");
    assert!(
        get(&c, "/").await.contains(r#"data-feco-auth="guest""#),
        "mọi phiên phải bị đăng xuất"
    );
    assert!(deletion_mark(&email).await.is_some());

    // Đăng nhập lại trong 30 ngày: yêu cầu xóa bị hủy.
    let home = login(&c, &email, &password).await;
    assert!(home.contains("yêu cầu xóa tài khoản đã được hủy"), "{home}");
    assert!(deletion_mark(&email).await.is_none());

    // Yêu cầu lại; sau 30 ngày tài khoản bị xóa hẳn.
    let page = request_deletion(&c).await;
    assert!(page.contains("đang chờ xóa"), "{page}");
    assert!(deletion_mark(&email).await.is_some());
    let k = kratos();
    let after_29_days = SystemTime::now() + Duration::from_secs(29 * 24 * 3600);
    let st = local_state();
    account::purge_due(&st, after_29_days).await.unwrap();
    assert!(
        k.identity_exists(&email).await.unwrap(),
        "chưa đủ 30 ngày thì chưa xóa"
    );
    let after_31_days = SystemTime::now() + Duration::from_secs(31 * 24 * 3600);
    assert!(account::purge_due(&st, after_31_days).await.unwrap() >= 1);
    assert!(!k.identity_exists(&email).await.unwrap());
    let page = login(&browser(), &email, &password).await;
    assert!(page.contains("Email hoặc mật khẩu không đúng"), "{page}");
}

/// Spec account-identity, "Khôi phục tài khoản": mã qua email, đặt mật khẩu mới, mọi
/// phiên khác bị đăng xuất.
#[tokio::test]
async fn password_recovery_signs_out_other_sessions() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("rec");
    let laptop = register_and_login(&email, &password, UA_WINDOWS_CHROME).await;

    // Trình duyệt khác yêu cầu mã khôi phục.
    let phone = browser();
    let page = get(&phone, "/recovery").await;
    let form = parse_group_form(&page, "code");
    let page = submit(&phone, &form, &[("email", &email), ("method", "code")]).await;
    assert!(page.contains("chúng tôi đã gửi mã khôi phục"), "{page}");
    let mail = wait_mail(&email, "Mã khôi phục").await;
    let code = Regex::new(r"\b\d{6}\b")
        .unwrap()
        .find(&mail)
        .expect("email có mã 6 số")
        .as_str()
        .to_owned();

    // Nhập mã: được chuyển sang trang cài đặt để đặt mật khẩu mới.
    let form = parse_group_form(&page, "code");
    let settings = submit(&phone, &form, &[("code", &code), ("method", "code")]).await;
    assert!(settings.contains("Cài đặt tài khoản"), "{settings}");
    let (_, new_password) = unique("rec-new");
    let form = parse_group_form(&settings, "password");
    let page = submit(
        &phone,
        &form,
        &[("password", &new_password), ("method", "password")],
    )
    .await;
    assert!(page.contains("Đã lưu thay đổi."), "{page}");

    // Thiết bị khác bị đăng xuất; mật khẩu cũ hết hiệu lực, mật khẩu mới dùng được.
    assert!(
        get(&laptop, "/")
            .await
            .contains(r#"data-feco-auth="guest""#),
        "laptop phải bị đăng xuất"
    );
    assert!(login(&browser(), &email, &password)
        .await
        .contains("Email hoặc mật khẩu không đúng"));
    assert!(login(&browser(), &email, &new_password)
        .await
        .contains(&email));
}

// ====================== Nhóm 3: đồng ý dữ liệu và đăng nhập một lần ======================

const HYDRA_PUBLIC: &str = "http://127.0.0.1:4444";
const HYDRA_ADMIN: &str = "http://127.0.0.1:4445";
const APP_CALLBACK: &str = "http://127.0.0.1:9999/cb";

/// Tạo một app con (OAuth client) với các scope khai báo như cổng nhà phát triển sẽ ghi.
async fn create_app(name: &str, scopes: Value) -> String {
    let body = serde_json::json!({
        "client_name": name,
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "scope": "openid offline_access profile email locale phone billing",
        "redirect_uris": [APP_CALLBACK],
        "token_endpoint_auth_method": "none",
        "subject_type": "pairwise",
        "policy_uri": "https://app.example/privacy",
        "metadata": {"developer": "Acme", "scopes": scopes},
    });
    let res: Value = reqwest::Client::new()
        .post(format!("{HYDRA_ADMIN}/admin/clients"))
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    res["client_id"].as_str().expect("client_id").to_owned()
}

/// VietLauncher: client công khai bên thứ nhất (không hiện màn hình đồng ý).
async fn create_launcher() -> String {
    let body = serde_json::json!({
        "client_name": "VietLauncher",
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "scope": "openid offline_access profile",
        "redirect_uris": [APP_CALLBACK, "http://127.0.0.1:47201/callback"],
        "token_endpoint_auth_method": "none",
    });
    let res: Value = reqwest::Client::new()
        .post(format!("{HYDRA_ADMIN}/admin/clients"))
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    res["client_id"].as_str().expect("client_id").to_owned()
}

/// VietLauncher di động: client công khai bên thứ nhất, chuyển hướng về scheme của app (và
/// APP_CALLBACK để test nhận code).
async fn create_mobile() -> String {
    let body = serde_json::json!({
        "client_name": "VietLauncher di động",
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "scope": "openid offline_access profile",
        "redirect_uris": [APP_CALLBACK, "vn.feco.launcher:/oauth2redirect"],
        "token_endpoint_auth_method": "none",
    });
    let res: Value = reqwest::Client::new()
        .post(format!("{HYDRA_ADMIN}/admin/clients"))
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    res["client_id"].as_str().expect("client_id").to_owned()
}

/// Trình duyệt dừng khi được chuyển về địa chỉ callback của app (như app thật nhận code).
fn app_browser() -> reqwest::Client {
    reqwest::Client::builder()
        .cookie_store(true)
        .user_agent(UA_WINDOWS_CHROME)
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.url().port() == Some(9999) {
                a.stop()
            } else {
                a.follow()
            }
        }))
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap()
}

struct Authorize {
    verifier: String,
    /// Trang đồng ý (nếu có) hoặc `None` khi đã về thẳng callback.
    consent_page: Option<String>,
    callback: Option<url::Url>,
}

fn pkce() -> (String, String) {
    use base64::Engine;
    use sha2::Digest;
    // RFC 7636: verifier dài 43–128 ký tự.
    let verifier = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(sha2::Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

async fn authorize(c: &reqwest::Client, client_id: &str, scope: &str) -> Authorize {
    let (verifier, challenge) = pkce();
    let mut url = url::Url::parse(&format!("{HYDRA_PUBLIC}/oauth2/auth")).unwrap();
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("scope", scope)
        .append_pair("redirect_uri", APP_CALLBACK)
        .append_pair("state", "trang-thai-du-dai")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    let res = c.get(url).send().await.unwrap();
    finish(res, verifier).await
}

async fn finish(res: reqwest::Response, verifier: String) -> Authorize {
    if res.status().is_redirection() {
        let loc = res.headers()["location"].to_str().unwrap();
        Authorize {
            verifier,
            consent_page: None,
            callback: Some(url::Url::parse(loc).unwrap()),
        }
    } else {
        Authorize {
            verifier,
            consent_page: Some(res.text().await.unwrap()),
            callback: None,
        }
    }
}

/// Gửi màn hình đồng ý: `action` là "accept" hoặc "deny"; `optional` là scope không
/// bắt buộc người dùng tích chọn.
async fn answer_consent(
    c: &reqwest::Client,
    a: Authorize,
    action: &str,
    optional: &[&str],
) -> Authorize {
    let page = a.consent_page.expect("phải có màn hình đồng ý");
    let form = parse_form_where(&page, "form[action=\"/oauth/consent\"]");
    let mut pairs = form.fields.clone();
    pairs.push(("action".into(), action.into()));
    for s in optional {
        pairs.push((format!("scope_{s}"), "on".into()));
    }
    let body = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .finish();
    let res = c
        .post(format!("{BASE}/oauth/consent"))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .unwrap();
    finish(res, a.verifier).await
}

fn query(u: &url::Url, k: &str) -> Option<String> {
    u.query_pairs()
        .find(|(n, _)| n == k)
        .map(|(_, v)| v.into_owned())
}

async fn exchange(client_id: &str, a: &Authorize) -> Value {
    let cb = a.callback.as_ref().expect("phải về callback");
    let code = query(cb, "code").unwrap_or_else(|| panic!("không có code: {cb}"));
    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "authorization_code")
        .append_pair("code", &code)
        .append_pair("redirect_uri", APP_CALLBACK)
        .append_pair("client_id", client_id)
        .append_pair("code_verifier", &a.verifier)
        .finish();
    reqwest::Client::new()
        .post(format!("{HYDRA_PUBLIC}/oauth2/token"))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

fn id_token_sub(tokens: &Value) -> String {
    use base64::Engine;
    let payload = tokens["id_token"]
        .as_str()
        .unwrap()
        .split('.')
        .nth(1)
        .unwrap();
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .unwrap();
    serde_json::from_slice::<Value>(&bytes).unwrap()["sub"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn me(token: &str, fields: Option<&str>) -> (u16, Value) {
    let mut url = format!("{BASE}/v1/me");
    if let Some(f) = fields {
        url.push_str(&format!("?fields={f}"));
    }
    let res = reqwest::Client::new()
        .get(url)
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    (res.status().as_u16(), res.json().await.unwrap())
}

fn scope_rows(consent_page: &str) -> Vec<String> {
    Html::parse_document(consent_page)
        .select(&Selector::parse("tr[data-scope]").unwrap())
        .map(|r| r.value().attr("data-scope").unwrap().to_owned())
        .collect()
}

/// Bộ nhận webhook của "app": ghi lại header chữ ký và thân yêu cầu.
/// Các yêu cầu webhook đã nhận: (sự kiện, chữ ký, thân).
type Received = std::sync::Arc<std::sync::Mutex<Vec<(String, String, Vec<u8>)>>>;

async fn webhook_receiver() -> (String, Received) {
    use axum::{body::Bytes, http::HeaderMap, routing::post, Router};
    let got: Received = Default::default();
    let sink = got.clone();
    let app = Router::new().route(
        "/hook",
        post(move |h: HeaderMap, b: Bytes| {
            let sink = sink.clone();
            async move {
                let header = |n: &str| {
                    h.get(n)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or_default()
                        .to_owned()
                };
                sink.lock().unwrap().push((
                    header("f-eco-event"),
                    header("f-eco-signature"),
                    b.to_vec(),
                ));
                "ok"
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/hook", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, got)
}

/// Spec user-data-consent: đồng ý một phần, ngoài scope, pairwise, xin thêm scope, từ chối,
/// sửa hồ sơ, ứng dụng đã kết nối, nhật ký, thu hồi và webhook `user.revoked`.
#[tokio::test]
async fn consent_scopes_pairwise_and_revocation() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let (email, password) = unique("consent");
    // Người dùng đăng ký và đăng nhập trên chính trình duyệt sẽ mở app.
    let user = app_browser();
    let form = parse_form(&get(&user, "/registration").await);
    submit(
        &user,
        &form,
        &[
            ("traits.email", &email),
            ("traits.name", "Lan Nguyễn"),
            ("password", &password),
            ("method", "password"),
        ],
    )
    .await;
    assert!(login(&user, &email, &password).await.contains(&email));

    let soundlab = create_app(
        "SoundLab",
        serde_json::json!({
            "profile": {"required": true, "purpose_vi": "Hiển thị trên bản nhạc bạn chia sẻ", "purpose_en": "Shown on tracks you share"},
            "email": {"required": false, "purpose_vi": "Gửi bản tin", "purpose_en": "Newsletter"},
            "phone": {"required": false, "purpose_vi": "Gửi mã xác nhận", "purpose_en": "Confirmation codes"}
        }),
    )
    .await;
    let (hook_url, hooks) = webhook_receiver().await;
    let hook_secret = store::register_webhook(&st.db, &st.data_key, &soundlab, &hook_url)
        .await
        .unwrap();

    // --- Scenario "Đồng ý một phần": chỉ đồng ý profile (email không tích).
    let a = authorize(&user, &soundlab, "openid profile email").await;
    let page = a.consent_page.clone().expect("màn hình đồng ý");
    assert!(page.contains("SoundLab") && page.contains("Acme"), "{page}");
    assert!(
        page.contains("Hiển thị trên bản nhạc bạn chia sẻ") && page.contains("Gửi bản tin"),
        "{page}"
    );
    assert!(page.contains("https://app.example/privacy"), "{page}");
    assert_eq!(scope_rows(&page), ["profile", "email"]);
    let a = answer_consent(&user, a, "accept", &[]).await;
    let tokens = exchange(&soundlab, &a).await;
    assert_eq!(tokens["scope"], "openid profile", "{tokens}");
    let token_a = tokens["access_token"].as_str().unwrap().to_owned();

    let (status, body) = me(&token_a, None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["name"], "Lan Nguyễn");
    assert!(body.get("email").is_none(), "không được có email: {body}");
    // --- Scenario "Gọi API ngoài scope".
    let (status, body) = me(&token_a, Some("email")).await;
    assert_eq!(status, 403);
    assert_eq!(body["error"], "insufficient_scope");
    assert!(
        body["message_vi"].as_str().unwrap().contains("email") && body["request_id"].is_string()
    );

    // --- Bản ghi đồng ý có phiên bản nội dung.
    let subject: uuid::Uuid = kratos()
        .list_identities()
        .await
        .unwrap()
        .into_iter()
        .find(|i| i["traits"]["email"] == email.as_str())
        .and_then(|i| i["id"].as_str().and_then(|s| s.parse().ok()))
        .unwrap();
    let history = store::consent_history(&st.db, subject).await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].action, "grant");
    assert_eq!(history[0].granted_scopes, ["openid", "profile"]);
    assert!(
        history[0].content_version.starts_with("v1-"),
        "{:?}",
        history[0]
    );

    // --- Scenario "Hai app khác nhau": `sub` riêng cho từng app, khớp giữa ID token và /v1/me.
    let noteapp = create_app(
        "NoteApp",
        serde_json::json!({"profile": {"required": true}}),
    )
    .await;
    let b = authorize(&user, &noteapp, "openid profile").await;
    let b = answer_consent(&user, b, "accept", &[]).await;
    let tokens_b = exchange(&noteapp, &b).await;
    let token_b = tokens_b["access_token"].as_str().unwrap().to_owned();
    let sub_a = me(&token_a, None).await.1["sub"]
        .as_str()
        .unwrap()
        .to_owned();
    let sub_b = me(&token_b, None).await.1["sub"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(sub_a, sub_b);
    assert_eq!(id_token_sub(&tokens), sub_a);
    assert_ne!(sub_a, subject.to_string(), "không lộ id danh tính thật");

    // --- Scenario "App xin thêm scope": chỉ hỏi phone, profile vẫn được giữ.
    let a2 = authorize(&user, &soundlab, "openid profile phone").await;
    let page = a2.consent_page.clone().expect("phải hỏi scope mới");
    assert_eq!(scope_rows(&page), ["phone"]);
    let a2 = answer_consent(&user, a2, "accept", &["phone"]).await;
    let t2 = exchange(&soundlab, &a2).await;
    assert_eq!(t2["scope"], "openid phone profile", "{t2}");

    // --- Scenario "Từ chối": app không nhận code.
    let mapapp = create_app("MapApp", serde_json::json!({"locale": {"required": true}})).await;
    let d = authorize(&user, &mapapp, "openid locale").await;
    let d = answer_consent(&user, d, "deny", &[]).await;
    let cb = d.callback.expect("về callback với lỗi");
    assert_eq!(query(&cb, "error").as_deref(), Some("access_denied"));
    assert!(query(&cb, "code").is_none());

    // --- Scenario "Sửa hồ sơ": đổi tên, app thấy tên mới ở lần gọi tiếp theo.
    let settings = get(&user, "/settings").await;
    let form = parse_group_form(&settings, "profile");
    let page = submit(
        &user,
        &form,
        &[
            ("traits.email", &email),
            ("traits.name", "Lan Nguyễn Thị"),
            ("traits.locale", "vi"),
            ("method", "profile"),
        ],
    )
    .await;
    assert!(page.contains("Đã lưu thay đổi."), "{page}");
    assert_eq!(me(&token_b, None).await.1["name"], "Lan Nguyễn Thị");

    // --- Trang "Ứng dụng đã kết nối" và nhật ký truy cập.
    let apps = get(&user, "/apps").await;
    assert!(
        apps.contains("SoundLab") && apps.contains("NoteApp"),
        "{apps}"
    );
    assert!(
        !apps.contains("MapApp"),
        "app bị từ chối không được liệt kê"
    );
    let detail = get(&user, &format!("/apps/{soundlab}")).await;
    assert!(detail.contains("Tên hiển thị và ảnh đại diện"), "{detail}");

    // --- Scenario "Thu hồi quyền".
    let form = parse_form_where(&apps, &format!("form[action=\"/apps/{soundlab}/revoke\"]"));
    let page = submit(&user, &form, &[]).await;
    assert!(page.contains("Đã thu hồi quyền."), "{page}");
    let (status, body) = me(&token_a, None).await;
    assert_eq!(status, 401);
    assert_eq!(body["error"], "invalid_token");
    assert_eq!(
        me(&token_b, None).await.0,
        200,
        "app khác không bị ảnh hưởng"
    );
    let again = authorize(&user, &soundlab, "openid profile").await;
    assert!(
        again.consent_page.is_some(),
        "lần mở sau phải hiện lại màn hình đồng ý"
    );
    let history = store::consent_history(&st.db, subject).await.unwrap();
    assert!(history
        .iter()
        .any(|r| r.action == "revoke" && r.client_id == soundlab));

    // --- Webhook `user.revoked` có chữ ký hợp lệ, chỉ mang `sub` riêng của app.
    feco_server::webhooks::deliver_due(&st.db, &st.http, &st.data_key)
        .await
        .unwrap();
    let got = hooks.lock().unwrap().clone();
    assert_eq!(got.len(), 1, "{got:?}");
    let (event, signature, body) = &got[0];
    assert_eq!(event, "user.revoked");
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    assert!(feco_server::webhooks::verify(
        &hook_secret,
        signature,
        body,
        now
    ));
    let payload: Value = serde_json::from_slice(body).unwrap();
    assert_eq!(payload["sub"], sub_a.as_str());
    assert!(!String::from_utf8_lossy(body).contains(&email));
}

/// Spec user-data-consent, "Xuất dữ liệu cá nhân": ZIP đủ nhóm dữ liệu, chỉ chủ tài khoản tải được.
#[tokio::test]
async fn personal_data_export() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("export");
    let user = app_browser();
    let form = parse_form(&get(&user, "/registration").await);
    submit(
        &user,
        &form,
        &[
            ("traits.email", &email),
            ("password", &password),
            ("method", "password"),
        ],
    )
    .await;
    assert!(login(&user, &email, &password).await.contains(&email));
    let app = create_app(
        "ExportApp",
        serde_json::json!({"profile": {"required": true}}),
    )
    .await;
    let a = authorize(&user, &app, "openid profile").await;
    let a = answer_consent(&user, a, "accept", &[]).await;
    let token = exchange(&app, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(me(&token, None).await.0, 200);

    let page = get(&user, "/account/export").await;
    let form = parse_form_where(&page, "form[action=\"/account/export\"]");
    let page = submit(&user, &form, &[]).await;
    assert!(page.contains("Đã nhận yêu cầu"), "{page}");
    let mail = wait_mail(&email, "Dữ liệu cá nhân").await;
    let link = Regex::new(r"http://127\.0\.0\.1:8080/account/export/[0-9a-f]{64}")
        .unwrap()
        .find(&mail)
        .expect("email có liên kết tải")
        .as_str()
        .to_owned();

    // Người khác (chưa đăng nhập) không tải được.
    let stranger = browser();
    let res = stranger.get(&link).send().await.unwrap();
    assert_ne!(
        res.headers()
            .get("content-type")
            .map(|v| v.to_str().unwrap()),
        Some("application/zip")
    );

    let res = user.get(&link).send().await.unwrap();
    assert_eq!(res.headers()["content-type"], "application/zip");
    let bytes = res.bytes().await.unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
    let mut names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "README.txt",
            "access_log_90_days.json",
            "builder_projects.json",
            "connected_apps.json",
            "consents.json",
            "invoices.json",
            "orders.json",
            "profile.json",
            "sessions.json"
        ]
    );
    let mut read = |n: &str| -> Value {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut zip.by_name(n).unwrap(), &mut s).unwrap();
        serde_json::from_str(&s).unwrap()
    };
    assert_eq!(read("profile.json")["traits"]["email"], email.as_str());
    assert_eq!(read("consents.json")[0]["client_id"], app.as_str());
    assert_eq!(
        read("access_log_90_days.json")[0]["client_id"],
        app.as_str()
    );
    assert_eq!(read("connected_apps.json")[0]["app_name"], "ExportApp");

    // File xuất được mã hóa khi lưu (spec platform-security, "Mã hóa khi truyền và khi lưu").
    let st = local_state();
    let (encrypted, head): (bool, Vec<u8>) = sqlx::query_as(
        "SELECT encrypted, substring(file from 1 for 4) FROM data_exports ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert!(encrypted);
    assert_ne!(&head[..2], b"PK", "file lưu không được là ZIP dạng rõ");
}

// ====================== Nhóm 4: bảo mật nền tảng ======================

async fn subject_of(email: &str) -> uuid::Uuid {
    kratos()
        .list_identities()
        .await
        .unwrap()
        .into_iter()
        .find(|i| i["traits"]["email"] == email)
        .and_then(|i| i["id"].as_str().and_then(|s| s.parse().ok()))
        .expect("có danh tính")
}

/// Spec platform-security, "Mã hóa khi truyền và khi lưu": mật khẩu băm Argon2id, khóa
/// webhook của nhà phát triển được mã hóa.
#[tokio::test]
async fn argon2id_passwords_and_encrypted_webhook_secrets() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("argon");
    register_and_login(&email, &password, UA_WINDOWS_CHROME).await;
    let id = subject_of(&email).await;
    let identity: Value = reqwest::Client::new()
        .get(format!(
            "http://127.0.0.1:4434/admin/identities/{id}?include_credential=password"
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let hash = identity["credentials"]["password"]["config"]["hashed_password"]
        .as_str()
        .expect("có mã băm mật khẩu");
    assert!(hash.starts_with("$argon2id$"), "{hash}");
    assert!(!hash.contains(&password));

    let st = local_state();
    let secret =
        store::register_webhook(&st.db, &st.data_key, "argon-app", "http://127.0.0.1:9/hook")
            .await
            .unwrap();
    let stored: String =
        sqlx::query_scalar("SELECT secret FROM app_webhooks WHERE client_id = 'argon-app'")
            .fetch_one(&st.db)
            .await
            .unwrap();
    assert!(stored.starts_with("enc:v1:"), "{stored}");
    assert!(!stored.contains(&secret));
}

/// Spec platform-security, "Nhật ký kiểm toán": ghi các thao tác nhạy cảm, không chứa bí
/// mật, không sửa được, chỉ xóa được bản ghi quá 1 năm.
#[tokio::test]
async fn audit_log_append_only_and_secret_free() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("audit");
    let c = register_and_login(&email, &password, UA_WINDOWS_CHROME).await;
    let subject = subject_of(&email).await;
    // Một lần đăng nhập sai và một lần đổi hồ sơ.
    let other = browser();
    login(&other, &email, "sai-mat-khau-hoan-toan").await;
    let settings = get(&c, "/settings").await;
    let form = parse_group_form(&settings, "profile");
    submit(
        &c,
        &form,
        &[
            ("traits.email", &email),
            ("traits.name", "Kiểm toán"),
            ("method", "profile"),
        ],
    )
    .await;

    let st = local_state();
    let actions: Vec<String> =
        sqlx::query_scalar("SELECT action FROM audit_log WHERE actor_id = $1 ORDER BY id")
            .bind(subject.to_string())
            .fetch_all(&st.db)
            .await
            .unwrap();
    assert!(actions.contains(&"auth.login".to_string()), "{actions:?}");
    assert!(
        actions.contains(&"account.profile_changed".to_string()),
        "{actions:?}"
    );
    let failed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'auth.login_failed' AND details->>'identifier_hash' = $1",
    )
    .bind(feco_server::audit::hash_identifier(&email))
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert_eq!(failed, 1);

    // Không có mật khẩu, token hay email dạng rõ của lần đăng nhập sai.
    let dump: String = sqlx::query_scalar("SELECT coalesce(string_agg(details::text || coalesce(target, ''), ' '), '') FROM audit_log")
        .fetch_one(&st.db)
        .await
        .unwrap();
    assert!(!dump.contains(&password));
    assert!(!dump.contains("sai-mat-khau-hoan-toan"));
    assert!(!dump.to_lowercase().contains("csrf"));

    // Scenario "Thử sửa nhật ký": cơ sở dữ liệu từ chối.
    let upd = sqlx::query("UPDATE audit_log SET action = 'x' WHERE actor_id = $1")
        .bind(subject.to_string())
        .execute(&st.db)
        .await;
    assert!(upd.unwrap_err().to_string().contains("append-only"));
    let del = sqlx::query("DELETE FROM audit_log WHERE actor_id = $1")
        .bind(subject.to_string())
        .execute(&st.db)
        .await;
    assert!(del.unwrap_err().to_string().contains("append-only"));
    let trunc = sqlx::query("TRUNCATE audit_log").execute(&st.db).await;
    assert!(trunc.is_err());

    // Lưu 1 năm: bản ghi quá 1 năm được tác vụ lưu trữ xóa, bản ghi mới thì không.
    sqlx::query(
        "INSERT INTO audit_log (at, actor_type, action) VALUES (now() - interval '366 days', 'system', 'test.old')",
    )
    .execute(&st.db)
    .await
    .unwrap();
    assert!(
        feco_server::audit::purge_older_than_one_year(&st.db)
            .await
            .unwrap()
            >= 1
    );
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE actor_id = $1")
        .bind(subject.to_string())
        .fetch_one(&st.db)
        .await
        .unwrap();
    assert!(remaining >= 2);
}

async fn mail_count(to: &str, subject: &str) -> usize {
    let list: Value = reqwest::Client::new()
        .get(format!("{MAILPIT}/api/v1/messages"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    list["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| {
            m["To"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|t| t["Address"] == to)
                && m["Subject"].as_str().is_some_and(|s| s.contains(subject))
        })
        .count()
}

/// Spec platform-security, "Phát hiện đăng nhập bất thường".
#[tokio::test]
async fn new_device_alert_and_not_me() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("device");
    let laptop = register_and_login(&email, &password, UA_WINDOWS_CHROME).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(
        mail_count(&email, "thiết bị mới").await,
        0,
        "lần đăng nhập đầu tiên không gửi cảnh báo"
    );
    // Đăng nhập lại cùng thiết bị: không cảnh báo.
    assert!(login(&browser(), &email, &password).await.contains(&email));

    // Thiết bị mới: có email kèm thông tin thiết bị và nút "Không phải tôi".
    let phone = browser_with(UA_LINUX_FIREFOX, "vi-VN");
    assert!(login(&phone, &email, &password).await.contains(&email));
    let mail = wait_mail(&email, "thiết bị mới").await;
    assert!(mail.contains("Firefox · Linux"), "{mail}");
    assert_eq!(mail_count(&email, "thiết bị mới").await, 1);
    let link = Regex::new(r"http://127\.0\.0\.1:8080/security/not-me/[0-9a-f]{64}")
        .unwrap()
        .find(&mail)
        .expect("có liên kết Không phải tôi")
        .as_str()
        .to_owned();

    // Chủ tài khoản bấm "Không phải tôi" từ trình duyệt bất kỳ.
    let owner = browser();
    let page = get(&owner, &link).await;
    let form = parse_form_where(&page, "form[action^=\"/security/not-me/\"]");
    let done = submit(&owner, &form, &[]).await;
    assert!(done.contains("Đã đăng xuất mọi thiết bị"), "{done}");
    assert!(get(&laptop, "/")
        .await
        .contains(r#"data-feco-auth="guest""#));
    assert!(get(&phone, "/").await.contains(r#"data-feco-auth="guest""#));
    // Liên kết chỉ dùng được một lần.
    assert!(get(&owner, &link).await.contains("Liên kết không hợp lệ"));
}

/// Spec platform-security, "Giới hạn tần suất": vượt hạn mức nhận 429 kèm Retry-After.
#[tokio::test]
async fn v1_me_rate_limit_per_user() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("rate");
    let user = app_browser();
    let form = parse_form(&get(&user, "/registration").await);
    submit(
        &user,
        &form,
        &[
            ("traits.email", &email),
            ("password", &password),
            ("method", "password"),
        ],
    )
    .await;
    assert!(login(&user, &email, &password).await.contains(&email));
    let app = create_app(
        "RateApp",
        serde_json::json!({"profile": {"required": true}}),
    )
    .await;
    let a = authorize(&user, &app, "openid profile").await;
    let a = answer_consent(&user, a, "accept", &[]).await;
    let token = exchange(&app, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();

    let http = reqwest::Client::new();
    let mut limited = None;
    for i in 1..=130 {
        let res = http
            .get(format!("{BASE}/v1/me"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        if res.status() == 429 {
            let retry: u64 = res.headers()["retry-after"]
                .to_str()
                .unwrap()
                .parse()
                .unwrap();
            let body: Value = res.json().await.unwrap();
            limited = Some((i, retry, body));
            break;
        }
        assert_eq!(res.status(), 200, "lần {i}");
    }
    let (i, retry, body) = limited.expect("phải bị giới hạn trước 130 lần");
    assert_eq!(i, 121, "hạn mức mặc định 120 lần/phút cho mỗi người dùng");
    assert!((1..=60).contains(&retry));
    assert_eq!(body["error"], "rate_limited");
}

async fn issue_launch_code(token: &str, client_id: &str) -> (u16, Value) {
    let res = reqwest::Client::new()
        .post(format!("{BASE}/v1/launch-codes"))
        .bearer_auth(token)
        .json(&serde_json::json!({ "client_id": client_id }))
        .send()
        .await
        .unwrap();
    (res.status().as_u16(), res.json().await.unwrap())
}

/// App con đổi mã khởi chạy: trả (mã HTTP, phản hồi, PKCE verifier).
async fn exchange_launch_code(code: &str, client_id: &str, scope: &str) -> (u16, Value, String) {
    let (verifier, challenge) = pkce();
    let res = reqwest::Client::new()
        .post(format!("{BASE}/v1/launch-codes/exchange"))
        .json(&serde_json::json!({
            "code": code,
            "client_id": client_id,
            "redirect_uri": APP_CALLBACK,
            "code_challenge": challenge,
            "scope": scope,
        }))
        .send()
        .await
        .unwrap();
    (res.status().as_u16(), res.json().await.unwrap(), verifier)
}

async fn audit_actions(target: &str) -> Vec<String> {
    let st = local_state();
    sqlx::query_scalar("SELECT action FROM audit_log WHERE target = $1 ORDER BY id")
        .bind(target)
        .fetch_all(&st.db)
        .await
        .unwrap()
}

/// Spec launcher, "Đăng nhập trong launcher" và "Mở app con và truyền phiên đăng nhập":
/// launcher đăng nhập không cần màn hình đồng ý, xin mã khởi chạy cho app; app đổi mã lấy token
/// đúng một lần; mã dùng lại, dùng sai app, hết hạn hoặc do app khác xin đều bị từ chối.
#[tokio::test]
async fn launcher_login_and_single_use_launch_codes() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let launcher = LAUNCHER.get().unwrap().clone();
    let (email, password) = unique("launch");
    let user = app_browser();
    let form = parse_form(&get(&user, "/registration").await);
    submit(
        &user,
        &form,
        &[
            ("traits.email", &email),
            ("traits.name", "Minh Trần"),
            ("password", &password),
            ("method", "password"),
        ],
    )
    .await;
    assert!(login(&user, &email, &password).await.contains(&email));

    // Launcher (bên thứ nhất): về thẳng callback, không có màn hình đồng ý.
    let a = authorize(&user, &launcher, "openid offline_access profile").await;
    assert!(a.consent_page.is_none(), "launcher không được hỏi đồng ý");
    let tokens = exchange(&launcher, &a).await;
    let launcher_token = tokens["access_token"].as_str().expect("token").to_owned();
    assert!(tokens["refresh_token"].is_string(), "{tokens}");
    let (status, me_body) = me(&launcher_token, None).await;
    assert_eq!((status, me_body["name"].as_str()), (200, Some("Minh Trần")));

    let scopes = serde_json::json!({
        "profile": {"required": true, "purpose_vi": "Hiển thị tên", "purpose_en": "Show your name"}
    });
    let soundlab = create_app("SoundLab", scopes.clone()).await;
    let other = create_app("OtherApp", scopes).await;

    // Chưa từng đồng ý cho SoundLab: mã khởi chạy không tự cấp quyền mới.
    let (status, body) = issue_launch_code(&launcher_token, &soundlab).await;
    assert_eq!(status, 200, "{body}");
    let (status, body, _) =
        exchange_launch_code(body["code"].as_str().unwrap(), &soundlab, "openid profile").await;
    assert_eq!(
        (status, body["error"].as_str()),
        (403, Some("consent_required"))
    );

    // Người dùng đồng ý một lần qua trình duyệt.
    let a = authorize(&user, &soundlab, "openid profile").await;
    let a = answer_consent(&user, a, "accept", &[]).await;
    let interactive = exchange(&soundlab, &a).await;
    let pairwise_sub = id_token_sub(&interactive);

    // Mở SoundLab từ launcher: đổi mã lấy code, rồi đổi code lấy token bằng PKCE verifier.
    let (status, issued) = issue_launch_code(&launcher_token, &soundlab).await;
    assert_eq!((status, issued["expires_in"].as_u64()), (200, Some(60)));
    let code = issued["code"].as_str().unwrap().to_owned();
    let (status, body, verifier) = exchange_launch_code(&code, &soundlab, "openid profile").await;
    assert_eq!(status, 200, "{body}");
    let callback = url::Url::parse(&format!(
        "{APP_CALLBACK}?code={}",
        body["authorization_code"].as_str().unwrap()
    ))
    .unwrap();
    let tokens = exchange(
        &soundlab,
        &Authorize {
            verifier,
            consent_page: None,
            callback: Some(callback),
        },
    )
    .await;
    assert_eq!(tokens["scope"], "openid profile", "{tokens}");
    assert_eq!(
        id_token_sub(&tokens),
        pairwise_sub,
        "vẫn là định danh riêng của app"
    );
    let (status, me_body) = me(tokens["access_token"].as_str().unwrap(), None).await;
    assert_eq!((status, me_body["name"].as_str()), (200, Some("Minh Trần")));

    // Scenario "Mã bị dùng lại": máy chủ từ chối và ghi sự kiện bảo mật.
    let (status, body, _) = exchange_launch_code(&code, &soundlab, "openid profile").await;
    assert_eq!(
        (status, body["error"].as_str()),
        (400, Some("invalid_grant"))
    );
    let actions = audit_actions(&soundlab).await;
    assert!(
        actions.contains(&"launch_code.reuse".to_owned()),
        "{actions:?}"
    );
    assert!(
        actions.contains(&"launch_code.exchange".to_owned()),
        "{actions:?}"
    );

    // Mã của SoundLab bị app khác dùng: từ chối, và mã bị đốt luôn.
    let (_, issued) = issue_launch_code(&launcher_token, &soundlab).await;
    let code = issued["code"].as_str().unwrap().to_owned();
    let (status, _, _) = exchange_launch_code(&code, &other, "openid profile").await;
    assert_eq!(status, 400);
    let (status, _, _) = exchange_launch_code(&code, &soundlab, "openid profile").await;
    assert_eq!(status, 400, "mã đã bị đốt");
    assert!(audit_actions(&soundlab)
        .await
        .contains(&"launch_code.client_mismatch".to_owned()));

    // Hết 60 giây: từ chối.
    let (_, issued) = issue_launch_code(&launcher_token, &soundlab).await;
    let code = issued["code"].as_str().unwrap().to_owned();
    let st = local_state();
    sqlx::query(
        "UPDATE launch_codes SET expires_at = now() - interval '1 second'
         WHERE client_id = $1 AND used_at IS NULL",
    )
    .bind(&soundlab)
    .execute(&st.db)
    .await
    .unwrap();
    let (status, _, _) = exchange_launch_code(&code, &soundlab, "openid profile").await;
    assert_eq!(status, 400);

    // Chỉ token của launcher được xin mã; app con không xin được mã cho app khác.
    let app_token = tokens["access_token"].as_str().unwrap();
    let (status, body) = issue_launch_code(app_token, &other).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (403, Some("launcher_only"))
    );
    let (status, body) = issue_launch_code(&launcher_token, "khong-ton-tai").await;
    assert_eq!(
        (status, body["error"].as_str()),
        (404, Some("unknown_client"))
    );
}

// ---------- Nhóm 7: danh mục Store (spec app-catalog) ----------

async fn register_in(user: &reqwest::Client, email: &str, password: &str, name: &str) {
    let form = parse_form(&get(user, "/registration").await);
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

async fn catalog_ids(query: &str) -> Vec<String> {
    let body: Value = reqwest::Client::new()
        .get(format!("{BASE}/v1/catalog?{query}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["apps"]
        .as_array()
        .expect("apps")
        .iter()
        .map(|a| a["id"].as_str().unwrap().to_owned())
        .collect()
}

fn catalog_app(id: &str, client_id: &str, name: &str) -> feco_server::catalog::AppInput {
    feco_server::catalog::AppInput {
        id: id.into(),
        client_id: client_id.into(),
        name: name.into(),
        developer: "Công ty Ví Dụ".into(),
        license: "MIT".into(),
        category: "Giáo dục".into(),
        summary: "Ghi chép và ôn tập".into(),
        description: "Mô tả dài".into(),
        ..Default::default()
    }
}

fn version(v: &str, platform: &str) -> feco_server::catalog::VersionInput {
    feco_server::catalog::VersionInput {
        version: v.into(),
        platform: platform.into(),
        size_bytes: 12 * 1_048_576,
        tuf_target: format!("app-{v}-{platform}.zip"),
        changelog: format!("Thay đổi của bản {v}"),
    }
}

/// Thay đổi hide-local-ai-and-binhai, "Tạm ẩn app khỏi Cửa hàng": máy chủ với
/// `FECO_HIDDEN_APPS` và `FECO_LOCAL_AI=false` bỏ app bị ẩn (và gói Local AI) khỏi V-Store, tìm
/// kiếm, Thư viện, `/v1/catalog`, `/v1/library`; trang và API chi tiết trả 404; app khác vẫn hiện.
#[tokio::test]
async fn hidden_apps_end_to_end() {
    use feco_server::catalog;
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let state = local_state();
    let tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let hidden_app = format!("an-app-{tag}");
    let local_ai_model = format!("veco-local-ai-e2e-{tag}");
    let shown_app = format!("hien-app-{tag}");
    for (id, name) in [
        (&hidden_app, format!("Văn Phòng Ẩn {tag}")),
        (&local_ai_model, format!("Mô Hình Ẩn {tag}")),
        (&shown_app, format!("Sổ Hiện {tag}")),
    ] {
        catalog::upsert_app(
            &state.db,
            &state.catalog,
            &catalog_app(id, &format!("client-{id}"), &name),
        )
        .await
        .unwrap();
        catalog::release_version(
            &state.db,
            &state.catalog,
            id,
            &version("1.0.0", "windows-x64"),
        )
        .await
        .unwrap();
    }
    let mut hidden = local_state();
    hidden.local_ai_enabled = false;
    hidden.hidden_apps = vec![format!("an-app-{tag}*")];
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hidden_base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(
            listener,
            router(std::sync::Arc::new(hidden))
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });
    let at = |p: &str| format!("{hidden_base}{p}");
    let anon = reqwest::Client::new();

    // V-Store và tìm kiếm.
    let store = get(&anon, &at(&format!("/store?q={tag}"))).await;
    assert!(store.contains(&shown_app), "{store}");
    assert!(
        !store.contains(&hidden_app) && !store.contains(&local_ai_model),
        "{store}"
    );
    for path in [
        format!("/store/{hidden_app}"),
        format!("/store/{hidden_app}/icon.png"),
        format!("/store/{local_ai_model}"),
    ] {
        assert_eq!(
            anon.get(at(&path)).send().await.unwrap().status(),
            404,
            "{path}"
        );
    }
    assert_eq!(
        anon.get(at(&format!("/store/{shown_app}")))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    // Trang chủ: "Ứng dụng nổi bật" và "Sắp ra mắt" không có app bị ẩn (kể cả gói Local AI).
    let home = get(&anon, &at("/")).await;
    let featured = home
        .split("id=\"featured\"")
        .nth(1)
        .map(|s| s.split("</section>").next().unwrap_or(""))
        .unwrap_or("");
    for href in featured.split("href=\"/store/").skip(1) {
        let id = href.split(['"', '/', '?']).next().unwrap();
        assert!(
            !id.starts_with(&format!("an-app-{tag}")) && !id.starts_with("veco-local-ai"),
            "app ẩn trong Ứng dụng nổi bật: {id}"
        );
    }
    assert!(
        !home.contains(&format!("/store/{hidden_app}"))
            && !home.contains(&format!("/store/{local_ai_model}")),
        "{home}"
    );
    // API danh mục.
    let list: Value = anon
        .get(at(&format!("/v1/catalog?q={tag}")))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ids: Vec<&str> = list["apps"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["id"].as_str())
        .collect();
    assert_eq!(ids, [shown_app.as_str()], "{list}");
    assert_eq!(list["local_ai"], false);
    assert_eq!(
        list["hidden_apps"],
        serde_json::json!([format!("an-app-{tag}*"), "veco-local-ai", "veco-local-ai-*"])
    );
    let res = anon
        .get(at(&format!("/v1/catalog/{hidden_app}")))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<Value>().await.unwrap()["error"], "app_hidden");
    assert_eq!(
        anon.get(at(&format!("/v1/catalog/{shown_app}")))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    // Thư viện: app đã cài bị ẩn không hiện.
    let (email, password) = unique("an-app");
    let user = app_browser();
    register_in(&user, &email, &password, "Lê Ẩn App").await;
    let subject = subject_of(&email).await;
    for id in [&hidden_app, &shown_app] {
        catalog::record_install(&state.db, subject, id, Some("1.0.0"))
            .await
            .unwrap();
    }
    let library = get(&user, &at("/library")).await;
    assert!(library.contains(&shown_app), "{library}");
    assert!(!library.contains(&hidden_app), "{library}");
    let launcher = LAUNCHER.get().unwrap().clone();
    let a = authorize(&user, &launcher, "openid offline_access profile").await;
    let token = exchange(&launcher, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let lib: Value = anon
        .get(at("/v1/library"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ids: Vec<&str> = lib["apps"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["id"].as_str())
        .collect();
    assert!(ids.contains(&shown_app.as_str()), "{lib}");
    assert!(!ids.contains(&hidden_app.as_str()), "{lib}");

    // Máy chủ chính (không ẩn gì): cả ba app hiện.
    let main: Value = anon
        .get(format!("{BASE}/v1/catalog?q={tag}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(main["apps"].as_array().unwrap().len(), 3, "{main}");
    assert_eq!(main["local_ai"], true);
    assert_eq!(main["hidden_apps"], serde_json::json!([]));
}

/// Spec app-catalog: chỉ hiện app đã duyệt, tìm không dấu và lọc, trang chi tiết có scope trước
/// nút cài, nhãn "Của V-Eco", đánh giá chỉ cho người đã cài, nhà phát triển trả lời, báo cáo vi
/// phạm có email kết quả, nhận xét vi phạm bị ẩn, app bị gỡ biến mất trong 5 phút.
#[tokio::test]
async fn catalog_search_detail_reviews_reports_and_removal() {
    use feco_server::catalog;
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
        .to_string();

    // Nhà phát triển và người dùng.
    let (dev_email, dev_password) = unique("dev");
    let developer = app_browser();
    register_in(&developer, &dev_email, &dev_password, "Nhà phát triển").await;
    let dev_subject = subject_of(&dev_email).await;
    let (email, password) = unique("store");
    let user = app_browser();
    register_in(&user, &email, &password, "Hà Linh").await;

    let client_id = create_app(
        "SoundLab",
        serde_json::json!({
            "profile": {"required": true, "purpose_vi": "Hiển thị trên bản nhạc bạn chia sẻ", "purpose_en": "Shown on tracks you share"},
            "email": {"required": false, "purpose_vi": "Gửi bản tin", "purpose_en": "Newsletter"}
        }),
    )
    .await;
    let notebook = format!("so-tay-{stamp}");
    let paid = format!("paid-{stamp}");
    let builder = format!("f-builder-{stamp}");
    let draft = format!("draft-{stamp}");
    let mut a = catalog_app(&notebook, &client_id, "Sổ tay Học tập");
    a.owner_subject = Some(dev_subject);
    a.developer = format!("Nhà PT {stamp}");
    catalog::upsert_app(&st.db, &st.catalog, &a).await.unwrap();
    catalog::release_version(
        &st.db,
        &st.catalog,
        &notebook,
        &version("1.1.0", "windows-x64"),
    )
    .await
    .unwrap();
    catalog::release_version(
        &st.db,
        &st.catalog,
        &notebook,
        &version("1.2.0", "windows-x64"),
    )
    .await
    .unwrap();
    let mut b = catalog_app(&paid, &client_id, &format!("Studio {stamp}"));
    b.price_vnd = 49_000;
    b.developer_verified = true;
    catalog::upsert_app(&st.db, &st.catalog, &b).await.unwrap();
    catalog::release_version(&st.db, &st.catalog, &paid, &version("2.0.0", "macos-arm64"))
        .await
        .unwrap();
    let mut c = catalog_app(&builder, &client_id, &format!("VietBuilder {stamp}"));
    c.first_party = true;
    catalog::upsert_app(&st.db, &st.catalog, &c).await.unwrap();
    catalog::release_version(
        &st.db,
        &st.catalog,
        &builder,
        &version("0.1.0", "windows-x64"),
    )
    .await
    .unwrap();
    // App chưa có phiên bản nào qua kiểm duyệt: không hiện.
    catalog::upsert_app(
        &st.db,
        &st.catalog,
        &catalog_app(&draft, &client_id, &format!("Nháp {stamp}")),
    )
    .await
    .unwrap();

    // --- "Tìm không dấu": "so tay hoc tap" tìm ra "Sổ tay Học tập".
    assert!(catalog_ids("q=so%20tay%20hoc%20tap")
        .await
        .contains(&notebook));
    assert!(
        catalog_ids("q=S%E1%BB%94%20TAY").await.contains(&notebook),
        "SỔ TAY"
    );
    assert!(
        catalog_ids(&format!("q=nha%20pt%20{stamp}"))
            .await
            .contains(&notebook),
        "theo nhà phát triển"
    );
    // Bộ lọc.
    let paid_ids = catalog_ids(&format!("q={stamp}&price=paid")).await;
    assert_eq!(paid_ids, vec![paid.clone()]);
    assert_eq!(
        catalog_ids(&format!("q={stamp}&os=macos")).await,
        vec![paid.clone()]
    );
    // linux-app-packages, scenario "Lọc app Linux": chỉ VietBuilder có gói linux-x64.
    catalog::release_version(
        &st.db,
        &st.catalog,
        &builder,
        &version("0.2.0", "linux-x64"),
    )
    .await
    .unwrap();
    assert_eq!(
        catalog_ids(&format!("q={stamp}&os=linux")).await,
        vec![builder.clone()]
    );
    let list = reqwest::get(format!("{BASE}/store?q={stamp}&os=linux"))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        list.contains(r#"<option value="linux" selected>Linux</option>"#),
        "{list}"
    );
    assert!(get(&user, &format!("/store/{builder}"))
        .await
        .contains("Linux (x64)"));
    assert_eq!(
        catalog_ids(&format!("q={stamp}&verified=1")).await,
        vec![paid.clone()]
    );
    let free = catalog_ids(&format!("q={stamp}&price=free&os=windows")).await;
    assert!(free.contains(&notebook) && free.contains(&builder) && !free.contains(&paid));
    assert!(
        !catalog_ids(&format!("q={stamp}")).await.contains(&draft),
        "chưa duyệt"
    );
    let res = reqwest::get(format!("{BASE}/store/{draft}")).await.unwrap();
    assert_eq!(res.status(), 404);

    // --- Trang chi tiết: scope và mục đích trước nút cài; license; chính sách; lịch sử.
    let page = get(&user, &format!("/store/{notebook}")).await;
    // Mỗi dòng: tên dữ liệu, nhãn bắt buộc bằng chữ, rồi mục đích.
    let scope_line = concat!(
        r#"<span class="scope-row__name">Tên hiển thị và ảnh đại diện</span>"#,
        r#"<span class="scope-tag scope-tag--req">bắt buộc</span>"#
    );
    let scope_at = page
        .find(scope_line)
        .unwrap_or_else(|| panic!("thiếu scope:\n{page}"));
    assert!(page[scope_at..].contains("Hiển thị trên bản nhạc bạn chia sẻ"));
    assert!(scope_at < page.find("Cài bằng VietLauncher").expect("nút cài"));
    assert!(page.contains(concat!(
        r#"<span class="scope-row__name">Địa chỉ email</span>"#,
        r#"<span class="scope-tag">không bắt buộc</span>"#
    )));
    assert!(page.contains("Gửi bản tin"));
    assert!(page.contains("https://app.example/privacy") && page.contains("MIT"));
    assert!(page.contains("1.2.0") && page.contains("Thay đổi của bản 1.1.0"));
    assert!(page.contains("quyền như mọi ứng dụng khác"));
    let detail: Value = reqwest::get(format!("{BASE}/v1/catalog/{notebook}"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(detail["latest_version"], "1.2.0");
    assert_eq!(detail["scopes"][0]["required"], true);
    // "Nhãn app của nền tảng".
    let page = get(&user, &format!("/store/{builder}")).await;
    assert!(page.contains("Của V-Eco") && page.contains(scope_line));
    assert!(page.contains("https://app.example/privacy"));

    // --- "Chưa cài app": không đánh giá được.
    let page = get(&user, &format!("/store/{notebook}")).await;
    let review_form = parse_form_where(&page, "#review-form");
    let page = submit(
        &user,
        &review_form,
        &[("rating", "2"), ("body", "Hay treo máy")],
    )
    .await;
    assert!(
        page.contains("Bạn cần cài app trước khi đánh giá"),
        "{page}"
    );

    // Launcher báo đã cài (chỉ token của launcher được báo).
    let launcher = LAUNCHER.get().unwrap().clone();
    let a = authorize(&user, &launcher, "openid offline_access profile").await;
    let launcher_token = exchange(&launcher, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let install = |token: String, app: String| async move {
        reqwest::Client::new()
            .post(format!("{BASE}/v1/catalog/installs"))
            .bearer_auth(token)
            .json(&serde_json::json!({ "app_id": app }))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16()
    };
    assert_eq!(install(launcher_token.clone(), notebook.clone()).await, 204);
    assert_eq!(
        install(launcher_token.clone(), format!("khong-co-{stamp}")).await,
        404
    );

    let page = submit(
        &user,
        &review_form,
        &[("rating", "2"), ("body", "Hay treo máy")],
    )
    .await;
    assert!(
        page.contains("Đã lưu nhận xét") && page.contains("★★☆☆☆"),
        "{page}"
    );
    assert!(page.contains("Hà Linh") && page.contains("Hay treo máy"));
    let review_id = catalog::reviews(&st.db, &notebook).await.unwrap()[0].id;

    // Người không phải nhà phát triển không trả lời được (và không thấy biểu mẫu trả lời).
    assert!(!page.contains("/reply\""));
    let csrf_form = parse_form_where(&page, "#review-form");
    let mut fake = csrf_form.fields.clone();
    fake.push(("body".into(), "Mạo danh".into()));
    let body = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fake.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .finish();
    let res = user
        .post(format!("{BASE}/store/{notebook}/reviews/{review_id}/reply"))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 403);

    // --- "Nhà phát triển trả lời": hiện ngay dưới nhận xét, nhãn "Nhà phát triển".
    let page = get(&developer, &format!("/store/{notebook}")).await;
    let reply_form = parse_form_where(
        &page,
        &format!("form[action=\"/store/{notebook}/reviews/{review_id}/reply\"]"),
    );
    let page = submit(
        &developer,
        &reply_form,
        &[("body", "Đã sửa ở bản 1.2.1, cảm ơn bạn")],
    )
    .await;
    let review_at = page.find("Hay treo máy").expect("nhận xét");
    let reply_at = page.find("Đã sửa ở bản 1.2.1").expect("trả lời");
    assert!(review_at < reply_at);
    assert!(page[review_at..reply_at].contains("Nhà phát triển"));

    // --- "Báo cáo vi phạm bản quyền": vào hàng chờ, người báo cáo nhận email khi xử lý.
    let page = get(&user, &format!("/store/{paid}")).await;
    let report_form = parse_form_where(&page, "#report-form");
    let page = submit(
        &user,
        &report_form,
        &[
            ("reason", "copyright"),
            ("details", "Sao chép giao diện của app khác"),
        ],
    )
    .await;
    assert!(page.contains("Đã gửi báo cáo"), "{page}");
    let queue = catalog::open_reports(&st.db).await.unwrap();
    let report = queue
        .iter()
        .find(|r| r.app_id == paid)
        .expect("báo cáo trong hàng chờ");
    assert_eq!(report.reason, "copyright");
    assert!(feco_server::store_web::resolve_and_notify(
        &st,
        report.id,
        true,
        "Đã gỡ phiên bản vi phạm"
    )
    .await
    .unwrap());
    let mail = wait_mail(&email, "Kết quả xử lý báo cáo").await;
    assert!(
        mail.contains(&paid) && mail.contains("Đã gỡ phiên bản vi phạm"),
        "{mail}"
    );

    // Nhận xét vi phạm bị ẩn sau khi quản trị viên xác nhận báo cáo.
    let page = get(&developer, &format!("/store/{notebook}")).await;
    let report_review = parse_form_where(
        &page,
        &format!("#review-{review_id} form[action=\"/store/{notebook}/report\"]"),
    );
    submit(
        &developer,
        &report_review,
        &[("reason", "inappropriate"), ("details", "Spam")],
    )
    .await;
    let report = catalog::open_reports(&st.db)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.review_id == Some(review_id))
        .expect("báo cáo nhận xét");
    feco_server::store_web::resolve_and_notify(&st, report.id, true, "Ẩn nhận xét")
        .await
        .unwrap();
    let page = get(&user, &format!("/store/{notebook}")).await;
    assert!(!page.contains("Hay treo máy"), "nhận xét đã bị ẩn");

    // --- "App bị gỡ": biến khỏi tìm kiếm và trang danh mục trong tối đa 5 phút (đo thời gian).
    // Tìm một lần để kết quả nằm trong bộ nhớ đệm của máy chủ, rồi gỡ từ một tiến trình khác
    // (như khi chạy nhiều bản veco-server).
    let q = "q=so%20tay&category=Gi%C3%A1o%20d%E1%BB%A5c&os=windows".to_owned();
    assert!(catalog_ids(&q).await.contains(&notebook));
    let started = std::time::Instant::now();
    assert!(
        catalog::remove_app(&st.db, &st.catalog, &notebook, "FakeCleaner")
            .await
            .unwrap()
    );
    let res = reqwest::get(format!("{BASE}/store/{notebook}"))
        .await
        .unwrap();
    assert_eq!(res.status(), 404, "trang chi tiết không còn ngay");
    while catalog_ids(&q).await.contains(&notebook) {
        assert!(
            started.elapsed() < Duration::from_secs(5 * 60),
            "quá 5 phút"
        );
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let elapsed = started.elapsed();
    eprintln!("app bị gỡ biến khỏi kết quả tìm kiếm sau {elapsed:?}");
    assert!(elapsed <= catalog::CACHE_TTL + Duration::from_secs(5));
    let list = get(&user, "/store?q=so+tay").await;
    assert!(!list.contains(&format!("/store/{notebook}")));
}

// ---------- Nhóm 8: cổng nhà phát triển (spec developer-portal) ----------

fn csrf_of(page: &str) -> String {
    Regex::new(r#"name="feco_csrf" value="([^"]+)""#)
        .unwrap()
        .captures(page)
        .unwrap_or_else(|| panic!("trang không có token CSRF:\n{page}"))[1]
        .to_owned()
}

/// Gửi một biểu mẫu; trả mã HTTP và nội dung trang cuối cùng (sau chuyển hướng).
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

async fn enable_totp(c: &reqwest::Client) {
    let settings = get(c, "/settings").await;
    let secret = text_of(&settings, "code#totp_secret_key");
    let form = parse_group_form(&settings, "totp");
    let page = submit(
        c,
        &form,
        &[("totp_code", &totp_now(&secret)), ("method", "totp")],
    )
    .await;
    assert!(page.contains("Đã lưu thay đổi."), "{page}");
}

/// Người dùng đủ điều kiện làm nhà phát triển: email đã xác minh, đã bật TOTP.
async fn developer_user(prefix: &str, name: &str) -> (reqwest::Client, String) {
    let (email, password) = unique(prefix);
    let c = app_browser();
    register_in(&c, &email, &password, name).await;
    grant_developer(&email).await;
    verify_email(&c, &email).await;
    enable_totp(&c).await;
    (c, email)
}

/// Cấp vai trò Lập trình viên (thay đổi platform-roles) như người vận hành làm bằng
/// `veco-catalog role-set`.
async fn grant_developer(email: &str) {
    feco_server::roles::set_role(
        &local_state().db,
        subject_of(email).await,
        email,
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
}

fn app_manifest(app_id: &str, version: &str) -> String {
    format!(
        r#"id = "{app_id}"
name = "SoundLab"
version = "{version}"
license = "MIT"
privacy_policy = "https://soundlab.example/privacy"
summary = "Thu âm và phối nhạc"
category = "Âm nhạc"

[[platforms]]
os = "windows"
arch = "x64"
entry = "SoundLab.exe"

[scopes.profile]
required = true
purpose = "Hiển thị trên bản nhạc bạn chia sẻ"
purpose_en = "Shown on tracks you share"

[scopes.email]
purpose = "Gửi bản tin"

[permissions]
network = true
microphone = true
"#
    )
}

/// Thư mục `dist/` chứa tệp chạy Windows đã ký hoặc chưa ký.
fn dist(root: &std::path::Path, signed: bool) -> std::path::PathBuf {
    let dir = root.join(if signed {
        "dist-signed"
    } else {
        "dist-unsigned"
    });
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("SoundLab.exe"),
        feco_server::codesign::fixtures::pe(signed),
    )
    .unwrap();
    dir
}

async fn f_dev_publish(
    manifest: &std::path::Path,
    package: &std::path::Path,
    token: &str,
) -> Result<String, String> {
    let args: Vec<String> = [
        "publish",
        "--manifest",
        &manifest.to_string_lossy(),
        "--package",
        &package.to_string_lossy(),
        "--server",
        BASE,
        "--token",
        token,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    f_dev::run(&args).await
}

async fn rollout_version(app_id: &str, device: &str) -> String {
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

/// Người duyệt V-Eco phát hành phiên bản đã duyệt tới mọi người dùng (thay đổi
/// repo-linked-submission: nhà phát triển không còn tự phát hành).
async fn reviewer_release(st: &AppState, version: uuid::Uuid) {
    feco_server::developer::release(st, version, "nguoi-duyet@vietsoft.test")
        .await
        .unwrap();
}

/// Spec developer-portal: đăng ký (email đã xác minh, 2FA, thỏa thuận), xác minh tên miền bằng
/// DNS TXT, client ID và địa chỉ chuyển hướng, nhóm và vai trò, manifest, nộp gói bằng `v-dev`
/// (đã ký và chưa ký), phát hành dần 10%, số liệu tổng hợp, xóa app.
#[tokio::test]
async fn developer_portal_end_to_end() {
    use feco_server::developer;
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let stamp = (SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
        % 1_000_000_000_000)
        .to_string();
    let app_id = format!("soundlab-{stamp}");
    let domain = format!("acme-{stamp}.vn");
    let work = tempfile::tempdir().unwrap();

    // --- 8.1 Đăng ký: cần email đã xác minh và xác thực hai lớp.
    let (email, password) = unique("owner");
    let owner = app_browser();
    register_in(&owner, &email, &password, "Chủ Acme").await;
    grant_developer(&email).await;
    let page = get(&owner, "/developer").await;
    assert!(
        page.contains("Bạn cần xác minh email trước khi đăng ký nhà phát triển"),
        "{page}"
    );
    verify_email(&owner, &email).await;
    let page = get(&owner, "/developer").await;
    assert!(page.contains("Bạn cần bật xác thực hai lớp"), "{page}");
    enable_totp(&owner).await;
    let page = get(&owner, "/developer").await;
    let form = parse_form_where(&page, "#register-form");
    let page = submit(
        &owner,
        &form,
        &[
            ("kind", "organization"),
            ("display_name", &format!("Acme {stamp}")),
            ("legal_name", "Công ty TNHH Acme"),
            ("business_id", "0101234567"),
            ("domain", &domain),
        ],
    )
    .await;
    assert!(
        page.contains("Đã đăng ký nhà phát triển") && page.contains("Chủ sở hữu"),
        "{page}"
    );
    let csrf = csrf_of(&page);
    let new_app: [(&str, &str); 4] = [
        ("app_id", &app_id),
        ("name", "SoundLab"),
        ("kind", "desktop"),
        ("redirects", APP_CALLBACK),
    ];

    // Scenario "Chưa chấp nhận thỏa thuận".
    let (status, body) = post(&owner, "/developer/apps", &csrf, &new_app).await;
    assert_eq!(status, 403, "{body}");
    assert!(
        body.contains("Bạn cần đọc và chấp nhận Thỏa thuận nhà phát triển trước"),
        "{body}"
    );
    let (_, page) = post(
        &owner,
        "/developer/agreement",
        &csrf,
        &[("accept_agreement", "on")],
    )
    .await;
    assert!(
        page.contains("Đã ghi nhận việc chấp nhận thỏa thuận"),
        "{page}"
    );
    let (version, accepted): (Option<String>, Option<time::OffsetDateTime>) = sqlx::query_as(
        "SELECT agreement_version, agreement_accepted_at FROM developer_accounts WHERE domain = $1",
    )
    .bind(&domain)
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert_eq!(version.as_deref(), Some(developer::AGREEMENT_VERSION));
    assert!(accepted.is_some(), "ghi thời điểm chấp nhận");

    // Scenario "Xác minh tên miền".
    let txt = text_of(&page, "#txt-record");
    assert!(txt.starts_with("feco-domain-verification="), "{txt}");
    let (status, body) = post(&owner, "/developer/domain", &csrf, &[]).await;
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("Chưa thấy bản ghi TXT"), "{body}");
    DNS.get()
        .unwrap()
        .lock()
        .unwrap()
        .insert(domain.clone(), vec!["v=spf1 -all".into(), txt.clone()]);
    let (_, page) = post(&owner, "/developer/domain", &csrf, &[]).await;
    assert!(
        page.contains("Tên miền đã được xác minh") && page.contains("id=\"verified\""),
        "{page}"
    );

    // --- 8.2 Client ID và địa chỉ chuyển hướng.
    let (_, page) = post(&owner, "/developer/apps", &csrf, &new_app).await;
    let client_id = text_of(&page, "#client-id");
    assert!(
        !page.contains("id=\"secret\""),
        "app desktop không có secret"
    );
    let http = reqwest::Client::new();
    let client: Value = http
        .get(format!("{HYDRA_ADMIN}/admin/clients/{client_id}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(client["token_endpoint_auth_method"], "none");
    assert_eq!(client["redirect_uris"][0], APP_CALLBACK);
    let (status, body) = post(
        &owner,
        &format!("/developer/apps/{app_id}/secret"),
        &csrf,
        &[],
    )
    .await;
    assert_eq!(status, 400, "{body}");

    // Scenario "Địa chỉ chuyển hướng lạ": Hydra không cấp mã.
    let (_, challenge) = pkce();
    let mut url = url::Url::parse(&format!("{HYDRA_PUBLIC}/oauth2/auth")).unwrap();
    url.query_pairs_mut()
        .append_pair("client_id", &client_id)
        .append_pair("response_type", "code")
        .append_pair("scope", "openid")
        .append_pair("redirect_uri", "http://127.0.0.1:9999/chua-dang-ky")
        .append_pair("state", "trang-thai-du-dai")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    let res = owner.get(url).send().await.unwrap();
    let (final_url, redirected_to) = (
        res.url().to_string(),
        res.headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned(),
    );
    let body = res.text().await.unwrap();
    assert!(!final_url.contains("code=") && !redirected_to.contains("code="));
    assert!(
        final_url.contains("error") || body.contains("redirect"),
        "Hydra phải từ chối: {final_url}\n{body}"
    );

    // App có máy chủ riêng: client secret hiện một lần và xoay vòng được.
    let server_app = format!("api-{stamp}");
    let (_, page) = post(
        &owner,
        "/developer/apps",
        &csrf,
        &[
            ("app_id", &server_app),
            ("name", "SoundLab API"),
            ("kind", "server"),
            ("redirects", "https://soundlab.example/cb"),
        ],
    )
    .await;
    let server_client = text_of(&page, "#client-id");
    let secret_1 = text_of(&page, "#secret code");
    let (_, page) = post(
        &owner,
        &format!("/developer/apps/{server_app}/secret"),
        &csrf,
        &[],
    )
    .await;
    let secret_2 = text_of(&page, "#secret code");
    assert_ne!(secret_1, secret_2);
    let token_error = |secret: String| {
        let http = http.clone();
        let server_client = server_client.clone();
        async move {
            let v: Value = http
                .post(format!("{HYDRA_PUBLIC}/oauth2/token"))
                .basic_auth(&server_client, Some(&secret))
                .header("content-type", "application/x-www-form-urlencoded")
                .body("grant_type=refresh_token&refresh_token=khong-co")
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            v["error"].as_str().unwrap_or_default().to_owned()
        }
    };
    assert_eq!(
        token_error(secret_1).await,
        "invalid_client",
        "secret cũ hết hiệu lực"
    );
    assert_ne!(
        token_error(secret_2).await,
        "invalid_client",
        "secret mới được chấp nhận"
    );

    // Nhóm và vai trò: mời một người Phát triển và một người Quản trị.
    let (dev_c, dev_email) = developer_user("dev", "Dev Acme").await;
    let (adm_c, adm_email) = developer_user("adm", "Admin Acme").await;
    for (invitee, role) in [(&dev_email, "developer"), (&adm_email, "admin")] {
        let (_, page) = post(
            &owner,
            "/developer/members",
            &csrf,
            &[("email", invitee), ("role", role)],
        )
        .await;
        assert!(page.contains("Đã gửi lời mời"), "{page}");
    }
    assert!(wait_mail(&dev_email, "Lời mời vào nhóm nhà phát triển")
        .await
        .contains("Phát triển"));
    for c in [&dev_c, &adm_c] {
        let page = get(c, "/developer").await;
        let form = parse_form_where(&page, "form.invitation");
        let page = submit(c, &form, &[]).await;
        assert!(page.contains("Bạn đã tham gia nhóm"), "{page}");
    }
    let dev_page = get(&dev_c, "/developer").await;
    assert_eq!(text_of(&dev_page, "#role"), "Phát triển");
    let csrf_dev = csrf_of(&dev_page);
    let csrf_adm = csrf_of(&get(&adm_c, "/developer").await);

    // --- 8.3 Manifest: scenario "Thiếu mục đích của scope" (qua cổng web).
    let manifest_path = format!("/developer/apps/{app_id}/manifest");
    let bad = app_manifest(&app_id, "1.2.0").replace("purpose = \"Gửi bản tin\"\n", "");
    let (status, body) = post(&dev_c, &manifest_path, &csrf_dev, &[("manifest", &bad)]).await;
    assert_eq!(status, 422, "{body}");
    assert!(body.contains("scopes.email.purpose là bắt buộc"), "{body}");

    // --- 8.4 Nộp bằng CLI v-dev: gói chưa ký bị từ chối, gói đã ký vào "Chờ duyệt".
    let (_, page) = post(&dev_c, "/developer/tokens", &csrf_dev, &[("name", "ci")]).await;
    let token = text_of(&page, "#secret code");
    assert!(token.starts_with("fdev_"), "{token}");
    let manifest_file = work.path().join("f-app.toml");
    std::fs::write(&manifest_file, app_manifest(&app_id, "1.2.0")).unwrap();
    let err = f_dev_publish(&manifest_file, &dist(work.path(), false), &token)
        .await
        .expect_err("gói chưa ký");
    assert!(
        err.contains("Gói Windows phải được ký Authenticode"),
        "{err}"
    );
    let err = f_dev_publish(&manifest_file, &dist(work.path(), true), "fdev_sai")
        .await
        .expect_err("token sai");
    assert!(err.contains("401"), "{err}");
    let out = f_dev_publish(&manifest_file, &dist(work.path(), true), &token)
        .await
        .expect("gói đã ký");
    assert!(out.contains("Chờ duyệt"), "{out}");
    let version_id = out
        .rsplit("mã phiên bản: ")
        .next()
        .unwrap()
        .trim()
        .to_owned();
    assert!(version_id.parse::<uuid::Uuid>().is_ok(), "{out}");

    // Chưa duyệt thì chưa phát hành được; bản đầu tiên qua kiểm tra tự động rồi duyệt thủ công.
    let id: uuid::Uuid = version_id.parse().unwrap();
    let err = feco_server::developer::release(&st, id, "nguoi-duyet@vietsoft.test")
        .await
        .expect_err("chưa qua kiểm duyệt");
    assert!(format!("{err:?}").contains("409"), "{err:?}");
    feco_server::review::process_due(&st).await.unwrap();
    feco_server::review::approve(&st, id, "e2e", "Đạt")
        .await
        .unwrap();

    // Scenario "Nhà phát triển gọi API phát hành" (thay đổi repo-linked-submission): mọi vai trò
    // của tài khoản nhà phát triển, kể cả Quản trị, bị từ chối.
    let release_path = format!("/developer/versions/{version_id}/release");
    for (c, csrf) in [(&dev_c, &csrf_dev), (&adm_c, &csrf_adm)] {
        let (status, body) = post(c, &release_path, csrf, &[]).await;
        assert_eq!(status, 403, "{body}");
        assert!(body.contains("quản trị V-Eco"), "{body}");
    }
    // Scenario "Phát hành chờ ký" (thay đổi blob-storage-for-distribution): phiên bản hiện "Đang
    // phát hành" tới khi hàng đợi ký xong, rồi "Đã phát hành".
    reviewer_release(&st, id).await;
    let page = get(&adm_c, &format!("/developer/apps/{app_id}")).await;
    assert!(page.contains("Đang phát hành"), "{page}");
    assert!(
        page.contains(r#"http-equiv="refresh""#),
        "trang tự tải lại khi đang phát hành"
    );
    sign_queue(&st).await;
    let page = get(&adm_c, &format!("/developer/apps/{app_id}")).await;
    assert!(page.contains("Đã phát hành"), "{page}");
    assert!(!page.contains(r#"http-equiv="refresh""#), "{page}");

    // Bản phát hành lên Store với dấu "Đã xác minh" và scope kèm mục đích từ manifest,
    // và được ký thành target TUF.
    let store = get(&owner, &format!("/store/{app_id}")).await;
    assert!(store.contains("Đã xác minh"), "{store}");
    assert!(
        store.contains(concat!(
            r#"<span class="scope-row__name">Tên hiển thị và ảnh đại diện</span>"#,
            r#"<span class="scope-tag scope-tag--req">bắt buộc</span>"#
        )) && store.contains("Hiển thị trên bản nhạc bạn chia sẻ"),
        "{store}"
    );
    assert!(store.contains("https://soundlab.example/privacy"));
    let repo = feco_tuf::Repo::open(TUF_REPO.get().unwrap());
    let tuf =
        feco_tuf::Client::for_local_repo(&repo, &repo.root_path(1), work.path().join("tuf-client"))
            .await
            .unwrap();
    let synced = tuf.sync().await.unwrap();
    let target = &synced.targets[&format!("{app_id}-1.2.0-windows-x64.zip")];
    // distribution-upkeep-and-real-email: metadata vừa ký thì máy chủ không ký lại; metadata đã
    // hết hạn (máy chủ tắt 3 ngày) thì việc định kỳ ký lại và launcher đồng bộ được.
    feco_server::developer::maintain_tuf(&st).await.unwrap();
    let round = feco_server::tuf_queue::process(&st).await.unwrap();
    assert_eq!(
        (round.done, round.signed),
        (1, false),
        "metadata còn hạn: không ký lại"
    );
    let keys: Vec<_> = st
        .tuf
        .as_ref()
        .unwrap()
        .sign_keys
        .iter()
        .map(feco_tuf::keys::source)
        .collect();
    repo.refresh(
        &keys,
        feco_tuf::Expiry::default(),
        jiff::Timestamp::now() - jiff::SignedDuration::from_hours(72),
    )
    .await
    .unwrap();
    let stale = feco_tuf::Client::for_local_repo(
        &repo,
        &repo.root_path(1),
        work.path().join("tuf-client-stale"),
    )
    .await
    .unwrap();
    assert!(format!("{:?}", stale.sync().await.unwrap_err()).contains("ExpiredMetadata"));
    feco_server::developer::maintain_tuf(&st).await.unwrap();
    let round = feco_server::tuf_queue::process(&st).await.unwrap();
    assert_eq!(
        (round.done, round.signed),
        (1, true),
        "metadata hết hạn: ký lại"
    );
    stale.sync().await.expect("đồng bộ được sau khi ký lại");
    let meta = target.meta.as_ref().expect("metadata của target");
    assert_eq!(meta.entry.as_deref(), Some("SoundLab.exe"));
    assert_eq!(meta.client_id.as_deref(), Some(client_id.as_str()));

    // Chỉ Chủ sở hữu xóa được app.
    let delete_path = format!("/developer/apps/{app_id}/delete");
    let (status, body) = post(&adm_c, &delete_path, &csrf_adm, &[]).await;
    assert_eq!(status, 403, "{body}");
    assert!(body.contains("Chỉ Chủ sở hữu mới xóa được app"), "{body}");

    // Scenario "Phiên bản không tăng".
    let older = app_manifest(&app_id, "1.1.9");
    let (status, body) = post(&dev_c, &manifest_path, &csrf_dev, &[("manifest", &older)]).await;
    assert_eq!(status, 422, "{body}");
    assert!(
        body.contains("phải lớn hơn bản đã phát hành 1.2.0"),
        "{body}"
    );

    // --- Bản cập nhật 1.3.0: người duyệt phát hành tới mọi người dùng (thay đổi
    // repo-linked-submission bỏ phát hành dần).
    std::fs::write(&manifest_file, app_manifest(&app_id, "1.3.0")).unwrap();
    let out = f_dev_publish(&manifest_file, &dist(work.path(), true), &token)
        .await
        .unwrap();
    let next_id: uuid::Uuid = out
        .rsplit("mã phiên bản: ")
        .next()
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    // Không đổi scope hay quyền: duyệt tự động.
    feco_server::review::process_due(&st).await.unwrap();
    // app-update-notices: chủ app cài 1.2.0 qua VietLauncher, theo dõi thông báo cập nhật và
    // "Ứng dụng của tôi" khi bản mới được phát hành.
    let owner_token = launcher_token_for(&owner).await;
    record_install_as(&owner_token, &app_id, "1.2.0").await;
    let owner_subject = subject_of(&email).await;
    assert_eq!(app_update_notes(owner_subject, &app_id).await, 0);
    for i in 0..20 {
        assert_eq!(
            rollout_version(&app_id, &format!("thiet-bi-{stamp}-{i}")).await,
            "1.2.0"
        );
    }
    assert_eq!(library_update(&owner_token, &app_id).await, Some(false));
    reviewer_release(&st, next_id).await;
    sign_queue(&st).await;
    for i in 0..20 {
        assert_eq!(
            rollout_version(&app_id, &format!("thiet-bi-{stamp}-{i}")).await,
            "1.3.0"
        );
    }
    // Scenario "Phát hành cho mọi người": đúng một thông báo, web và di động hiện "Có bản mới".
    assert_eq!(app_update_notes(owner_subject, &app_id).await, 1);
    let title: String = sqlx::query_scalar(
        "SELECT title FROM notifications WHERE subject = $1 AND category = 'app_updates' AND link = $2",
    )
    .bind(owner_subject)
    .bind(format!("/store/{app_id}"))
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert!(title.ends_with("có bản cập nhật 1.3.0"), "{title}");
    assert_eq!(library_update(&owner_token, &app_id).await, Some(true));
    // Scenario "Không báo hai lần".
    feco_server::notifications::announce_updates(&st, None)
        .await
        .unwrap();
    assert_eq!(app_update_notes(owner_subject, &app_id).await, 1);
    // Scenario "Đã cập nhật trên máy tính": VietLauncher báo 1.3.0 thì hết "Có bản mới".
    record_install_as(&owner_token, &app_id, "1.3.0").await;
    assert_eq!(library_update(&owner_token, &app_id).await, Some(false));
    // Chủ app gỡ app (VietLauncher báo gỡ): app rời "Ứng dụng của tôi" và không còn được tính trong
    // số liệu lượt cài bên dưới.
    let res = reqwest::Client::new()
        .delete(format!("{BASE}/v1/catalog/installs/{app_id}"))
        .bearer_auth(&owner_token)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 204);
    assert_eq!(library_update(&owner_token, &app_id).await, None);

    // Nộp qua cổng web: manifest, tải gói (multipart), gửi duyệt.
    let web_manifest = app_manifest(&app_id, "1.4.0");
    let (_, page) = post(
        &dev_c,
        &manifest_path,
        &csrf_dev,
        &[("manifest", &web_manifest)],
    )
    .await;
    assert!(page.contains("Manifest hợp lệ"), "{page}");
    let upload_form = parse_form_where(&page, "form[enctype=\"multipart/form-data\"]");
    let web_upload = |signed: bool| {
        let (c, action, csrf) = (dev_c.clone(), upload_form.action.clone(), csrf_dev.clone());
        async move {
            let mut bytes = Vec::new();
            {
                use std::io::Write;
                let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
                zip.start_file("SoundLab.exe", zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(&feco_server::codesign::fixtures::pe(signed))
                    .unwrap();
                zip.finish().unwrap();
            }
            let form = reqwest::multipart::Form::new()
                .text("feco_csrf", csrf)
                .text("platform", "windows-x64")
                .part(
                    "file",
                    reqwest::multipart::Part::bytes(bytes).file_name("windows-x64.zip"),
                );
            let res = c
                .post(format!("{BASE}{action}"))
                .multipart(form)
                .send()
                .await
                .unwrap();
            (res.status().as_u16(), res.text().await.unwrap())
        }
    };
    let (status, body) = web_upload(false).await;
    assert_eq!(status, 422, "{body}");
    assert!(
        body.contains("Gói Windows phải được ký Authenticode"),
        "{body}"
    );
    let (_, page) = web_upload(true).await;
    assert!(page.contains("Đã nhận gói"), "{page}");
    let web_id = upload_form.action.split('/').nth(3).unwrap().to_owned();
    let (_, page) = post(
        &dev_c,
        &format!("/developer/versions/{web_id}/submit"),
        &csrf_dev,
        &[],
    )
    .await;
    assert!(
        page.contains("Đã gửi duyệt") && page.contains("Chờ duyệt"),
        "{page}"
    );

    // Nhà phát triển cá nhân: không cần tên pháp lý hay tên miền; không mời được thành viên.
    let (solo, _) = developer_user("solo", "Lập Trình Viên").await;
    let page = get(&solo, "/developer").await;
    let form = parse_form_where(&page, "#register-form");
    let page = submit(
        &solo,
        &form,
        &[
            ("kind", "individual"),
            ("display_name", &format!("Solo {stamp}")),
            ("accept_agreement", "on"),
        ],
    )
    .await;
    assert!(
        page.contains("Đã đăng ký nhà phát triển") && page.contains("Chủ sở hữu"),
        "{page}"
    );
    assert!(
        !page.contains("id=\"agreement-form\"") && !page.contains("id=\"txt-record\""),
        "{page}"
    );
    let (status, body) = post(
        &solo,
        "/developer/members",
        &csrf_of(&page),
        &[("email", "ai-do@example.com"), ("role", "developer")],
    )
    .await;
    assert_eq!(status, 400, "{body}");

    // Số liệu tổng hợp: một người dùng cài, mở app và app báo một lần lỗi.
    let (fan_email, fan_password) = unique("fan");
    let fan = app_browser();
    register_in(&fan, &fan_email, &fan_password, "Người Hâm Mộ").await;
    let launcher = LAUNCHER.get().unwrap().clone();
    let a = authorize(&fan, &launcher, "openid offline_access profile").await;
    let launcher_token = exchange(&launcher, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let res = http
        .post(format!("{BASE}/v1/catalog/installs"))
        .bearer_auth(&launcher_token)
        .json(&serde_json::json!({ "app_id": app_id, "version": "1.3.0" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 204);
    let a = authorize(&fan, &client_id, "openid profile").await;
    let consent = a.consent_page.clone().expect("màn hình đồng ý");
    assert!(
        consent.contains("Hiển thị trên bản nhạc bạn chia sẻ"),
        "{consent}"
    );
    let a = answer_consent(&fan, a, "accept", &[]).await;
    let app_token = exchange(&client_id, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    // App desktop trong danh mục cần giấy phép cài cho máy (vnd-prices-and-device-licenses).
    licensed(&launcher_token, &app_id).await;
    assert_eq!(
        launch_on(&launcher_token, &client_id, Some(TEST_DEVICE))
            .await
            .0,
        200
    );
    let res = http
        .post(format!("{BASE}/v1/apps/crashes"))
        .bearer_auth(&app_token)
        .json(&serde_json::json!({ "version": "1.3.0" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 204);
    // Scenario "Xem số liệu": số tổng hợp, không có email hay tên người dùng.
    let page = get(&owner, &format!("/developer/apps/{app_id}")).await;
    assert_eq!(text_of(&page, "#m-installs"), "1");
    assert_eq!(text_of(&page, "#m-active7"), "1");
    assert_eq!(text_of(&page, "#m-active30"), "1");
    assert_eq!(text_of(&page, "#m-crashes"), "1");
    assert_eq!(text_of(&page, "#m-versions"), "1.3.0: 1");
    assert!(
        !page.contains(&fan_email) && !page.contains("Người Hâm Mộ"),
        "{page}"
    );

    // Chủ sở hữu xóa app: biến khỏi Store, OAuth client bị xóa.
    let (_, page) = post(&owner, &delete_path, &csrf, &[]).await;
    assert!(
        !page.contains(&format!("/developer/apps/{app_id}\"")),
        "{page}"
    );
    let res = reqwest::get(format!("{BASE}/store/{app_id}"))
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    let res = http
        .get(format!("{HYDRA_ADMIN}/admin/clients/{client_id}"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    // launcher-store-sync, scenario "App bị xóa trên web": target của app bị gỡ khỏi kho TUF nên
    // VietLauncher không còn thấy app sau lần đồng bộ kế tiếp. Máy chủ kiểm thử có thể đã tự xử lý
    // yêu cầu ký; xử lý thêm ở đây cho chắc rồi chờ tối đa 30 giây.
    let prefix = format!("{app_id}-");
    let mut gone = false;
    for _ in 0..30 {
        feco_server::tuf_queue::process(&st).await.unwrap();
        let synced = tuf.sync().await.unwrap();
        if !synced.targets.keys().any(|t| t.starts_with(&prefix)) {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    assert!(gone, "app đã xóa vẫn còn trong kho TUF");
}

// ---------- Nhóm 9: kiểm duyệt (spec app-review) ----------

/// Nhà phát triển cá nhân đã chấp nhận thỏa thuận, có một app desktop và token cho `v-dev`.
/// Trả (trình duyệt, email, token).
async fn developer_with_app(
    prefix: &str,
    display: &str,
    app_id: &str,
) -> (reqwest::Client, String, String) {
    let (c, email) = developer_user(prefix, display).await;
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
    let (_, page) = post(
        &c,
        "/developer/apps",
        &csrf,
        &[
            ("app_id", app_id),
            ("name", "SoundLab"),
            ("kind", "desktop"),
            ("redirects", APP_CALLBACK),
        ],
    )
    .await;
    assert!(page.contains("client-id"), "{page}");
    let (_, page) = post(&c, "/developer/tokens", &csrf, &[("name", "ci")]).await;
    (c, email, text_of(&page, "#secret code"))
}

/// Thư mục gói với các tệp cho trước.
fn dist_with(
    root: &std::path::Path,
    name: &str,
    files: Vec<(&str, Vec<u8>)>,
) -> std::path::PathBuf {
    let dir = root.join(name);
    for (file, bytes) in files {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    dir
}

/// Nộp một phiên bản bằng `v-dev`; trả mã phiên bản.
async fn submit_version(
    work: &std::path::Path,
    token: &str,
    manifest: &str,
    dist: &std::path::Path,
) -> uuid::Uuid {
    let file = work.join(format!("f-app-{}.toml", uuid::Uuid::new_v4()));
    std::fs::write(&file, manifest).unwrap();
    let out = f_dev_publish(&file, dist, token)
        .await
        .expect("nộp phiên bản");
    assert!(out.contains("Chờ duyệt"), "{out}");
    out.rsplit("mã phiên bản: ")
        .next()
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

async fn version_state(st: &AppState, id: uuid::Uuid) -> (String, Option<String>, String) {
    let (status, stage, note): (String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT status, review_stage, review_note FROM app_versions WHERE id = $1")
            .bind(id)
            .fetch_one(&st.db)
            .await
            .unwrap();
    (status, stage, note.unwrap_or_default())
}

/// Spec app-review: kiểm tra tự động (EICAR qua hai engine, kiến trúc, packer), duyệt thủ công
/// hay tự động, từ chối theo chính sách kèm email và kháng nghị một lần, quét lại định kỳ, gỡ
/// khẩn cấp lan tới danh mục, launcher và nhà phát triển.
#[tokio::test]
async fn app_review_end_to_end() {
    use feco_server::{codesign::fixtures, review, scan};
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let stamp = (SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
        % 1_000_000_000_000)
        .to_string();
    let work = tempfile::tempdir().unwrap();
    let signed_exe = || ("SoundLab.exe", fixtures::pe(true));

    // --- Scenario "Phát hiện mã độc" (mẫu thử EICAR).
    let bad_app = format!("fakecleaner-{stamp}");
    let (bad_c, bad_email, bad_token) =
        developer_with_app("malware", &format!("Bad {stamp}"), &bad_app).await;
    // Gói zip dựng sẵn (nén deflate): tệp EICAR không bao giờ nằm trần trên đĩa, nên phần mềm
    // diệt virus của máy chạy test không cách ly nó trước khi máy chủ kịp quét.
    let infected = work.path().join("infected");
    std::fs::create_dir_all(&infected).unwrap();
    {
        use std::io::Write;
        let file = std::fs::File::create(infected.join("windows-x64.zip")).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in [signed_exe(), ("data/eicar.com", scan::eicar())] {
            zip.start_file(name, options).unwrap();
            zip.write_all(&bytes).unwrap();
        }
        zip.finish().unwrap();
    }
    let id = submit_version(
        work.path(),
        &bad_token,
        &app_manifest(&bad_app, "1.0.0"),
        &infected,
    )
    .await;
    review::process_due(&st).await.unwrap();
    let (status, _, note) = version_state(&st, id).await;
    assert_eq!(status, "rejected");
    assert!(
        note.starts_with("Bị từ chối: mã độc") && note.contains("data/eicar.com"),
        "{note}"
    );
    let page = get(&bad_c, &format!("/developer/apps/{bad_app}")).await;
    assert!(page.contains("Bị từ chối: mã độc"), "{page}");
    let home = get(&bad_c, "/developer").await;
    assert!(home.contains("đang bị tạm khóa chờ điều tra"), "{home}");
    let alert = wait_mail(ADMIN_EMAIL, &format!("Phát hiện mã độc trong {bad_app}")).await;
    assert!(
        alert.contains("tạm khóa") && alert.contains("EICAR"),
        "{alert}"
    );
    assert!(wait_mail(&bad_email, "bị từ chối").await.contains("Mã độc"));
    let err = f_dev_publish(&work.path().join("x.toml"), &infected, &bad_token)
        .await
        .unwrap_err();
    assert!(err.contains("x.toml"), "{err}");
    std::fs::write(
        work.path().join("again.toml"),
        app_manifest(&bad_app, "1.0.1"),
    )
    .unwrap();
    let err = f_dev_publish(&work.path().join("again.toml"), &infected, &bad_token)
        .await
        .unwrap_err();
    assert!(err.contains("đang bị tạm khóa chờ điều tra"), "{err}");

    // Nhà phát triển thứ hai: SoundLab.
    let app = format!("soundlab-r{stamp}");
    let display = format!("Good {stamp}");
    let (c, email, token) = developer_with_app("review", &display, &app).await;

    // --- Scenario "Kiến trúc không khớp".
    let arm = dist_with(
        work.path(),
        "arm",
        vec![("SoundLab.exe", fixtures::pe_for(0xaa64, true, &[]))],
    );
    let id = submit_version(work.path(), &token, &app_manifest(&app, "0.9.0"), &arm).await;
    review::process_due(&st).await.unwrap();
    let (status, _, note) = version_state(&st, id).await;
    assert_eq!(status, "rejected");
    assert!(
        note.contains(
            "Kiến trúc không khớp: f-app.toml khai báo windows-x64 nhưng SoundLab.exe là arm64"
        ),
        "{note}"
    );
    // Gói bị làm rối bằng packer.
    let packed = dist_with(
        work.path(),
        "packed",
        vec![(
            "SoundLab.exe",
            fixtures::pe_for(0x8664, true, &["UPX0", "UPX1"]),
        )],
    );
    let id = submit_version(work.path(), &token, &app_manifest(&app, "0.9.1"), &packed).await;
    review::process_due(&st).await.unwrap();
    let (status, _, note) = version_state(&st, id).await;
    assert_eq!(status, "rejected");
    assert!(note.contains("làm rối bằng UPX"), "{note}");

    // --- Bản đầu tiên qua kiểm tra tự động: vào hàng chờ duyệt thủ công.
    let marker = format!("build {stamp}");
    let clean = dist_with(
        work.path(),
        "clean",
        vec![
            signed_exe(),
            ("data/build.txt", marker.clone().into_bytes()),
        ],
    );
    let v120 = submit_version(work.path(), &token, &app_manifest(&app, "1.2.0"), &clean).await;
    review::process_due(&st).await.unwrap();
    assert_eq!(version_state(&st, v120).await.1.as_deref(), Some("manual"));
    let queue = review::manual_queue(&st.db).await.unwrap();
    let item = queue
        .iter()
        .find(|q| q.version_id == v120)
        .expect("trong hàng chờ");
    assert_eq!(item.reason, "Phiên bản đầu tiên của app");
    let page = get(&c, &format!("/developer/apps/{app}")).await;
    assert!(page.contains("Chờ duyệt thủ công"), "{page}");
    review::approve(&st, v120, "e2e", "Đạt").await.unwrap();
    reviewer_release(&st, v120).await;
    sign_queue(&st).await;

    // --- Scenario "Bản cập nhật không đổi quyền": 1.2.1 được duyệt tự động.
    let v121 = submit_version(work.path(), &token, &app_manifest(&app, "1.2.1"), &clean).await;
    review::process_due(&st).await.unwrap();
    let (status, stage, note) = version_state(&st, v121).await;
    assert_eq!(
        (status.as_str(), stage.as_deref()),
        ("approved", Some("done"))
    );
    assert!(note.starts_with("Duyệt tự động"), "{note}");

    // --- Scenario "Thêm scope": 1.3.0 thêm `phone` vào hàng chờ duyệt thủ công.
    let with_phone = app_manifest(&app, "1.3.0").replace(
        "[permissions]",
        "[scopes.phone]\npurpose = \"Gửi mã xác nhận\"\n\n[permissions]",
    );
    let v130 = submit_version(work.path(), &token, &with_phone, &clean).await;
    review::process_due(&st).await.unwrap();
    assert_eq!(version_state(&st, v130).await.1.as_deref(), Some("manual"));
    let queue = review::manual_queue(&st.db).await.unwrap();
    assert_eq!(
        queue
            .iter()
            .find(|q| q.version_id == v130)
            .map(|q| q.reason.as_str()),
        Some("Thêm scope dữ liệu: phone")
    );

    // --- Scenario "Bị từ chối": email nêu điều khoản và cách sửa, kèm nút Kháng nghị.
    review::reject(
        &st,
        v130,
        "e2e",
        "undeclared_data",
        "App dùng email để gửi tiếp thị trong khi khai báo \"chỉ để đăng nhập\".",
    )
    .await
    .unwrap();
    let mail = wait_mail(&email, &format!("{app} 1.3.0 bị từ chối")).await;
    assert!(
        mail.contains("Điều 2 chính sách nội dung: Thu thập hoặc dùng dữ liệu trái khai báo"),
        "{mail}"
    );
    assert!(
        mail.contains("Cách khắc phục:") && mail.contains("Kháng nghị"),
        "{mail}"
    );
    assert!(mail.contains(&format!("/developer/apps/{app}")), "{mail}");
    // Kháng nghị một lần qua cổng.
    let page = get(&c, &format!("/developer/apps/{app}")).await;
    let form = parse_form_where(&page, ".appeal-form");
    let page = submit(
        &c,
        &form,
        &[(
            "message",
            "Email chỉ dùng để đăng nhập; chúng tôi đã gỡ bản tin.",
        )],
    )
    .await;
    assert!(page.contains("Đã gửi kháng nghị"), "{page}");
    let (status, body) = post(
        &c,
        &format!("/developer/versions/{v130}/appeal"),
        &csrf_of(&page),
        &[("message", "Lần hai")],
    )
    .await;
    assert_eq!(status, 409, "{body}");
    assert!(
        body.contains("Mỗi lần từ chối chỉ được kháng nghị một lần"),
        "{body}"
    );
    assert!(review::open_appeals(&st.db)
        .await
        .unwrap()
        .iter()
        .any(|a| a.version_id == v130));
    review::resolve_appeal(&st, v130, "e2e", true, "Đã xác minh bản tin đã gỡ")
        .await
        .unwrap();
    assert_eq!(version_state(&st, v130).await.0, "approved");
    assert!(
        wait_mail(&email, &format!("Kết quả kháng nghị {app} 1.3.0"))
            .await
            .contains("được chấp nhận")
    );

    // --- Scenario "Giả mạo thương hiệu" (bản thêm quyền camera nên vào duyệt thủ công).
    let fake_brand = with_phone
        .replace("version = \"1.3.0\"", "version = \"1.4.0\"")
        .replace("name = \"SoundLab\"", "name = \"MegaOffice Pro\"")
        .replace("microphone = true", "microphone = true\ncamera = true");
    let v140 = submit_version(work.path(), &token, &fake_brand, &clean).await;
    review::process_due(&st).await.unwrap();
    assert_eq!(version_state(&st, v140).await.1.as_deref(), Some("manual"));
    review::reject(
        &st,
        v140,
        "e2e",
        "brand_impersonation",
        "Tên và biểu tượng giống bộ ứng dụng văn phòng MegaOffice.",
    )
    .await
    .unwrap();
    let (status, _, note) = version_state(&st, v140).await;
    assert_eq!(status, "rejected");
    assert!(note.contains("Giả mạo thương hiệu"), "{note}");
    let policy = get(&c, "/policy/content").await;
    assert!(
        policy.contains("Giả mạo thương hiệu") && policy.contains("Đào tiền mã hóa ẩn"),
        "{policy}"
    );

    // --- Scenario "Phát hiện muộn": cơ sở dữ liệu mã độc mới nhận ra một tệp trong bản 1.2.0
    // đã phát hành 20 ngày; quản trị viên nhận cảnh báo kèm số người đang cài.
    feco_server::catalog::record_install(&st.db, uuid::Uuid::new_v4(), &app, Some("1.2.0"))
        .await
        .unwrap();
    sqlx::query("INSERT INTO malware_signatures (sha256, name) VALUES ($1, $2)")
        .bind(scan::sha256_hex(marker.as_bytes()))
        .bind(format!("Trojan.Late.{stamp}"))
        .execute(&st.db)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE app_versions SET released_at = now() - interval '20 days',
             last_scanned_at = now() - interval '20 days' WHERE id = $1",
    )
    .bind(v120)
    .execute(&st.db)
    .await
    .unwrap();
    assert!(review::enqueue_rescans(&st.db).await.unwrap() >= 1);
    review::process_due(&st).await.unwrap();
    let alert = wait_mail(
        ADMIN_EMAIL,
        &format!("Quét lại phát hiện mã độc trong {app} 1.2.0"),
    )
    .await;
    assert!(alert.contains("1 người dùng đang cài"), "{alert}");
    assert!(alert.contains("Thu hồi khẩn cấp"), "{alert}");

    // --- Scenario "Thu hồi toàn bộ app" (đo thời gian lan tới danh mục).
    let before = catalog_ids(&format!("q=good%20{stamp}")).await;
    assert!(before.contains(&app), "{before:?}");
    let client_id: String =
        sqlx::query_scalar("SELECT client_id FROM developer_apps WHERE app_id = $1")
            .bind(&app)
            .fetch_one(&st.db)
            .await
            .unwrap();
    let (hook_url, _hooks) = webhook_receiver().await;
    store::register_webhook(&st.db, &st.data_key, &client_id, &hook_url)
        .await
        .unwrap();
    let started = std::time::Instant::now();
    let n = review::revoke(&st, &app, None, "e2e", "Lừa đảo")
        .await
        .unwrap();
    assert!(n >= 2, "thu hồi mọi phiên bản: {n}");
    // Spec app-sdk, "Sự kiện cho app": app nhận webhook app.version.revoked.
    let payload: Value = sqlx::query_scalar(
        "SELECT payload FROM webhook_outbox WHERE client_id = $1 AND event_type = 'app.version.revoked'",
    )
    .bind(&client_id)
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert_eq!(payload["app_id"], app.as_str());
    assert_eq!(payload["reason"], "Lừa đảo");
    assert!(
        payload["versions"].as_array().unwrap().len() >= 2,
        "{payload}"
    );
    let res = reqwest::get(format!("{BASE}/v1/catalog/{app}"))
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    assert!(!catalog_ids(&format!("q={stamp}")).await.contains(&app));
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(5 * 60), "{elapsed:?}");
    eprintln!("app bị thu hồi biến khỏi danh mục sau {elapsed:?}");
    // Launcher: metadata TUF mới có bản ghi thu hồi cho mọi phiên bản đã ký của app, sau khi
    // hàng đợi ký đưa việc thu hồi vào metadata (thay đổi blob-storage-for-distribution, B3.1).
    sign_queue(&st).await;
    let repo = feco_tuf::Repo::open(TUF_REPO.get().unwrap());
    let tuf =
        feco_tuf::Client::for_local_repo(&repo, &repo.root_path(1), work.path().join("tuf-client"))
            .await
            .unwrap();
    let synced = tuf.sync().await.unwrap();
    // Chỉ 1.2.0 đã được phát hành (đã ký thành target).
    {
        let version = "1.2.0";
        let target = format!("{app}-{version}-windows-x64.zip");
        let revoked = synced
            .revocation(&target)
            .unwrap_or_else(|| panic!("thiếu bản ghi thu hồi {target}"));
        assert_eq!(revoked.reason, "Lừa đảo");
        assert!(!synced.targets.contains_key(&target));
    }
    let mail = wait_mail(&email, &format!("{app}: thu hồi khẩn cấp")).await;
    assert!(
        mail.contains("toàn bộ app") && mail.contains("Lừa đảo"),
        "{mail}"
    );
    let actions: Vec<String> = sqlx::query_scalar("SELECT action FROM audit_log WHERE target = $1")
        .bind(&app)
        .fetch_all(&st.db)
        .await
        .unwrap();
    for a in [
        "review.approve",
        "review.reject",
        "review.appeal",
        "review.revoke",
    ] {
        assert!(actions.contains(&a.to_owned()), "{a}: {actions:?}");
    }
}

// ---------- Nhóm 10: V-SDK (spec app-sdk) ----------

/// App con xin cả scope `purchases` (kiểm tra quyền sử dụng).
async fn create_sdk_app(name: &str) -> String {
    let body = serde_json::json!({
        "client_name": name,
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "scope": "openid offline_access profile email purchases",
        "redirect_uris": [APP_CALLBACK],
        "token_endpoint_auth_method": "none",
        "subject_type": "pairwise",
        "policy_uri": "https://app.example/privacy",
        "metadata": {"developer": "Kho Việt", "scopes": {
            "profile": {"required": true, "purpose_vi": "Hiển thị tên", "purpose_en": "Show your name"},
            "purchases": {"required": true, "purpose_vi": "Kiểm tra bản quyền", "purpose_en": "Check your licence"}
        }},
    });
    let res: Value = reqwest::Client::new()
        .post(format!("{HYDRA_ADMIN}/admin/clients"))
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    res["client_id"].as_str().expect("client_id").to_owned()
}

/// "Trình duyệt hệ thống" của người dùng cho V-SDK: mở trang đăng nhập (đã có phiên), đồng ý nếu
/// được hỏi, rồi theo chuyển hướng về địa chỉ loopback mà V-SDK đang nghe.
fn open_in(user: reqwest::Client) -> impl FnOnce(&url::Url) -> Result<(), String> {
    move |url| {
        let url = url.clone();
        tokio::spawn(async move {
            let res = user.get(url).send().await.unwrap();
            let mut a = finish(res, String::new()).await;
            if a.consent_page.is_some() {
                a = answer_consent(&user, a, "accept", &[]).await;
            }
            let callback = a.callback.expect("phải về callback của app");
            reqwest::get(callback).await.unwrap();
        });
        Ok(())
    }
}

fn repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Thư viện C ABI của V-SDK cho binding Python; tự dựng nếu chưa có.
fn fsdk_c_library() -> std::path::PathBuf {
    let name = if cfg!(windows) {
        "fsdk_c.dll"
    } else if cfg!(target_os = "macos") {
        "libfsdk_c.dylib"
    } else {
        "libfsdk_c.so"
    };
    built("fsdk-c", name)
}

/// Tệp trong `target/debug` do gói `package` dựng ra; tự dựng nếu chưa có.
fn built(package: &str, file: &str) -> std::path::PathBuf {
    let target = std::env::var("CARGO_TARGET_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| repo_root().join("target"));
    let path = target.join("debug").join(file);
    if !path.exists() {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = std::process::Command::new(cargo)
            .args(["build", "-p", package])
            .current_dir(repo_root())
            .status()
            .unwrap()
            .success();
        assert!(ok && path.exists(), "không dựng được {}", path.display());
    }
    path
}

/// App mẫu của một binding: trình chạy (thử lần lượt), tham số, biến môi trường thêm.
struct Example {
    programs: Vec<String>,
    args: Vec<String>,
    env: Vec<(&'static str, String)>,
}

/// Chạy app mẫu của một binding như VietLauncher mở app (biến môi trường kèm mã khởi chạy);
/// trả JSON app in ra, hoặc `None` nếu máy không có trình chạy (trừ khi FECO_E2E_SDKS=1).
fn run_example(programs: &[&str], args: &[String], env: &[(&str, String)]) -> Option<Value> {
    let required = std::env::var("FECO_E2E_SDKS").is_ok();
    for program in programs {
        let mut cmd = std::process::Command::new(program);
        cmd.args(args).current_dir(repo_root());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let out = match cmd.output() {
            Ok(out) => out,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => panic!("{program}: {e}"),
        };
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{program} {args:?}: {}\n{stdout}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        let start = stdout
            .lines()
            .position(|l| l.starts_with('{'))
            .unwrap_or_else(|| panic!("không có JSON: {stdout}"));
        let json: String = stdout
            .lines()
            .skip(start)
            .take_while(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(
                "
",
            );
        return Some(serde_json::from_str(&json).unwrap());
    }
    assert!(!required, "thiếu trình chạy {programs:?}");
    eprintln!("bỏ qua app mẫu {args:?}: máy không có {programs:?}");
    None
}

/// Spec app-sdk: V-SDK Rust đăng nhập qua launcher và qua trình duyệt (PKCE), tự làm mới token,
/// `/v1/me` theo scope, `/v1/entitlements` chỉ của chính app, webhook có chữ ký kiểm được bằng
/// V-SDK, mã lỗi thống nhất; app mẫu Python, TypeScript (và C trong CI) đăng nhập được.
#[tokio::test]
async fn sdk_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let launcher = LAUNCHER.get().unwrap().clone();
    let (email, password) = unique("sdk");
    let user = app_browser();
    register_in(&user, &email, &password, "Lan Phạm").await;
    let a = authorize(&user, &launcher, "openid offline_access profile").await;
    let launcher_token = exchange(&launcher, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();

    let kho = create_sdk_app("QuanLyKho").await;
    let other = create_sdk_app("AppKhac").await;
    let scopes = "openid offline_access profile purchases";
    let config = |client: &str, scopes: &str| {
        fsdk::Config::new(client, &format!("{HYDRA_PUBLIC}/"), &format!("{BASE}/"))
            .unwrap()
            .redirect_uri(APP_CALLBACK)
            .scopes(scopes)
    };

    // --- Scenario "Chạy ngoài launcher": V-SDK mở trình duyệt, PKCE, người dùng đồng ý một lần.
    let browser_session = fsdk::login_with(&config(&kho, scopes), open_in(user.clone()))
        .await
        .expect("đăng nhập qua trình duyệt");
    let me_browser = browser_session.me().await.unwrap();
    assert_eq!(me_browser.name.as_deref(), Some("Lan Phạm"));
    assert!(browser_session.granted_scopes().await.contains("purchases"));
    assert!(browser_session.id_token().await.is_some());

    // --- Scenario "Đăng nhập bằng V-SDK": launcher mở app với mã khởi chạy trong biến môi trường.
    let (status, issued) = issue_launch_code(&launcher_token, &kho).await;
    assert_eq!(status, 200, "{issued}");
    for (k, v) in [
        (
            "FECO_LAUNCH_CODE",
            issued["code"].as_str().unwrap().to_owned(),
        ),
        ("FECO_CLIENT_ID", kho.clone()),
        ("FECO_ISSUER_URL", format!("{HYDRA_PUBLIC}/")),
        ("FECO_SERVER_URL", format!("{BASE}/")),
        ("FSDK_REDIRECT_URI", APP_CALLBACK.to_owned()),
        ("FSDK_SCOPES", scopes.to_owned()),
    ] {
        std::env::set_var(k, v);
    }
    let session = fsdk::session_from_launcher().await;
    for k in [
        "FECO_LAUNCH_CODE",
        "FECO_CLIENT_ID",
        "FECO_ISSUER_URL",
        "FECO_SERVER_URL",
    ] {
        std::env::remove_var(k);
    }
    let session = session.expect("phiên từ launcher");
    let me = session.me().await.unwrap();
    // Scenario "Token chỉ có profile": không có email.
    assert_eq!(me.sub, me_browser.sub, "cùng định danh riêng của app");
    assert_eq!(me.name.as_deref(), Some("Lan Phạm"));
    assert!(
        me.email.is_none() && me.raw.get("email").is_none(),
        "{}",
        me.raw
    );
    assert_ne!(me.sub, subject_of(&email).await.to_string(), "sub pairwise");

    // Tự làm mới token: token sắp hết hạn thì V-SDK đổi refresh token lấy token mới.
    let old_access = session.access_token().await.unwrap();
    let old_refresh = session.refresh_token().await;
    session.expire_now().await;
    let new_access = session.access_token().await.unwrap();
    assert_ne!(old_access, new_access);
    assert_ne!(
        session.refresh_token().await,
        old_refresh,
        "refresh token xoay vòng"
    );
    assert_eq!(session.me().await.unwrap().sub, me.sub);

    // --- Scenario "App được xây theo yêu cầu" + webhook entitlement.changed.
    let (hook_url, hooks) = webhook_receiver().await;
    let secret = store::register_webhook(&st.db, &st.data_key, &kho, &hook_url)
        .await
        .unwrap();
    assert!(session.entitlements().await.unwrap().is_empty());
    let subject = subject_of(&email).await;
    use feco_server::entitlements;
    assert!(
        entitlements::grant(&st, &kho, subject, "owner", "custom-build:DH-0001", None)
            .await
            .unwrap()
    );
    entitlements::grant(&st, &other, subject, "license", "purchase:DH-0002", None)
        .await
        .unwrap();
    let list = session.entitlements().await.unwrap();
    assert_eq!(list.len(), 1, "chỉ thấy quyền với chính app: {list:?}");
    assert_eq!(list[0].kind, "owner");
    assert_eq!(list[0].source.as_deref(), Some("custom-build:DH-0001"));
    feco_server::webhooks::deliver_due(&st.db, &st.http, &st.data_key)
        .await
        .unwrap();
    let got = hooks.lock().unwrap().clone();
    let (_, signature, body) = got
        .iter()
        .find(|(event, ..)| event == "entitlement.changed")
        .unwrap_or_else(|| panic!("thiếu entitlement.changed: {got:?}"));
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    assert!(fsdk::verify_webhook(&secret, signature, body, now));
    assert!(!fsdk::verify_webhook(&secret, signature, b"{}", now));
    assert!(!fsdk::verify_webhook(&secret, signature, body, now + 3600));
    let payload: Value = serde_json::from_slice(body).unwrap();
    assert_eq!(
        (
            payload["sub"].as_str(),
            payload["kind"].as_str(),
            payload["action"].as_str()
        ),
        (Some(me.sub.as_str()), Some("owner"), Some("granted"))
    );

    // Token không có scope purchases: 403 insufficient_scope.
    let (_, issued) = issue_launch_code(&launcher_token, &kho).await;
    let narrow = fsdk::session_from_launch(
        &config(&kho, "openid profile"),
        &fsdk::Launch {
            code: issued["code"].as_str().unwrap().to_owned(),
        },
    )
    .await
    .unwrap();
    match narrow.entitlements().await {
        Err(fsdk::Error::Api(e)) => {
            assert_eq!((e.status, e.error.as_str()), (403, "insufficient_scope"))
        }
        other => panic!("{other:?}"),
    }
    session.report_crash("1.0.0").await.unwrap();

    // --- App mẫu của các binding đăng nhập được (sandbox: biến môi trường như launcher truyền).
    let library = fsdk_c_library();
    let mut examples = vec![
        Example {
            programs: vec!["python3".into(), "python".into()],
            args: vec!["sdk/python/examples/login.py".into()],
            env: vec![("FSDK_LIBRARY", library.to_string_lossy().into_owned())],
        },
        Example {
            programs: vec!["node".into()],
            args: vec!["sdk/typescript/examples/login.ts".into()],
            env: vec![],
        },
    ];
    // Demo App (tools/feco-demo-app) dùng V-SDK khi VietLauncher mở nó.
    let demo_app = if cfg!(windows) {
        "veco-demo-app.exe"
    } else {
        "veco-demo-app"
    };
    examples.push(Example {
        programs: vec![built("feco-demo-app", demo_app)
            .to_string_lossy()
            .into_owned()],
        args: vec![],
        env: vec![],
    });
    if let Ok(c_example) = std::env::var("FSDK_C_EXAMPLE") {
        let lib_dir = library.parent().unwrap().to_string_lossy().into_owned();
        examples.push(Example {
            programs: vec![c_example],
            args: vec![],
            env: vec![("LD_LIBRARY_PATH", lib_dir)],
        });
    }
    for example in examples {
        let (_, issued) = issue_launch_code(&launcher_token, &kho).await;
        let mut env = vec![
            (
                "FECO_LAUNCH_CODE",
                issued["code"].as_str().unwrap().to_owned(),
            ),
            ("FECO_CLIENT_ID", kho.clone()),
            ("FECO_ISSUER_URL", format!("{HYDRA_PUBLIC}/")),
            ("FECO_SERVER_URL", format!("{BASE}/")),
            ("FSDK_REDIRECT_URI", APP_CALLBACK.to_owned()),
            ("FSDK_SCOPES", scopes.to_owned()),
        ];
        env.extend(example.env.iter().cloned());
        let programs: Vec<&str> = example.programs.iter().map(String::as_str).collect();
        let Some(out) = run_example(&programs, &example.args, &env) else {
            continue;
        };
        let me_out = if out.get("me").is_some() {
            &out["me"]
        } else {
            &out
        };
        assert_eq!(me_out["sub"], me.sub.as_str(), "{out}");
        assert_eq!(me_out["name"], "Lan Phạm", "{out}");
        assert!(me_out.get("email").is_none(), "{out}");
        if let Some(list) = out.get("entitlements") {
            assert_eq!(list[0]["kind"], "owner", "{out}");
        }
        eprintln!(
            "app mẫu {:?} đăng nhập được",
            example.args.first().unwrap_or(&example.programs[0])
        );
    }

    // --- Scenario "Token hết hạn" (token đã bị thu hồi): mọi endpoint trả 401 invalid_token.
    let dead = session.access_token().await.unwrap();
    session.logout().await.unwrap();
    let http = reqwest::Client::new();
    for (method, path, body) in [
        ("GET", "/v1/me", Value::Null),
        ("GET", "/v1/entitlements", Value::Null),
        (
            "POST",
            "/v1/apps/crashes",
            serde_json::json!({"version": "1.0.0"}),
        ),
        (
            "POST",
            "/v1/launch-codes",
            serde_json::json!({"client_id": kho}),
        ),
        (
            "POST",
            "/v1/catalog/installs",
            serde_json::json!({"app_id": "x"}),
        ),
    ] {
        let mut req = http
            .request(method.parse().unwrap(), format!("{BASE}{path}"))
            .bearer_auth(&dead);
        if !body.is_null() {
            req = req.json(&body);
        }
        let res = req.send().await.unwrap();
        let status = res.status().as_u16();
        let body: Value = res.json().await.unwrap();
        assert_eq!(status, 401, "{path}: {body}");
        assert_eq!(body["error"], "invalid_token", "{path}: {body}");
        for field in ["message", "message_vi", "request_id"] {
            assert!(
                body[field].as_str().is_some_and(|s| !s.is_empty()),
                "{path} thiếu {field}: {body}"
            );
        }
        assert!(feco_server::errors::documented("invalid_token"));
    }
    match session.me().await {
        Err(fsdk::Error::Api(e)) => {
            assert_eq!((e.status, e.error.as_str()), (401, "invalid_token"));
            assert!(!e.request_id.is_empty());
        }
        other => panic!("{other:?}"),
    }

    // Tài liệu liệt kê mọi mã lỗi kèm cách xử lý, và chính sách phiên bản API.
    let docs = reqwest::get(format!("{BASE}/developer/docs"))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let rows = Html::parse_document(&docs)
        .select(&Selector::parse("#error-codes td.code").unwrap())
        .count();
    assert_eq!(rows, feco_server::errors::CODES.len());
    assert!(docs.contains("12 tháng") || docs.contains("12 months"));
}

/// tasks.md 10.4 (spec app-sdk, "Chuẩn mở cho xác thực"): app Python dùng thư viện OIDC phổ biến
/// (Authlib, không dùng V-SDK) khám phá cấu hình, đăng nhập bằng PKCE và kiểm chữ ký ID token qua
/// JWKS; ID token bị sửa thì bị từ chối. Cần `pip install authlib requests` (CI đặt
/// `FECO_E2E_SDKS=1` nên thiếu là lỗi).
#[tokio::test]
async fn standard_oidc_library_integration() {
    if !e2e_ready() {
        return;
    }
    let python = ["python3", "python"].into_iter().find(|p| {
        std::process::Command::new(p)
            .args(["-c", "import authlib, requests"])
            .output()
            .is_ok_and(|o| o.status.success())
    });
    let Some(python) = python else {
        assert!(
            std::env::var("FECO_E2E_SDKS").is_err(),
            "CI phải có Authlib để chạy kiểm thử này"
        );
        eprintln!("bỏ qua: chưa cài authlib, requests (pip install authlib requests)");
        return;
    };
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("oidc");
    let user = app_browser();
    register_in(&user, &email, &password, "Hải Đỗ").await;
    let client_id = create_sdk_app("OidcChuan").await;
    let mut child = std::process::Command::new(python)
        .args([
            "examples/standard-oidc/authlib_login.py",
            &format!("{HYDRA_PUBLIC}/"),
            &client_id,
            APP_CALLBACK,
        ])
        .current_dir(repo_root())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::{BufRead, Write};
    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let auth_url = line.trim().to_owned();
    assert!(auth_url.starts_with(HYDRA_PUBLIC), "{auth_url}");
    let res = user.get(&auth_url).send().await.unwrap();
    let mut a = finish(res, String::new()).await;
    if a.consent_page.is_some() {
        a = answer_consent(&user, a, "accept", &[]).await;
    }
    let callback = a.callback.expect("về callback");
    writeln!(child.stdin.take().unwrap(), "{callback}").unwrap();
    let mut rest = String::new();
    std::io::Read::read_to_string(&mut stdout, &mut rest).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{rest}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out: Value = serde_json::from_str(rest.trim()).unwrap();
    assert_eq!(out["aud"], client_id.as_str(), "{out}");
    assert_eq!(out["iss"], format!("{HYDRA_PUBLIC}/"), "{out}");
    assert_eq!(out["tampered_rejected"], true, "{out}");
    let (status, me_body) = me(out["access_token"].as_str().unwrap(), None).await;
    assert_eq!(status, 200);
    assert_eq!(
        me_body["sub"], out["sub"],
        "sub trong ID token trùng /v1/me"
    );
    assert_ne!(me_body["sub"], subject_of(&email).await.to_string());
}

// ---------- Đơn xây app theo yêu cầu (tasks.md 12.1–12.5) ----------

/// Gửi yêu cầu xây app qua biểu mẫu multipart; trả (mã HTTP, trang cuối, địa chỉ cuối).
async fn send_order_request(
    c: &reqwest::Client,
    title: &str,
    accept_tos: bool,
    files: Vec<(&str, reqwest::Body)>,
) -> (u16, String, String) {
    let csrf = csrf_of(&get(c, "/orders").await);
    let mut form = reqwest::multipart::Form::new()
        .text("feco_csrf", csrf)
        .text("title", title.to_owned())
        .text(
            "description",
            "Quản lý nhập, xuất, tồn kho; in mã vạch; báo cáo theo tháng.",
        )
        .text("platform", "windows")
        .text("wanted_by", "2027-03-31")
        .text("budget_vnd", "30.000.000");
    if accept_tos {
        form = form.text("accept_tos", "on");
    }
    for (name, body) in files {
        form = form.part(
            "files",
            reqwest::multipart::Part::stream(body).file_name(name.to_owned()),
        );
    }
    let res = c
        .post(format!("{BASE}/orders"))
        .multipart(form)
        .send()
        .await
        .unwrap();
    let status = res.status().as_u16();
    let url = res.url().to_string();
    (status, res.text().await.unwrap(), url)
}

fn order_id_of(url: &str) -> uuid::Uuid {
    Regex::new(r"/orders/([0-9a-f-]{36})")
        .unwrap()
        .captures(url)
        .unwrap_or_else(|| panic!("không phải trang đơn: {url}"))[1]
        .parse()
        .unwrap()
}

fn three_milestones(valid_days: Option<i64>) -> feco_server::orders::QuoteInput {
    let m = |title: &str, amount: i64, days: i32| feco_server::orders::MilestoneInput {
        title: title.into(),
        deliverable: format!("Sản phẩm của {title}"),
        amount_vnd: amount,
        days,
        free_revisions: None,
    };
    feco_server::orders::QuoteInput {
        scope: "Nhập, xuất, tồn kho, in mã vạch, báo cáo.".into(),
        exclusions: "Đồng bộ phần mềm kế toán.".into(),
        ownership: "Khách hàng sở hữu toàn bộ mã nguồn sau khi thanh toán đủ.".into(),
        valid_days,
        milestones: vec![
            m("Đặt cọc", 9_000_000, 7),
            m("Bản chạy thử", 12_000_000, 30),
            m("Bản hoàn chỉnh", 9_000_000, 45),
        ],
    }
}

async fn pending_charge(
    db: &feco_server::store::Db,
    order: uuid::Uuid,
) -> (uuid::Uuid, i64, String) {
    sqlx::query_as(
        "SELECT id, amount_vnd, reason FROM payment_requests
         WHERE order_id = $1 AND kind = 'charge' AND status = 'pending' ORDER BY created_at DESC LIMIT 1",
    )
    .bind(order)
    .fetch_one(db)
    .await
    .expect("có yêu cầu thanh toán đang chờ")
}

fn delivery(app: &str, version: &str) -> feco_server::orders::Delivery {
    feco_server::orders::Delivery {
        app_id: app.into(),
        app_version: version.into(),
        notes: format!("Bản {version}"),
        check_report: "Nhập kho: đạt\nXuất kho: đạt".into(),
    }
}

/// Spec custom-build-orders: gửi yêu cầu (tệp, giới hạn 200 MB, Điều khoản dịch vụ), máy trạng
/// thái và lịch sử, báo giá theo mốc (đặt cọc, hết hạn, thương lượng), đặt cọc, bàn giao dạng app
/// riêng tư, lượt sửa, nhắc sau 7 ngày và tự nghiệm thu sau 14 ngày (thời gian mô phỏng), tin nhắn,
/// tranh chấp, bàn giao cuối chỉ khi trả đủ, hủy đơn.
/// Task 14.3: người dùng chọn tiếng Anh khi đăng ký (trait `locale`) nhận thông báo đơn hàng
/// bằng tiếng Anh, trong email lẫn trung tâm thông báo.
#[tokio::test]
async fn notifications_follow_the_user_language() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("english-customer");
    let user = browser_with(UA_WINDOWS_CHROME, "en-US,en;q=0.9");
    // Ô "Language" của trang đăng ký (mặc định theo ngôn ngữ giao diện): chọn English.
    let page = get(&user, "/registration").await;
    assert!(page.contains(r#"name="traits.locale""#), "{page}");
    submit(
        &user,
        &parse_form(&page),
        &[
            ("traits.email", email.as_str()),
            ("traits.name", "Alex"),
            ("traits.locale", "en"),
            ("password", password.as_str()),
            ("method", "password"),
        ],
    )
    .await;
    assert!(login(&user, &email, &password).await.contains(&email));
    let identity = local_state()
        .kratos
        .get_identity(&subject_of(&email).await.to_string())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(identity["traits"]["locale"], "en", "{identity}");
    // Liên kết xác minh mở được ở trình duyệt bất kỳ (helper kiểm chữ tiếng Việt).
    verify_email(&app_browser(), &email).await;
    let (status, page, url) =
        send_order_request(&user, "Inventory app for my shop", true, vec![]).await;
    assert_eq!(status, 200, "{page}");
    let order = feco_server::orders::get(&local_state().db, order_id_of(&url))
        .await
        .unwrap();
    let mail = wait_mail(&email, &format!("Request {} received", order.code)).await;
    assert!(
        mail.contains("within 3 business days") && !mail.contains("ngày làm việc"),
        "{mail}"
    );
    // Trung tâm thông báo trên web: dropdown chuông ở header (đoạn HTML /notifications/panel).
    let center = get(&user, "/notifications/panel").await;
    assert!(
        center.contains(&format!("Request {} received", order.code)),
        "{center}"
    );
}

#[tokio::test]
async fn custom_build_order_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::orders::{self, Resolution, Status};
    use time::{Duration as Days, OffsetDateTime};
    let state = local_state();
    let db = state.db.clone();

    // Khách hàng chưa xác minh email: không gửi được yêu cầu.
    let (email, password) = unique("khach-xay-app");
    let user = app_browser();
    register_in(&user, &email, &password, "Chị Hoa").await;
    let page = get(&user, "/orders").await;
    assert!(
        page.contains("Hãy xác minh email trước khi gửi yêu cầu."),
        "{page}"
    );
    verify_email(&user, &email).await;
    let customer = subject_of(&email).await;

    // Chưa chấp nhận Điều khoản dịch vụ: bị từ chối.
    let (status, page, _) = send_order_request(&user, "Thiếu điều khoản", false, vec![]).await;
    assert_eq!(status, 400, "{page}");
    assert!(
        page.contains("Bạn cần chấp nhận Điều khoản dịch vụ xây app"),
        "{page}"
    );

    // Scenario "Tệp quá lớn": tổng vượt 200 MB thì bị từ chối, không tạo đơn.
    let big = vec![0u8; 201 * 1024 * 1024];
    let (status, page, _) = send_order_request(
        &user,
        "Tệp quá lớn",
        true,
        vec![("video.mp4", reqwest::Body::from(big))],
    )
    .await;
    assert_eq!(status, 413, "{page}");
    assert!(page.contains("vượt giới hạn 200 MB"), "{page}");
    assert!(
        orders::list_for(&db, customer).await.unwrap().is_empty(),
        "không tạo đơn khi tệp quá lớn"
    );

    // Scenario "Gửi yêu cầu": đơn "Đã gửi", email xác nhận kèm mã đơn, đội V-Eco có việc báo giá.
    let spec = b"%PDF-1.4 spec kho".to_vec();
    let (status, page, url) = send_order_request(
        &user,
        "App quản lý kho cho cửa hàng",
        true,
        vec![("spec-kho.pdf", reqwest::Body::from(spec.clone()))],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    let id = order_id_of(&url);
    assert!(page.contains(r#"data-status="submitted""#), "{page}");
    assert!(page.contains("spec-kho.pdf"), "{page}");
    let order = orders::get(&db, id).await.unwrap();
    assert_eq!(order.tos_version.as_deref(), Some(orders::TOS_VERSION));
    let mail = wait_mail(&email, &format!("Đã nhận yêu cầu {}", order.code)).await;
    assert!(
        mail.contains(&order.code) && mail.contains("3 ngày làm việc"),
        "{mail}"
    );
    wait_mail(ADMIN_EMAIL, &format!("Đơn {} cần báo giá", order.code)).await;
    // Tệp đính kèm tải lại được, và chỉ chủ đơn thấy đơn.
    let file_id = orders::files(&db, id).await.unwrap()[0].id;
    let bytes = user
        .get(format!("{BASE}/orders/{id}/files/{file_id}"))
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(bytes.as_ref(), spec.as_slice());
    let (other_email, other_password) = unique("nguoi-khac");
    let other = app_browser();
    register_in(&other, &other_email, &other_password, "Người khác").await;
    let res = other
        .get(format!("{BASE}/orders/{id}"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 404);

    // Scenario "Chuyển trạng thái không hợp lệ".
    let mut conn = db.acquire().await.unwrap();
    let err = orders::transition(&mut conn, id, Status::Completed, orders::SYSTEM_ACTOR, "")
        .await
        .unwrap_err();
    assert!(err.to_string().contains("invalid_transition"), "{err}");
    drop(conn);
    assert_eq!(
        orders::get(&db, id).await.unwrap().status,
        Status::Submitted
    );

    // Báo giá đặt cọc quá 30% bị từ chối.
    let mut greedy = three_milestones(None);
    greedy.milestones[0].amount_vnd = 10_000_000;
    greedy.milestones[2].amount_vnd = 8_000_000;
    assert!(
        orders::create_quote(&state, id, "Lan", &greedy, OffsetDateTime::now_utc())
            .await
            .is_err()
    );

    // Scenario "Báo giá hết hạn": nút Chấp nhận bị vô hiệu, có nút "Yêu cầu báo giá lại".
    let past = OffsetDateTime::now_utc() - Days::days(8);
    orders::create_quote(&state, id, "Lan", &three_milestones(None), past)
        .await
        .unwrap();
    wait_mail(&email, &format!("Báo giá cho đơn {}", order.code)).await;
    let page = get(&user, &format!("/orders/{id}")).await;
    assert!(
        page.contains("Khách hàng sở hữu toàn bộ mã nguồn"),
        "quyền sở hữu hiện trước khi chấp nhận"
    );
    assert!(
        page.contains(r#"<button type="submit" disabled>Chấp nhận báo giá</button>"#),
        "{page}"
    );
    assert!(page.contains("Yêu cầu báo giá lại"), "{page}");
    let (status, page) = post(
        &user,
        &format!("/orders/{id}/accept-quote"),
        &csrf_of(&page),
        &[],
    )
    .await;
    assert_eq!(status, 409, "{page}");
    assert!(page.contains("Báo giá đã hết hạn"), "{page}");

    // Scenario "Thương lượng": đơn vẫn "Đã báo giá", đội V-Eco nhận đề nghị.
    let page = get(&user, &format!("/orders/{id}")).await;
    let (_, page) = post(
        &user,
        &format!("/orders/{id}/adjust"),
        &csrf_of(&page),
        &[("note", "Xin giãn mốc 2 thêm 10 ngày")],
    )
    .await;
    assert!(page.contains(r#"data-status="quoted""#), "{page}");
    assert!(page.contains("Xin giãn mốc 2 thêm 10 ngày"), "{page}");
    wait_mail(
        ADMIN_EMAIL,
        &format!("Đơn {} đề nghị điều chỉnh", order.code),
    )
    .await;

    // Scenario "Khách chấp nhận báo giá": báo giá mới 9 + 12 + 9 triệu → yêu cầu thanh toán 9 triệu.
    orders::create_quote(
        &state,
        id,
        "Lan",
        &three_milestones(None),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    let page = get(&user, &format!("/orders/{id}")).await;
    assert!(
        page.contains("Báo giá số 2") && page.contains("30.000.000 ₫"),
        "{page}"
    );
    // Chưa trả đủ: bàn giao cuối bị khóa.
    let res = user
        .get(format!("{BASE}/orders/{id}/handover"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 403);
    let (_, page) = post(
        &user,
        &format!("/orders/{id}/accept-quote"),
        &csrf_of(&page),
        &[],
    )
    .await;
    assert!(
        page.contains("Yêu cầu thanh toán tiền đặt cọc đã được tạo"),
        "{page}"
    );
    let (deposit, amount, _) = pending_charge(&db, id).await;
    assert_eq!(amount, 9_000_000);
    assert_eq!(
        orders::get(&db, id).await.unwrap().status,
        Status::Quoted,
        "chỉ bắt đầu khi đặt cọc thành công"
    );

    // Scenario "Đặt cọc thành công": "Đang thực hiện", email kèm lịch các mốc tính từ hôm nay.
    let start = OffsetDateTime::now_utc();
    orders::payment_settled(&state, deposit, true, start)
        .await
        .unwrap();
    let o = orders::get(&db, id).await.unwrap();
    assert_eq!(o.status, Status::InProgress);
    let mail = wait_mail(&email, &format!("Đơn {} bắt đầu thực hiện", order.code)).await;
    assert!(mail.contains("Mốc 3: Bản hoàn chỉnh"), "{mail}");
    let q = orders::current_quote(&db, id).await.unwrap().unwrap();
    assert_eq!(
        q.milestones[1].due_at.unwrap().date(),
        (start + Days::days(30)).date()
    );

    // App riêng tư: không hiện công khai, chỉ khách hàng của đơn thấy qua launcher.
    let app = format!("kho-{}", &id.simple().to_string()[..8]);
    let client_id = uuid::Uuid::new_v4().to_string();
    feco_server::catalog::upsert_app(
        &db,
        &state.catalog,
        &catalog_app(&app, &client_id, "Kho Cửa Hàng"),
    )
    .await
    .unwrap();
    // Đặt riêng tư trước khi phát hành, để app không hiện công khai lúc nào.
    feco_server::catalog::set_private(&db, &state.catalog, &app, Some(customer))
        .await
        .unwrap();
    for v in ["0.1.0", "0.2.0", "0.2.1", "0.2.2", "1.0.0"] {
        feco_server::catalog::release_version(
            &db,
            &state.catalog,
            &app,
            &version(v, "windows-x64"),
        )
        .await
        .unwrap();
    }
    assert!(
        !catalog_ids("q=Kho").await.contains(&app),
        "app riêng tư không hiện công khai"
    );
    let launcher = LAUNCHER.get().unwrap().clone();
    let a = authorize(&user, &launcher, "openid offline_access profile").await;
    let token = exchange(&launcher, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let private: Value = reqwest::Client::new()
        .get(format!("{BASE}/v1/catalog/private"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        private["apps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == app.as_str()),
        "{private}"
    );
    assert!(
        feco_server::catalog::private_for(&db, subject_of(&other_email).await)
            .await
            .unwrap()
            .is_empty()
    );

    // Mốc 1: bàn giao (bản build qua launcher, ghi chú, kết quả kiểm tra) rồi khách nghiệm thu
    // → yêu cầu thanh toán mốc 2.
    assert!(
        orders::deliver(&state, id, 1, "Lan", &delivery(&app, "9.9.9"), start)
            .await
            .is_err(),
        "bản chưa phát hành"
    );
    orders::deliver(&state, id, 1, "Lan", &delivery(&app, "0.1.0"), start)
        .await
        .unwrap();
    assert!(feco_server::entitlements::active(&db, &client_id, customer)
        .await
        .unwrap()
        .iter()
        .any(|e| e.kind == "license"));
    let page = get(&user, &format!("/orders/{id}")).await;
    assert!(
        page.contains(r#"data-status="delivered""#) && page.contains(&format!("{app} 0.1.0")),
        "{page}"
    );
    assert!(page.contains("Nhập kho: đạt"), "{page}");
    let (_, page) = post(
        &user,
        &format!("/orders/{id}/accept-milestone"),
        &csrf_of(&page),
        &[("milestone", "1")],
    )
    .await;
    assert!(page.contains(r#"data-status="in_progress""#), "{page}");
    let (m2, amount, _) = pending_charge(&db, id).await;
    assert_eq!(
        amount, 12_000_000,
        "Scenario \"Nghiệm thu mốc\": yêu cầu thanh toán mốc kế tiếp"
    );
    orders::payment_settled(&state, m2, true, start)
        .await
        .unwrap();

    // Scenario "Yêu cầu sửa trong giới hạn": mốc 2 còn 2 lượt → quay lại thực hiện, còn 1 lượt.
    orders::deliver(&state, id, 2, "Lan", &delivery(&app, "0.2.0"), start)
        .await
        .unwrap();
    let page = get(&user, &format!("/orders/{id}")).await;
    let (_, page) = post(
        &user,
        &format!("/orders/{id}/revise"),
        &csrf_of(&page),
        &[("milestone", "2"), ("note", "Xuất kho âm khi bấm hai lần")],
    )
    .await;
    assert!(page.contains(r#"data-status="in_progress""#), "{page}");
    let left = |q: orders::Quote| q.milestones[1].revisions_left();
    assert_eq!(
        left(orders::current_quote(&db, id).await.unwrap().unwrap()),
        1
    );
    wait_mail(
        ADMIN_EMAIL,
        &format!("Đơn {} yêu cầu sửa mốc 2", order.code),
    )
    .await;
    orders::deliver(&state, id, 2, "Lan", &delivery(&app, "0.2.1"), start)
        .await
        .unwrap();
    assert_eq!(
        orders::request_revision(&state, customer, id, 2, "Thiếu nút in")
            .await
            .unwrap(),
        0
    );
    // Scenario "Hết lượt sửa miễn phí": cần báo giá bổ sung.
    orders::deliver(&state, id, 2, "Lan", &delivery(&app, "0.2.2"), start)
        .await
        .unwrap();
    let page = get(&user, &format!("/orders/{id}")).await;
    let (status, page) = post(
        &user,
        &format!("/orders/{id}/revise"),
        &csrf_of(&page),
        &[("milestone", "2"), ("note", "Đổi màu nút")],
    )
    .await;
    assert_eq!(status, 409, "{page}");
    assert!(page.contains("cần báo giá bổ sung"), "{page}");

    // Nghiệm thu theo thời gian (mô phỏng): nhắc sau 7 ngày, tự nghiệm thu sau 14 ngày.
    // (Đơn còn sót từ lần chạy trước có thể cũng được xử lý, nên chỉ xét đơn này.)
    orders::process_due(&state, start + Days::days(6))
        .await
        .unwrap();
    assert_eq!(
        mail_count(
            &email,
            &format!("Nhắc nghiệm thu mốc 2 của đơn {}", order.code)
        )
        .await,
        0
    );
    orders::process_due(&state, start + Days::days(7) + Days::hours(1))
        .await
        .unwrap();
    assert_eq!(
        orders::get(&db, id).await.unwrap().status,
        Status::Delivered,
        "chưa tự nghiệm thu trước 14 ngày"
    );
    wait_mail(
        &email,
        &format!("Nhắc nghiệm thu mốc 2 của đơn {}", order.code),
    )
    .await;
    orders::process_due(&state, start + Days::days(8))
        .await
        .unwrap();
    assert_eq!(
        mail_count(
            &email,
            &format!("Nhắc nghiệm thu mốc 2 của đơn {}", order.code)
        )
        .await,
        1,
        "chỉ nhắc một lần"
    );
    assert!(
        orders::process_due(&state, start + Days::days(14) + Days::hours(1))
            .await
            .unwrap()
            >= 1
    );
    let history = orders::history(&db, id).await.unwrap();
    assert!(
        history
            .iter()
            .any(|e| e.actor == orders::SYSTEM_ACTOR && e.note == "Nghiệm thu mốc 2"),
        "{history:?}"
    );
    let (m3, amount, _) = pending_charge(&db, id).await;
    assert_eq!(amount, 9_000_000);

    // Scenario "Gửi tin nhắn": đội V-Eco hỏi, khách nhận email và trả lời ngay trong đơn (có tệp).
    orders::post_message(
        &state,
        id,
        Some("Lan"),
        "Chị nhập kho theo lô hay theo từng món ạ?",
    )
    .await
    .unwrap();
    wait_mail(&email, &format!("Tin nhắn mới trong đơn {}", order.code)).await;
    let page = get(&user, &format!("/orders/{id}")).await;
    assert!(
        page.contains("Chị nhập kho theo lô hay theo từng món ạ?"),
        "{page}"
    );
    let form = reqwest::multipart::Form::new()
        .text("feco_csrf", csrf_of(&page))
        .text("body", "Theo lô, mẫu phiếu đính kèm.")
        .part(
            "files",
            reqwest::multipart::Part::bytes(b"lo,ma,sl".to_vec()).file_name("phieu-nhap.csv"),
        );
    let page = user
        .post(format!("{BASE}/orders/{id}/messages"))
        .multipart(form)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        page.contains("Theo lô, mẫu phiếu đính kèm.") && page.contains("phieu-nhap.csv"),
        "{page}"
    );
    wait_mail(
        ADMIN_EMAIL,
        &format!("Tin nhắn mới trong đơn {}", order.code),
    )
    .await;

    // Scenario "Mở tranh chấp" cho mốc 3: quản trị viên có việc kèm hạn 2 ngày làm việc; giải
    // quyết bằng hoàn một phần.
    orders::payment_settled(&state, m3, true, start)
        .await
        .unwrap();
    let delivered = OffsetDateTime::now_utc();
    orders::deliver(&state, id, 3, "Lan", &delivery(&app, "1.0.0"), delivered)
        .await
        .unwrap();
    let page = get(&user, &format!("/orders/{id}")).await;
    let (_, page) = post(
        &user,
        &format!("/orders/{id}/dispute"),
        &csrf_of(&page),
        &[
            ("milestone", "3"),
            ("note", "Báo cáo tháng không đúng spec mục 4"),
        ],
    )
    .await;
    assert!(page.contains(r#"data-status="disputed""#), "{page}");
    let respond_by = orders::business_days_after(OffsetDateTime::now_utc(), 2);
    let alert = wait_mail(ADMIN_EMAIL, &format!("Tranh chấp đơn {} mốc 3", order.code)).await;
    assert!(
        alert.contains(
            &respond_by
                .format(&time::macros::format_description!("[day]/[month]/[year]"))
                .unwrap()
        ),
        "{alert}"
    );
    let refund = orders::resolve_dispute(&state, id, "admin", Resolution::PartialRefund(2_000_000))
        .await
        .unwrap();
    assert!(refund.is_some());
    assert_eq!(
        orders::get(&db, id).await.unwrap().status,
        Status::Delivered
    );
    wait_mail(&email, &format!("Kết quả tranh chấp đơn {}", order.code)).await;
    // Quá 14 ngày sau bàn giao: không mở tranh chấp được nữa.
    assert!(
        orders::open_dispute(&state, customer, id, 3, "muộn", delivered + Days::days(15))
            .await
            .is_err()
    );

    // Nghiệm thu mốc cuối → Hoàn tất; đã trả đủ → tải được bàn giao cuối.
    let page = get(&user, &format!("/orders/{id}")).await;
    let (_, page) = post(
        &user,
        &format!("/orders/{id}/accept-milestone"),
        &csrf_of(&page),
        &[("milestone", "3")],
    )
    .await;
    assert!(page.contains(r#"data-status="completed""#), "{page}");
    assert!(page.contains(r#"id="handover""#), "{page}");
    let key = orders::handover_key(&orders::get(&db, id).await.unwrap());
    feco_server::storage::files_store(&state)
        .put(
            &key,
            feco_storage::Source::from(b"PK\x05\x06 ban giao".to_vec()),
            &feco_storage::PutOptions::default(),
        )
        .await
        .unwrap();
    let res = user
        .get(format!("{BASE}/orders/{id}/handover"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 200);
    assert_eq!(res.headers()["content-type"], "application/zip");
    assert_eq!(res.bytes().await.unwrap().as_ref(), b"PK\x05\x06 ban giao");
    // Lịch sử đầy đủ: ai, khi nào, từ đâu sang đâu.
    let page = get(&user, &format!("/orders/{id}")).await;
    for step in [
        "Nháp",
        "Đã gửi",
        "Đã báo giá",
        "Đang thực hiện",
        "Đã bàn giao",
        "Đang tranh chấp",
        "Hoàn tất",
        "Đội V-Eco (Lan)",
        "Hệ thống",
    ] {
        assert!(page.contains(step), "lịch sử thiếu {step}");
    }

    // Scenario "Hủy khi đang ở mốc 2": hoàn mốc 2, giữ tiền đặt cọc.
    let (_, page, url) = send_order_request(&user, "App bán hàng", true, vec![]).await;
    assert!(page.contains(r#"data-status="submitted""#), "{page}");
    let second = order_id_of(&url);
    orders::create_quote(
        &state,
        second,
        "Lan",
        &three_milestones(None),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    orders::accept_quote(&state, customer, second, OffsetDateTime::now_utc())
        .await
        .unwrap();
    let (dep, _, _) = pending_charge(&db, second).await;
    orders::payment_settled(&state, dep, true, OffsetDateTime::now_utc())
        .await
        .unwrap();
    orders::deliver(
        &state,
        second,
        1,
        "Lan",
        &delivery(&app, "0.1.0"),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    orders::accept_milestone(
        &state,
        second,
        1,
        &orders::customer_actor(customer),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    let (m2, _, _) = pending_charge(&db, second).await;
    orders::payment_settled(&state, m2, true, OffsetDateTime::now_utc())
        .await
        .unwrap();
    let page = get(&user, &format!("/orders/{second}")).await;
    let (_, page) = post(
        &user,
        &format!("/orders/{second}/cancel"),
        &csrf_of(&page),
        &[("note", "Đổi kế hoạch")],
    )
    .await;
    assert!(page.contains(r#"data-status="cancelled""#), "{page}");
    let refunds: Vec<(i64, String)> = sqlx::query_as(
        "SELECT amount_vnd, reason FROM payment_requests WHERE order_id = $1 AND kind = 'refund'",
    )
    .bind(second)
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(
        refunds,
        vec![(12_000_000, "Hủy đơn: hoàn mốc 2".to_owned())],
        "giữ tiền đặt cọc"
    );

    // Rà soát bảo mật thanh toán (12/12/2026): cổng đã thu khoản đặt cọc nhưng chưa ghi xong vào
    // đơn (đang xuất hóa đơn) thì khách chưa hủy được, kẻo mất tiền cọc mà không có lệnh hoàn.
    let (_, _, url) = send_order_request(&user, "App kho hàng", true, vec![]).await;
    let fourth = order_id_of(&url);
    orders::create_quote(
        &state,
        fourth,
        "Lan",
        &three_milestones(None),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    orders::accept_quote(&state, customer, fourth, OffsetDateTime::now_utc())
        .await
        .unwrap();
    let (dep4, amount4, _) = pending_charge(&db, fourth).await;
    sqlx::query(
        "INSERT INTO payment_transactions (id, request_id, attempt, provider, method, gateway_ref, amount_vnd,
             status, gateway_trans_id, created_at, expires_at, settled_at)
         VALUES ($1, $2, 1, 'manual', 'bank_transfer', $3, $4, 'succeeded', 'e2e', now(), now(), now())",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(dep4)
    .bind(format!("E2E-HUY-{}", uuid::Uuid::new_v4().simple()))
    .bind(amount4)
    .execute(&db)
    .await
    .unwrap();
    let err = orders::cancel(&state, customer, fourth, "Đổi ý")
        .await
        .expect_err("chưa cho hủy khi khoản đặt cọc đang được ghi nhận");
    assert!(format!("{err:?}").contains("payment_settling"), "{err:?}");
    let still: String = sqlx::query_scalar("SELECT status FROM payment_requests WHERE id = $1")
        .bind(dep4)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(
        still, "pending",
        "khoản đặt cọc không bị chuyển sang đã hủy"
    );
    // Ghi nhận xong: khoản đặt cọc đã trả, hủy lúc này đi theo quy tắc hủy đơn thường.
    orders::payment_settled(&state, dep4, true, OffsetDateTime::now_utc())
        .await
        .unwrap();
    orders::cancel(&state, customer, fourth, "Đổi ý")
        .await
        .unwrap();

    // Hủy trước khi đặt cọc: không mất phí, không có yêu cầu thanh toán nào còn chờ.
    let (_, _, url) = send_order_request(&user, "App chấm công", true, vec![]).await;
    let third = order_id_of(&url);
    orders::create_quote(
        &state,
        third,
        "Lan",
        &three_milestones(None),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    orders::accept_quote(&state, customer, third, OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert!(orders::cancel(&state, customer, third, "")
        .await
        .unwrap()
        .is_empty());
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM payment_requests WHERE order_id = $1 AND status = 'pending'",
    )
    .bind(third)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(pending, 0);
    assert!(
        orders::cancel(&state, customer, third, "").await.is_err(),
        "đã hủy thì là điểm cuối"
    );

    // Điều khoản dịch vụ xây app (bản nháp, phiên bản đang áp dụng).
    let terms = get(&reqwest::Client::new(), "/policy/custom-build").await;
    assert!(
        terms.contains(orders::TOS_VERSION) && terms.contains("Quyền sở hữu mã nguồn"),
        "{terms}"
    );
}

// ---------- Thanh toán và hóa đơn (tasks.md 13.1–13.6) ----------

/// Chờ email có tiêu đề chứa `subject`; trả nội dung chữ và tên các tệp đính kèm.
async fn wait_mail_with_files(to: &str, subject: &str) -> (String, Vec<String>) {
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
            let files = msg["Attachments"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a["FileName"].as_str().map(str::to_owned))
                .collect();
            return (msg["Text"].as_str().unwrap_or_default().to_owned(), files);
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    panic!("không thấy email tới {to} với tiêu đề chứa {subject:?}");
}

/// Khách chọn phương thức trên trang thanh toán; trả mã giao dịch (`app_trans_id`) mà V-Eco tạo
/// trên cổng (trình duyệt được chuyển tới trang của cổng giả).
async fn start_payment(c: &reqwest::Client, request: uuid::Uuid, method: &str) -> String {
    start_payment_url(c, request, method).await.0
}

/// Như `start_payment`, kèm địa chỉ cổng mà trình duyệt được chuyển tới.
async fn start_payment_url(
    c: &reqwest::Client,
    request: uuid::Uuid,
    method: &str,
) -> (String, String) {
    let page = get(c, &format!("/payments/{request}/pay")).await;
    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair("feco_csrf", &csrf_of(&page))
        .append_pair("method", method)
        .finish();
    let res = c
        .post(format!("{BASE}/payments/{request}/pay"))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .unwrap();
    let url = res.url().clone();
    if let Some((_, r)) = url.query_pairs().find(|(k, _)| k == "vnp_TxnRef") {
        return (r.into_owned(), url.to_string());
    }
    assert!(
        url.path().starts_with("/pay/"),
        "phải chuyển sang trang của cổng: {url} {}",
        res.text().await.unwrap()
    );
    (
        url.path().trim_start_matches("/pay/").to_owned(),
        url.to_string(),
    )
}

async fn zp_callback(body: &Value) -> Value {
    reqwest::Client::new()
        .post(format!("{BASE}/v1/payments/zalopay/callback"))
        .json(body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

/// Toàn bộ dữ liệu trong cơ sở dữ liệu, mỗi dòng một bản ghi JSON.
async fn dump_database(db: &feco_server::store::Db) -> String {
    let tables: Vec<String> = sqlx::query_scalar("SELECT table_name::text FROM information_schema.tables WHERE table_schema = 'public' AND table_type = 'BASE TABLE'")
        .fetch_all(db)
        .await
        .unwrap();
    let mut out = String::new();
    for t in tables {
        let rows: Option<String> = sqlx::query_scalar(&format!(
            "SELECT string_agg(row_to_json(x)::text, E'\\n') FROM \"{t}\" x"
        ))
        .fetch_one(db)
        .await
        .unwrap();
        out.push_str(&rows.unwrap_or_default());
        out.push('\n');
    }
    out
}

/// Spec payments: chọn phương thức, vòng đời giao dịch (webhook có chữ ký, trang chuyển hướng giả,
/// liên kết hết hạn sau 15 phút), không thu hai lần, hoàn tiền (một phần, vượt số đã thu, hai người
/// duyệt), hóa đơn cho khách doanh nghiệp, lịch sử và tải lại hóa đơn, đối soát giao dịch thiếu
/// webhook, và quét nhật ký cùng cơ sở dữ liệu sau một giao dịch thẻ thử.
#[tokio::test]
async fn payments_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::{
        orders::{self, Status},
        payments::{self, Requester, Settled, TxStatus},
    };
    use time::{Duration as Span, OffsetDateTime};
    let state = local_state();
    let db = state.db.clone();
    let fake = ZALOPAY.get().unwrap().clone();

    let (email, password) = unique("khach-thanh-toan");
    let user = app_browser();
    register_in(&user, &email, &password, "Anh Nam").await;
    verify_email(&user, &email).await;
    let customer = subject_of(&email).await;

    // Thông tin xuất hóa đơn: doanh nghiệp cần mã số thuế hợp lệ.
    let page = get(&user, "/payments").await;
    assert!(page.contains("Bạn chưa có giao dịch nào."), "{page}");
    let billing = |tax: &'static str| {
        vec![
            ("kind", "company"),
            ("name", "Công ty TNHH Kho Vui"),
            ("tax_code", tax),
            ("address", "12 Láng Hạ, Hà Nội"),
            ("email", email.as_str()),
        ]
    };
    let (status, page) = post(
        &user,
        "/payments/billing",
        &csrf_of(&page),
        &billing("01012345"),
    )
    .await;
    assert_eq!(status, 400, "{page}");
    assert!(page.contains("mã số thuế hợp lệ"), "{page}");
    let (_, page) = post(
        &user,
        "/payments/billing",
        &csrf_of(&page),
        &billing("0101234567"),
    )
    .await;
    assert!(page.contains("Đã lưu thông tin xuất hóa đơn."), "{page}");

    // Đơn 1 (9 + 12 + 9 triệu), khách chấp nhận báo giá: có yêu cầu thanh toán 9 triệu.
    let (_, _, url) = send_order_request(&user, "App bán hàng có hóa đơn", true, vec![]).await;
    let order = order_id_of(&url);
    let now = OffsetDateTime::now_utc();
    orders::create_quote(&state, order, "Lan", &three_milestones(None), now)
        .await
        .unwrap();
    orders::accept_quote(&state, customer, order, now)
        .await
        .unwrap();
    let (deposit, _, _) = pending_charge(&db, order).await;

    // Scenario "Chọn phương thức": số tiền, nội dung mốc, bốn phương thức.
    let page = get(&user, &format!("/orders/{order}")).await;
    assert!(
        page.contains(&format!("/payments/{deposit}/pay")),
        "trang đơn có nút Thanh toán"
    );
    let page = get(&user, &format!("/payments/{deposit}/pay")).await;
    assert!(
        page.contains("9.000.000 ₫") && page.contains("Mốc 1: Đặt cọc"),
        "{page}"
    );
    for m in [
        "QR chuyển khoản (VietQR)",
        "Thẻ ATM nội địa",
        "Ví điện tử ZaloPay",
        "Thẻ quốc tế (Visa, Mastercard, JCB)",
    ] {
        assert!(page.contains(m), "thiếu phương thức {m}");
    }
    // Người khác không mở được trang thanh toán của khách này.
    let (other_email, other_password) = unique("khac-thanh-toan");
    let other = app_browser();
    register_in(&other, &other_email, &other_password, "Người khác").await;
    assert_eq!(
        other
            .get(format!("{BASE}/payments/{deposit}/pay"))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        404
    );

    // Scenario "Liên kết hết hạn": quá 15 phút chưa trả → Hết hạn, tạo được liên kết mới.
    let first = start_payment(&user, deposit, "zalopay:domestic_card").await;
    assert_eq!(
        start_payment(&user, deposit, "zalopay:domestic_card").await,
        first,
        "liên kết còn hạn được dùng lại (idempotent)"
    );
    let created = fake.order(&first).unwrap();
    assert_eq!(created.amount, 9_000_000);
    assert!(
        created.embed_data.contains("domestic_card")
            && created.embed_data.contains("/payments/return"),
        "{}",
        created.embed_data
    );
    assert!(
        !created.description.contains(&email),
        "không gửi email khách cho cổng"
    );
    payments::process_due(&state, OffsetDateTime::now_utc() + Span::minutes(16))
        .await
        .unwrap();
    assert_eq!(
        payments::by_ref(&state, &first).await.unwrap().status,
        TxStatus::Expired
    );
    let second = start_payment(&user, deposit, "zalopay:domestic_card").await;
    assert_ne!(second, first, "liên kết mới cho cùng mốc");
    assert_eq!(payments::by_ref(&state, &second).await.unwrap().attempt, 2);

    // Scenario "Trang chuyển hướng bị giả": tham số "thành công" không có tác dụng.
    let fake_return = get(
        &user,
        &format!("/payments/return?apptransid={second}&status=1&checksum=gia"),
    )
    .await;
    assert!(
        fake_return.contains(r#"data-status="pending""#),
        "{fake_return}"
    );
    assert_eq!(
        payments::by_ref(&state, &second).await.unwrap().status,
        TxStatus::Pending
    );
    assert_eq!(
        orders::get(&db, order).await.unwrap().status,
        Status::Quoted
    );

    // Khách đổi sang VietQR (lần thử 3) và mở thêm thẻ quốc tế (lần thử 4) ở tab khác.
    let qr = start_payment(&user, deposit, "zalopay:vietqr").await;
    let card = start_payment(&user, deposit, "zalopay:international_card").await;

    // Scenario "Khách đóng trình duyệt sau khi trả tiền" + "Webhook đến hai lần": trả bằng thẻ
    // trên trang của cổng, không quay về; cổng gửi webhook đã ký ba lần.
    const PAN: &str = "4111111111111111";
    const CVV: &str = "987";
    let mut callback = fake.pay(&card, 36, Some(PAN));
    // Phòng trường hợp cổng gửi kèm dữ liệu thẻ: V-Eco phải lọc trước khi lưu.
    let mut data: Value = serde_json::from_str(callback["data"].as_str().unwrap()).unwrap();
    data["card_number"] = Value::from(PAN);
    data["cvv"] = Value::from(CVV);
    let data = data.to_string();
    callback = serde_json::json!({"data": data, "mac": feco_server::zalopay::hmac_hex(ZP_KEY2, &data), "type": 1});
    let mut forged = callback.clone();
    forged["mac"] = Value::from(feco_server::zalopay::hmac_hex("khoa-gia", &data));
    assert_eq!(
        zp_callback(&forged).await["return_code"],
        -1,
        "chữ ký sai bị từ chối"
    );
    assert_eq!(
        payments::by_ref(&state, &card).await.unwrap().status,
        TxStatus::Pending
    );
    for _ in 0..3 {
        assert_eq!(zp_callback(&callback).await["return_code"], 1);
    }
    let paid_card = payments::by_ref(&state, &card).await.unwrap();
    assert_eq!(paid_card.status, TxStatus::Succeeded);
    let o = orders::get(&db, order).await.unwrap();
    assert_eq!(
        o.status,
        Status::InProgress,
        "đơn được cập nhật như bình thường"
    );
    wait_mail(&email, &format!("Đã nhận thanh toán đơn {}", o.code)).await;
    assert_eq!(
        mail_count(&email, &format!("Đã nhận thanh toán đơn {}", o.code)).await,
        1,
        "chỉ ghi nhận một lần"
    );
    let succeeded: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM payment_transactions WHERE request_id = $1 AND status = 'succeeded'",
    )
    .bind(deposit)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(succeeded, 1);

    // Scenario "Khách doanh nghiệp": hóa đơn mang tên công ty và mã số thuế, gửi qua email.
    let (mail, files) =
        wait_mail_with_files(&email, &format!("Hóa đơn thanh toán đơn {}", o.code)).await;
    assert!(
        mail.contains("Công ty TNHH Kho Vui") && mail.contains("0101234567"),
        "{mail}"
    );
    assert!(
        files
            .iter()
            .any(|f| f.starts_with("FECO-NHAP-") && f.ends_with(".html")),
        "{files:?}"
    );

    // Trang chuyển về sau khi đã trả: Thành công.
    let back = get(&user, &format!("/payments/return?apptransid={card}")).await;
    assert!(back.contains(r#"data-status="succeeded""#), "{back}");

    // Scenario "Khách trả hai lần": trả tiếp bằng QR → giao dịch thứ hai tự hoàn, quản trị viên được báo.
    let second_pay = fake.pay(&qr, 38, None);
    assert_eq!(zp_callback(&second_pay).await["return_code"], 1);
    let twice = payments::by_ref(&state, &qr).await.unwrap();
    assert_eq!(twice.status, TxStatus::Succeeded);
    assert_eq!(
        twice.refunded_vnd, 9_000_000,
        "đã hoàn toàn bộ giao dịch thứ hai"
    );
    assert_eq!(
        fake.refunded(twice.gateway_trans_id.as_deref().unwrap()),
        9_000_000,
        "cổng nhận lệnh hoàn"
    );
    assert_eq!(
        fake.refunded(paid_card.gateway_trans_id.as_deref().unwrap()),
        0
    );
    wait_mail(ADMIN_EMAIL, &format!("Giao dịch {qr} thu thừa")).await;
    wait_mail(&email, &format!("Hoàn tiền đơn {}", o.code)).await;
    wait_mail_with_files(&email, &format!("Hóa đơn điều chỉnh đơn {}", o.code)).await;
    // Giao dịch còn treo (lần thử 2) cổng cũng báo đã trả qua truy vấn chủ động: cũng tự hoàn.
    let _ = fake.pay(&second, 39, None); // mất webhook
    assert!(matches!(
        payments::confirm(&state, &second, "query", OffsetDateTime::now_utc())
            .await
            .unwrap(),
        TxStatus::Succeeded
    ));
    assert_eq!(
        payments::by_ref(&state, &second)
            .await
            .unwrap()
            .refunded_vnd,
        9_000_000
    );

    // Scenario "Hoàn một phần" và "Hoàn vượt số đã thu" (giao dịch 9 triệu bằng thẻ).
    let partial = payments::request_refund(
        &state,
        paid_card.id,
        4_000_000,
        "Tranh chấp mốc 1",
        Requester::Admin("lan".into()),
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        payments::refund(&state, partial).await.unwrap().status,
        "succeeded"
    );
    assert_eq!(
        fake.refunded(paid_card.gateway_trans_id.as_deref().unwrap()),
        4_000_000
    );
    let err = payments::request_refund(
        &state,
        paid_card.id,
        6_000_000,
        "Hoàn thêm",
        Requester::Admin("lan".into()),
        None,
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("refund_exceeds_payment"), "{err}");
    let page = get(&user, "/payments").await;
    assert!(
        page.contains("Đã hoàn một phần") && page.contains("Đã hoàn tiền"),
        "{page}"
    );

    // Scenario "Tải lại hóa đơn": từ Lịch sử thanh toán; người khác không tải được.
    let invoice = Regex::new(r#"href="(/payments/invoices/[0-9a-f-]{36})""#)
        .unwrap()
        .captures(&page)
        .unwrap()[1]
        .to_owned();
    let doc = get(&user, &invoice).await;
    assert!(
        doc.contains("Công ty TNHH Kho Vui") && doc.contains("0101234567"),
        "{doc}"
    );
    assert_eq!(
        other
            .get(format!("{BASE}{invoice}"))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        404
    );

    // Đơn 2 (18 + 30 + 12 triệu): Scenario "Giao dịch thiếu webhook" qua đối soát hằng ngày.
    let (_, _, url) = send_order_request(&user, "App chấm công", true, vec![]).await;
    let order2 = order_id_of(&url);
    let mut q = three_milestones(None);
    for (m, amount) in q
        .milestones
        .iter_mut()
        .zip([18_000_000, 30_000_000, 12_000_000])
    {
        m.amount_vnd = amount;
    }
    orders::create_quote(&state, order2, "Lan", &q, OffsetDateTime::now_utc())
        .await
        .unwrap();
    orders::accept_quote(&state, customer, order2, OffsetDateTime::now_utc())
        .await
        .unwrap();
    let (deposit2, _, _) = pending_charge(&db, order2).await;
    let missing = start_payment(&user, deposit2, "zalopay:zalopay_wallet").await;
    let _ = fake.pay(&missing, 38, None); // cổng đã thu, webhook không tới
    let today = OffsetDateTime::now_utc()
        .to_offset(time::macros::offset!(+7))
        .date();
    let mismatches = payments::reconcile(&state, today, OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert!(
        mismatches
            .iter()
            .any(|m| m.gateway_ref == missing && m.kind == "missing_webhook"),
        "{mismatches:?}"
    );
    assert_eq!(
        payments::by_ref(&state, &missing).await.unwrap().status,
        TxStatus::Succeeded
    );
    assert_eq!(
        orders::get(&db, order2).await.unwrap().status,
        Status::InProgress,
        "đơn được cập nhật"
    );
    wait_mail(ADMIN_EMAIL, &format!("Đối soát ngày {today}")).await;
    // Chạy lại: không còn chênh lệch thiếu webhook.
    let again = payments::reconcile(&state, today, OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert!(!again.iter().any(|m| m.gateway_ref == missing), "{again:?}");

    // Scenario "Hoàn tiền lớn": 15 triệu chờ quản trị viên thứ hai phê duyệt.
    let tx2 = payments::by_ref(&state, &missing).await.unwrap();
    let big = payments::request_refund(
        &state,
        tx2.id,
        15_000_000,
        "Khách hủy phần lớn phạm vi",
        Requester::Admin("lan".into()),
        None,
    )
    .await
    .unwrap();
    let r = payments::refund(&state, big).await.unwrap();
    assert_eq!(
        (r.status.as_str(), r.label(true)),
        ("pending_approval", "Chờ phê duyệt")
    );
    assert_eq!(
        fake.refunded(tx2.gateway_trans_id.as_deref().unwrap()),
        0,
        "chưa gửi lệnh tới cổng"
    );
    let err = payments::approve_refund(&state, big, "lan")
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("second_approver_required"),
        "{err}"
    );
    assert_eq!(
        payments::approve_refund(&state, big, "minh")
            .await
            .unwrap()
            .status,
        "succeeded"
    );
    assert_eq!(
        fake.refunded(tx2.gateway_trans_id.as_deref().unwrap()),
        15_000_000
    );
    // Vượt số đã thu: 15 + 13 > 18 triệu.
    assert!(payments::request_refund(
        &state,
        tx2.id,
        13_000_000,
        "Hoàn thêm",
        Requester::Admin("lan".into()),
        None
    )
    .await
    .is_err());
    // Callback trùng của một giao dịch đã ghi nhận vẫn là "Duplicate".
    assert_eq!(
        payments::settle(
            &state,
            &missing,
            tx2.gateway_trans_id.as_deref().unwrap(),
            18_000_000,
            None,
            "callback",
            OffsetDateTime::now_utc()
        )
        .await
        .unwrap(),
        Settled::Duplicate
    );

    // tasks.md 13.6: sau giao dịch thẻ thử, không có số thẻ đầy đủ hay CVV trong nhật ký và CSDL.
    assert!(
        fake.inner.lock().unwrap().cards.iter().any(|c| c == PAN),
        "khách đã nhập thẻ trên trang của cổng"
    );
    let dump = dump_database(&db).await;
    let logs = String::from_utf8_lossy(&LOGS.lock().unwrap()).into_owned();
    assert!(
        logs.contains(&card),
        "nhật ký có ghi về giao dịch này (đã bắt được nhật ký)"
    );
    for (name, text) in [("cơ sở dữ liệu", &dump), ("nhật ký", &logs)] {
        assert!(
            !text.contains(PAN) && !text.contains("4111 1111 1111 1111"),
            "số thẻ trong {name}"
        );
        let lower = text.to_ascii_lowercase();
        assert!(
            !lower.contains("\"cvv\"") && !lower.contains("\"card_number\""),
            "trường thẻ trong {name}"
        );
    }
    assert!(
        dump.contains(&card),
        "bản sao CSDL có dữ liệu giao dịch (phép quét có nghĩa)"
    );
}

/// Tạo một đơn đã chấp nhận báo giá (9 + 12 + 9 triệu); trả (đơn, yêu cầu thanh toán đặt cọc).
async fn accepted_order(
    state: &AppState,
    user: &reqwest::Client,
    customer: uuid::Uuid,
    title: &str,
) -> (uuid::Uuid, uuid::Uuid) {
    let (_, _, url) = send_order_request(user, title, true, vec![]).await;
    let order = order_id_of(&url);
    let now = time::OffsetDateTime::now_utc();
    feco_server::orders::create_quote(state, order, "Lan", &three_milestones(None), now)
        .await
        .unwrap();
    feco_server::orders::accept_quote(state, customer, order, now)
        .await
        .unwrap();
    let (deposit, _, _) = pending_charge(&state.db, order).await;
    (order, deposit)
}

/// Task 13.2: cổng VNPAY (QR, thẻ ATM, thẻ quốc tế) và MoMo (ví): ký URL thanh toán, IPN có chữ
/// ký (lặp lại, giả mạo), truy vấn chủ động (hết hạn, thiếu IPN), hoàn tiền một phần.
#[tokio::test]
async fn vnpay_and_momo_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::{
        orders::{self, Status},
        payments::{self, Requester, TxStatus},
    };
    use time::{Duration as Span, OffsetDateTime};
    let state = local_state();
    let db = state.db.clone();
    let vnpay = VNPAY.get().unwrap().clone();
    let momo = MOMO.get().unwrap().clone();

    let (email, password) = unique("khach-vnpay-momo");
    let user = app_browser();
    register_in(&user, &email, &password, "Chị Mai").await;
    verify_email(&user, &email).await;
    let customer = subject_of(&email).await;

    // Trang thanh toán hiện phương thức của cả ba cổng.
    let (order, deposit) = accepted_order(&state, &user, customer, "App giữ chỗ nhà hàng").await;
    let page = get(&user, &format!("/payments/{deposit}/pay")).await;
    for m in [
        "QR chuyển khoản (VietQR) (VNPAY)",
        "Thẻ ATM nội địa (VNPAY)",
        "Thẻ quốc tế (Visa, Mastercard, JCB) (VNPAY)",
        "Ví điện tử MoMo (MoMo)",
        "Ví điện tử ZaloPay (ZaloPay)",
    ] {
        assert!(page.contains(m), "thiếu {m}");
    }

    // VNPAY: URL thanh toán được ký đúng (cổng giả kiểm chữ ký như VNPAY).
    let (txn, url) = start_payment_url(&user, deposit, "vnpay:vietqr").await;
    assert!(
        url.contains("vnp_BankCode=VNPAYQR") && url.contains("vnp_Amount=900000000"),
        "{url}"
    );
    assert!(!txn.contains('_'), "mã giao dịch VNPAY chỉ có chữ và số");
    assert_eq!(vnpay.open(&url).unwrap(), txn);
    // IPN có chữ ký: ghi nhận một lần; lặp lại → 02; giả mạo → 97.
    let ipn = vnpay.pay(&txn, "QRCODE");
    let call = |params: std::collections::BTreeMap<String, String>| async move {
        let q = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(params.iter())
            .finish();
        reqwest::Client::new()
            .get(format!("{BASE}/v1/payments/vnpay/ipn?{q}"))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()
    };
    let mut forged = ipn.clone();
    forged.insert("vnp_Amount".into(), "100".into());
    assert_eq!(call(forged).await["RspCode"], "97");
    assert_eq!(call(ipn.clone()).await["RspCode"], "00");
    assert_eq!(call(ipn.clone()).await["RspCode"], "02", "IPN lặp lại");
    let paid = payments::by_ref(&state, &txn).await.unwrap();
    assert_eq!(
        (paid.status, paid.provider.as_str()),
        (TxStatus::Succeeded, "vnpay")
    );
    assert_eq!(
        orders::get(&db, order).await.unwrap().status,
        Status::InProgress
    );
    // Trang chuyển về của VNPAY (vnp_TxnRef) cũng tra đúng giao dịch.
    let back = get(
        &user,
        &format!("/payments/return?vnp_TxnRef={txn}&vnp_ResponseCode=00"),
    )
    .await;
    assert!(back.contains(r#"data-status="succeeded""#), "{back}");
    // Hoàn một phần qua API hoàn tiền của VNPAY (chữ ký pipe, HMAC-SHA512).
    let r = payments::request_refund(
        &state,
        paid.id,
        4_000_000,
        "Tranh chấp",
        Requester::Admin("lan".into()),
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        payments::refund(&state, r).await.unwrap().status,
        "succeeded"
    );
    assert_eq!(vnpay.refunded(&txn), 4_000_000);

    // VNPAY querydr: liên kết hết hạn → Hết hạn; trả mà thiếu IPN → truy vấn ghi nhận.
    let (order2, deposit2) = accepted_order(&state, &user, customer, "App đặt lịch spa").await;
    let (atm, url) = start_payment_url(&user, deposit2, "vnpay:domestic_card").await;
    vnpay.open(&url).unwrap();
    payments::process_due(&state, OffsetDateTime::now_utc() + Span::minutes(16))
        .await
        .unwrap();
    assert_eq!(
        payments::by_ref(&state, &atm).await.unwrap().status,
        TxStatus::Expired
    );
    let (card, url) = start_payment_url(&user, deposit2, "vnpay:international_card").await;
    assert_ne!(card, atm);
    vnpay.open(&url).unwrap();
    let _ = vnpay.pay(&card, "ATM"); // IPN không tới
    assert_eq!(
        payments::confirm(&state, &card, "query", OffsetDateTime::now_utc())
            .await
            .unwrap(),
        TxStatus::Succeeded
    );
    assert_eq!(
        orders::get(&db, order2).await.unwrap().status,
        Status::InProgress
    );

    // MoMo: ví MoMo, IPN có chữ ký trả 204, giả mạo bị từ chối; hoàn một phần.
    let (order3, deposit3) = accepted_order(&state, &user, customer, "App bán vé").await;
    let wallet = start_payment(&user, deposit3, "momo:momo_wallet").await;
    let created = momo.order(&wallet).unwrap();
    assert_eq!(created.amount, 9_000_000);
    assert!(
        created.ipn_url.ends_with("/v1/payments/momo/ipn"),
        "{}",
        created.ipn_url
    );
    let ipn = momo.pay(&wallet, 777_001);
    let post_ipn = |b: Value| async move {
        reqwest::Client::new()
            .post(format!("{BASE}/v1/payments/momo/ipn"))
            .json(&b)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16()
    };
    let mut bad = ipn.clone();
    bad["amount"] = Value::from(1000);
    assert_eq!(post_ipn(bad).await, 400);
    assert_eq!(post_ipn(ipn.clone()).await, 204);
    assert_eq!(
        post_ipn(ipn).await,
        204,
        "IPN lặp lại vẫn được nhận, không ghi hai lần"
    );
    let tx = payments::by_ref(&state, &wallet).await.unwrap();
    assert_eq!(
        (tx.status, tx.provider.as_str()),
        (TxStatus::Succeeded, "momo")
    );
    assert_eq!(
        orders::get(&db, order3).await.unwrap().status,
        Status::InProgress
    );
    let r = payments::request_refund(
        &state,
        tx.id,
        2_000_000,
        "Hoàn một phần",
        Requester::Admin("lan".into()),
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        payments::refund(&state, r).await.unwrap().status,
        "succeeded"
    );
    assert_eq!(momo.refunded(777_001), 2_000_000);

    // MoMo thiếu IPN: truy vấn chủ động ghi nhận.
    let (order4, deposit4) = accepted_order(&state, &user, customer, "App học từ vựng").await;
    let wallet = start_payment(&user, deposit4, "momo:momo_wallet").await;
    let _ = momo.pay(&wallet, 777_002);
    assert_eq!(
        payments::confirm(&state, &wallet, "query", OffsetDateTime::now_utc())
            .await
            .unwrap(),
        TxStatus::Succeeded
    );
    assert_eq!(
        orders::get(&db, order4).await.unwrap().status,
        Status::InProgress
    );
}

/// Task 13.4: hóa đơn điện tử qua MISA meInvoice (máy chủ giả cùng giao thức): phát hành sau khi
/// thanh toán thành công cho khách doanh nghiệp, gửi email kèm PDF và mã tra cứu, hóa đơn điều
/// chỉnh giảm khi hoàn tiền tham chiếu hóa đơn gốc, tải lại PDF.
#[tokio::test]
async fn misa_einvoice_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::payments::{self, BillingProfile, Requester};
    let misa = feco_server::misa::testing::FakeMisa::serve("e2e-misa", "e2e-misa-secret")
        .await
        .unwrap();
    let mut vars = SERVER_VARS.get().unwrap().clone();
    for (k, v) in [
        ("FECO_MISA_CLIENT_ID", "e2e-misa"),
        ("FECO_MISA_CLIENT_SECRET", "e2e-misa-secret"),
        ("FECO_MISA_TAX_CODE", "0109999999"),
        ("FECO_MISA_USERNAME", "ketoan@f-eco.test"),
        ("FECO_MISA_PASSWORD", "e2e-fake-misa-password"),
        ("FECO_MISA_INV_SERIES", "1C26TFE"),
        ("FECO_MISA_VAT_RATE", "10%"),
    ] {
        vars.insert(k.into(), v.into());
    }
    vars.insert("FECO_MISA_ENDPOINT".into(), misa.endpoint());
    let state = AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap();
    let now = time::OffsetDateTime::now_utc();

    let (email, password) = unique("khach-hoa-don");
    let user = app_browser();
    register_in(&user, &email, &password, "Anh Long").await;
    verify_email(&user, &email).await;
    let customer = subject_of(&email).await;
    payments::save_billing_profile(
        &state,
        customer,
        &BillingProfile {
            kind: "company".into(),
            name: "Công ty CP Phần mềm Sao Mai".into(),
            tax_code: Some("0312345678".into()),
            address: "12 Lê Lợi, Quận 1, TP Hồ Chí Minh".into(),
            email: email.clone(),
        },
    )
    .await
    .unwrap();
    let (order, deposit) = accepted_order(&state, &user, customer, "App kế toán kho").await;
    let code = feco_server::orders::get(&state.db, order)
        .await
        .unwrap()
        .code;
    let gateway_ref = start_payment(&user, deposit, "zalopay:vietqr").await;
    let body = ZALOPAY.get().unwrap().pay(&gateway_ref, 38, None);
    assert_eq!(
        payments::handle_callback(&state, &body, now).await["return_code"],
        1
    );

    // Hóa đơn gốc phát hành qua MISA với thông tin doanh nghiệp; giá đã gồm thuế 10%.
    let inv = misa
        .published
        .lock()
        .unwrap()
        .last()
        .cloned()
        .expect("đã phát hành ở MISA");
    assert_eq!(inv["BuyerLegalName"], "Công ty CP Phần mềm Sao Mai");
    assert_eq!(inv["BuyerTaxCode"], "0312345678");
    assert_eq!(inv["InvSeries"], "1C26TFE");
    assert_eq!(
        (
            inv["TotalAmount"].as_i64(),
            inv["TotalAmountWithoutVAT"].as_i64(),
            inv["TotalVATAmount"].as_i64()
        ),
        (Some(9_000_000), Some(8_181_818), Some(818_182))
    );
    let original_no = misa.numbers.lock().unwrap().last().cloned().unwrap();
    let (mail, files) =
        wait_mail_with_files(&email, &format!("Hóa đơn thanh toán đơn {code}")).await;
    assert!(
        mail.contains("Mã tra cứu hóa đơn điện tử: TRA") && mail.contains("0312345678"),
        "{mail}"
    );
    assert!(
        files
            .iter()
            .any(|f| f.starts_with("1C26TFE-") && f.ends_with(".pdf")),
        "{files:?}"
    );
    let invoices = payments::invoices_of(&state, customer).await.unwrap();
    let original = invoices.iter().find(|i| i.kind == "original").unwrap();
    assert_eq!(original.provider, "misa");
    let pdf = payments::invoice_document(&state, customer, original.id)
        .await
        .unwrap();
    assert_eq!(pdf.content_type, "application/pdf");
    assert!(pdf.bytes.starts_with(b"%PDF"));

    // Hoàn 4 triệu → hóa đơn điều chỉnh giảm qua MISA, tham chiếu hóa đơn gốc.
    let tx = payments::by_ref(&state, &gateway_ref).await.unwrap();
    payments::request_refund(
        &state,
        tx.id,
        4_000_000,
        "Tranh chấp mốc 1",
        Requester::Admin("lan".into()),
        None,
    )
    .await
    .unwrap();
    let adj = misa.published.lock().unwrap().last().cloned().unwrap();
    assert_eq!(adj["ReferenceType"], 2);
    assert_eq!(adj["OrgInvNo"], original_no.as_str());
    assert_eq!(adj["OrgInvSeries"], "C26TFE");
    assert_eq!(adj["TotalAmount"], 4_000_000);
    let (mail, _) = wait_mail_with_files(&email, &format!("Hóa đơn điều chỉnh đơn {code}")).await;
    assert!(mail.contains("điều chỉnh giảm"), "{mail}");
}

// ---------- Bảng quản trị và thông báo (tasks.md 14.1–14.3) ----------

/// Khóa bảo mật phần mềm cho kiểm thử: tạo và ký phản hồi WebAuthn (ES256, attestation "none")
/// như một khóa phần cứng, để đăng ký passkey và đăng nhập bước hai với Kratos thật.
struct SoftKey {
    key: aws_lc_rs::signature::EcdsaKeyPair,
    id: Vec<u8>,
    counter: u32,
}

mod cbor {
    fn head(out: &mut Vec<u8>, major: u8, v: u64) {
        let m = major << 5;
        match v {
            0..=23 => out.push(m | v as u8),
            24..=0xff => out.extend_from_slice(&[m | 24, v as u8]),
            0x100..=0xffff => {
                out.push(m | 25);
                out.extend_from_slice(&(v as u16).to_be_bytes());
            }
            _ => {
                out.push(m | 26);
                out.extend_from_slice(&(v as u32).to_be_bytes());
            }
        }
    }
    pub fn int(out: &mut Vec<u8>, v: i64) {
        if v >= 0 {
            head(out, 0, v as u64)
        } else {
            head(out, 1, (-1 - v) as u64)
        }
    }
    pub fn bytes(out: &mut Vec<u8>, b: &[u8]) {
        head(out, 2, b.len() as u64);
        out.extend_from_slice(b);
    }
    pub fn text(out: &mut Vec<u8>, s: &str) {
        head(out, 3, s.len() as u64);
        out.extend_from_slice(s.as_bytes());
    }
    pub fn map(out: &mut Vec<u8>, n: usize) {
        head(out, 5, n as u64);
    }
}

fn b64url(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

fn sha256(b: &[u8]) -> Vec<u8> {
    use sha2::Digest;
    sha2::Sha256::digest(b).to_vec()
}

/// Tùy chọn WebAuthn Kratos đặt trong `onclick` của nút passkey.
fn webauthn_options(page: &str, button: &str) -> Value {
    let doc = Html::parse_document(page);
    let onclick = doc
        .select(&Selector::parse(&format!("button[name=\"{button}\"]")).unwrap())
        .next()
        .and_then(|b| b.value().attr("onclick").map(str::to_owned))
        .unwrap_or_else(|| panic!("trang không có nút {button}:\n{page}"));
    let start = onclick.find('(').unwrap() + 1;
    let end = onclick.rfind(')').unwrap();
    serde_json::from_str(&onclick[start..end])
        .unwrap_or_else(|e| panic!("tùy chọn WebAuthn không đọc được ({e}): {onclick}"))
}

impl SoftKey {
    fn new() -> Self {
        let key = aws_lc_rs::signature::EcdsaKeyPair::generate(
            &aws_lc_rs::signature::ECDSA_P256_SHA256_ASN1_SIGNING,
        )
        .unwrap();
        let mut id = vec![0u8; 32];
        getrandom_fill(&mut id);
        SoftKey {
            key,
            id,
            counter: 0,
        }
    }

    fn client_data(kind: &str, challenge: &str) -> Vec<u8> {
        serde_json::json!({"type": kind, "challenge": challenge, "origin": BASE, "crossOrigin": false}).to_string().into_bytes()
    }

    /// Phản hồi `navigator.credentials.create()`.
    fn register(&self, options: &Value) -> String {
        use aws_lc_rs::signature::KeyPair;
        let pk = &options["publicKey"];
        let rp_id = pk["rp"]["id"].as_str().unwrap();
        let point = self.key.public_key().as_ref();
        let mut cose = Vec::new();
        cbor::map(&mut cose, 5);
        cbor::int(&mut cose, 1);
        cbor::int(&mut cose, 2);
        cbor::int(&mut cose, 3);
        cbor::int(&mut cose, -7);
        cbor::int(&mut cose, -1);
        cbor::int(&mut cose, 1);
        cbor::int(&mut cose, -2);
        cbor::bytes(&mut cose, &point[1..33]);
        cbor::int(&mut cose, -3);
        cbor::bytes(&mut cose, &point[33..65]);
        let mut auth = sha256(rp_id.as_bytes());
        auth.push(0x45); // UP, UV, AT
        auth.extend_from_slice(&0u32.to_be_bytes());
        auth.extend_from_slice(&[0u8; 16]);
        auth.extend_from_slice(&(self.id.len() as u16).to_be_bytes());
        auth.extend_from_slice(&self.id);
        auth.extend_from_slice(&cose);
        let mut att = Vec::new();
        cbor::map(&mut att, 3);
        cbor::text(&mut att, "fmt");
        cbor::text(&mut att, "none");
        cbor::text(&mut att, "attStmt");
        cbor::map(&mut att, 0);
        cbor::text(&mut att, "authData");
        cbor::bytes(&mut att, &auth);
        let client = Self::client_data("webauthn.create", pk["challenge"].as_str().unwrap());
        serde_json::json!({
            "id": b64url(&self.id), "rawId": b64url(&self.id), "type": "public-key",
            "response": {"attestationObject": b64url(&att), "clientDataJSON": b64url(&client)},
            "clientExtensionResults": {}
        })
        .to_string()
    }

    /// Phản hồi `navigator.credentials.get()`.
    fn assert(&mut self, options: &Value) -> String {
        let pk = &options["publicKey"];
        let rp_id = pk["rpId"].as_str().unwrap();
        self.counter += 1;
        let mut auth = sha256(rp_id.as_bytes());
        auth.push(0x05); // UP, UV
        auth.extend_from_slice(&self.counter.to_be_bytes());
        let client = Self::client_data("webauthn.get", pk["challenge"].as_str().unwrap());
        let mut signed = auth.clone();
        signed.extend_from_slice(&sha256(&client));
        let sig = self
            .key
            .sign(&aws_lc_rs::rand::SystemRandom::new(), &signed)
            .unwrap();
        serde_json::json!({
            "id": b64url(&self.id), "rawId": b64url(&self.id), "type": "public-key",
            "response": {"authenticatorData": b64url(&auth), "clientDataJSON": b64url(&client), "signature": b64url(sig.as_ref())},
            "clientExtensionResults": {}
        })
        .to_string()
    }
}

fn getrandom_fill(b: &mut [u8]) {
    use aws_lc_rs::rand::SecureRandom;
    aws_lc_rs::rand::SystemRandom::new().fill(b).unwrap();
}

/// Gửi biểu mẫu của một nhóm Kratos, thay các trường ẩn trùng tên bằng giá trị mới.
async fn submit_group(
    c: &reqwest::Client,
    page: &str,
    group: &str,
    extra: &[(&str, &str)],
) -> String {
    let mut form = parse_group_form(page, group);
    form.fields
        .retain(|(k, _)| !extra.iter().any(|(e, _)| e == k));
    submit(c, &form, extra).await
}

/// Một quản trị viên có passkey, đã đăng nhập bằng mật khẩu và passkey.
async fn admin_with_passkey(
    state: &AppState,
    prefix: &str,
    roles: &[feco_server::admin::Role],
) -> (reqwest::Client, String) {
    let (email, password) = unique(prefix);
    let c = app_browser();
    register_in(&c, &email, &password, "Quản trị viên").await;
    verify_email(&c, &email).await;
    feco_server::admin::set_member(state, "khoi-tao", &email, roles)
        .await
        .unwrap();
    // Chưa có passkey: không vào được bảng quản trị.
    let res = c.get(format!("{BASE}/admin")).send().await.unwrap();
    assert_eq!(res.status().as_u16(), 403);
    assert!(
        res.text().await.unwrap().contains("passkey"),
        "phải yêu cầu passkey"
    );
    // Thêm passkey (khóa bảo mật) trong Cài đặt.
    let key = SoftKey::new();
    let settings = get(&c, "/settings").await;
    let options = webauthn_options(&settings, "webauthn_register_trigger");
    let page = submit_group(
        &c,
        &settings,
        "webauthn",
        &[
            ("webauthn_register", &key.register(&options)),
            ("webauthn_register_displayname", "Khóa thử"),
        ],
    )
    .await;
    assert!(page.contains("Đã lưu thay đổi."), "{page}");
    // Mật khẩu vẫn chưa đủ: phiên phải có bước passkey.
    let mut key = key;
    let other = app_browser();
    let page = login(&other, &email, &password).await;
    let options = webauthn_options(&page, "webauthn_login_trigger");
    let home = submit_group(
        &other,
        &page,
        "webauthn",
        &[("webauthn_login", &key.assert(&options))],
    )
    .await;
    assert!(home.contains(&email), "{home}");
    (other, email)
}

/// Spec admin-console và notifications.
#[tokio::test]
async fn admin_console_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::{
        admin::Role,
        notifications::{self, Category, Note},
        orders, payments,
    };
    use time::{Duration as Span, OffsetDateTime};
    let state = local_state();
    let db = state.db.clone();

    // Khách hàng có hai đơn đang thực hiện (đặt cọc đã thu).
    let (cust_email, cust_password) = unique("khach-quan-tri");
    let customer_browser = app_browser();
    register_in(&customer_browser, &cust_email, &cust_password, "Chị Thu").await;
    verify_email(&customer_browser, &cust_email).await;
    let customer = subject_of(&cust_email).await;
    let (late, late_deposit) =
        accepted_order(&state, &customer_browser, customer, "App tồn kho sắp trễ").await;
    let (calm, calm_deposit) =
        accepted_order(&state, &customer_browser, customer, "App lịch hẹn").await;
    for d in [late_deposit, calm_deposit] {
        payments::record_manual(&state, d, OffsetDateTime::now_utc())
            .await
            .unwrap();
    }
    // Mốc 2 của đơn "sắp trễ" còn 1 ngày tới hạn, chưa bàn giao.
    sqlx::query("UPDATE order_milestones SET due_at = now() + interval '1 day' WHERE order_id = $1 AND position = 2").bind(late).execute(&db).await.unwrap();
    let late_code = orders::get(&db, late).await.unwrap().code;
    let calm_code = orders::get(&db, calm).await.unwrap().code;

    // Scenario "Hỗ trợ cố hoàn tiền": chức năng bị ẩn, gọi thẳng bị 403.
    let (support, support_email) = admin_with_passkey(&state, "ho-tro", &[Role::Support]).await;
    let home = get(&support, "/admin").await;
    assert!(
        home.contains("Hỗ trợ người dùng") && !home.contains("/admin/refunds"),
        "{home}"
    );
    // Scenario "Thẻ theo vai trò" (web-ui-and-japanese): Hỗ trợ không thấy doanh thu hay hoàn tiền.
    assert!(home.contains(r#"id="kpi-users""#), "{home}");
    for hidden in [
        "kpi-revenue",
        "kpi-refunds",
        "revenue-chart",
        "kpi-role-requests",
    ] {
        assert!(!home.contains(hidden), "Hỗ trợ không được thấy {hidden}");
    }
    // Passkey bắt buộc (cờ dev tắt): không có cảnh báo.
    assert!(!home.contains("dev-no-passkey"));
    // Trang hồ sơ: người đã có passkey thấy xác thực hai lớp đang bật, và lối tắt Bảng quản trị.
    let profile = get(&support, "/account").await;
    assert!(profile.contains("Đang bật xác thực hai lớp"), "{profile}");
    assert!(profile.contains("link-admin"), "{profile}");
    assert_eq!(
        support
            .get(format!("{BASE}/admin/refunds"))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        403
    );
    let token = csrf_of(&get(&support, "/orders").await);
    let (status, _) = post(
        &support,
        "/admin/refunds",
        &token,
        &[
            ("transaction", &uuid::Uuid::new_v4().to_string()),
            ("amount", "1000"),
            ("reason", "thử"),
        ],
    )
    .await;
    assert_eq!(status, 403, "API hoàn tiền từ chối vai trò Hỗ trợ");

    // Scenario "Xem hồ sơ": phải nhập lý do, lần xem vào nhật ký kiểm toán; email bị che.
    let page = get(&support, &format!("/admin/users?q={cust_email}")).await;
    let results: Vec<String> = Html::parse_document(&page)
        .select(&Selector::parse(".user-result code").unwrap())
        .map(|c| c.text().collect())
        .collect();
    assert_eq!(
        results,
        vec![feco_server::admin::mask_email(&cust_email)],
        "{page}"
    );
    let by_order = get(&support, &format!("/admin/users?q={late_code}")).await;
    assert!(
        by_order.contains(&format!("/admin/users/{customer}/view")),
        "tìm được theo mã đơn"
    );
    let (status, _) = post(
        &support,
        &format!("/admin/users/{customer}/view"),
        &csrf_of(&page),
        &[("reason", "")],
    )
    .await;
    assert_eq!(status, 400);
    let (status, profile) = post(
        &support,
        &format!("/admin/users/{customer}/view"),
        &csrf_of(&page),
        &[("reason", "Phiếu HT-1024")],
    )
    .await;
    assert_eq!(status, 200, "{profile}");
    assert!(
        profile.contains(&late_code) && !profile.contains(&cust_email),
        "{profile}"
    );
    let logged: Option<Value> = sqlx::query_scalar("SELECT details FROM audit_log WHERE action = 'admin.user_view' AND target = $1 AND actor_id = $2 ORDER BY at DESC LIMIT 1")
        .bind(customer.to_string())
        .bind(&support_email)
        .fetch_optional(&db)
        .await
        .unwrap();
    assert_eq!(logged.unwrap()["reason"], "Phiếu HT-1024");
    // Đăng xuất mọi phiên của người dùng theo yêu cầu.
    let (_, profile) = post(
        &support,
        &format!("/admin/users/{customer}/logout"),
        &csrf_of(&profile),
        &[("reason", "Phiếu HT-1024")],
    )
    .await;
    assert!(profile.contains("Đã đăng xuất mọi phiên"), "{profile}");
    assert!(state
        .kratos
        .identity_sessions(&customer.to_string())
        .await
        .unwrap()
        .iter()
        .all(|s| s["active"] != true));
    login(&customer_browser, &cust_email, &cust_password).await;

    // Quản lý dự án, tài chính, người duyệt, quản trị hệ thống.
    let (pm, pm_email) = admin_with_passkey(
        &state,
        "quan-ly",
        &[
            Role::ProjectManager,
            Role::Finance,
            Role::Reviewer,
            Role::Sysadmin,
        ],
    )
    .await;

    // Scenario "Đơn sắp trễ": cảnh báo, đứng đầu danh sách.
    let list = get(&pm, "/admin/orders").await;
    let rows: Vec<(String, bool)> = Html::parse_document(&list)
        .select(&Selector::parse("tr.admin-order").unwrap())
        .map(|r| {
            (
                r.value().attr("data-code").unwrap().to_owned(),
                r.value().attr("class").unwrap().contains("warning"),
            )
        })
        .collect();
    // (Đơn còn lại từ lần chạy trước có thể cũng đang cảnh báo.)
    assert!(rows.contains(&(late_code.clone(), true)), "{rows:?}");
    let first_calm = rows.iter().position(|r| !r.1).unwrap_or(rows.len());
    assert!(
        rows[first_calm..].iter().all(|r| !r.1),
        "đơn cảnh báo đứng đầu: {rows:?}"
    );
    assert!(rows.contains(&(calm_code.clone(), false)), "{rows:?}");

    // Scenario "Tin nhắn mới trong đơn": email chỉ báo có tin nhắn, không chép nội dung.
    let detail = get(&pm, &format!("/admin/orders/{late}")).await;
    let (status, _) = post(
        &pm,
        &format!("/admin/orders/{late}/message"),
        &csrf_of(&detail),
        &[("body", "Mật mã kho là KHO-7781, chị đổi giúp nhé")],
    )
    .await;
    assert_eq!(status, 200);
    let mail = wait_mail(&cust_email, &format!("Tin nhắn mới trong đơn {late_code}")).await;
    assert!(
        mail.contains(&format!("Bạn có tin nhắn mới trong đơn #{late_code}"))
            && !mail.contains("KHO-7781"),
        "{mail}"
    );
    assert!(mail.contains(&format!("/orders/{late}#thread")), "{mail}");

    // Tài chính hoàn một phần qua bảng quản trị.
    let tx: uuid::Uuid =
        sqlx::query_scalar("SELECT t.id FROM payment_transactions t WHERE t.request_id = $1")
            .bind(late_deposit)
            .fetch_one(&db)
            .await
            .unwrap();
    let refunds = get(&pm, "/admin/refunds").await;
    // Biểu mẫu hoàn tiền có nhãn cho từng ô.
    for id in ["refund-tx", "refund-amount", "refund-reason"] {
        assert!(
            refunds.contains(&format!(r#"for="{id}""#)),
            "thiếu nhãn {id}"
        );
    }
    let (status, page) = post(
        &pm,
        "/admin/refunds",
        &csrf_of(&refunds),
        &[
            ("transaction", &tx.to_string()),
            ("amount", "1.000.000"),
            ("reason", "Hỗ trợ thiện chí"),
        ],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(
        payments::transaction(&state, tx)
            .await
            .unwrap()
            .refunded_vnd,
        1_000_000
    );

    // Scenario "Xem khác biệt quyền": SoundLab 1.3.0 thêm scope phone so với 1.2.0.
    let account = uuid::Uuid::new_v4();
    let app = format!("soundlab-{}", &account.simple().to_string()[..8]);
    sqlx::query("INSERT INTO developer_accounts (id, kind, display_name, domain_token) VALUES ($1, 'individual', 'Nhóm SoundLab', 'x')").bind(account).execute(&db).await.unwrap();
    sqlx::query("INSERT INTO developer_apps (app_id, account_id, client_id, name, kind) VALUES ($1, $2, $3, 'SoundLab', 'desktop')")
        .bind(&app)
        .bind(account)
        .bind(uuid::Uuid::new_v4().to_string())
        .execute(&db)
        .await
        .unwrap();
    let manifest = |v: &str, extra: &str| {
        let text = format!(
            "id = \"{app}\"\nname = \"SoundLab\"\nversion = \"{v}\"\nlicense = \"MIT\"\nprivacy_policy = \"https://soundlab.example/privacy\"\nsummary = \"Thu âm\"\ncategory = \"Âm nhạc\"\n\n[[platforms]]\nos = \"windows\"\narch = \"x64\"\nentry = \"SoundLab.exe\"\n\n[scopes.profile]\npurpose = \"Hiển thị trên bản nhạc bạn chia sẻ\"\n{extra}"
        );
        (
            serde_json::to_value(feco_manifest::parse(&text).unwrap()).unwrap(),
            text,
        )
    };
    for (v, extra, status, stage, at) in [
        (
            "1.2.0",
            "",
            "approved",
            "done",
            OffsetDateTime::now_utc() - Span::days(30),
        ),
        (
            "1.3.0",
            "\n[scopes.phone]\npurpose = \"gửi mã xác nhận\"\n",
            "pending_review",
            "manual",
            OffsetDateTime::now_utc(),
        ),
    ] {
        let (json, toml) = manifest(v, extra);
        sqlx::query(
            "INSERT INTO app_versions (id, app_id, version, manifest, manifest_toml, status, created_by, created_at, submitted_at, review_stage, manual_reason)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, $9, 'Thêm scope')",
        )
        .bind(uuid::Uuid::new_v4())
        .bind(&app)
        .bind(v)
        .bind(json)
        .bind(toml)
        .bind(status)
        .bind(account)
        .bind(at)
        .bind(stage)
        .execute(&db)
        .await
        .unwrap();
    }
    let queue = get(&pm, "/admin/reviews").await;
    assert!(queue.contains(&format!("{app} 1.3.0")), "{queue}");
    assert!(
        queue.contains("Thêm scope: phone (mục đích: gửi mã xác nhận)"),
        "{queue}"
    );
    let version_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM app_versions WHERE app_id = $1 AND version = '1.3.0'")
            .bind(&app)
            .fetch_one(&db)
            .await
            .unwrap();
    let (status, page) = post(
        &pm,
        &format!("/admin/reviews/{version_id}/reject"),
        &csrf_of(&queue),
        &[("clause", "misleading"), ("note", "")],
    )
    .await;
    assert_eq!(status, 400, "quyết định phải kèm lý do: {page}");

    // Quản trị hệ thống thêm vai trò; người không phải quản trị bị 403.
    let members = get(&pm, "/admin/members").await;
    let (status, page) = post(
        &pm,
        "/admin/members",
        &csrf_of(&members),
        &[
            ("email", &cust_email),
            ("platform_role", "admin"),
            ("role", "support"),
            ("reason", "Hỗ trợ khách hàng ca tối"),
        ],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("Đã đổi vai trò."), "{page}");
    assert_eq!(
        feco_server::admin::admin_roles(&state, customer)
            .await
            .unwrap()
            .unwrap()
            .1,
        vec![Role::Support]
    );
    feco_server::admin::set_member(&state, "khoi-tao", &cust_email, &[])
        .await
        .unwrap();

    // ---- platform-roles: phân quyền người dùng ----
    use feco_server::roles::{self, PlatformRole};
    // Scenario "Thiếu lý do": bị từ chối, vai trò không đổi.
    let members = get(&pm, "/admin/members").await;
    let (status, page) = post(
        &pm,
        "/admin/members",
        &csrf_of(&members),
        &[
            ("email", &cust_email),
            ("platform_role", "developer"),
            ("reason", " "),
        ],
    )
    .await;
    assert_eq!(status, 400, "{page}");
    assert!(page.contains("Cần nhập lý do."), "{page}");
    assert_eq!(
        roles::role_of(&db, customer).await.unwrap(),
        PlatformRole::User
    );
    // Scenario "Tự hạ quyền".
    let (status, page) = post(
        &pm,
        "/admin/members",
        &csrf_of(&members),
        &[
            ("email", &pm_email),
            ("platform_role", "user"),
            ("reason", "Thử tự hạ quyền"),
        ],
    )
    .await;
    assert_eq!(status, 400, "{page}");
    assert!(
        page.contains("Không được tự đổi vai trò của chính mình."),
        "{page}"
    );
    // Scenario "Người dùng mở Cổng nhà phát triển".
    let page = get(&customer_browser, "/developer").await;
    assert!(page.contains("Cần quyền Lập trình viên"), "{page}");
    assert!(!page.contains("register-form"), "{page}");
    // Scenario "Gửi và được duyệt" / "Gửi trùng".
    let dev_csrf = csrf_of(&page);
    let (status, page) = post(
        &customer_browser,
        "/developer/role-request",
        &dev_csrf,
        &[("note", "Tôi muốn phát hành app ghi chú")],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("request-pending"), "{page}");
    // Đang chờ duyệt: trang không còn biểu mẫu; gửi trực tiếp lần nữa vẫn bị chặn.
    assert!(!page.contains("role-request-form"), "{page}");
    let (status, page) = post(
        &customer_browser,
        "/developer/role-request",
        &dev_csrf,
        &[("note", "Gửi lại")],
    )
    .await;
    assert_eq!(status, 409, "{page}");
    assert!(page.contains("đang chờ duyệt"), "{page}");
    wait_mail(
        ADMIN_EMAIL,
        &format!("{cust_email} yêu cầu vai trò Lập trình viên cá nhân"),
    )
    .await;
    let members = get(&pm, "/admin/members").await;
    assert!(
        members.contains("Tôi muốn phát hành app ghi chú"),
        "{members}"
    );
    // Scenario "Quản trị hệ thống mở bảng quản trị": thẻ đếm yêu cầu đang chờ, dẫn tới Phân quyền.
    let pending: i64 =
        sqlx::query_scalar("SELECT count(*) FROM role_requests WHERE status = 'pending'")
            .fetch_one(&db)
            .await
            .unwrap();
    assert!(pending >= 1);
    let dash = get(&pm, "/admin").await;
    let doc = Html::parse_document(&dash);
    let card = doc
        .select(&Selector::parse("a#kpi-role-requests").unwrap())
        .next()
        .unwrap_or_else(|| panic!("thiếu thẻ yêu cầu quyền: {dash}"));
    assert_eq!(card.value().attr("href"), Some("/admin/members"));
    let value: String = card
        .select(&Selector::parse(".kpi-value").unwrap())
        .next()
        .unwrap()
        .text()
        .collect();
    assert_eq!(value.trim(), pending.to_string());
    let request = roles::pending_requests(&db)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.subject == customer)
        .unwrap();
    let (status, page) = post(
        &pm,
        &format!("/admin/members/requests/{}/approve", request.id),
        &csrf_of(&members),
        &[("note", "")],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(
        roles::role_of(&db, customer).await.unwrap(),
        PlatformRole::Developer
    );
    assert!(page.contains("platform-role"), "{page}");
    // Dòng người giữ vai trò có nút "Sửa" mang sẵn email và mã vai trò để điền biểu mẫu.
    let doc = Html::parse_document(&page);
    let edit = doc
        .select(
            &Selector::parse(&format!(
                r#"#members tr[data-subject="{customer}"] .member-edit"#
            ))
            .unwrap(),
        )
        .next()
        .expect("dòng vừa cấp quyền có nút Sửa");
    assert_eq!(edit.value().attr("data-email"), Some(cust_email.as_str()));
    assert_eq!(edit.value().attr("data-platform"), Some("developer"));
    wait_mail(&cust_email, "Đã được cấp quyền Lập trình viên").await;
    let page = get(&customer_browser, "/developer").await;
    assert!(!page.contains("need-role"), "{page}");
    let logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'role.set' AND target = $1 AND details->>'to' = 'developer'",
    )
    .bind(customer.to_string())
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(logged, 1, "đổi vai trò được ghi nhật ký kiểm toán");

    assert_eq!(
        customer_browser
            .get(format!("{BASE}/admin"))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        403
    );

    // Scenario "Báo giá mới": email và thông báo trong launcher mở đúng trang báo giá.
    let (_, _, url) = send_order_request(&customer_browser, "App đặt món", true, vec![]).await;
    let fresh = order_id_of(&url);
    orders::create_quote(
        &state,
        fresh,
        "Lan",
        &three_milestones(None),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    let fresh_code = orders::get(&db, fresh).await.unwrap().code;
    wait_mail(&cust_email, &format!("Báo giá cho đơn {fresh_code}")).await;
    let launcher = LAUNCHER.get().unwrap().clone();
    let a = authorize(
        &customer_browser,
        &launcher,
        "openid offline_access profile",
    )
    .await;
    let token = exchange(&launcher, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    // Scenario "Lập trình viên mở launcher": launcher đọc vai trò bằng token của chính nó.
    let role: Value = reqwest::Client::new()
        .get(format!("{BASE}/v1/account/role"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(role["role"], "developer", "{role}");
    assert!(
        role["developer_portal"]
            .as_str()
            .unwrap()
            .ends_with("/developer"),
        "{role}"
    );
    let center: Value = reqwest::Client::new()
        .get(format!("{BASE}/v1/notifications"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let quote = center["notifications"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["title"] == format!("Báo giá cho đơn {fresh_code}"))
        .expect("có thông báo báo giá")
        .clone();
    assert!(
        quote["link"]
            .as_str()
            .unwrap()
            .ends_with(&format!("/orders/{fresh}#quote")),
        "{quote}"
    );

    // Scenario "Tắt thông báo cập nhật": không còn email cập nhật app, vẫn nhận email bảo mật.
    let page = get(&customer_browser, "/notifications/panel").await;
    assert!(
        page.contains("Báo giá cho đơn"),
        "trung tâm thông báo trên web"
    );
    // Cài đặt thông báo nằm ở trang tài khoản.
    let page = get(&customer_browser, "/account").await;
    let (_, page) = post(
        &customer_browser,
        "/notifications/settings",
        &csrf_of(&page),
        &[],
    )
    .await;
    assert!(page.contains("Đã lưu tùy chọn thông báo."), "{page}");
    notifications::notify(
        &state,
        customer,
        None,
        Category::AppUpdates,
        &Note::vi(
            "SoundLab có bản cập nhật 1.3.0",
            "Bản mới.",
            "/store/soundlab",
        ),
    )
    .await;
    notifications::notify(
        &state,
        customer,
        None,
        Category::Security,
        &Note::vi(
            "Cảnh báo bảo mật thử nghiệm",
            "Có đăng nhập mới.",
            "/sessions",
        ),
    )
    .await;
    wait_mail(&cust_email, "Cảnh báo bảo mật thử nghiệm").await;
    assert_eq!(
        mail_count(&cust_email, "SoundLab có bản cập nhật").await,
        0,
        "đã tắt thông báo cập nhật"
    );

    // Scenario "Hủy đăng ký từ email": bản tin mặc định tắt; bật rồi hủy từ email, không cần đăng nhập.
    assert!(
        !notifications::enabled(&state, customer, Category::Newsletter).await,
        "bản tin mặc định tắt"
    );
    let page = get(&customer_browser, "/account").await;
    post(
        &customer_browser,
        "/notifications/settings",
        &csrf_of(&page),
        &[("on", "newsletter")],
    )
    .await;
    notifications::notify(
        &state,
        customer,
        None,
        Category::Newsletter,
        &Note::vi("Bản tin V-Eco tháng 11", "Tin mới.", "/store"),
    )
    .await;
    let mail = wait_mail(&cust_email, "Bản tin V-Eco tháng 11").await;
    let link = Regex::new(r"https?://\S+/notifications/unsubscribe/\S+")
        .unwrap()
        .find(&mail)
        .expect("email có liên kết hủy đăng ký")
        .as_str()
        .to_owned();
    let stranger = reqwest::Client::builder()
        .cookie_store(true)
        .build()
        .unwrap();
    let page = get(&stranger, &link).await;
    let form = parse_form_where(&page, "form#unsubscribe-form");
    let done = submit(&stranger, &form, &[]).await;
    assert!(done.contains("Đã hủy đăng ký"), "{done}");
    assert!(!notifications::enabled(&state, customer, Category::Newsletter).await);
    let tampered = link.replace("newsletter", "security");
    assert_eq!(
        stranger
            .get(&tampered)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        404,
        "không hủy được thông báo bắt buộc"
    );
}

/// Bản 1.0, luồng tích hợp app con từ đầu tới cuối: nhà phát triển nộp app bằng `v-dev` → kiểm
/// duyệt → phát hành (ký target TUF) → VietLauncher thật đồng bộ, cài, chuẩn bị lệnh mở app với mã
/// khởi chạy → app dùng V-SDK đổi mã lấy phiên, đọc `/v1/me`, quyền sử dụng, báo lỗi khi chạy.
#[tokio::test]
async fn child_app_integration_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let st = local_state();
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
        % 1_000_000_000_000;
    let app_id = format!("quanlykho-{stamp}");
    let work = tempfile::tempdir().unwrap();

    // 1. Nhà phát triển: app desktop, manifest, gói có tệp chạy đã ký, nộp bằng v-dev.
    let (dev_c, dev_email, token) = developer_with_app("tich-hop", "Nhóm Kho", &app_id).await;
    // platform-roles, scenario "Thu hồi quyền khi đang có token": token v-dev bị từ chối ngay
    // khi chủ token không còn vai trò Lập trình viên; cấp lại thì dùng tiếp được.
    let manifest_url = format!("{BASE}/v1/dev/apps/{app_id}/versions");
    let by = feco_server::roles::ChangedBy {
        subject: None,
        name: "e2e".into(),
    };
    feco_server::roles::set_role(
        &st.db,
        subject_of(&dev_email).await,
        &dev_email,
        feco_server::roles::PlatformRole::User,
        &[],
        &by,
        "Thử thu hồi",
    )
    .await
    .unwrap();
    let res = reqwest::Client::new()
        .post(&manifest_url)
        .bearer_auth(&token)
        .body("")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 403);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["error"], "developer_role_required", "{body}");
    grant_developer(&dev_email).await;
    let client_id = text_of(
        &get(&dev_c, &format!("/developer/apps/{app_id}")).await,
        "#client-id",
    );
    let manifest = format!(
        r#"id = "{app_id}"
name = "Quản Lý Kho"
version = "1.0.0"
license = "MIT"
privacy_policy = "https://kho.example/privacy"
summary = "Quản lý nhập xuất tồn"
category = "Năng suất"
source = "https://github.com/nhom-kho/quan-ly-kho"
website = "https://kho.example"
features = ["Nhập kho bằng mã vạch", "Báo cáo tồn kho"]
release_notes = "Bản đầu tiên"

[[platforms]]
os = "windows"
arch = "x64"
entry = "QuanLyKho.exe"

[scopes.profile]
required = true
purpose = "Hiển thị tên người nhập kho"

[scopes.purchases]
purpose = "Kiểm tra bản quyền"
"#
    );
    let dist = dist_with(
        work.path(),
        "dist",
        vec![
            ("QuanLyKho.exe", feco_server::codesign::fixtures::pe(true)),
            ("data/mau.csv", b"ma,ten".to_vec()),
            // Manifest có `source`: gói phải kèm giấy phép gốc (improve-launcher-experience).
            ("LICENSE", b"MIT License".to_vec()),
        ],
    );
    let version = submit_version(work.path(), &token, &manifest, &dist).await;

    // 2. Kiểm duyệt rồi phát hành 100% kênh stable.
    feco_server::review::process_due(&st).await.unwrap();
    feco_server::review::approve(&st, version, "e2e", "Đạt")
        .await
        .unwrap();
    reviewer_release(&st, version).await;
    let page = get(&dev_c, &format!("/developer/apps/{app_id}")).await;
    assert!(page.contains("Đang phát hành"), "{page}");
    sign_queue(&st).await;
    let detail = reqwest::Client::new()
        .get(format!("{BASE}/v1/catalog/{app_id}"))
        .send()
        .await
        .unwrap();
    assert_eq!(detail.status().as_u16(), 200, "app hiện trong Store");

    // 3. VietLauncher: đồng bộ metadata TUF máy chủ đã ký, cài, kiểm tra tệp.
    let repo = feco_tuf::Repo::open(TUF_REPO.get().unwrap());
    let paths = feco_launcher::paths::Paths::new(work.path().join("launcher"));
    let tuf = feco_tuf::Client::for_local_repo(&repo, &repo.root_path(1), paths.tuf_datastore())
        .await
        .unwrap();
    let mut launcher = feco_launcher::install::Launcher::open(paths, tuf, "windows-x64").unwrap();
    launcher.sync(jiff::Timestamp::now()).await.unwrap();
    let entry = launcher
        .catalog_latest()
        .into_iter()
        .find(|e| e.app == app_id)
        .cloned()
        .expect("app có trong danh mục của launcher");
    assert_eq!(
        (entry.version.as_str(), entry.entry.as_str()),
        ("1.0.0", "QuanLyKho.exe")
    );
    assert_eq!(entry.client_id.as_deref(), Some(client_id.as_str()));
    // Thông tin hiển thị được máy chủ ký cùng target (scenario "Phát hành ghi thông tin hiển thị").
    assert_eq!(entry.info.summary.as_deref(), Some("Quản lý nhập xuất tồn"));
    assert_eq!(entry.info.category.as_deref(), Some("Năng suất"));
    assert_eq!(entry.info.developer.as_deref(), Some("Nhóm Kho"));
    assert_eq!(
        entry.info.source.as_deref(),
        Some("https://github.com/nhom-kho/quan-ly-kho")
    );
    assert!(!entry.info.terminal);
    // Nội dung trang chi tiết (scenario "Phát hành có ghi chú").
    assert_eq!(entry.info.website.as_deref(), Some("https://kho.example"));
    assert_eq!(
        entry.info.features,
        ["Nhập kho bằng mã vạch", "Báo cáo tồn kho"]
    );
    assert_eq!(entry.info.release_notes.as_deref(), Some("Bản đầu tiên"));
    assert_eq!(entry.info.license.as_deref(), Some("MIT"));
    assert!(entry
        .info
        .released_at
        .as_deref()
        .is_some_and(|t| t.parse::<jiff::Timestamp>().is_ok()));
    assert_eq!(entry.platforms, ["windows-x64"]);
    // Ghi chú phát hành cũng là lịch sử thay đổi trên Store.
    let store_page = reqwest::Client::new()
        .get(format!("{BASE}/store/{app_id}"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(store_page.contains("Bản đầu tiên"), "{store_page}");
    launcher
        .install(&entry, jiff::Timestamp::now())
        .await
        .unwrap();
    let plan = launcher.prepare_launch(&app_id).unwrap();
    assert!(
        plan.program.ends_with("QuanLyKho.exe"),
        "{:?}",
        plan.program
    );
    assert!(
        plan.working_dir.join("data/mau.csv").exists(),
        "gói được giải nén đủ tệp"
    );

    // 4. Người dùng đăng nhập launcher; launcher xin mã khởi chạy cho đúng app và truyền qua môi trường.
    let (email, password) = unique("nguoi-dung-kho");
    let user = app_browser();
    register_in(&user, &email, &password, "Anh Hải").await;
    let launcher_client = LAUNCHER.get().unwrap().clone();
    let a = authorize(&user, &launcher_client, "openid offline_access profile").await;
    let launcher_token = exchange(&launcher_client, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    // App desktop trong danh mục cần giấy phép cài cho máy (vnd-prices-and-device-licenses).
    licensed(&launcher_token, &app_id).await;
    let (status, issued) = launch_on(&launcher_token, &client_id, Some(TEST_DEVICE)).await;
    assert_eq!(status, 200, "{issued}");
    let cmd = feco_launcher::launch::command(
        &plan,
        &feco_launcher::launch::LaunchEnv {
            launch_code: issued["code"].as_str().map(str::to_owned),
            server_url: format!("{BASE}/"),
            issuer_url: format!("{HYDRA_PUBLIC}/"),
            broker_url: None,
            broker_secret: None,
            ai_url: None,
            ai_key: None,
            ai_mode: None,
        },
    );
    let env: HashMap<String, String> = cmd
        .get_envs()
        .filter_map(|(k, v)| {
            Some((
                k.to_string_lossy().into_owned(),
                v?.to_string_lossy().into_owned(),
            ))
        })
        .collect();
    assert_eq!(env["FECO_CLIENT_ID"], client_id);
    // Mở app thì ghi lần mở gần nhất (sắp xếp "Mở gần đây" trong Thư viện).
    launcher
        .mark_opened(&app_id, jiff::Timestamp::now())
        .unwrap();
    let mine = launcher.my_apps();
    let mine = mine.iter().find(|a| a.app == app_id).unwrap();
    assert!(mine.last_opened.is_some());
    assert_eq!(mine.info.category.as_deref(), Some("Năng suất"));

    // 5. App con (V-SDK) đọc đúng các biến launcher truyền, đổi mã lấy phiên.
    let config = fsdk::Config::new(
        &env["FECO_CLIENT_ID"],
        &env["FECO_ISSUER_URL"],
        &env["FECO_SERVER_URL"],
    )
    .unwrap()
    .redirect_uri(APP_CALLBACK)
    .scopes("openid offline_access profile purchases");
    // Lần đầu: người dùng chưa đồng ý chia sẻ dữ liệu với app, mã khởi chạy không đủ.
    let first = fsdk::session_from_launch(
        &config,
        &fsdk::Launch {
            code: env["FECO_LAUNCH_CODE"].clone(),
        },
    )
    .await;
    assert!(
        matches!(first, Err(fsdk::Error::ConsentRequired)),
        "{first:?}"
    );
    // V-SDK mở trình duyệt để người dùng đồng ý một lần (màn hình đồng ý theo scope).
    let consenting = user.clone();
    fsdk::login_with(&config, move |url: &url::Url| {
        let url = url.clone();
        tokio::spawn(async move {
            let res = consenting.get(url).send().await.unwrap();
            let a = finish(res, String::new()).await;
            // Đồng ý cả scope tùy chọn "purchases" để app kiểm tra bản quyền.
            let a = answer_consent(&consenting, a, "accept", &["purchases"]).await;
            reqwest::get(a.callback.expect("về callback của app"))
                .await
                .unwrap();
        });
        Ok(())
    })
    .await
    .expect("đồng ý qua trình duyệt");
    // Từ lần mở sau, launcher truyền mã khởi chạy và app vào thẳng.
    let (_, issued) = launch_on(&launcher_token, &client_id, Some(TEST_DEVICE)).await;
    let code = issued["code"].as_str().unwrap().to_owned();
    let session = fsdk::session_from_launch(&config, &fsdk::Launch { code: code.clone() })
        .await
        .expect("app nhận phiên từ launcher");
    let me = session.me().await.unwrap();
    assert_eq!(me.name.as_deref(), Some("Anh Hải"));
    // Scenario "Token của app khác": chỉ VietLauncher được hỏi vai trò.
    let res = reqwest::Client::new()
        .get(format!("{BASE}/v1/account/role"))
        .bearer_auth(session.access_token().await.unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 403);
    assert_ne!(
        me.sub,
        subject_of(&email).await.to_string(),
        "app nhận mã định danh riêng (pairwise)"
    );
    assert!(session.entitlements().await.unwrap().is_empty());
    feco_server::entitlements::grant(
        &st,
        &client_id,
        subject_of(&email).await,
        "license",
        "e2e",
        None,
    )
    .await
    .unwrap();
    assert_eq!(session.entitlements().await.unwrap()[0].kind, "license");
    session.report_crash("1.0.0").await.unwrap();
    // Mã khởi chạy chỉ dùng một lần.
    assert!(fsdk::session_from_launch(&config, &fsdk::Launch { code })
        .await
        .is_err());
}

/// Thay đổi web-ui-and-japanese, spec platform-support: "Trình duyệt tiếng Nhật", "Chọn tiếng
/// Nhật", "Đổi sang chủ đề tối và phong cách Trời sao", "Cookie hỏng".
#[tokio::test]
async fn web_japanese_and_appearance() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    // Trình duyệt tiếng Nhật: trang đầu tiên đã là tiếng Nhật.
    let jp = browser_with(UA_WINDOWS_CHROME, "ja-JP,ja;q=0.9,en;q=0.8");
    let page = get(&jp, "/login").await;
    assert!(page.contains(r#"lang="ja""#), "{page}");
    assert!(page.contains("サインイン"), "{page}");

    // Chọn tiếng Nhật từ trình duyệt tiếng Việt; lựa chọn được nhớ cho trang sau.
    let c = browser();
    let page = get(&c, "/login").await;
    assert!(page.contains(r#"lang="vi""#) && page.contains("Đăng nhập"));
    assert!(
        page.contains(r#"href="/lang/ja""#),
        "thanh trên cùng có nút 日本語"
    );
    let page = get(&c, "/lang/ja?next=/login").await;
    assert!(
        page.contains("サインイン") && page.contains(r#"lang="ja""#),
        "{page}"
    );
    let store = get(&c, "/store").await;
    assert!(
        store.contains(r#"lang="ja""#) && store.contains("ストア"),
        "{store}"
    );
    // Không có `next`: quay lại trang trước (Referer cùng nguồn), không chuyển hướng ra ngoài.
    let res = c
        .get(format!("{BASE}/lang/vi"))
        .header("referer", format!("{BASE}/store?q=notes"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.url().path(), "/store");
    let res = c
        .get(format!("{BASE}/lang/vi"))
        .header("referer", "https://evil.example/x")
        .send()
        .await
        .unwrap();
    assert_eq!(res.url().as_str(), format!("{BASE}/"));

    // Trang Giao diện: chọn Trời sao, chủ đề tối, cỡ chữ 110%, chế độ gọn.
    let prefs = get(&c, "/preferences").await;
    assert!(
        prefs.contains(r#"data-style-option="starry_night""#),
        "{prefs}"
    );
    assert_eq!(
        Html::parse_document(&prefs)
            .select(&Selector::parse(r#"input[name="style"]"#).unwrap())
            .count(),
        10,
        "đủ 10 phong cách như VietLauncher"
    );
    let (status, _) = post(
        &c,
        "/preferences",
        "sai-token",
        &[("style", "starry_night")],
    )
    .await;
    assert_eq!(status, 403, "thiếu CSRF bị từ chối");
    let (status, page) = post(
        &c,
        "/preferences",
        &csrf_of(&prefs),
        &[
            ("lang", "ja"),
            ("style", "starry_night"),
            ("theme", "dark"),
            ("accent", "pink"),
            ("density", "compact"),
            ("size", "110"),
            ("next", "/store"),
        ],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("外観を保存しました。"), "{page}");
    let store = get(&c, "/store").await;
    for attr in [
        r#"data-style="starry_night""#,
        r#"data-theme="dark""#,
        r#"data-accent="pink""#,
        r#"data-density="compact""#,
        "--scale:1.10",
        r#"lang="ja""#,
    ] {
        assert!(store.contains(attr), "thiếu {attr}");
    }
    assert!(store.contains(r#"<link rel="stylesheet" href="/ui.css">"#));
    // Nền trang dùng bảng màu Trời sao (CSS sinh từ bảng màu chung).
    let css = c
        .get(format!("{BASE}/ui.css"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let starry = feco_core::ui_palette::StyleId::StarryNight
        .palette()
        .unwrap();
    assert!(css.contains(":root[data-style=starry_night]{--radius:"));
    assert!(css.contains(&format!(
        "--bg:{};",
        feco_core::ui_palette::hex(starry.window)
    )));
    // Khôi phục mặc định.
    let prefs = get(&c, "/preferences").await;
    let (_, _) = post(&c, "/preferences", &csrf_of(&prefs), &[("reset", "1")]).await;
    let store = get(&c, "/store").await;
    assert!(store.contains(r#"data-style="plain""#) && !store.contains(r#"style="--scale"#));

    // Cookie hỏng: về Chân phương, cỡ chữ kẹp ở 125%.
    let raw = reqwest::Client::new();
    let page = raw
        .get(format!("{BASE}/store"))
        .header("cookie", "feco_ui=style=khong-ton-tai&size=900")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(page.contains(r#"data-style="plain""#), "{page}");
    assert!(page.contains("--scale:1.25"), "{page}");
}

/// Spec admin-console, "Ngoại lệ passkey ở môi trường dev": scenario "Dev không có passkey".
/// Chạy thêm một máy chủ với `FECO_ADMIN_PASSKEY_OPTIONAL=true` (cùng Kratos, cùng cơ sở dữ liệu).
#[tokio::test]
async fn dev_admin_without_passkey() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let mut vars = SERVER_VARS.get().cloned().unwrap();
    vars.insert("FECO_ADMIN_PASSKEY_OPTIONAL".into(), "true".into());
    let state =
        std::sync::Arc::new(AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dev_base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(
            listener,
            router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap()
    });
    // Quản trị viên chỉ đăng nhập bằng mật khẩu (chưa có passkey).
    let (email, password) = unique("qtv-dev");
    let c = app_browser();
    register_in(&c, &email, &password, "Quản trị viên dev").await;
    verify_email(&c, &email).await;
    feco_server::admin::set_member(
        &local_state(),
        "khoi-tao",
        &email,
        &[
            feco_server::admin::Role::Sysadmin,
            feco_server::admin::Role::Finance,
        ],
    )
    .await
    .unwrap();
    // Máy chủ bình thường vẫn đòi passkey.
    let res = c.get(format!("{BASE}/admin")).send().await.unwrap();
    assert_eq!(res.status().as_u16(), 403);
    // Máy chủ dev có cờ: vào được, kèm cảnh báo; dashboard có thẻ và biểu đồ của Tài chính.
    let res = c.get(format!("{dev_base}/admin")).send().await.unwrap();
    assert_eq!(res.status().as_u16(), 200);
    let page = res.text().await.unwrap();
    assert!(page.contains(r#"id="dev-no-passkey""#), "{page}");
    assert!(
        page.contains("Chế độ dev: không bắt buộc passkey"),
        "{page}"
    );
    for id in [
        "kpi-role-requests",
        "kpi-users",
        "kpi-refunds",
        "kpi-revenue",
        "revenue-chart",
    ] {
        assert!(page.contains(id), "thiếu {id}");
    }
    // Biểu đồ 14 cột khi có doanh thu; không có thì hiện thông báo trống thay cho cột phẳng.
    let bars = Html::parse_document(&page)
        .select(&Selector::parse("#revenue-chart .bar").unwrap())
        .count();
    if page.contains(r#"id="revenue-chart-empty""#) {
        assert_eq!(bars, 0);
    } else {
        assert_eq!(bars, 14);
    }
    // Trang con cũng hiện cảnh báo.
    let members = c
        .get(format!("{dev_base}/admin/members"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(members.contains("dev-no-passkey"));
    let _ = sqlx::query("DELETE FROM admin_members WHERE email = $1")
        .bind(&email)
        .execute(&local_state().db)
        .await;
}

/// tasks.md 15.2: kiểm thử tải `/v1/me` (1.000 yêu cầu/giây, p95 dưới 300 ms).
///
/// Không chạy cùng bộ E2E thường (`#[ignore]`): chạy riêng bằng
/// `FECO_E2E=1 cargo test -p feco-server --test e2e_auth --release -- --ignored load_v1_me --nocapture`.
/// Tốc độ và thời gian đổi được bằng `FECO_LOAD_RPS`, `FECO_LOAD_SECONDS`. Biên bản ghi ra
/// `target/load-v1-me.md`.
#[tokio::test]
#[ignore]
async fn load_v1_me() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let rps: u32 = std::env::var("FECO_LOAD_RPS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1000);
    let seconds: u64 = std::env::var("FECO_LOAD_SECONDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30);
    // Token thật của một app qua luồng OAuth đầy đủ.
    let (email, password) = unique("tai");
    let user = app_browser();
    register_in(&user, &email, &password, "Người thử tải").await;
    let app = create_app(
        "LoadApp",
        serde_json::json!({"profile": {"required": true}}),
    )
    .await;
    let a = authorize(&user, &app, "openid profile").await;
    let a = answer_consent(&user, a, "accept", &[]).await;
    let token = exchange(&app, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(me(&token, None).await.0, 200);
    // Máy chủ riêng với giới hạn tần suất rất cao: đo hiệu năng, không đo bộ chặn.
    let mut vars = SERVER_VARS.get().cloned().unwrap();
    for k in [
        "FECO_RATE_IP_PER_MIN",
        "FECO_RATE_APP_PER_MIN",
        "FECO_RATE_USER_PER_MIN",
    ] {
        vars.insert(k.into(), "100000000".into());
    }
    let state =
        std::sync::Arc::new(AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(
            listener,
            router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap()
    });
    let client = reqwest::Client::builder()
        .pool_max_idle_per_host(512)
        .build()
        .unwrap();
    // Làm nóng kết nối.
    let _ = feco_server::loadtest::run(
        client.clone(),
        format!("{base}/v1/me"),
        token.clone(),
        100,
        std::time::Duration::from_secs(2),
        512,
    )
    .await;
    let report = feco_server::loadtest::run(
        client,
        format!("{base}/v1/me"),
        token,
        rps,
        std::time::Duration::from_secs(seconds),
        2048,
    )
    .await;
    let md = report.markdown();
    println!("{md}");
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/load-v1-me.md");
    let _ = std::fs::write(&out, &md);
    assert_eq!(report.errors, 0, "{report:?}");
    assert!(report.p95_ms < 300.0, "p95 {:.1} ms", report.p95_ms);
}

/// Thay đổi launcher-windows-and-web-profile, spec account-identity "Trang hồ sơ": scenario
/// "Người dùng mở trang hồ sơ", "Lập trình viên thấy lối tắt Cổng nhà phát triển"; spec
/// platform-support "Tiếng Pháp trên web": scenario "Trình duyệt tiếng Pháp".
#[tokio::test]
async fn profile_page_and_french() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (email, password) = unique("ho-so");
    let user = app_browser();
    register_in(&user, &email, &password, "Lê Thu Hà").await;
    verify_email(&user, &email).await;
    let app = create_app(
        "ProfileApp",
        serde_json::json!({"profile": {"required": true}}),
    )
    .await;
    let a = authorize(&user, &app, "openid profile").await;
    let a = answer_consent(&user, a, "accept", &[]).await;
    let _ = exchange(&app, &a).await;

    let other = browser();
    login(&other, &email, &password).await;
    let sessions_page = get(&user, "/sessions").await;
    let form = parse_form_where(&sessions_page, "form[action=\"/sessions/revoke-others\"]");
    submit(&user, &form, &[]).await;

    let page = get(&user, "/account").await;
    let doc = Html::parse_document(&page);
    let text = |sel: &str| -> String {
        doc.select(&Selector::parse(sel).unwrap())
            .next()
            .unwrap_or_else(|| panic!("thiếu {sel}: {page}"))
            .text()
            .collect::<String>()
            .trim()
            .to_owned()
    };
    assert_eq!(text("#email"), email);
    assert_eq!(text(".avatar"), "LH");
    assert_eq!(text("#platform-role"), "Người dùng phổ thông");
    assert_eq!(text("#stat-apps .stat-value"), "1");
    assert_eq!(text("#stat-orders .stat-value"), "0");
    // Số thiết bị trên hồ sơ khớp trang "Thiết bị đang đăng nhập": phiên đã đăng xuất (ở đây:
    // phiên trên máy khác vừa bị thu hồi) không được đếm.
    let sessions_page = get(&user, "/sessions").await;
    let rows = Html::parse_document(&sessions_page)
        .select(&Selector::parse("#sessions tr[data-session]").unwrap())
        .count();
    assert_eq!(
        text("#stat-sessions .stat-value"),
        rows.to_string(),
        "{sessions_page}"
    );
    assert!(page.contains("Đã xác minh"), "{page}");
    assert!(text("#two-factor").contains("Chưa bật"));
    assert!(!page.contains("link-admin") && !page.contains("link-developer"));
    for href in [
        "/settings",
        "/sessions",
        "/apps",
        "/account/export",
        "/account/delete",
        "/orders",
        "/payments",
        "/logout",
    ] {
        assert!(
            page.contains(&format!(r#"href="{href}""#)),
            "thiếu lối tắt {href}"
        );
    }
    // Lối vào trang Giao diện tạm ẩn; trang vẫn mở được bằng địa chỉ (phần test Giao diện ở trên).
    assert!(!page.contains(r#"href="/preferences""#), "{page}");
    // Lập trình viên: lối tắt Cổng nhà phát triển đang tạm ẩn (thay đổi hide-developer-nav), nhưng
    // vai trò vẫn hiện và Cổng nhà phát triển vẫn mở được bằng địa chỉ.
    grant_developer(&email).await;
    let page = get(&user, "/account").await;
    assert!(
        !page.contains("link-developer") && page.contains("Lập trình viên"),
        "{page}"
    );
    assert!(!page.contains("link-admin"));
    let status = user
        .get(format!("{BASE}/developer"))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(status, 200);

    // Trình duyệt tiếng Pháp.
    let fr = browser_with(UA_WINDOWS_CHROME, "fr-FR,fr;q=0.9,en;q=0.5");
    let page = get(&fr, "/login").await;
    assert!(
        page.contains(r#"lang="fr""#) && page.contains("Se connecter"),
        "{page}"
    );
    assert!(page.contains(r#"href="/lang/fr""#));
    let page = get(&user, "/lang/fr?next=/account").await;
    assert!(page.contains("Modifier le profil"), "{page}");
    let _ = get(&user, "/lang/vi").await;
}

/// tasks.md 15.3, spec platform-support "Độ sẵn sàng": scenario "Sự cố dịch vụ" (trang trạng
/// thái hiện sự cố sau hai lần kiểm tra lỗi, đóng khi dịch vụ trở lại).
#[tokio::test]
async fn status_page_shows_incidents() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::status::{self, Component};
    let state = local_state();
    let now = time::OffsetDateTime::now_utc();
    // Dịch vụ thật đang chạy: kiểm tra thật đều đạt.
    for (c, ok, _, detail) in status::probe(&state).await {
        assert!(ok, "{c:?}: {detail}");
    }
    status::run_once(&state).await;
    let c = browser();
    let page = get(&c, "/status").await;
    assert!(page.contains(r#"data-state="operational""#), "{page}");
    assert!(page.contains(r#"data-component="oauth""#));
    // Hai lần lỗi liên tiếp của dịch vụ đăng nhập cho app: mở sự cố.
    status::record(
        &state.db,
        Component::Oauth,
        false,
        5000,
        "timeout",
        now + time::Duration::seconds(1),
    )
    .await
    .unwrap();
    let page = get(&c, "/status").await;
    assert!(
        !page.contains(r#"data-state="outage""#),
        "một lần lỗi chưa là sự cố"
    );
    status::record(
        &state.db,
        Component::Oauth,
        false,
        5000,
        "timeout",
        now + time::Duration::seconds(61),
    )
    .await
    .unwrap();
    let page = get(&c, "/status").await;
    assert!(
        page.contains(r#"<tr data-component="oauth" data-state="outage">"#),
        "{page}"
    );
    assert!(page.contains(r#"data-open="true""#), "{page}");
    let json: Value = c
        .get(format!("{BASE}/status.json"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(json["state"], "outage");
    // Dịch vụ trở lại: sự cố đóng.
    status::record(
        &state.db,
        Component::Oauth,
        true,
        3,
        "",
        now + time::Duration::seconds(121),
    )
    .await
    .unwrap();
    let page = get(&c, "/status").await;
    assert!(
        page.contains(r#"<tr data-component="oauth" data-state="operational">"#),
        "{page}"
    );
    assert!(
        page.contains(r#"data-component="oauth" data-open="false""#),
        "{page}"
    );
}

/// QUESTIONS 80, spec admin-console "Đếm người dùng có bộ nhớ đệm": scenario "Mở dashboard hai
/// lần liền".
#[tokio::test]
async fn admin_user_count_is_cached() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let state = local_state();
    let n = feco_server::admin::user_count(&state).await.unwrap();
    let (email, password) = unique("dem");
    register_in(&app_browser(), &email, &password, "Người mới").await;
    assert_eq!(
        feco_server::admin::user_count(&state).await.unwrap(),
        n,
        "trong 10 phút dùng số cũ"
    );
    // Quá 10 phút: đếm lại.
    *state.user_count.lock().unwrap() = Some((
        std::time::Instant::now()
            - feco_server::admin::USER_COUNT_TTL
            - std::time::Duration::from_secs(1),
        n,
    ));
    assert_eq!(feco_server::admin::user_count(&state).await.unwrap(), n + 1);
}

// ---------- Thay đổi fcoin-wallet-and-marketplace ----------

async fn balance_of(db: &feco_server::store::Db, subject: uuid::Uuid) -> i64 {
    feco_server::wallet::summary(db, subject)
        .await
        .unwrap()
        .balance
}

/// Nạp V-Coin qua giao dịch "manual" (dev): tạo lệnh nạp rồi ghi nhận đã thu.
async fn topup_manual(state: &AppState, subject: uuid::Uuid, email: &str, coins: i64) {
    let t = feco_server::wallet::create_topup(state, subject, email, coins)
        .await
        .unwrap();
    feco_server::payments::record_manual(state, t.request, time::OffsetDateTime::now_utc())
        .await
        .unwrap();
}

/// Access token của VietLauncher cho người dùng đang đăng nhập trong `user`.
async fn launcher_token_for(user: &reqwest::Client) -> String {
    let launcher = LAUNCHER.get().unwrap().clone();
    let a = authorize(user, &launcher, "openid offline_access profile").await;
    exchange(&launcher, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// VietLauncher báo đã cài (hoặc cập nhật lên) `version` của `app`.
async fn record_install_as(token: &str, app: &str, version: &str) {
    let res = reqwest::Client::new()
        .post(format!("{BASE}/v1/catalog/installs"))
        .bearer_auth(token)
        .json(&serde_json::json!({"app_id": app, "version": version}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 204);
}

/// Số thông báo cập nhật của `app` mà người dùng đã nhận.
async fn app_update_notes(subject: uuid::Uuid, app: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE subject = $1 AND category = 'app_updates' AND link = $2",
    )
    .bind(subject)
    .bind(format!("/store/{app}"))
    .fetch_one(&local_state().db)
    .await
    .unwrap()
}

/// `update_available` của `app` trong `GET /v1/library` (`None`: app không có trong danh sách).
async fn library_update(token: &str, app: &str) -> Option<bool> {
    let lib: serde_json::Value = reqwest::Client::new()
        .get(format!("{BASE}/v1/library"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    lib["apps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == app)
        .map(|a| a["update_available"].as_bool().unwrap())
}

/// App có giá trong danh mục, có một phiên bản đã phát hành, chủ là `owner`.
async fn priced_app(
    state: &AppState,
    id: &str,
    name: &str,
    price_coin: u64,
    owner: Option<uuid::Uuid>,
) {
    let mut a = catalog_app(id, &format!("client-{id}"), name);
    a.price_vnd = price_coin * 1000;
    a.owner_subject = owner;
    feco_server::catalog::upsert_app(&state.db, &state.catalog, &a)
        .await
        .unwrap();
    feco_server::catalog::release_version(
        &state.db,
        &state.catalog,
        id,
        &version("1.0.0", "windows-x64"),
    )
    .await
    .unwrap();
}

async fn wallet_api(token: &str) -> (u16, Value) {
    let res = reqwest::Client::new()
        .get(format!("{BASE}/v1/wallet"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    (
        res.status().as_u16(),
        res.json().await.unwrap_or(Value::Null),
    )
}

async fn buy_api(token: &str, app: &str, price: i64) -> (u16, Value) {
    let res = reqwest::Client::new()
        .post(format!("{BASE}/v1/wallet/purchases"))
        .bearer_auth(token)
        .json(&serde_json::json!({"app_id": app, "expected_price": price}))
        .send()
        .await
        .unwrap();
    (
        res.status().as_u16(),
        res.json().await.unwrap_or(Value::Null),
    )
}

/// Spec fcoin-wallet, admin-console (Ví V-Coin), payments (nạp, hoàn của lệnh rút), app-catalog
/// (giá V-Coin), launcher (API ví): ví, tỷ giá, nạp, rút, mua app, phí, khóa ví, thống kê.
#[tokio::test]
async fn fcoin_wallet_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::{admin::Role, wallet};
    let state = local_state();
    let db = state.db.clone();
    let fake = ZALOPAY.get().unwrap().clone();
    wallet::set_rate(&state, "e2e", 1000, "Đặt lại tỷ giá cho kiểm thử")
        .await
        .unwrap();
    wallet::set_fees(&state, "e2e", wallet::Fees::default())
        .await
        .unwrap();

    let (email, password) = unique("vi-fcoin");
    let user = app_browser();
    register_in(&user, &email, &password, "Minh Ví").await;
    let subject = subject_of(&email).await;
    let (dev_email, dev_password) = unique("ban-app");
    let dev_browser = app_browser();
    register_in(&dev_browser, &dev_email, &dev_password, "Lan Bán App").await;
    let dev = subject_of(&dev_email).await;

    // Scenario "Tỷ giá ban đầu".
    let page = get(&user, "/wallet").await;
    assert!(page.contains("1 V-Coin = 1.000 ₫"), "{page}");
    assert_eq!(text_of(&page, "#balance"), "0 V-Coin");

    // Scenario "Ngoài giới hạn".
    let (status, page) = post(&user, "/wallet/topup", &csrf_of(&page), &[("coins", "5")]).await;
    assert_eq!(status, 400);
    assert!(
        page.contains("Số V-Coin nạp phải từ 10 đến 50.000."),
        "{page}"
    );

    // Scenario "Trang thanh toán của lệnh nạp" + "Nạp thành công" + "Callback lặp lại".
    let res = user
        .post(format!("{BASE}/wallet/topup"))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(format!("feco_csrf={}&coins=50", csrf_of(&page)))
        .send()
        .await
        .unwrap();
    let pay_url = res.url().clone();
    let pay_page = res.text().await.unwrap();
    assert!(pay_url.path().ends_with("/pay"), "{pay_url}");
    assert!(
        pay_page.contains("Nạp 50 V-Coin") && pay_page.contains("50.000 ₫"),
        "{pay_page}"
    );
    assert!(pay_page.contains("zalopay:vietqr"), "{pay_page}");
    let request: uuid::Uuid = pay_url.path().split('/').nth(2).unwrap().parse().unwrap();
    let gateway_ref = start_payment(&user, request, "zalopay:vietqr").await;
    let callback = fake.pay(&gateway_ref, 38, None);
    assert_eq!(zp_callback(&callback).await["return_code"], 1);
    assert_eq!(balance_of(&db, subject).await, 50);
    assert_eq!(zp_callback(&callback).await["return_code"], 1);
    assert_eq!(
        balance_of(&db, subject).await,
        50,
        "callback lặp lại không cộng thêm"
    );
    let page = get(&user, "/wallet").await;
    assert!(
        page.contains(r#"data-status="succeeded""#),
        "lệnh nạp thành công: {page}"
    );
    assert!(
        page.contains("+50 V-Coin"),
        "lịch sử có dòng Nạp +50: {page}"
    );
    wait_mail(&email, "Đã nạp 50 V-Coin").await;

    // Scenario "Trang app có giá" + "Mua app".
    let app = format!("so-tay-pro-{}", &subject.simple().to_string()[..8]);
    priced_app(&state, &app, "So Tay Pro", 49, Some(dev)).await;
    let store = get(&user, &format!("/store/{app}")).await;
    assert!(
        store.contains("49 V-Coin") && store.contains("49.000 ₫"),
        "{store}"
    );
    assert!(store.contains("Mua · 49 V-Coin"), "{store}");
    let (status, page) = post(
        &user,
        &format!("/store/{app}/buy"),
        &csrf_of(&store),
        &[("expected_price", "49")],
    )
    .await;
    assert_eq!(status, 200);
    assert!(
        page.contains("Đã mua app.") && page.contains(r#"id="owned""#),
        "{page}"
    );
    assert_eq!(balance_of(&db, subject).await, 1);
    assert_eq!(balance_of(&db, dev).await, 49);
    let source: String = sqlx::query_scalar(
        "SELECT source FROM entitlements WHERE client_id = $1 AND subject = $2 AND kind = 'license'",
    )
    .bind(format!("client-{app}"))
    .bind(subject)
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(source.starts_with("fcoin:GD-"), "{source}");

    // Scenario "Mua lại".
    let token = launcher_token_for(&user).await;
    let (status, body) = buy_api(&token, &app, 49).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (409, Some("already_owned"))
    );
    assert_eq!(balance_of(&db, subject).await, 1);

    // Scenario "Không đủ V-Coin" (API launcher).
    let other_app = format!("{app}-2");
    priced_app(&state, &other_app, "So Tay Plus", 49, Some(dev)).await;
    let (status, body) = buy_api(&token, &other_app, 49).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (402, Some("insufficient_funds")),
        "{body}"
    );
    assert!(
        body["message_vi"]
            .as_str()
            .unwrap()
            .contains("còn thiếu 48 V-Coin"),
        "{body}"
    );

    // GET /v1/wallet: số dư, app đã mua, giá.
    let (status, w) = wallet_api(&token).await;
    assert_eq!(status, 200, "{w}");
    assert_eq!(w["balance"], 1);
    assert_eq!(w["rate_vnd"], 1000);
    assert!(
        w["owned"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a == app.as_str()),
        "{w}"
    );
    assert_eq!(w["prices"][&other_app], 49);

    // Scenario "Token của app khác".
    let scopes = serde_json::json!({"profile": {"required": true, "purpose_vi": "Tên", "purpose_en": "Name"}});
    let other_client = create_app("WalletSnoop", scopes).await;
    let a = authorize(&user, &other_client, "openid profile").await;
    let a = answer_consent(&user, a, "accept", &[]).await;
    let other_token = exchange(&other_client, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, body) = wallet_api(&other_token).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (403, Some("launcher_only"))
    );

    // Scenario "Rút quá số dư".
    let page = get(&user, "/wallet").await;
    let (status, page) = post(
        &user,
        "/wallet/withdraw",
        &csrf_of(&page),
        &[
            ("coins", "40"),
            ("method", "bank"),
            ("bank", "Vietcombank"),
            ("holder", "MINH VI"),
            ("number", "0123456789"),
        ],
    )
    .await;
    assert_eq!(status, 402, "{page}");
    assert!(page.contains("Không đủ V-Coin"), "{page}");
    assert_eq!(balance_of(&db, subject).await, 1);

    // Nạp thêm 100 qua ZaloPay để rút hoàn về giao dịch nạp.
    let t = wallet::create_topup(&state, subject, &email, 100)
        .await
        .unwrap();
    let gateway_ref = start_payment(&user, t.request, "zalopay:vietqr").await;
    zp_callback(&fake.pay(&gateway_ref, 38, None)).await;
    assert_eq!(balance_of(&db, subject).await, 101);

    let (finance, finance_email) = admin_with_passkey(&state, "tai-chinh", &[Role::Finance]).await;

    // Scenario "Rút hoàn về giao dịch nạp".
    let page = get(&user, "/wallet").await;
    let source_tx = Regex::new(r#"<option value="([0-9a-f-]{36})">NAP-"#)
        .unwrap()
        .captures(&page)
        .expect("có giao dịch nạp để hoàn")[1]
        .to_owned();
    let (status, page) = post(
        &user,
        "/wallet/withdraw",
        &csrf_of(&page),
        &[
            ("coins", "20"),
            ("method", "source"),
            ("source", &source_tx),
        ],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(balance_of(&db, subject).await, 81);
    let wd: uuid::Uuid = sqlx::query_scalar(
        "SELECT id FROM wallet_withdrawals WHERE subject = $1 AND method = 'source'",
    )
    .bind(subject)
    .fetch_one(&db)
    .await
    .unwrap();
    let admin_page = get(&finance, "/admin/wallet").await;
    // Đã có lượt nạp trong 30 ngày: biểu đồ có 30 cột, không hiện thông báo trống.
    assert_eq!(
        Html::parse_document(&admin_page)
            .select(&Selector::parse("#wallet-chart .bar").unwrap())
            .count(),
        30
    );
    assert!(!admin_page.contains("wallet-chart-empty"));
    assert_eq!(
        Html::parse_document(&admin_page)
            .select(&Selector::parse("#wallet-kpis .kpi").unwrap())
            .count(),
        4
    );
    let (status, page) = post(
        &finance,
        &format!("/admin/wallet/withdrawals/{wd}/approve"),
        &csrf_of(&admin_page),
        &[],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    let w = wallet::withdrawal(&db, wd).await.unwrap();
    assert_eq!(w.status, "paid", "{w:?}");
    let zp_trans: String =
        sqlx::query_scalar("SELECT gateway_trans_id FROM payment_transactions WHERE id = $1::uuid")
            .bind(&source_tx)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(
        fake.refunded(&zp_trans),
        20_000,
        "cổng nhận lệnh hoàn 20.000 ₫"
    );
    assert_eq!(balance_of(&db, subject).await, 81);

    // Scenario "Rút chuyển khoản ngân hàng" + "Tài chính duyệt lệnh rút".
    let page = get(&user, "/wallet").await;
    let (status, _) = post(
        &user,
        "/wallet/withdraw",
        &csrf_of(&page),
        &[
            ("coins", "60"),
            ("method", "bank"),
            ("bank", "Vietcombank"),
            ("holder", "MINH VI"),
            ("number", "0123 4567 89"),
        ],
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(balance_of(&db, subject).await, 21);
    let wd: uuid::Uuid = sqlx::query_scalar("SELECT id FROM wallet_withdrawals WHERE subject = $1 AND method = 'bank' AND status = 'pending'")
        .bind(subject).fetch_one(&db).await.unwrap();
    let stored: String =
        sqlx::query_scalar("SELECT account_enc FROM wallet_withdrawals WHERE id = $1")
            .bind(wd)
            .fetch_one(&db)
            .await
            .unwrap();
    assert!(!stored.contains("0123456789"), "số tài khoản phải mã hóa");
    let admin_page = get(&finance, "/admin/wallet").await;
    assert!(
        admin_page.contains("···6789") && !admin_page.contains("0123456789"),
        "{admin_page}"
    );
    let pending_before = wallet::overview(&db, time::OffsetDateTime::now_utc())
        .await
        .unwrap()
        .withdrawals_pending;
    post(
        &finance,
        &format!("/admin/wallet/withdrawals/{wd}/approve"),
        &csrf_of(&admin_page),
        &[],
    )
    .await;
    let (_, page) = post(
        &finance,
        &format!("/admin/wallet/withdrawals/{wd}/reveal"),
        &csrf_of(&admin_page),
        &[],
    )
    .await;
    assert!(page.contains("0123456789"), "Hiện số tài khoản: {page}");
    let (status, _) = post(
        &finance,
        &format!("/admin/wallet/withdrawals/{wd}/paid"),
        &csrf_of(&admin_page),
        &[("reference", "FT2611150001")],
    )
    .await;
    assert_eq!(status, 200);
    let w = wallet::withdrawal(&db, wd).await.unwrap();
    assert_eq!(
        (w.status.as_str(), w.payout_ref.as_deref()),
        ("paid", Some("FT2611150001"))
    );
    let pending_after = wallet::overview(&db, time::OffsetDateTime::now_utc())
        .await
        .unwrap()
        .withdrawals_pending;
    assert_eq!(pending_before - pending_after, 60);
    let actions = audit_actions(&w.code).await;
    for a in [
        "wallet.withdrawal_approve",
        "wallet.withdrawal_paid",
        "wallet.withdrawal_reveal",
    ] {
        assert!(actions.iter().any(|x| x == a), "thiếu {a}: {actions:?}");
    }

    // Scenario "Bị từ chối".
    let page = get(&user, "/wallet").await;
    post(
        &user,
        "/wallet/withdraw",
        &csrf_of(&page),
        &[
            ("coins", "20"),
            ("method", "bank"),
            ("bank", "ACB"),
            ("holder", "MINH VI"),
            ("number", "99887766"),
        ],
    )
    .await;
    assert_eq!(balance_of(&db, subject).await, 1);
    let wd: uuid::Uuid = sqlx::query_scalar(
        "SELECT id FROM wallet_withdrawals WHERE subject = $1 AND status = 'pending'",
    )
    .bind(subject)
    .fetch_one(&db)
    .await
    .unwrap();
    let admin_page = get(&finance, "/admin/wallet").await;
    post(
        &finance,
        &format!("/admin/wallet/withdrawals/{wd}/reject"),
        &csrf_of(&admin_page),
        &[("reason", "Sai tên chủ tài khoản")],
    )
    .await;
    assert_eq!(balance_of(&db, subject).await, 21);
    wait_mail(&email, "không được duyệt").await;

    // Scenario "Kiểm duyệt viên mở trang Ví" + "Không phải Tài chính".
    let (reviewer, _) = admin_with_passkey(&state, "kiem-duyet-vi", &[Role::Reviewer]).await;
    assert_eq!(
        reviewer
            .get(format!("{BASE}/admin/wallet"))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        403
    );
    let (status, _) = post(
        &reviewer,
        "/admin/wallet/rate",
        "x",
        &[("rate", "5"), ("reason", "thử")],
    )
    .await;
    assert!(status == 403, "{status}");
    assert_eq!(wallet::rate(&db).await.unwrap(), 1000);

    // Scenario "Đổi tỷ giá".
    let admin_page = get(&finance, "/admin/wallet").await;
    let (status, page) = post(
        &finance,
        "/admin/wallet/rate",
        &csrf_of(&admin_page),
        &[("rate", "1200"), ("reason", "Điều chỉnh quý I")],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert!(
        page.contains("1.200 ₫") && page.contains("Điều chỉnh quý I"),
        "{page}"
    );
    let t = wallet::create_topup(&state, subject, &email, 10)
        .await
        .unwrap();
    assert_eq!(t.amount_vnd, 12_000);
    wallet::set_rate(&state, &finance_email, 1000, "Trả lại tỷ giá sau kiểm thử")
        .await
        .unwrap();

    // Scenario "Phí bán app": phí 10% → nhà phát triển nhận 45, phí 4.
    let (status, _) = post(
        &finance,
        "/admin/wallet/fees",
        &csrf_of(&admin_page),
        &[("app_bps", "1000"), ("project_bps", "0")],
    )
    .await;
    assert_eq!(status, 200);
    let fees_before = wallet::overview(&db, time::OffsetDateTime::now_utc())
        .await
        .unwrap()
        .fees;
    topup_manual(&state, subject, &email, 100).await;
    let dev_before = balance_of(&db, dev).await;
    let (status, body) = buy_api(&token, &other_app, 49).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(balance_of(&db, dev).await - dev_before, 45);
    let fees_after = wallet::overview(&db, time::OffsetDateTime::now_utc())
        .await
        .unwrap()
        .fees;
    assert_eq!(fees_after - fees_before, 4);
    wallet::set_fees(&state, "e2e", wallet::Fees::default())
        .await
        .unwrap();

    // Scenario "Ví bị khóa".
    let admin_page = get(&finance, "/admin/wallet").await;
    let (status, _) = post(
        &finance,
        "/admin/wallet/freeze",
        &csrf_of(&admin_page),
        &[("email", &email), ("reason", "Nghi gian lận")],
    )
    .await;
    assert_eq!(status, 200);
    let third = format!("{app}-3");
    priced_app(&state, &third, "So Tay Max", 5, Some(dev)).await;
    let before = balance_of(&db, subject).await;
    let (status, body) = buy_api(&token, &third, 5).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (423, Some("wallet_frozen"))
    );
    assert_eq!(balance_of(&db, subject).await, before);
    assert!(get(&user, "/wallet").await.contains("wallet-frozen"));
    wallet::set_frozen(&state, &finance_email, &email, false, "Đã xác minh")
        .await
        .unwrap();

    // Scenario "Lệnh lớn cần hai người duyệt": 12.000 V-Coin = 12.000.000 ₫.
    topup_manual(&state, subject, &email, 12_000).await;
    let wd = wallet::create_withdrawal(
        &state,
        subject,
        &email,
        12_000,
        wallet::Payout::Bank {
            bank: "BIDV".into(),
            holder: "MINH VI".into(),
            number: "11112222".into(),
        },
        "",
    )
    .await
    .unwrap();
    let w = wallet::approve_withdrawal(&state, wd, &finance_email)
        .await
        .unwrap();
    assert_eq!((w.status.as_str(), w.approvals.len()), ("pending", 1));
    let again = wallet::approve_withdrawal(&state, wd, &finance_email).await;
    assert!(matches!(
        again,
        Err(feco_server::orders::OrderError::Problem {
            code: "second_approver_required",
            ..
        })
    ));
    wallet::reject_withdrawal(&state, wd, &finance_email, "Dọn kiểm thử")
        .await
        .unwrap();

    // Scenario "Cổng từ chối hoàn".
    let t = wallet::create_topup(&state, subject, &email, 30)
        .await
        .unwrap();
    let gateway_ref = start_payment(&user, t.request, "zalopay:vietqr").await;
    zp_callback(&fake.pay(&gateway_ref, 38, None)).await;
    let src: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM payment_transactions WHERE gateway_ref = $1")
            .bind(&gateway_ref)
            .fetch_one(&db)
            .await
            .unwrap();
    let before = balance_of(&db, subject).await;
    fake.reject_refunds(true);
    let wd =
        wallet::create_withdrawal(&state, subject, &email, 20, wallet::Payout::Source(src), "")
            .await
            .unwrap();
    wallet::approve_withdrawal(&state, wd, &finance_email)
        .await
        .unwrap();
    fake.reject_refunds(false);
    assert_eq!(wallet::withdrawal(&db, wd).await.unwrap().status, "failed");
    assert_eq!(balance_of(&db, subject).await, before, "V-Coin về lại ví");
    let alert: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM admin_alerts WHERE kind = 'withdrawal_failed' AND details->>'withdrawal' = $1)")
        .bind(wd.to_string()).fetch_one(&db).await.unwrap();
    assert!(alert, "quản trị viên nhận cảnh báo");

    // Scenario "Hai lần trừ song song": ví 100, hai lệnh trừ 80 cùng lúc.
    let (p_email, p_password) = unique("song-song");
    let p_user = app_browser();
    register_in(&p_user, &p_email, &p_password, "Song Song").await;
    let p = subject_of(&p_email).await;
    topup_manual(&state, p, &p_email, 100).await;
    let s1 = std::sync::Arc::new(local_state());
    let bank = || wallet::Payout::Bank {
        bank: "ACB".into(),
        holder: "SONG SONG".into(),
        number: "12345678".into(),
    };
    let (a, b) = tokio::join!(
        wallet::create_withdrawal(&s1, p, &p_email, 80, bank(), ""),
        wallet::create_withdrawal(&s1, p, &p_email, 80, bank(), "")
    );
    assert_eq!(
        [a.is_ok(), b.is_ok()].iter().filter(|x| **x).count(),
        1,
        "{a:?} {b:?}"
    );
    assert_eq!(balance_of(&db, p).await, 20);

    // Scenario "Thống kê chi tiêu": nạp 100, mua hai app tổng 60 trong tháng.
    let (c_email, c_password) = unique("thong-ke");
    let c_user = app_browser();
    register_in(&c_user, &c_email, &c_password, "Thống Kê").await;
    let c = subject_of(&c_email).await;
    topup_manual(&state, c, &c_email, 100).await;
    let small = format!("{app}-11");
    priced_app(&state, &small, "Ghi Chú Nhỏ", 11, Some(dev)).await;
    wallet::purchase(&state, c, &c_email, &other_app, Some(49))
        .await
        .unwrap();
    wallet::purchase(&state, c, &c_email, &small, Some(11))
        .await
        .unwrap();
    let stats = get(&c_user, "/wallet/stats").await;
    assert_eq!(text_of(&stats, "#month-income"), "100 V-Coin", "{stats}");
    assert_eq!(text_of(&stats, "#month-spend"), "60 V-Coin", "{stats}");
    assert!(stats.contains(r#"data-cat="wallet.cat.apps""#), "{stats}");

    // Scenario "Bất biến sổ cái".
    let check = wallet::check_ledger(&db).await.unwrap();
    assert!(check.ok(), "{check:?}");
}

/// Spec app-catalog "Nhà phát triển đặt giá".
#[tokio::test]
async fn developer_sets_app_price() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let state = local_state();
    let app_id = format!("gia-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let (dev, _, _) = developer_with_app("dat-gia", "Lan Studio", &app_id).await;
    let page = get(&dev, &format!("/developer/apps/{app_id}")).await;
    assert!(page.contains(r#"id="price-form""#), "{page}");
    let (status, page) = post(
        &dev,
        &format!("/developer/apps/{app_id}/price"),
        &csrf_of(&page),
        &[("price", "99000")],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("Đã lưu giá."), "{page}");
    // Lần niêm yết sau (phát hành) lấy giá nhà phát triển đặt.
    let client: String =
        sqlx::query_scalar("SELECT client_id FROM developer_apps WHERE app_id = $1")
            .bind(&app_id)
            .fetch_one(&state.db)
            .await
            .unwrap();
    priced_app(&state, &app_id, "SoundLab", 0, None).await;
    let _ = client;
    let (price, coin): (i64, i64) =
        sqlx::query_as("SELECT price_vnd, price_coin FROM catalog_apps WHERE id = $1")
            .bind(&app_id)
            .fetch_one(&state.db)
            .await
            .unwrap();
    // Giá bằng ₫ (vnd-prices-and-device-licenses); giá V-Coin suy ra theo tỷ giá.
    assert_eq!((price, coin), (99_000, 99));
    assert!(!catalog_ids("price=free").await.contains(&app_id));
    assert!(catalog_ids("price=paid").await.contains(&app_id));
    let store = get(&app_browser(), &format!("/store/{app_id}")).await;
    assert!(store.contains("99.000 ₫"), "{store}");
}

/// Spec account-identity (sáu vai trò, xin vai trò) và admin-console (duyệt yêu cầu vai trò).
#[tokio::test]
async fn six_roles_and_role_requests() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::{
        admin::Role,
        roles::{self, PlatformRole},
    };
    let state = local_state();
    let db = state.db.clone();

    // Scenario "Lập trình viên có từ trước": mã `developer` giữ nguyên, tên mới.
    let (lan, lan_email) = developer_user("lap-trinh-cu", "Lan").await;
    assert_eq!(
        roles::role_of(&db, subject_of(&lan_email).await)
            .await
            .unwrap(),
        PlatformRole::Developer
    );
    let home = get(&lan, "/account").await;
    assert_eq!(text_of(&home, "#platform-role"), "Lập trình viên cá nhân");
    assert!(get(&lan, "/developer").await.contains("register-form"));

    // Scenario "Thiếu mã số thuế" + "Xin vai trò Khách hàng doanh nghiệp".
    let (email, password) = unique("doanh-nghiep");
    let minh = app_browser();
    register_in(&minh, &email, &password, "Minh An").await;
    verify_email(&minh, &email).await;
    let page = get(&minh, "/account/role").await;
    assert_eq!(text_of(&page, "#current-role"), "Người dùng phổ thông");
    let (status, page) = post(
        &minh,
        "/account/role",
        &csrf_of(&page),
        &[("role", "dev_company"), ("note", "Công ty phần mềm")],
    )
    .await;
    assert_eq!(status, 400);
    assert!(page.contains("mã số thuế hợp lệ"), "{page}");
    let (status, page) = post(
        &minh,
        "/account/role",
        &csrf_of(&page),
        &[
            ("role", "business_customer"),
            ("legal_name", "Công ty TNHH Minh An"),
            ("tax_code", "0101234567"),
            ("note", "Đặt làm app nội bộ"),
        ],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("role-pending"), "{page}");
    let (sysadmin, _) = admin_with_passkey(&state, "he-thong-vt", &[Role::Sysadmin]).await;
    let members = get(&sysadmin, "/admin/members").await;
    assert!(
        members.contains("Khách hàng doanh nghiệp")
            && members.contains("Công ty TNHH Minh An · MST 0101234567"),
        "{members}"
    );
    let id = roles::pending_requests(&db)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.email == email)
        .unwrap()
        .id;
    let (status, _) = post(
        &sysadmin,
        &format!("/admin/members/requests/{id}/approve"),
        &csrf_of(&members),
        &[("note", "")],
    )
    .await;
    assert_eq!(status, 200);
    let minh_subject = subject_of(&email).await;
    assert_eq!(
        roles::role_of(&db, minh_subject).await.unwrap(),
        PlatformRole::BusinessCustomer
    );
    wait_mail(&email, "Đã được cấp vai trò Khách hàng doanh nghiệp").await;

    // Scenario "Duyệt yêu cầu Công ty" + "Công ty vào Cổng nhà phát triển".
    let (c_email, c_password) = unique("cong-ty");
    let co = app_browser();
    register_in(&co, &c_email, &c_password, "Lan Co").await;
    verify_email(&co, &c_email).await;
    enable_totp(&co).await;
    let page = get(&co, "/account/role").await;
    post(
        &co,
        "/account/role",
        &csrf_of(&page),
        &[
            ("role", "dev_company"),
            ("legal_name", "Công ty CP Lan Soft"),
            ("tax_code", "0312345678"),
        ],
    )
    .await;
    let id = roles::pending_requests(&db)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.email == c_email)
        .unwrap()
        .id;
    let members = get(&sysadmin, "/admin/members").await;
    post(
        &sysadmin,
        &format!("/admin/members/requests/{id}/approve"),
        &csrf_of(&members),
        &[("note", "")],
    )
    .await;
    let co_subject = subject_of(&c_email).await;
    assert_eq!(
        roles::role_of(&db, co_subject).await.unwrap(),
        PlatformRole::DevCompany
    );
    assert!(audit_actions(&co_subject.to_string())
        .await
        .iter()
        .any(|a| a == "role.set"));
    let dev_page = get(&co, "/developer").await;
    assert!(dev_page.contains("register-form"), "{dev_page}");
}

/// Spec software-projects và admin-console (trang Dự án).
#[tokio::test]
async fn software_projects_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::{
        admin::Role,
        projects,
        roles::{self, PlatformRole},
        wallet,
    };
    let state = local_state();
    let db = state.db.clone();
    wallet::set_fees(&state, "e2e", wallet::Fees::default())
        .await
        .unwrap();
    let by = roles::ChangedBy {
        subject: None,
        name: "e2e".into(),
    };

    // Lan (Lập trình viên cá nhân) bật hồ sơ nhận việc.
    let (lan, lan_email) = developer_user("lan-nhan-viec", "Lan").await;
    let lan_subject = subject_of(&lan_email).await;
    let page = get(&lan, "/projects").await;
    let tag = &lan_subject.simple().to_string()[..6];
    let name = format!("Lan Mobile {tag}");
    let (status, _) = post(
        &lan,
        "/projects/profile",
        &csrf_of(&page),
        &[
            ("display_name", &name),
            ("headline", "App di động"),
            ("skills", "Flutter, Dart"),
            ("accepting", "on"),
        ],
    )
    .await;
    assert_eq!(status, 200);

    // Scenario "Người dùng phổ thông gửi yêu cầu".
    let (u_email, u_password) = unique("pho-thong");
    let plain = app_browser();
    register_in(&plain, &u_email, &u_password, "Phổ Thông").await;
    let page = get(&plain, &format!("/projects/new?provider={lan_subject}")).await;
    assert!(
        page.contains("need-customer") && !page.contains("new-project"),
        "{page}"
    );

    // Khách hàng doanh nghiệp.
    let (b_email, b_password) = unique("dn-dat-hang");
    let biz = app_browser();
    register_in(&biz, &b_email, &b_password, "Minh An").await;
    let biz_subject = subject_of(&b_email).await;
    roles::set_role(
        &db,
        biz_subject,
        &b_email,
        PlatformRole::BusinessCustomer,
        &[],
        &by,
        "Kiểm thử",
    )
    .await
    .unwrap();

    // Scenario "Khách hàng tìm người nhận việc".
    let page = get(&biz, "/projects/providers?q=flutter").await;
    assert!(
        page.contains(&name) && page.contains("Lập trình viên cá nhân"),
        "{page}"
    );
    assert!(!page.contains(&lan_email), "không lộ email");

    // Gửi yêu cầu ngân sách 500.
    let page = get(&biz, &format!("/projects/new?provider={lan_subject}")).await;
    let res = biz
        .post(format!("{BASE}/projects/new"))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("feco_csrf", &csrf_of(&page))
                .append_pair("provider", &lan_subject.to_string())
                .append_pair("title", "App bán hàng")
                .append_pair("description", "Ứng dụng bán hàng cho cửa hàng nhỏ")
                .append_pair("budget", "500")
                .finish(),
        )
        .send()
        .await
        .unwrap();
    let id: uuid::Uuid = res
        .url()
        .path()
        .trim_start_matches("/projects/")
        .parse()
        .unwrap();
    wait_mail(&lan_email, "Yêu cầu làm phần mềm mới: App bán hàng").await;

    // Scenario "Thương lượng hai vòng" + "Tự chấp nhận đề nghị của mình".
    let page = get(&lan, &format!("/projects/{id}")).await;
    post(
        &lan,
        &format!("/projects/{id}/offer"),
        &csrf_of(&page),
        &[("price", "800"), ("days", "20")],
    )
    .await;
    let page = get(&biz, &format!("/projects/{id}")).await;
    post(
        &biz,
        &format!("/projects/{id}/offer"),
        &csrf_of(&page),
        &[("price", "650"), ("days", "20")],
    )
    .await;
    let own: uuid::Uuid = sqlx::query_scalar(
        "SELECT id FROM project_offers WHERE project_id = $1 AND status = 'open'",
    )
    .bind(id)
    .fetch_one(&db)
    .await
    .unwrap();
    let (status, page) = post(
        &biz,
        &format!("/projects/{id}/accept-offer"),
        &csrf_of(&page),
        &[("offer", &own.to_string())],
    )
    .await;
    assert_eq!(status, 403, "{page}");
    let page = get(&lan, &format!("/projects/{id}")).await;
    post(
        &lan,
        &format!("/projects/{id}/accept-offer"),
        &csrf_of(&page),
        &[("offer", &own.to_string())],
    )
    .await;
    let p = projects::get(&db, id).await.unwrap();
    assert_eq!(
        (p.status.as_str(), p.price_coin, p.days),
        ("agreed", Some(650), Some(20))
    );

    // Scenario "Doanh nghiệp lập và hai bên ký" + "Ký quỹ khi hợp đồng chưa ký đủ".
    let page = get(&biz, &format!("/projects/{id}")).await;
    assert!(page.contains("contract-form"), "{page}");
    let (status, page) = post(
        &biz,
        &format!("/projects/{id}/contract"),
        &csrf_of(&page),
        &[
            ("customer_name", "Công ty TNHH Minh An"),
            ("provider_name", "Trần Thị Lan"),
            ("extra", "Bảo hành 3 tháng."),
        ],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    post(
        &biz,
        &format!("/projects/{id}/sign"),
        &csrf_of(&page),
        &[("agree", "on"), ("name", "công ty tnhh minh an")],
    )
    .await;
    wallet_topup_for(&state, biz_subject, &b_email, 700).await;
    let page = get(&biz, &format!("/projects/{id}")).await;
    let (status, page) = post(&biz, &format!("/projects/{id}/fund"), &csrf_of(&page), &[]).await;
    assert_eq!(status, 409, "{page}");
    assert!(page.contains("chưa được hai bên ký đủ"), "{page}");
    assert_eq!(balance_of(&db, biz_subject).await, 700);
    let page = get(&lan, &format!("/projects/{id}")).await;
    let (status, page) = post(
        &lan,
        &format!("/projects/{id}/sign"),
        &csrf_of(&page),
        &[("agree", "on"), ("name", "Trần Thị Lan")],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    let c = projects::contract(&db, id).await.unwrap().unwrap();
    assert_eq!(c.status, "signed");
    assert_eq!(c.sha256, projects::sha256_hex(&c.body));
    assert!(page.contains(&c.sha256), "{page}");

    // Scenario "Trả tiền sau khi nhận bàn giao" + "Yêu cầu sửa".
    let page = get(&biz, &format!("/projects/{id}")).await;
    let (status, _) = post(&biz, &format!("/projects/{id}/fund"), &csrf_of(&page), &[]).await;
    assert_eq!(status, 200);
    assert_eq!(balance_of(&db, biz_subject).await, 50);
    let page = get(&lan, &format!("/projects/{id}")).await;
    post(
        &lan,
        &format!("/projects/{id}/deliver"),
        &csrf_of(&page),
        &[("note", "Bản 1"), ("link", "https://example.com/build1")],
    )
    .await;
    let page = get(&biz, &format!("/projects/{id}")).await;
    post(
        &biz,
        &format!("/projects/{id}/revise"),
        &csrf_of(&page),
        &[("reason", "Thiếu màn hình đăng nhập")],
    )
    .await;
    let p = projects::get(&db, id).await.unwrap();
    assert_eq!((p.status.as_str(), p.escrow_coin), ("in_progress", 650));
    let page = get(&lan, &format!("/projects/{id}")).await;
    post(
        &lan,
        &format!("/projects/{id}/deliver"),
        &csrf_of(&page),
        &[("note", "Bản 2 có đăng nhập")],
    )
    .await;
    let lan_before = balance_of(&db, lan_subject).await;
    let page = get(&biz, &format!("/projects/{id}")).await;
    post(
        &biz,
        &format!("/projects/{id}/accept"),
        &csrf_of(&page),
        &[],
    )
    .await;
    let p = projects::get(&db, id).await.unwrap();
    assert_eq!((p.status.as_str(), p.escrow_coin), ("completed", 0));
    assert_eq!(balance_of(&db, lan_subject).await - lan_before, 650);
    assert_eq!(balance_of(&db, biz_subject).await, 50);

    // Khách hàng cá nhân: scenario "Khách hàng cá nhân lập hợp đồng", "Không đủ V-Coin để ký quỹ",
    // "Chia ký quỹ".
    let (i_email, i_password) = unique("ca-nhan");
    let ind = app_browser();
    register_in(&ind, &i_email, &i_password, "Cá Nhân").await;
    let ind_subject = subject_of(&i_email).await;
    roles::set_role(
        &db,
        ind_subject,
        &i_email,
        PlatformRole::Customer,
        &[],
        &by,
        "Kiểm thử",
    )
    .await
    .unwrap();
    let i_ref = i_email.as_str();
    let agreed = |title: &'static str| {
        let state = &state;
        let i_email = i_ref;
        async move {
            let pid = projects::create(
                state,
                ind_subject,
                i_email,
                lan_subject,
                title,
                "Mô tả đủ dài cho dự án",
                None,
                None,
            )
            .await
            .unwrap();
            projects::offer(state, pid, lan_subject, 650, 10, "")
                .await
                .unwrap();
            let offer: uuid::Uuid = sqlx::query_scalar(
                "SELECT id FROM project_offers WHERE project_id = $1 AND status = 'open'",
            )
            .bind(pid)
            .fetch_one(&state.db)
            .await
            .unwrap();
            projects::accept_offer(state, pid, ind_subject, offer)
                .await
                .unwrap();
            pid
        }
    };
    let split = agreed("App lịch hẹn").await;
    let page = get(&ind, &format!("/projects/{split}")).await;
    assert!(!page.contains("contract-form"));
    let (status, page) = post(
        &ind,
        &format!("/projects/{split}/contract"),
        &csrf_of(&page),
        &[("customer_name", "Cá Nhân"), ("provider_name", "Lan")],
    )
    .await;
    assert_eq!(status, 403);
    assert!(
        page.contains("Cần vai trò Khách hàng doanh nghiệp hoặc Công ty"),
        "{page}"
    );
    wallet_topup_for(&state, ind_subject, &i_email, 100).await;
    let (status, page) = post(
        &ind,
        &format!("/projects/{split}/fund"),
        &csrf_of(&page),
        &[],
    )
    .await;
    assert_eq!(status, 402);
    assert!(page.contains("còn thiếu 550 V-Coin"), "{page}");
    assert_eq!(projects::get(&db, split).await.unwrap().status, "agreed");
    wallet_topup_for(&state, ind_subject, &i_email, 1300).await;
    projects::fund(&state, split, ind_subject).await.unwrap();
    projects::dispute(&state, split, ind_subject, "Chậm tiến độ")
        .await
        .unwrap();
    let (lan_before, ind_before) = (
        balance_of(&db, lan_subject).await,
        balance_of(&db, ind_subject).await,
    );
    projects::resolve(&state, split, "pm@f-eco.test", 400, "Đã làm được một phần")
        .await
        .unwrap();
    assert_eq!(balance_of(&db, lan_subject).await - lan_before, 400);
    assert_eq!(balance_of(&db, ind_subject).await - ind_before, 250);
    assert_eq!(projects::get(&db, split).await.unwrap().status, "resolved");

    // Scenario "Xử lý tranh chấp" trên trang Dự án của bảng quản trị.
    let refund = agreed("App ghi chú").await;
    projects::fund(&state, refund, ind_subject).await.unwrap();
    projects::dispute(&state, refund, lan_subject, "Khách không phản hồi")
        .await
        .unwrap();
    let (pm, _) = admin_with_passkey(&state, "quan-ly-du-an", &[Role::ProjectManager]).await;
    let page = get(&pm, &format!("/admin/projects/{refund}")).await;
    assert!(page.contains("resolve-form"), "{page}");
    let ind_before = balance_of(&db, ind_subject).await;
    let (status, page) = post(
        &pm,
        &format!("/admin/projects/{refund}/resolve"),
        &csrf_of(&page),
        &[("mode", "refund"), ("note", "Hoàn toàn bộ")],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(balance_of(&db, ind_subject).await - ind_before, 650);
    assert_eq!(projects::get(&db, refund).await.unwrap().status, "resolved");
    wait_mail(&i_email, "Tranh chấp dự án").await;
    assert!(
        audit_actions(&projects::get(&db, refund).await.unwrap().code)
            .await
            .iter()
            .any(|a| a == "project.resolve")
    );
    assert!(wallet::check_ledger(&db).await.unwrap().ok());
}

async fn wallet_topup_for(state: &AppState, subject: uuid::Uuid, email: &str, coins: i64) {
    topup_manual(state, subject, email, coins).await;
}

/// Thay đổi launcher-logos-and-updates: logo app trên Store, biểu tượng trang, trang "Ứng dụng
/// của tôi" trên web báo bản mới như Thư viện của VietLauncher.
#[tokio::test]
async fn app_logos_and_web_library() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use base64::Engine;
    let state = local_state();
    let tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let png = include_bytes!("../../../assets/logos/f-launcher-128.png");

    // Scenario "Logo app trên Store".
    let app = format!("logo-{tag}");
    let mut a = catalog_app(&app, &format!("client-{app}"), "Logo App");
    a.icon = Some(base64::engine::general_purpose::STANDARD.encode(png));
    feco_server::catalog::upsert_app(&state.db, &state.catalog, &a)
        .await
        .unwrap();
    feco_server::catalog::release_version(
        &state.db,
        &state.catalog,
        &app,
        &version("1.0.0", "windows-x64"),
    )
    .await
    .unwrap();
    let res = reqwest::get(format!("{BASE}/store/{app}/icon.png"))
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 200);
    assert_eq!(res.headers()["content-type"], "image/png");
    assert_eq!(res.bytes().await.unwrap().as_ref(), png.as_slice());
    let browser = app_browser();
    let page = get(&browser, &format!("/store/{app}")).await;
    assert!(
        page.contains(&format!(r#"src="/store/{app}/icon.png""#)),
        "{page}"
    );
    // Cập nhật thông tin không kèm logo thì giữ logo cũ.
    a.icon = None;
    feco_server::catalog::upsert_app(&state.db, &state.catalog, &a)
        .await
        .unwrap();
    assert!(feco_server::catalog::icon(&state.db, &app)
        .await
        .unwrap()
        .is_some());
    // App không có logo: chữ cái đầu, và icon.png trả 404.
    let plain = format!("plain-{tag}");
    feco_server::catalog::upsert_app(
        &state.db,
        &state.catalog,
        &catalog_app(&plain, &format!("client-{plain}"), "Plain App"),
    )
    .await
    .unwrap();
    assert_eq!(
        reqwest::get(format!("{BASE}/store/{plain}/icon.png"))
            .await
            .unwrap()
            .status()
            .as_u16(),
        404
    );
    // Biểu tượng trang là logo VietSoft (assets/logos/vietsoft.svg), như logo trên header.
    let fav = reqwest::get(format!("{BASE}/favicon.svg")).await.unwrap();
    assert_eq!(fav.headers()["content-type"], "image/svg+xml");
    assert_eq!(
        fav.text().await.unwrap(),
        include_str!("../../../assets/logos/vietsoft.svg")
    );
    assert!(page.contains(r#"href="/favicon.svg?v="#));

    // Scenario "Ứng dụng của tôi trên web": cài 1.0.0 qua launcher, có bản 1.1.0 → báo bản mới.
    let (email, password) = unique("thu-vien-web");
    let user = app_browser();
    register_in(&user, &email, &password, "Thư Viện").await;
    let token = launcher_token_for(&user).await;
    let res = reqwest::Client::new()
        .post(format!("{BASE}/v1/catalog/installs"))
        .bearer_auth(&token)
        .json(&serde_json::json!({"app_id": app, "version": "1.0.0"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 204);
    let lib = get(&user, "/library").await;
    assert!(
        lib.contains(&format!(r#"data-app="{app}" data-update="false""#)),
        "{lib}"
    );
    feco_server::catalog::release_version(
        &state.db,
        &state.catalog,
        &app,
        &version("1.1.0", "windows-x64"),
    )
    .await
    .unwrap();
    let lib = get(&user, "/library").await;
    assert!(
        lib.contains(&format!(r#"data-app="{app}" data-update="true""#)),
        "{lib}"
    );
    assert!(
        lib.contains("updates-banner") && lib.contains("Mở VietLauncher để cập nhật."),
        "{lib}"
    );
    // App đã mua mà chưa cài cũng có trong danh sách.
    let paid = format!("mua-{tag}");
    priced_app(&state, &paid, "Mua Rồi", 5, None).await;
    let subject = subject_of(&email).await;
    topup_manual(&state, subject, &email, 10).await;
    feco_server::wallet::purchase(&state, subject, &email, &paid, Some(5))
        .await
        .unwrap();
    let lib = get(&user, "/library").await;
    assert!(
        lib.contains(&format!(r#"data-app="{paid}""#)) && lib.contains("Đã mua"),
        "{lib}"
    );
}

// ============ admin-list-tools: lọc, sắp xếp, tìm kiếm danh sách quản trị ============

/// Thay đổi admin-list-tools: scenario "Tìm theo người gửi", "Sắp xếp theo người gửi", "Lọc theo
/// thời gian", "Lọc trạng thái", "Đơn đã xong", "Xóa lọc" và "Người duyệt app" (`admin_sections`).
#[tokio::test]
async fn admin_list_tools() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::admin::Role;
    let state = local_state();
    let db = &state.db;
    let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_owned();
    let (admin, _) = admin_with_passkey(
        &state,
        "loc-danh-sach",
        &[Role::Reviewer, Role::ProjectManager, Role::Support],
    )
    .await;

    // --- Hàng chờ duyệt: hai app của hai nhà phát triển.
    for (dev, app) in [
        (format!("Công ty Âu Lạc {tag}"), format!("aulac-{tag}")),
        (format!("Beta Studio {tag}"), format!("beta-{tag}")),
    ] {
        let account = uuid::Uuid::new_v4();
        sqlx::query(
            "INSERT INTO developer_accounts (id, kind, display_name, domain_token)
             VALUES ($1, 'organization', $2, 'x')",
        )
        .bind(account)
        .bind(&dev)
        .execute(db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO developer_apps (app_id, account_id, client_id, name, kind)
             VALUES ($1, $2, $1, $1, 'desktop')",
        )
        .bind(&app)
        .bind(account)
        .execute(db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO app_versions (id, app_id, version, manifest, manifest_toml, status, created_by,
                 submitted_at, review_stage, manual_reason)
             VALUES ($1, $2, '1.0.0', '{}', '', 'pending_review', $1, now(), 'manual', 'Lần đầu')",
        )
        .bind(uuid::Uuid::new_v4())
        .bind(&app)
        .execute(db)
        .await
        .unwrap();
    }
    // Scenario "Tìm theo người gửi": không phân biệt dấu và hoa thường.
    let page = get(&admin, &format!("/admin/reviews?q=au+lac+{tag}")).await;
    assert!(
        page.contains(&format!(r#"data-app="aulac-{tag}""#)),
        "{page}"
    );
    assert!(
        !page.contains(&format!(r#"data-app="beta-{tag}""#)),
        "{page}"
    );
    assert!(page.contains(&format!("Công ty Âu Lạc {tag}")), "{page}");
    let count = text_of(&page, "#list-count");
    assert!(count.starts_with("Đang hiện 1/"), "{count}");
    assert!(page.contains(r#"id="list-clear""#), "có nút Xóa lọc");
    // Scenario "Xóa lọc": trang không điều kiện có cả hai, không có nút Xóa lọc.
    let page = get(&admin, "/admin/reviews").await;
    assert!(page.contains(&format!(r#"data-app="aulac-{tag}""#)));
    assert!(page.contains(&format!(r#"data-app="beta-{tag}""#)));
    assert!(!page.contains(r#"id="list-clear""#));

    // --- Đơn xây app: ba đơn của ba khách, một đơn đã hoàn thành, một đơn tạo hôm qua.
    for (code, email, status, days_ago) in [
        (
            format!("DH-{tag}-1"),
            format!("chi-{tag}@example.com"),
            "submitted",
            0,
        ),
        (
            format!("DH-{tag}-2"),
            format!("an-{tag}@example.com"),
            "submitted",
            1,
        ),
        (
            format!("DH-{tag}-3"),
            format!("binh-{tag}@example.com"),
            "completed",
            0,
        ),
    ] {
        sqlx::query(
            "INSERT INTO orders (id, code, customer, customer_email, title, description, status, created_at)
             VALUES (gen_random_uuid(), $1, $2, $3, $1, 'Đơn thử', $4, now() - make_interval(days => $5))",
        )
        .bind(&code)
        .bind(uuid::Uuid::new_v4())
        .bind(&email)
        .bind(status)
        .bind(days_ago)
        .execute(db)
        .await
        .unwrap();
    }
    let codes = |page: &str| -> Vec<String> {
        let doc = scraper::Html::parse_document(page);
        let sel = scraper::Selector::parse("tr.admin-order").unwrap();
        doc.select(&sel)
            .filter_map(|e| e.value().attr("data-code").map(str::to_owned))
            .collect()
    };
    // Scenario "Đơn đã xong": mặc định chỉ đơn đang mở.
    let page = get(&admin, &format!("/admin/orders?q={tag}")).await;
    assert_eq!(codes(&page), [format!("DH-{tag}-1"), format!("DH-{tag}-2")]);
    let page = get(&admin, &format!("/admin/orders?q={tag}&status=all")).await;
    assert_eq!(codes(&page).len(), 3, "{page}");
    let page = get(&admin, &format!("/admin/orders?q={tag}&status=completed")).await;
    assert_eq!(codes(&page), [format!("DH-{tag}-3")]);
    // Scenario "Sắp xếp theo người gửi": theo email khách hàng (an < binh < chi).
    let page = get(
        &admin,
        &format!("/admin/orders?q={tag}&status=all&sort=sender"),
    )
    .await;
    assert_eq!(
        codes(&page),
        [
            format!("DH-{tag}-2"),
            format!("DH-{tag}-3"),
            format!("DH-{tag}-1")
        ]
    );
    let page = get(
        &admin,
        &format!("/admin/orders?q={tag}&status=all&sort=sender_desc"),
    )
    .await;
    assert_eq!(codes(&page)[0], format!("DH-{tag}-1"));
    // Scenario "Lọc theo thời gian": chỉ đơn tạo hôm qua.
    let yesterday = (time::OffsetDateTime::now_utc() - time::Duration::days(1))
        .date()
        .to_string();
    let page = get(
        &admin,
        &format!("/admin/orders?q={tag}&from={yesterday}&to={yesterday}"),
    )
    .await;
    assert_eq!(codes(&page), [format!("DH-{tag}-2")]);
    assert!(
        page.contains(&format!(r#"value="{yesterday}""#)),
        "giữ ngày trong ô lọc"
    );

    // --- Báo cáo tin nhắn: scenario "Lọc trạng thái".
    let (customer, developer) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
    let conversation: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO conversations (kind, customer, developer, customer_name, developer_name)
         VALUES ('direct', $1, $2, $3, 'Nhà phát triển') RETURNING id",
    )
    .bind(customer)
    .bind(developer)
    .bind(format!("Khách Hàng {tag}"))
    .fetch_one(db)
    .await
    .unwrap();
    let mut ids = Vec::new();
    for (reason, handled) in [
        (format!("spam {tag}"), false),
        (format!("lừa đảo {tag}"), true),
    ] {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO chat_reports (conversation_id, reporter, reason, handled_at, handled_by)
             VALUES ($1, $2, $3, CASE WHEN $4 THEN now() END, CASE WHEN $4 THEN 'e2e' END)
             RETURNING id",
        )
        .bind(conversation)
        .bind(customer)
        .bind(&reason)
        .bind(handled)
        .fetch_one(db)
        .await
        .unwrap();
        ids.push(id);
    }
    let reports = |page: &str| -> Vec<String> {
        let doc = scraper::Html::parse_document(page);
        let sel = scraper::Selector::parse("tr.chat-report").unwrap();
        doc.select(&sel)
            .filter_map(|e| e.value().attr("data-report").map(str::to_owned))
            .collect()
    };
    let page = get(&admin, &format!("/admin/chat-reports?q={tag}")).await;
    assert_eq!(reports(&page).len(), 2, "{page}");
    assert!(
        page.contains(&format!("Khách Hàng {tag}")),
        "tên người báo cáo"
    );
    let page = get(
        &admin,
        &format!("/admin/chat-reports?q={tag}&status=handled"),
    )
    .await;
    assert_eq!(reports(&page), [ids[1].to_string()]);
    let page = get(&admin, &format!("/admin/chat-reports?q=lua+dao+{tag}")).await;
    assert_eq!(reports(&page), [ids[1].to_string()]);
    // Tìm theo người báo cáo, không dấu.
    let page = get(
        &admin,
        &format!("/admin/chat-reports?q=khach+hang+{tag}&sort=old"),
    )
    .await;
    assert_eq!(reports(&page), [ids[0].to_string(), ids[1].to_string()]);

    // --- Dự án: thanh công cụ có mặt, không khớp thì báo không có dòng nào.
    let page = get(&admin, "/admin/projects?q=khong-co-du-an-nao-nhu-vay").await;
    assert!(page.contains(r#"id="list-tools""#), "{page}");
    assert!(text_of(&page, "#list-count").starts_with("Đang hiện 0/"));

    // --- Giao diện điện thoại: bảng cuộn ngang dưới 800px.
    assert!(page.contains(".admin-main table { display:block; overflow-x:auto; }"));

    // --- Scenario "Người duyệt app": `admin_sections` theo vai trò.
    let (reviewer, _) = admin_with_passkey(&state, "chi-duyet", &[Role::Reviewer]).await;
    let token = launcher_token_for(&reviewer).await;
    let role: serde_json::Value = reqwest::Client::new()
        .get(format!("{BASE}/v1/account/role"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        role["admin_sections"],
        serde_json::json!([{"key": "reviews", "url": format!("{BASE}/admin/reviews")}])
    );
    let (plain_email, plain_password) = unique("khong-quan-tri");
    let plain = app_browser();
    register_in(&plain, &plain_email, &plain_password, "Người Dùng").await;
    let token = launcher_token_for(&plain).await;
    let role: serde_json::Value = reqwest::Client::new()
        .get(format!("{BASE}/v1/account/role"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(role["admin_sections"], serde_json::json!([]));
}

// ============ app-update-notices: thông báo cập nhật đúng người, gỡ app ============

/// Scenario "Kênh beta", "Người đã có bản mới", "Phát hành bằng công cụ vận hành", "Gỡ app"
/// (thay đổi app-update-notices). Phát hành dần, tạm dừng và không báo hai lần nằm trong
/// `developer_portal_end_to_end` (luồng phát hành thật của cổng nhà phát triển).
#[tokio::test]
async fn app_update_notices() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let state = local_state();
    let tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let app = format!("notice-{tag}");
    feco_server::catalog::upsert_app(
        &state.db,
        &state.catalog,
        &catalog_app(&app, &format!("client-{app}"), "Notice App"),
    )
    .await
    .unwrap();
    let release = |v: &'static str| {
        let (state, app) = (&state, app.clone());
        async move {
            feco_server::catalog::release_version(
                &state.db,
                &state.catalog,
                &app,
                &version(v, "windows-x64"),
            )
            .await
            .unwrap();
        }
    };
    release("1.0.0").await;
    feco_server::notifications::announce_updates(&state, None)
        .await
        .unwrap();

    // Hai người: Cũ cài 1.0.0, Mới đã có 1.1.0 (ví dụ nhận qua phát hành dần).
    let (old_email, password) = unique("ban-cu");
    let old_user = app_browser();
    register_in(&old_user, &old_email, &password, "Bản Cũ").await;
    let old_token = launcher_token_for(&old_user).await;
    record_install_as(&old_token, &app, "1.0.0").await;
    let old_subject = subject_of(&old_email).await;
    let (new_email, password) = unique("ban-moi");
    let new_user = app_browser();
    register_in(&new_user, &new_email, &password, "Bản Mới").await;
    let new_token = launcher_token_for(&new_user).await;
    record_install_as(&new_token, &app, "1.1.0").await;
    let new_subject = subject_of(&new_email).await;

    // Scenario "Kênh beta": không ai nhận thông báo, web không hiện "Có bản mới".
    release("1.1.0").await;
    sqlx::query(
        "UPDATE catalog_versions SET channel = 'beta' WHERE app_id = $1 AND version = '1.1.0'",
    )
    .bind(&app)
    .execute(&state.db)
    .await
    .unwrap();
    feco_server::notifications::announce_updates(&state, Some(&app))
        .await
        .unwrap();
    assert_eq!(app_update_notes(old_subject, &app).await, 0);
    assert_eq!(library_update(&old_token, &app).await, Some(false));

    // Scenario "Phát hành bằng công cụ vận hành" và "Người đã có bản mới": bản 1.1.0 lên kênh
    // ổn định bằng veco-catalog (không có thông báo ngay); việc định kỳ báo cho người cài 1.0.0,
    // không báo cho người đã có 1.1.0.
    sqlx::query(
        "UPDATE catalog_versions SET channel = 'stable' WHERE app_id = $1 AND version = '1.1.0'",
    )
    .bind(&app)
    .execute(&state.db)
    .await
    .unwrap();
    assert_eq!(app_update_notes(old_subject, &app).await, 0);
    feco_server::notifications::announce_updates(&state, None)
        .await
        .unwrap();
    assert_eq!(app_update_notes(old_subject, &app).await, 1);
    assert_eq!(app_update_notes(new_subject, &app).await, 0);
    assert_eq!(library_update(&old_token, &app).await, Some(true));
    assert_eq!(library_update(&new_token, &app).await, Some(false));
    let lib = get(&old_user, "/library").await;
    assert!(
        lib.contains(&format!(r#"data-app="{app}" data-update="true""#)),
        "{lib}"
    );

    // Scenario "Gỡ app": VietLauncher báo gỡ; app rời "Ứng dụng của tôi", không nhận thông báo nữa.
    let delete = |token: String, app: String| async move {
        reqwest::Client::new()
            .delete(format!("{BASE}/v1/catalog/installs/{app}"))
            .bearer_auth(token)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16()
    };
    assert_eq!(delete(old_token.clone(), app.clone()).await, 204);
    assert_eq!(
        delete(old_token.clone(), app.clone()).await,
        204,
        "gỡ lần hai"
    );
    assert_eq!(library_update(&old_token, &app).await, None);
    let lib = get(&old_user, "/library").await;
    assert!(!lib.contains(&format!(r#"data-app="{app}""#)), "{lib}");
    release("1.2.0").await;
    feco_server::notifications::announce_updates(&state, None)
        .await
        .unwrap();
    assert_eq!(app_update_notes(old_subject, &app).await, 1);
    assert_eq!(app_update_notes(new_subject, &app).await, 1);
    // Không có token VietLauncher thì không gỡ được.
    let res = reqwest::Client::new()
        .delete(format!("{BASE}/v1/catalog/installs/{app}"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 401);

    // App đã mua vẫn còn trong danh sách sau khi gỡ, với nhãn "Đã mua".
    let paid = format!("notice-mua-{tag}");
    priced_app(&state, &paid, "Notice Mua", 5, None).await;
    topup_manual(&state, new_subject, &new_email, 10).await;
    feco_server::wallet::purchase(&state, new_subject, &new_email, &paid, Some(5))
        .await
        .unwrap();
    record_install_as(&new_token, &paid, "1.0.0").await;
    assert_eq!(delete(new_token.clone(), paid.clone()).await, 204);
    let lib = get(&new_user, "/library").await;
    assert!(
        lib.contains(&format!(r#"data-app="{paid}""#)) && lib.contains("Đã mua"),
        "{lib}"
    );
}

// ============ launcher-sidebar-and-web-apps: app web trên Store, đăng nhập phía máy chủ ============

/// Địa chỉ chuyển hướng của backend ThesisAI trong môi trường dev.
const WEB_APP_CALLBACK: &str = "http://localhost:8000/api/auth/feco/callback";

/// Trình duyệt dừng khi được chuyển về app (callback của app desktop ở cổng 9999, của backend app
/// web ở cổng 8000).
fn web_app_browser() -> reqwest::Client {
    reqwest::Client::builder()
        .cookie_store(true)
        .user_agent(UA_WINDOWS_CHROME)
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if matches!(a.url().port(), Some(9999) | Some(8000)) {
                a.stop()
            } else {
                a.follow()
            }
        }))
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap()
}

async fn authorize_to(
    c: &reqwest::Client,
    client_id: &str,
    scope: &str,
    redirect_uri: &str,
) -> Authorize {
    let (verifier, challenge) = pkce();
    let mut url = url::Url::parse(&format!("{HYDRA_PUBLIC}/oauth2/auth")).unwrap();
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("scope", scope)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("state", "trang-thai-cua-thesisai")
        .append_pair("nonce", "nonce-cua-thesisai")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    let res = c.get(url).send().await.unwrap();
    finish(res, verifier).await
}

/// Backend app web đổi mã lấy token bằng client secret (`client_secret_basic`).
async fn exchange_with_secret(
    client_id: &str,
    secret: &str,
    redirect_uri: &str,
    a: &Authorize,
) -> (u16, Value) {
    let cb = a.callback.as_ref().expect("phải về callback");
    let code = query(cb, "code").unwrap_or_else(|| panic!("không có code: {cb}"));
    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "authorization_code")
        .append_pair("code", &code)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("code_verifier", &a.verifier)
        .finish();
    let res = reqwest::Client::new()
        .post(format!("{HYDRA_PUBLIC}/oauth2/token"))
        .basic_auth(client_id, Some(secret))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .unwrap();
    (res.status().as_u16(), res.json().await.unwrap())
}

/// Spec app-catalog "App web trên Store" và "Đăng nhập bằng V-Eco cho app web".
#[tokio::test]
async fn web_apps_and_server_side_login() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let state = local_state();
    let tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let app = format!("web-{tag}");
    let url = "http://localhost:3000/auth/feco";

    // --- Scenario "Trang app web".
    let mut a = catalog_app(&app, &format!("client-{app}"), "ThesisAI");
    a.web_url = Some(url.into());
    feco_server::catalog::upsert_app(&state.db, &state.catalog, &a)
        .await
        .unwrap();
    feco_server::catalog::release_version(
        &state.db,
        &state.catalog,
        &app,
        &version("0.1.0", "web"),
    )
    .await
    .unwrap();
    let page = get(&app_browser(), &format!("/store/{app}")).await;
    assert!(
        page.contains(&format!(
            r#"<p id="open-web"><a class="button" href="{url}""#
        )) && page.contains("Mở ứng dụng web"),
        "{page}"
    );
    assert!(page.contains("<span>Web</span>"), "{page}");
    assert!(!page.contains(r#"id="install""#), "{page}");
    // Địa chỉ không an toàn bị bỏ qua, địa chỉ cũ giữ nguyên.
    a.web_url = Some("http://example.com/app".into());
    feco_server::catalog::upsert_app(&state.db, &state.catalog, &a)
        .await
        .unwrap();
    let d = feco_server::catalog::detail(&state.db, &app)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(d.listing.web_url.as_deref(), Some(url));

    // --- Scenario "Lọc theo Windows".
    for os in ["windows", "macos", "linux"] {
        let found = feco_server::catalog::search(
            &state.db,
            &feco_server::catalog::Filters {
                os: Some(os.into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert!(found.iter().any(|l| l.id == app), "{os}");
    }
    let found = feco_server::catalog::search(
        &state.db,
        &feco_server::catalog::Filters {
            q: Some("thesisai".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let listed = found
        .iter()
        .find(|l| l.id == app)
        .expect("có trong danh mục");
    assert_eq!(listed.web_url.as_deref(), Some(url));
    assert_eq!(listed.platforms, ["web"]);
    let json = serde_json::to_value(listed).unwrap();
    assert_eq!(json["web_url"], url);

    // --- Scenario "Ứng dụng của tôi".
    let (email, password) = unique("thesisai");
    let user = web_app_browser();
    register_in(&user, &email, &password, "Sinh Viên").await;
    let token = launcher_token_for(&user).await;
    let res = reqwest::Client::new()
        .post(format!("{BASE}/v1/catalog/installs"))
        .bearer_auth(&token)
        .json(&serde_json::json!({"app_id": app, "version": "0.1.0"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 204);
    let lib = get(&user, "/library").await;
    assert!(
        lib.contains(&format!(r#"class="button open-web" href="{url}""#)),
        "{lib}"
    );

    // --- Scenario "ThesisAI đăng nhập bằng V-Eco": client phía máy chủ có secret.
    let secret = format!("bi-mat-{}", uuid::Uuid::new_v4().simple());
    let client: Value = reqwest::Client::new()
        .post(format!("{HYDRA_ADMIN}/admin/clients"))
        .json(&serde_json::json!({
            "client_name": "ThesisAI",
            "client_secret": secret,
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "scope": "openid offline_access profile email",
            "redirect_uris": [WEB_APP_CALLBACK],
            "token_endpoint_auth_method": "client_secret_basic",
            "subject_type": "pairwise",
            "policy_uri": "https://thesisai.example/privacy",
            "metadata": {"developer": "ThesisAI", "scopes": {
                "profile": {"required": true, "purpose_vi": "Hiện tên của bạn", "purpose_en": "Show your name"},
                "email": {"required": true, "purpose_vi": "Liên kết tài khoản ThesisAI", "purpose_en": "Link your ThesisAI account"}
            }},
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let client_id = client["client_id"].as_str().expect("client_id").to_owned();
    let a = authorize_to(&user, &client_id, "openid profile email", WEB_APP_CALLBACK).await;
    let a = answer_consent(&user, a, "accept", &[]).await;
    let cb = a.callback.clone().expect("về backend ThesisAI");
    assert_eq!(cb.port(), Some(8000));
    assert_eq!(cb.path(), "/api/auth/feco/callback");
    assert_eq!(
        query(&cb, "state").as_deref(),
        Some("trang-thai-cua-thesisai")
    );
    let (status, tokens) = exchange_with_secret(&client_id, &secret, WEB_APP_CALLBACK, &a).await;
    assert_eq!(status, 200, "{tokens}");
    let sub = id_token_sub(&tokens);
    let identity = subject_of(&email).await.to_string();
    assert_ne!(sub, identity, "sub là pairwise, không phải mã danh tính");
    let (status, body) = me(tokens["access_token"].as_str().unwrap(), None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["email"], email.as_str());
    assert!(body["email_verified"].is_boolean(), "{body}");
    assert_eq!(body["name"], "Sinh Viên");

    // --- Scenario "Sai client secret": lần đăng nhập sau không hỏi lại đồng ý.
    let again = authorize_to(&user, &client_id, "openid profile email", WEB_APP_CALLBACK).await;
    assert!(again.callback.is_some(), "đã đồng ý thì về thẳng app");
    let (status, body) =
        exchange_with_secret(&client_id, "sai-bi-mat", WEB_APP_CALLBACK, &again).await;
    assert_eq!(status, 401, "{body}");
    assert_eq!(body["error"], "invalid_client");
    assert!(body.get("access_token").is_none());

    // --- Scenario "Chuyển hướng lạ": Hydra không chuyển mã tới địa chỉ chưa đăng ký.
    let evil = authorize_to(
        &user,
        &client_id,
        "openid profile email",
        "http://localhost:8000/evil",
    )
    .await;
    if let Some(cb) = &evil.callback {
        assert!(query(cb, "code").is_none(), "{cb}");
        assert_ne!(cb.path(), "/evil", "{cb}");
    }
}

// ============ role-at-registration: chọn vai trò khi đăng ký, quản trị viên xác nhận ============

/// Gửi biểu mẫu đăng ký kèm các trường vai trò; trả về trang kết quả.
async fn register_with_role(
    c: &reqwest::Client,
    email: &str,
    password: &str,
    name: &str,
    role: &[(&str, &str)],
) -> String {
    let page = get(c, "/registration").await;
    let form = parse_form(&page);
    let mut extra: Vec<(&str, &str)> = vec![
        ("traits.email", email),
        ("traits.name", name),
        ("password", password),
        ("method", "password"),
    ];
    extra.extend_from_slice(role);
    submit(c, &form, &extra).await
}

/// Phần thông báo của trang (bỏ email để so hai trang với nhau).
fn page_messages(html: &str, email: &str) -> Vec<String> {
    let doc = Html::parse_document(html);
    doc.select(&Selector::parse(".msg").unwrap())
        .map(|m| m.text().collect::<String>().replace(email, "EMAIL"))
        .collect()
}

/// Spec account-identity "Chọn vai trò khi đăng ký", "Thông tin tổ chức khi đăng ký", "Trang sau
/// khi đăng ký không lộ email đã dùng"; spec admin-console "Xác nhận vai trò chọn khi đăng ký".
#[tokio::test]
async fn role_chosen_at_registration() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::{
        admin::Role,
        roles::{self, PlatformRole},
    };
    let state = local_state();
    let db = state.db.clone();
    let pending_of = |email: String| {
        let db = db.clone();
        async move {
            roles::pending_requests(&db)
                .await
                .unwrap()
                .into_iter()
                .find(|r| r.email == email)
        }
    };

    // Trang đăng ký có ô Vai trò với năm lựa chọn, mặc định Người dùng phổ thông.
    let page = get(&browser(), "/registration").await;
    let doc = Html::parse_document(&page);
    let options: Vec<(String, bool)> = doc
        .select(&Selector::parse("select[name=feco_role] option").unwrap())
        .map(|o| {
            (
                o.text().collect::<String>(),
                o.value().attr("selected").is_some(),
            )
        })
        .collect();
    assert_eq!(
        options,
        [
            ("Người dùng phổ thông".to_string(), true),
            ("Khách hàng cá nhân".to_string(), false),
            ("Khách hàng doanh nghiệp".to_string(), false),
            ("Lập trình viên cá nhân".to_string(), false),
            ("Công ty phát triển phần mềm".to_string(), false),
        ],
        "{page}"
    );
    assert!(page.contains(r#"name="feco_legal_name""#) && page.contains(r#"name="feco_tax_code""#));

    // --- Scenario "Đăng ký làm Khách hàng doanh nghiệp".
    let (mai_email, mai_password) = unique("mai-doanh-nghiep");
    let mai = browser();
    let sent = register_with_role(
        &mai,
        &mai_email,
        &mai_password,
        "Mai Hoa",
        &[
            ("feco_role", "business_customer"),
            ("feco_legal_name", "Công ty TNHH Hoa Mai"),
            ("feco_tax_code", "0312345678"),
        ],
    )
    .await;
    assert!(
        sent.contains("Vai trò Khách hàng doanh nghiệp cần quản trị viên duyệt"),
        "{sent}"
    );
    let req = pending_of(mai_email.clone())
        .await
        .expect("có yêu cầu đang chờ");
    assert_eq!(req.role, "business_customer");
    assert_eq!(req.note, roles::REGISTRATION_NOTE);
    assert_eq!(req.legal_name.as_deref(), Some("Công ty TNHH Hoa Mai"));
    assert_eq!(req.tax_code.as_deref(), Some("0312345678"));
    let mai_subject = subject_of(&mai_email).await;
    assert_eq!(req.subject, mai_subject);
    assert_eq!(
        roles::role_of(&db, mai_subject).await.unwrap(),
        PlatformRole::User,
        "chờ duyệt thì vẫn là Người dùng phổ thông"
    );
    wait_mail(
        ADMIN_EMAIL,
        &format!("{mai_email} yêu cầu vai trò Khách hàng doanh nghiệp"),
    )
    .await;

    // --- Scenario "Duyệt vai trò chọn khi đăng ký".
    let (sysadmin, _) = admin_with_passkey(&state, "he-thong-dk", &[Role::Sysadmin]).await;
    let members = get(&sysadmin, "/admin/members").await;
    let doc = Html::parse_document(&members);
    let card = doc
        .select(&Selector::parse(&format!(r#"div[data-request="{}"]"#, req.id)).unwrap())
        .next()
        .unwrap_or_else(|| panic!("{members}"))
        .text()
        .collect::<String>();
    assert!(
        card.contains("Chọn khi đăng ký")
            && card.contains("Email chưa xác minh")
            && card.contains("Công ty TNHH Hoa Mai · MST 0312345678"),
        "{card}"
    );
    // Email chưa xác minh thì chưa duyệt được (rà soát trước production).
    let (status, body) = post(
        &sysadmin,
        &format!("/admin/members/requests/{}/approve", req.id),
        &csrf_of(&members),
        &[("note", "")],
    )
    .await;
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("chưa xác minh email"), "{body}");
    assert_eq!(
        roles::role_of(&db, mai_subject).await.unwrap(),
        PlatformRole::User
    );
    verify_email(&mai, &mai_email).await;
    let members = get(&sysadmin, "/admin/members").await;
    assert!(members.contains("Email đã xác minh"), "{members}");
    let (status, _) = post(
        &sysadmin,
        &format!("/admin/members/requests/{}/approve", req.id),
        &csrf_of(&members),
        &[("note", "")],
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        roles::role_of(&db, mai_subject).await.unwrap(),
        PlatformRole::BusinessCustomer
    );
    wait_mail(&mai_email, "Đã được cấp vai trò Khách hàng doanh nghiệp").await;

    // --- Scenario "Công ty thiếu mã số thuế": không tạo tài khoản, giữ giá trị đã nhập.
    let (co_email, co_password) = unique("cong-ty-thieu-mst");
    let page = register_with_role(
        &browser(),
        &co_email,
        &co_password,
        "Sao Mai",
        &[
            ("feco_role", "dev_company"),
            ("feco_legal_name", "Công ty CP Phần mềm Sao Mai"),
            ("feco_tax_code", ""),
        ],
    )
    .await;
    assert!(
        page.contains("Mã số thuế gồm 10 chữ số")
            && page.contains(r#"value="Công ty CP Phần mềm Sao Mai""#)
            && page.contains(&format!(r#"value="{co_email}""#)),
        "{page}"
    );
    assert!(!state.kratos.identity_exists(&co_email).await.unwrap());

    // --- Scenario "Vai trò lạ".
    let (x_email, x_password) = unique("vai-tro-la");
    let page = register_with_role(
        &browser(),
        &x_email,
        &x_password,
        "X",
        &[("feco_role", "admin")],
    )
    .await;
    assert!(page.contains("Vai trò không hợp lệ"), "{page}");
    assert!(!state.kratos.identity_exists(&x_email).await.unwrap());

    // --- Scenario "Đăng ký làm Người dùng phổ thông": không có yêu cầu.
    let (nam_email, nam_password) = unique("nam-pho-thong");
    let sent = register_with_role(&browser(), &nam_email, &nam_password, "Nam", &[]).await;
    assert!(!sent.contains("cần quản trị viên duyệt"), "{sent}");
    assert!(state.kratos.identity_exists(&nam_email).await.unwrap());
    assert!(pending_of(nam_email.clone()).await.is_none());

    // --- Scenario "Email đã có tài khoản": trang giống hệt đăng ký mới, không có yêu cầu mới.
    let (fresh_email, fresh_password) = unique("lap-trinh-moi");
    let fresh = register_with_role(
        &browser(),
        &fresh_email,
        &fresh_password,
        "Hùng",
        &[("feco_role", "developer")],
    )
    .await;
    let again = register_with_role(
        &browser(),
        &nam_email,
        "mat-khau-khac-123456",
        "Ai Đó",
        &[("feco_role", "developer")],
    )
    .await;
    assert_eq!(
        page_messages(&fresh, &fresh_email),
        page_messages(&again, &nam_email)
    );
    assert!(page_messages(&again, &nam_email)
        .iter()
        .any(|m| m.contains("Vai trò Lập trình viên cá nhân cần quản trị viên duyệt")));
    assert!(pending_of(nam_email.clone()).await.is_none());

    // --- Scenario "Từ chối không có lý do", rồi "Từ chối vai trò chọn khi đăng ký".
    let hung = pending_of(fresh_email.clone())
        .await
        .expect("yêu cầu của Hùng");
    let members = get(&sysadmin, "/admin/members").await;
    let (status, body) = post(
        &sysadmin,
        &format!("/admin/members/requests/{}/reject", hung.id),
        &csrf_of(&members),
        &[("note", "")],
    )
    .await;
    assert_ne!(status, 500, "{body}");
    assert!(
        pending_of(fresh_email.clone()).await.is_some(),
        "vẫn đang chờ"
    );
    let members = get(&sysadmin, "/admin/members").await;
    let (status, _) = post(
        &sysadmin,
        &format!("/admin/members/requests/{}/reject", hung.id),
        &csrf_of(&members),
        &[("note", "Chưa có hồ sơ năng lực")],
    )
    .await;
    assert_eq!(status, 200);
    assert!(pending_of(fresh_email.clone()).await.is_none());
    assert_eq!(
        roles::role_of(&db, subject_of(&fresh_email).await)
            .await
            .unwrap(),
        PlatformRole::User
    );
    let mail = wait_mail(
        &fresh_email,
        "Yêu cầu vai trò Lập trình viên cá nhân chưa được duyệt",
    )
    .await;
    assert!(mail.contains("Chưa có hồ sơ năng lực"), "{mail}");
}

// ============ production-readiness: quản trị viên mặc định, quản trị viên chuyển V-Coin ============

/// Spec admin-console "Tài khoản quản trị viên mặc định", "Bảo vệ tài khoản quản trị viên mặc định".
#[tokio::test]
async fn default_admin_is_always_on() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::{
        admin::Role,
        bootstrap,
        roles::{self, ChangedBy, PlatformRole, RoleError},
    };
    let state = local_state();
    let tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let dir = tempfile::tempdir().unwrap();
    let cfg = feco_config::AdminBootstrapConfig {
        email: format!("admin-{tag}@f-eco.test"),
        password_file: dir.path().join("admin-password"),
        generate_password: true,
    };

    // --- Scenario "Lần khởi động đầu".
    let first = bootstrap::ensure_admin(&state, &cfg).await.unwrap();
    assert!(first.created && first.roles_restored);
    let identity = state
        .kratos
        .find_identity(&cfg.email)
        .await
        .unwrap()
        .expect("đã tạo danh tính");
    assert_eq!(identity["state"], "active");
    assert_eq!(identity["verifiable_addresses"][0]["verified"], true);
    assert_eq!(
        roles::role_of(&state.db, first.subject).await.unwrap(),
        PlatformRole::Admin
    );
    let mut have = roles::admin_roles(&state.db, first.subject).await.unwrap();
    have.sort();
    let mut all: Vec<String> = Role::ALL.iter().map(|r| r.as_str().to_owned()).collect();
    all.sort();
    assert_eq!(have, all);
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'admin.bootstrap' AND target = $1",
    )
    .bind(first.subject.to_string())
    .fetch_one(&state.db)
    .await
    .unwrap();
    assert!(audited >= 1);
    // Mật khẩu sinh ra đăng nhập được, và không bị đặt lại ở lượt sau.
    let password = std::fs::read_to_string(&cfg.password_file).unwrap();
    let c = browser();
    assert!(login(&c, &cfg.email, password.trim())
        .await
        .contains(&cfg.email));
    let again = bootstrap::ensure_admin(&state, &cfg).await.unwrap();
    assert!(!again.created && !again.reactivated && !again.roles_restored);

    // --- Scenario "Tài khoản bị tắt".
    state
        .kratos
        .set_identity_state(&first.subject.to_string(), "inactive")
        .await
        .unwrap();
    let back = bootstrap::ensure_admin(&state, &cfg).await.unwrap();
    assert!(back.reactivated);
    let identity = state
        .kratos
        .find_identity(&cfg.email)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(identity["state"], "active");

    // --- Scenario "Hạ vai trò tài khoản mặc định": cả bảng quản trị và CLI đều đi qua set_role.
    let by = ChangedBy {
        subject: None,
        name: "nguoi-van-hanh".into(),
    };
    let err = roles::set_role(
        &state.db,
        first.subject,
        &cfg.email,
        PlatformRole::User,
        &[],
        &by,
        "Thử hạ vai trò",
    )
    .await
    .unwrap_err();
    assert!(matches!(err, RoleError::ProtectedAccount), "{err:?}");
    let err = roles::set_role(
        &state.db,
        first.subject,
        &cfg.email,
        PlatformRole::Admin,
        &[Role::Reviewer],
        &by,
        "Bỏ Quản trị hệ thống",
    )
    .await
    .unwrap_err();
    assert!(matches!(err, RoleError::ProtectedAccount));
    assert_eq!(
        roles::role_of(&state.db, first.subject).await.unwrap(),
        PlatformRole::Admin
    );
    assert!(bootstrap::is_system_admin(&state.db, first.subject)
        .await
        .unwrap());
}

/// Đọc khóa idempotency của biểu mẫu chuyển V-Coin.
fn transfer_idem(page: &str) -> String {
    Regex::new(r#"name="idem" value="([^"]+)""#)
        .unwrap()
        .captures(page)
        .unwrap_or_else(|| panic!("trang không có biểu mẫu chuyển V-Coin:\n{page}"))[1]
        .to_owned()
}

async fn coins_of(state: &AppState, email: &str) -> i64 {
    feco_server::wallet::summary(&state.db, subject_of(email).await)
        .await
        .unwrap()
        .balance
}

/// Spec admin-console "Quản trị viên chuyển V-Coin", "Ràng buộc khi chuyển V-Coin".
#[tokio::test]
async fn admin_transfers_f_coin() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::admin::Role;
    let state = local_state();
    let (a, a_email) = admin_with_passkey(&state, "tai-chinh-a", &[Role::Finance]).await;
    let (b, _) = admin_with_passkey(&state, "tai-chinh-b", &[Role::Finance]).await;
    let (lan_email, lan_password) = unique("lan-nhan-coin");
    let lan = app_browser();
    register_in(&lan, &lan_email, &lan_password, "Lan").await;
    verify_email(&lan, &lan_email).await;
    topup_manual(&state, subject_of(&a_email).await, &a_email, 200).await;
    let lan_start = coins_of(&state, &lan_email).await;

    // --- Scenario "Chuyển từ ví của quản trị viên" và "Gửi lại biểu mẫu".
    let page = get(&a, "/admin/wallet").await;
    assert!(page.contains("transfer-form"), "{page}");
    let idem = transfer_idem(&page);
    let form = [
        ("email", lan_email.as_str()),
        ("coins", "50"),
        ("source", "own"),
        ("reason", "Hoàn tiền hỗ trợ"),
        ("idem", idem.as_str()),
    ];
    let (status, body) = post(&a, "/admin/wallet/transfer", &csrf_of(&page), &form).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("Đã chuyển V-Coin"), "{body}");
    let (status, _) = post(&a, "/admin/wallet/transfer", &csrf_of(&page), &form).await;
    assert_eq!(status, 200);
    assert_eq!(coins_of(&state, &a_email).await, 150);
    assert_eq!(coins_of(&state, &lan_email).await, lan_start + 50);
    let mail = wait_mail(&lan_email, "Bạn nhận được 50 V-Coin").await;
    assert!(mail.contains("Hoàn tiền hỗ trợ"), "{mail}");

    // --- Scenario "Ví của quản trị viên không đủ".
    let page = get(&a, "/admin/wallet").await;
    let (status, body) = post(
        &a,
        "/admin/wallet/transfer",
        &csrf_of(&page),
        &[
            ("email", lan_email.as_str()),
            ("coins", "190"),
            ("source", "own"),
            ("reason", "Quá số dư"),
            ("idem", transfer_idem(&page).as_str()),
        ],
    )
    .await;
    assert_eq!(status, 402, "{body}");
    assert!(body.contains("còn thiếu 40 V-Coin"), "{body}");
    assert_eq!(coins_of(&state, &a_email).await, 150);

    // --- Scenario "Chuyển cho chính mình".
    let page = get(&a, "/admin/wallet").await;
    let (status, body) = post(
        &a,
        "/admin/wallet/transfer",
        &csrf_of(&page),
        &[
            ("email", a_email.as_str()),
            ("coins", "10"),
            ("source", "platform"),
            ("reason", "Tự cấp"),
            ("idem", transfer_idem(&page).as_str()),
        ],
    )
    .await;
    assert_eq!(status, 400, "{body}");
    assert!(body.contains("chính mình"), "{body}");
    assert_eq!(coins_of(&state, &a_email).await, 150);

    // --- Scenario "Cấp từ quỹ nền tảng" (dưới 1.000.000 ₫).
    let page = get(&a, "/admin/wallet").await;
    let (status, body) = post(
        &a,
        "/admin/wallet/transfer",
        &csrf_of(&page),
        &[
            ("email", lan_email.as_str()),
            ("coins", "100"),
            ("source", "platform"),
            ("reason", "Khuyến mại ra mắt"),
            ("idem", transfer_idem(&page).as_str()),
        ],
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(coins_of(&state, &lan_email).await, lan_start + 150);

    // --- Scenario "Cấp lớn cần người thứ hai".
    let page = get(&a, "/admin/wallet").await;
    let (status, body) = post(
        &a,
        "/admin/wallet/transfer",
        &csrf_of(&page),
        &[
            ("email", lan_email.as_str()),
            ("coins", "2000"),
            ("source", "platform"),
            ("reason", "Bồi hoàn sự cố"),
            ("idem", transfer_idem(&page).as_str()),
        ],
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert!(
        body.contains("chờ một quản trị viên Tài chính khác duyệt"),
        "{body}"
    );
    assert_eq!(coins_of(&state, &lan_email).await, lan_start + 150);
    let grant = feco_server::wallet::pending_grants(&state.db)
        .await
        .unwrap()
        .into_iter()
        .find(|g| g.recipient_email == lan_email)
        .expect("yêu cầu cấp đang chờ");
    let page = get(&a, "/admin/wallet").await;
    let (status, _) = post(
        &a,
        &format!("/admin/wallet/grants/{}/approve", grant.id),
        &csrf_of(&page),
        &[],
    )
    .await;
    assert_eq!(status, 403, "người tạo không tự duyệt");
    let page = get(&b, "/admin/wallet").await;
    assert!(page.contains(&grant.code), "{page}");
    let (status, body) = post(
        &b,
        &format!("/admin/wallet/grants/{}/approve", grant.id),
        &csrf_of(&page),
        &[],
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(coins_of(&state, &lan_email).await, lan_start + 2150);
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action IN ('wallet.admin_transfer', 'wallet.admin_grant', 'wallet.grant_request') AND actor_type = 'admin' AND actor_id = ANY($1)",
    )
    .bind(vec![a_email.clone(), grant.requested_by.clone()])
    .fetch_one(&state.db)
    .await
    .unwrap();
    assert!(audited >= 3, "{audited}");
    // Sổ cái vẫn cân.
    let check = feco_server::wallet::check_ledger(&state.db).await.unwrap();
    assert!(
        check.total == 0 && check.mismatched.is_empty() && check.unbalanced.is_empty(),
        "{check:?}"
    );
}

// ============ mobile-launcher: client di động dùng API dành cho launcher ============

/// Spec launcher "Client di động là app bên thứ nhất", "Ứng dụng của tôi dạng JSON".
#[tokio::test]
async fn mobile_client_uses_launcher_apis() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let state = local_state();
    let mobile = MOBILE.get().unwrap().clone();
    let (email, password) = unique("dien-thoai");
    let user = app_browser();
    register_in(&user, &email, &password, "Điện Thoại").await;

    // Bên thứ nhất: không có màn hình đồng ý.
    let a = authorize(&user, &mobile, "openid offline_access profile").await;
    assert!(a.consent_page.is_none(), "app di động không hỏi đồng ý");
    let tokens = exchange(&mobile, &a).await;
    let token = tokens["access_token"]
        .as_str()
        .expect("access token")
        .to_owned();
    assert!(tokens["refresh_token"].is_string(), "{tokens}");
    let http = reqwest::Client::new();

    // --- Scenario "Ví từ điện thoại".
    let res = http
        .get(format!("{BASE}/v1/wallet"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 200);
    let wallet: Value = res.json().await.unwrap();
    assert_eq!(wallet["balance"], 0, "{wallet}");

    // --- Scenario "Thư viện có app web".
    let tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let app = format!("web-mobile-{tag}");
    let mut a = catalog_app(&app, &format!("client-{app}"), "ThesisAI");
    a.web_url = Some("http://localhost:3000/auth/feco".into());
    feco_server::catalog::upsert_app(&state.db, &state.catalog, &a)
        .await
        .unwrap();
    feco_server::catalog::release_version(
        &state.db,
        &state.catalog,
        &app,
        &version("0.1.0", "web"),
    )
    .await
    .unwrap();
    let res = http
        .post(format!("{BASE}/v1/catalog/installs"))
        .bearer_auth(&token)
        .json(&serde_json::json!({"app_id": app, "version": "0.1.0"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 204);
    let res = http
        .get(format!("{BASE}/v1/library"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 200);
    let lib: Value = res.json().await.unwrap();
    let item = lib["apps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == app.as_str())
        .cloned()
        .unwrap_or_else(|| panic!("{lib}"));
    assert_eq!(item["web_url"], "http://localhost:3000/auth/feco");
    assert_eq!(item["installed_version"], "0.1.0");
    assert_eq!(item["update_available"], false);

    // Thông báo và vai trò cũng đọc được.
    for path in ["/v1/notifications", "/v1/account/role"] {
        let res = http
            .get(format!("{BASE}{path}"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(res.status().as_u16(), 200, "{path}");
    }

    // --- Scenario "Mã khởi chạy từ điện thoại".
    let res = http
        .post(format!("{BASE}/v1/launch-codes"))
        .bearer_auth(&token)
        .json(&serde_json::json!({"client_id": format!("client-{app}")}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 403);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["error"], "launcher_only", "{body}");

    // Token của app khác vẫn bị từ chối ở /v1/library.
    let res = http
        .get(format!("{BASE}/v1/library"))
        .bearer_auth("khong-phai-token")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 401);
}

// ---------- Thay đổi oidc-login-and-token-reuse ----------

/// Kratos có nhà cung cấp OIDC giả (infra/kratos/kratos.e2e-oidc.yml) không. CI bắt buộc
/// (`FECO_E2E_OIDC=1`); trên máy thì chạy Kratos bằng `FECO_KRATOS_E2E_OIDC=1 scripts/dev-local.sh kratos`.
async fn kratos_has_fake_oidc() -> bool {
    let flow: Value = reqwest::Client::new()
        .get("http://127.0.0.1:4433/self-service/login/api")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let has = flow["ui"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|n| n["group"] == "oidc" && n["attributes"]["value"] == "google");
    if !has {
        assert!(
            std::env::var("FECO_E2E_OIDC").is_err(),
            "FECO_E2E_OIDC=1 nhưng Kratos chưa có nhà cung cấp OIDC giả"
        );
        eprintln!("bỏ qua: Kratos chưa chạy với infra/kratos/kratos.e2e-oidc.yml");
    }
    has
}

/// Bấm nút đăng nhập bằng `provider` trên trang `/login` (hoặc `/registration`) của V-Eco;
/// trả trang cuối cùng sau mọi chuyển hướng.
async fn sign_in_with(c: &reqwest::Client, page_path: &str, provider: &str) -> String {
    let page = get(c, page_path).await;
    let form = parse_group_form(&page, "oidc");
    submit(c, &form, &[("provider", provider)]).await
}

async fn identity_of(email: &str) -> Option<Value> {
    kratos()
        .list_identities()
        .await
        .unwrap()
        .into_iter()
        .find(|i| i["traits"]["email"] == email)
}

/// Spec account-identity, "Đăng nhập bằng tài khoản bên ngoài" và "Nhà cung cấp đăng nhập
/// ngoài": nút trên trang, tài khoản mới có email đã xác minh, nhật ký kiểm toán, liên kết với
/// tài khoản có sẵn sau khi nhập mật khẩu, email chưa xác minh không được dùng.
#[tokio::test]
async fn external_login_with_fake_oidc_provider() {
    if !e2e_ready() || !kratos_has_fake_oidc().await {
        return;
    }
    let _serial = SERIAL.lock().await;
    let oidc = FAKE_OIDC.get().unwrap();

    // Nút đăng nhập Google, bốn thứ tiếng.
    let page = get(&browser(), "/login").await;
    assert!(page.contains("Đăng nhập bằng Google"), "{page}");
    assert!(page.contains("Đăng nhập bằng GitHub"), "{page}");
    let page = get(&browser_with(UA_WINDOWS_CHROME, "ja"), "/registration").await;
    assert!(page.contains("Google で登録"), "{page}");

    // Đăng nhập Google lần đầu: tài khoản mới, email đã xác minh, rồi tới bước chọn vai trò
    // (có nút bỏ qua, QUESTIONS 226).
    let (email, _) = unique("google");
    let stamp = uuid::Uuid::new_v4().simple().to_string();
    oidc.next_user(
        "google",
        serde_json::json!({"sub": format!("g-{stamp}"), "email": email, "email_verified": true, "name": "Lan Google"}),
    );
    let c = browser();
    let home = sign_in_with(&c, "/login", "google").await;
    assert!(home.contains(&email), "{home}");
    assert!(home.contains(r#"id="role-welcome""#), "{home}");
    let identity = identity_of(&email).await.expect("tài khoản mới");
    assert_eq!(identity["traits"]["name"], "Lan Google");
    let address = &identity["verifiable_addresses"][0];
    assert_eq!(
        (address["value"].as_str(), address["verified"].as_bool()),
        (Some(email.as_str()), Some(true)),
        "{identity}"
    );
    // Nhật ký kiểm toán: auth.login với phương thức oidc, một lần cho mỗi phiên.
    let subject = identity["id"].as_str().unwrap().to_owned();
    let st = local_state();
    let rows: Vec<Value> = sqlx::query_scalar(
        "SELECT details FROM audit_log WHERE action = 'auth.login' AND target = $1",
    )
    .bind(&subject)
    .fetch_all(&st.db)
    .await
    .unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (rows[0]["methods"][0].as_str(), rows[0]["provider"].as_str()),
        (Some("oidc"), Some("google"))
    );
    get(&c, "/auth/after-login?next=/").await;
    let again: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'auth.login' AND target = $1",
    )
    .bind(&subject)
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert_eq!(again, 1, "mỗi phiên chỉ ghi một lần");
    // `next` lạ không đưa người dùng ra ngoài V-Eco.
    let res = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
        .get(format!(
            "{BASE}/auth/after-login?next=https://evil.example/"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(res.headers()["location"], "/");

    // Liên kết với tài khoản có sẵn: GitHub cùng email thì phải nhập mật khẩu cũ.
    let (email, password) = unique("link");
    register_and_login(&email, &password, UA_WINDOWS_CHROME).await;
    let old_id = identity_of(&email).await.unwrap()["id"].clone();
    oidc.next_user(
        "github",
        serde_json::json!({"sub": format!("gh-{stamp}"), "email": email, "email_verified": true}),
    );
    let c2 = browser();
    let page = sign_in_with(&c2, "/login", "github").await;
    assert!(
        page.contains(&format!("Email {email} đã có tài khoản V-Eco")),
        "{page}"
    );
    assert!(!get(&c2, "/").await.contains(&email), "chưa được đăng nhập");
    let form = parse_group_form(&page, "password");
    let home = submit(
        &c2,
        &form,
        &[
            ("identifier", &email),
            ("password", &password),
            ("method", "password"),
        ],
    )
    .await;
    assert!(home.contains(&email), "{home}");
    let linked = identity_of(&email).await.unwrap();
    assert_eq!(linked["id"], old_id, "không tạo tài khoản mới");
    // Lần sau GitHub vào thẳng đúng tài khoản cũ.
    let c3 = browser();
    let home = sign_in_with(&c3, "/login", "github").await;
    assert!(home.contains(&email), "{home}");
    let same_email = kratos()
        .list_identities()
        .await
        .unwrap()
        .iter()
        .filter(|i| i["traits"]["email"] == email)
        .count();
    assert_eq!(same_email, 1);

    // Email chưa xác minh ở nhà cung cấp: không tạo tài khoản với email đó, hỏi email.
    let (unverified, _) = unique("unverified");
    oidc.next_user(
        "google",
        serde_json::json!({"sub": format!("g2-{stamp}"), "email": unverified, "email_verified": false}),
    );
    let c4 = browser();
    let page = sign_in_with(&c4, "/registration", "google").await;
    assert!(page.contains(r#"name="traits.email""#), "{page}");
    assert!(!page.contains(&unverified), "{page}");
    assert!(identity_of(&unverified).await.is_none());
}

/// Gửi yêu cầu tới một điểm nhận token; trả mã và thân JSON.
async fn token_request(endpoint: &str, form: &[(&str, &str)]) -> (u16, Value) {
    let body = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form.iter())
        .finish();
    let res = reqwest::Client::new()
        .post(endpoint)
        .header("content-type", "application/x-www-form-urlencoded")
        .header("user-agent", UA_LINUX_FIREFOX)
        .body(body)
        .send()
        .await
        .unwrap();
    (
        res.status().as_u16(),
        res.json().await.unwrap_or(Value::Null),
    )
}

/// Đăng nhập launcher và đổi mã qua điểm nhận token của V-Eco; trả refresh token.
async fn launcher_refresh_token(user: &reqwest::Client, launcher: &str) -> String {
    let a = authorize(user, launcher, "openid offline_access profile").await;
    let cb = a.callback.as_ref().expect("launcher về thẳng callback");
    let code = query(cb, "code").unwrap();
    let (status, tokens) = token_request(
        &format!("{BASE}/oauth2/token"),
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", APP_CALLBACK),
            ("client_id", launcher),
            ("code_verifier", &a.verifier),
        ],
    )
    .await;
    assert_eq!(status, 200, "{tokens}");
    tokens["refresh_token"].as_str().unwrap().to_owned()
}

async fn refresh_at(endpoint: &str, launcher: &str, token: &str) -> (u16, Value) {
    token_request(
        endpoint,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", token),
            ("client_id", launcher),
        ],
    )
    .await
}

/// Spec account-identity, "Refresh token bị dùng lại" và "Nhận biết refresh token bị dùng lại".
#[tokio::test]
async fn refresh_token_reuse_alert() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let launcher = LAUNCHER.get().unwrap().clone();
    let proxy = format!("{BASE}/oauth2/token");
    let hydra = format!("{HYDRA_PUBLIC}/oauth2/token");
    const ALERT: &str = "có dấu hiệu bị sao chép";

    // Tài liệu discovery trỏ token_endpoint về V-Eco.
    let discovery: Value = reqwest::get(format!("{HYDRA_PUBLIC}/.well-known/openid-configuration"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(discovery["token_endpoint"], proxy.as_str());

    let (email, password) = unique("reuse");
    let user = app_browser();
    register_in(&user, &email, &password, "Minh Trần").await;
    let subject = subject_of(&email).await;

    // Dùng lại token đã xoay vòng: A → B → C, rồi gửi lại A.
    let a = launcher_refresh_token(&user, &launcher).await;
    let (s, t) = refresh_at(&proxy, &launcher, &a).await;
    assert_eq!(s, 200, "{t}");
    let b = t["refresh_token"].as_str().unwrap().to_owned();
    let (s, t) = refresh_at(&proxy, &launcher, &b).await;
    assert_eq!(s, 200, "{t}");
    let c = t["refresh_token"].as_str().unwrap().to_owned();
    let (s, t) = refresh_at(&proxy, &launcher, &a).await;
    assert!(s >= 400, "token cũ phải bị từ chối: {s} {t}");
    let mail = wait_mail(&email, ALERT).await;
    assert!(
        mail.contains("refresh token") && mail.contains("/sessions"),
        "{mail}"
    );
    assert!(mail.contains("Linux") || mail.contains("Firefox"), "{mail}");
    assert!(!mail.contains(&a), "email không chứa token");
    // Hydra đã thu hồi cả chuỗi: token mới nhất cũng hết hiệu lực.
    let (s, _) = refresh_at(&proxy, &launcher, &c).await;
    assert!(s >= 400);
    let st = local_state();
    let notes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE subject = $1 AND category = 'security' AND link = '/sessions'",
    )
    .bind(subject)
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert_eq!(notes, 1);
    assert!(audit_actions(&subject.to_string())
        .await
        .contains(&"auth.refresh_token_reused".to_owned()));
    // Không lưu token gốc.
    let stored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM oauth_refresh_tokens WHERE token_hash = $1 OR token_hash = $2",
    )
    .bind(&a)
    .bind(feco_server::token_proxy::hash(&a))
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert_eq!(stored, 1, "chỉ có băm");

    // Gửi lại lần nữa: vẫn bị từ chối, không có email thứ hai.
    let (s, _) = refresh_at(&proxy, &launcher, &a).await;
    assert!(s >= 400);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(mail_count(&email, ALERT).await, 1);

    // Token bị dùng thẳng với Hydra (bỏ qua V-Eco) rồi chủ token gửi lên: vẫn cảnh báo.
    let d = launcher_refresh_token(&user, &launcher).await;
    let (s, t) = refresh_at(&hydra, &launcher, &d).await;
    assert_eq!(s, 200, "{t}");
    let (s, _) = refresh_at(&proxy, &launcher, &d).await;
    assert!(s >= 400);
    for _ in 0..20 {
        if mail_count(&email, ALERT).await == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    assert_eq!(mail_count(&email, ALERT).await, 2);

    // Gỡ quyền app không gây cảnh báo.
    let e = launcher_refresh_token(&user, &launcher).await;
    let (s, t) = refresh_at(&proxy, &launcher, &e).await;
    assert_eq!(s, 200, "{t}");
    let f = t["refresh_token"].as_str().unwrap().to_owned();
    feco_server::connected::revoke_app(&st, subject, &launcher)
        .await
        .unwrap();
    let (s, _) = refresh_at(&proxy, &launcher, &f).await;
    assert!(s >= 400);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(mail_count(&email, ALERT).await, 2);
}

/// Nạp `coins` V-Coin qua cổng ZaloPay giả (trang thanh toán, callback có chữ ký); trả id giao dịch.
async fn zp_topup(
    state: &AppState,
    user: &reqwest::Client,
    subject: uuid::Uuid,
    email: &str,
    coins: i64,
) -> uuid::Uuid {
    let t = feco_server::wallet::create_topup(state, subject, email, coins)
        .await
        .unwrap();
    let gateway_ref = start_payment(user, t.request, "zalopay:vietqr").await;
    zp_callback(&ZALOPAY.get().unwrap().pay(&gateway_ref, 38, None)).await;
    feco_server::payments::by_ref(state, &gateway_ref)
        .await
        .unwrap()
        .id
}

async fn notification_count(db: &feco_server::store::Db, subject: uuid::Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM notifications WHERE subject = $1")
        .bind(subject)
        .fetch_one(db)
        .await
        .unwrap()
}

async fn withdrawal_refund(db: &feco_server::store::Db, wd: uuid::Uuid) -> uuid::Uuid {
    sqlx::query_scalar("SELECT refund_id FROM wallet_withdrawals WHERE id = $1")
        .bind(wd)
        .fetch_one(db)
        .await
        .unwrap()
}

/// Thay đổi fcoin-payments-hardening: lịch sử thanh toán gồm lệnh nạp, hóa đơn điều chỉnh, lệnh hoàn
/// chưa rõ kết quả, lệnh rút và lệnh nạp không bị treo, mua app trọn vẹn, số V-Coin còn thiếu,
/// thống kê, ví bị khóa trên web, đối soát không dừng.
#[tokio::test]
async fn fcoin_payments_hardening_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::{admin::Role, payments, wallet};
    use time::OffsetDateTime;
    let state = local_state();
    let db = state.db.clone();
    let fake = ZALOPAY.get().unwrap().clone();
    wallet::set_rate(&state, "e2e", 1000, "Đặt lại tỷ giá cho kiểm thử")
        .await
        .unwrap();
    wallet::set_fees(&state, "e2e", wallet::Fees::default())
        .await
        .unwrap();

    let (email, password) = unique("hoan-ro");
    let user = app_browser();
    register_in(&user, &email, &password, "Minh Đối Chiếu").await;
    let subject = subject_of(&email).await;
    let (other_email, other_password) = unique("nguoi-khac");
    let other = app_browser();
    register_in(&other, &other_email, &other_password, "Người Khác").await;
    let (finance, finance_email) =
        admin_with_passkey(&state, "tai-chinh-hr", &[Role::Finance]).await;
    let (support, _) = admin_with_passkey(&state, "ho-tro-hr", &[Role::Support]).await;

    // Nạp 100 V-Coin qua ZaloPay.
    let topup_tx = zp_topup(&state, &user, subject, &email, 100).await;
    assert_eq!(balance_of(&db, subject).await, 100);
    let topup_code: String = sqlx::query_scalar(
        "SELECT w.code FROM wallet_topups w JOIN payment_requests r ON r.topup_id = w.id
         JOIN payment_transactions t ON t.request_id = r.id WHERE t.id = $1",
    )
    .bind(topup_tx)
    .fetch_one(&db)
    .await
    .unwrap();

    // Scenario "Đối chiếu: cổng đã hoàn": cổng nhận lệnh hoàn nhưng trả lỗi, lệnh giữ "đang xử lý".
    fake.refund_outage(Some(true));
    let wd = wallet::create_withdrawal(
        &state,
        subject,
        &email,
        20,
        wallet::Payout::Source(topup_tx),
        "",
    )
    .await
    .unwrap();
    wallet::approve_withdrawal(&state, wd, &finance_email)
        .await
        .unwrap();
    fake.refund_outage(None);
    assert_eq!(
        wallet::withdrawal(&db, wd).await.unwrap().status,
        "processing"
    );
    let refund = withdrawal_refund(&db, wd).await;
    let r = payments::refund(&state, refund).await.unwrap();
    assert_eq!(r.status, "processing");
    assert!(
        r.failure
            .as_deref()
            .unwrap_or("")
            .contains("chưa rõ kết quả"),
        "{r:?}"
    );
    // Worker không làm gì được: chưa có mã hoàn của cổng.
    payments::process_due(&state, OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert_eq!(
        payments::refund(&state, refund).await.unwrap().status,
        "processing"
    );

    // Scenario "Hỗ trợ không kết thúc được lệnh hoàn".
    let (status, _) = post(
        &support,
        &format!("/admin/refunds/{refund}/resolve"),
        &csrf_of(&get(&support, "/orders").await),
        &[("outcome", "refunded"), ("note", "ZP-REF-1")],
    )
    .await;
    assert_eq!(status, 403);
    assert_eq!(
        payments::refund(&state, refund).await.unwrap().status,
        "processing"
    );

    let page = get(&finance, "/admin/refunds").await;
    assert!(
        page.contains(&format!(r#"action="/admin/refunds/{refund}/resolve""#))
            && page.contains("chưa rõ kết quả"),
        "{page}"
    );
    let (status, page) = post(
        &finance,
        &format!("/admin/refunds/{refund}/resolve"),
        &csrf_of(&page),
        &[("outcome", "refunded"), ("note", "ZP-REF-1")],
    )
    .await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(
        payments::refund(&state, refund).await.unwrap().status,
        "succeeded"
    );
    assert_eq!(wallet::withdrawal(&db, wd).await.unwrap().status, "paid");
    // Mã hoàn của cổng được lưu; trùng với mã đã ghi ở lần chạy trước cũng không lỗi.
    let gateway_refund: Option<String> =
        sqlx::query_scalar("SELECT gateway_refund_id FROM refunds WHERE id = $1")
            .bind(refund)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(gateway_refund.as_deref(), Some("ZP-REF-1"));
    assert_eq!(balance_of(&db, subject).await, 80);
    assert!(audit_actions(&refund.to_string())
        .await
        .iter()
        .any(|a| a == "payment.refund_resolve"));
    // Scenario "Rút V-Coin về giao dịch nạp chưa có hóa đơn": không có hóa đơn điều chỉnh.
    let invoices: i64 =
        sqlx::query_scalar("SELECT count(*) FROM invoices WHERE transaction_id = $1")
            .bind(topup_tx)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(
        invoices, 0,
        "lệnh nạp không có hóa đơn gốc nên không có hóa đơn điều chỉnh"
    );

    // Scenario "Đối chiếu: cổng không hoàn".
    fake.refund_outage(Some(false));
    let wd2 = wallet::create_withdrawal(
        &state,
        subject,
        &email,
        20,
        wallet::Payout::Source(topup_tx),
        "",
    )
    .await
    .unwrap();
    wallet::approve_withdrawal(&state, wd2, &finance_email)
        .await
        .unwrap();
    fake.refund_outage(None);
    assert_eq!(balance_of(&db, subject).await, 60);
    let refund2 = withdrawal_refund(&db, wd2).await;
    let notes_before = notification_count(&db, subject).await;
    let r = payments::resolve_refund(
        &state,
        refund2,
        &finance_email,
        payments::Resolution::NotRefunded,
        "Trang cổng không có lệnh hoàn này",
    )
    .await
    .unwrap();
    assert_eq!(r.status, "failed");
    assert_eq!(wallet::withdrawal(&db, wd2).await.unwrap().status, "failed");
    assert_eq!(balance_of(&db, subject).await, 80, "20 V-Coin về lại ví");
    assert!(notification_count(&db, subject).await > notes_before);
    // Lệnh đã kết thúc thì không đối chiếu lại được.
    let again = payments::resolve_refund(
        &state,
        refund2,
        &finance_email,
        payments::Resolution::Refunded,
        "ZP-REF-2",
    )
    .await;
    assert!(matches!(
        again,
        Err(feco_server::orders::OrderError::Problem {
            code: "not_processing",
            ..
        })
    ));

    // Scenario "Lệnh nạp trong lịch sử thanh toán".
    let history = get(&user, "/payments").await;
    let row = Regex::new(&format!(
        r#"(?s)<tr class="payment topup"[^>]*data-code="{topup_code}".*?</tr>"#
    ))
    .unwrap()
    .find(&history)
    .unwrap_or_else(|| panic!("có dòng lệnh nạp: {history}"))
    .as_str()
    .to_owned();
    assert!(
        row.contains("Nạp V-Coin · 100 V-Coin")
            && row.contains("100.000 ₫")
            && row.contains(r#"data-status="succeeded""#)
            && row.contains(r#"href="/wallet""#),
        "{row}"
    );
    assert!(
        row.contains("20.000 ₫"),
        "kèm lệnh hoàn của lệnh rút: {row}"
    );
    assert!(!get(&other, "/payments").await.contains(&topup_code));

    // Scenario "Cổng chưa cấu hình": máy chủ không có cấu hình ZaloPay khi gửi lệnh hoàn.
    let wd3 = wallet::create_withdrawal(
        &state,
        subject,
        &email,
        20,
        wallet::Payout::Source(topup_tx),
        "",
    )
    .await
    .unwrap();
    let mut no_zalopay = local_state();
    no_zalopay.zalopay = None;
    wallet::approve_withdrawal(&no_zalopay, wd3, &finance_email)
        .await
        .unwrap();
    let w3 = wallet::withdrawal(&db, wd3).await.unwrap();
    assert_eq!(w3.status, "failed", "{w3:?}");
    assert_eq!(balance_of(&db, subject).await, 80);

    // Scenario "Lệnh rút đã duyệt nhưng chưa có lệnh hoàn": lỗi giữa lúc duyệt và lúc tạo lệnh hoàn.
    let zp_trans: String =
        sqlx::query_scalar("SELECT gateway_trans_id FROM payment_transactions WHERE id = $1")
            .bind(topup_tx)
            .fetch_one(&db)
            .await
            .unwrap();
    let refunded_before = fake.refunded(&zp_trans);
    let wd4 = wallet::create_withdrawal(
        &state,
        subject,
        &email,
        20,
        wallet::Payout::Source(topup_tx),
        "",
    )
    .await
    .unwrap();
    sqlx::query(
        "UPDATE wallet_withdrawals SET status = 'approved', approvals = ARRAY[$2::text], decided_at = now() - interval '2 minutes' WHERE id = $1",
    )
    .bind(wd4)
    .bind(&finance_email)
    .execute(&db)
    .await
    .unwrap();
    let report = payments::process_due(&state, OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert!(report.withdrawals_resumed >= 1, "{report:?}");
    payments::process_due(&state, OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert_eq!(wallet::withdrawal(&db, wd4).await.unwrap().status, "paid");
    assert_eq!(
        fake.refunded(&zp_trans) - refunded_before,
        20_000,
        "cổng nhận đúng một lệnh hoàn"
    );
    assert_eq!(balance_of(&db, subject).await, 60);

    // Scenario "Lệnh nạp quá hạn".
    let late = wallet::create_topup(&state, subject, &email, 50)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE wallet_topups SET created_at = now() - interval '31 minutes' WHERE id = $1",
    )
    .bind(late.topup)
    .execute(&db)
    .await
    .unwrap();
    let report = payments::process_due(&state, OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert!(report.topups_expired >= 1, "{report:?}");
    let late_status: String = sqlx::query_scalar("SELECT status FROM wallet_topups WHERE id = $1")
        .bind(late.topup)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(late_status, "cancelled");
    let page = get(&user, "/wallet").await;
    assert!(
        page.contains(&format!(
            r#"data-code="{}" data-status="cancelled""#,
            late.code
        )) || page.contains(&late.code),
        "{page}"
    );
    assert!(
        !page.contains(&format!("/payments/{}/pay", late.request)),
        "không còn liên kết trả tiền: {page}"
    );

    // Mua app: "Thiếu giá đã thấy", "Hai yêu cầu mua cùng lúc", "Số V-Coin còn thiếu".
    let (dev_email, dev_password) = unique("ban-app-hr");
    let dev_browser = app_browser();
    register_in(&dev_browser, &dev_email, &dev_password, "Lan Bán App").await;
    let dev = subject_of(&dev_email).await;
    let app = format!("so-tay-hr-{}", &subject.simple().to_string()[..8]);
    priced_app(&state, &app, "So Tay HR", 49, Some(dev)).await;
    let (buyer_email, buyer_password) = unique("mua-cung-luc");
    let buyer_browser = app_browser();
    register_in(
        &buyer_browser,
        &buyer_email,
        &buyer_password,
        "Mua Cùng Lúc",
    )
    .await;
    let buyer = subject_of(&buyer_email).await;
    topup_manual(&state, buyer, &buyer_email, 120).await;
    let token = launcher_token_for(&buyer_browser).await;
    let res = reqwest::Client::new()
        .post(format!("{BASE}/v1/wallet/purchases"))
        .bearer_auth(&token)
        .json(&serde_json::json!({"app_id": app}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 400);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["error"], "invalid_request", "{body}");
    assert_eq!(balance_of(&db, buyer).await, 120);
    let ((s1, b1), (s2, b2)) = tokio::join!(buy_api(&token, &app, 49), buy_api(&token, &app, 49));
    let mut statuses = [s1, s2];
    statuses.sort();
    assert_eq!(statuses, [201, 409], "{b1} {b2}");
    assert!(
        [&b1, &b2].iter().any(|b| b["error"] == "already_owned"),
        "{b1} {b2}"
    );
    assert_eq!(balance_of(&db, buyer).await, 71);
    let licenses: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM entitlements WHERE client_id = $1 AND subject = $2 AND kind = 'license' AND revoked_at IS NULL",
    )
    .bind(format!("client-{app}"))
    .bind(buyer)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(licenses, 1);

    let (poor_email, poor_password) = unique("thieu-coin");
    let poor_browser = app_browser();
    register_in(&poor_browser, &poor_email, &poor_password, "Thiếu Coin").await;
    let poor = subject_of(&poor_email).await;
    topup_manual(&state, poor, &poor_email, 10).await;
    let poor_token = launcher_token_for(&poor_browser).await;
    let (status, body) = buy_api(&poor_token, &app, 49).await;
    assert_eq!(status, 402, "{body}");
    assert_eq!(body["error"], "insufficient_funds", "{body}");
    assert_eq!(body["shortfall"], 39, "{body}");
    assert!(
        body["topup_url"]
            .as_str()
            .unwrap_or("")
            .ends_with("/wallet#topup"),
        "{body}"
    );
    let store = get(&poor_browser, &format!("/store/{app}")).await;
    assert_eq!(
        text_of(&store, "#shortfall strong"),
        "Còn thiếu 39 V-Coin",
        "{store}"
    );
    assert!(
        store.contains(r#"id="topup-link" href="/wallet#topup""#),
        "{store}"
    );
    // Người đã mua không thấy dòng còn thiếu.
    assert!(!get(&buyer_browser, &format!("/store/{app}"))
        .await
        .contains(r#"id="shortfall""#));

    // Scenario "Nhận V-Coin từ quản trị viên".
    let (g_email, g_password) = unique("duoc-cap");
    let g_browser = app_browser();
    register_in(&g_browser, &g_email, &g_password, "Được Cấp").await;
    let g = subject_of(&g_email).await;
    topup_manual(&state, g, &g_email, 100).await;
    let finance_subject = subject_of(&finance_email).await;
    let idem = uuid::Uuid::new_v4().to_string();
    let outcome = wallet::admin_transfer(
        &state,
        &wallet::TransferRequest {
            admin_subject: finance_subject,
            admin_email: &finance_email,
            recipient: g,
            recipient_email: &g_email,
            coins: 30,
            source: wallet::TransferSource::Platform,
            reason: "Thưởng thử nghiệm",
            idem: &idem,
        },
    )
    .await
    .unwrap();
    assert!(
        matches!(outcome, wallet::TransferOutcome::Posted(_)),
        "{outcome:?}"
    );
    let stats = get(&g_browser, "/wallet/stats").await;
    assert_eq!(text_of(&stats, "#month-income"), "130 V-Coin", "{stats}");
    let cats = Regex::new(
        r#"data-cat="(wallet\.cat\.[a-z_]+)"><span>[^<]*</span><strong>([^<]*)</strong>"#,
    )
    .unwrap()
    .captures_iter(&stats)
    .map(|c| (c[1].to_owned(), c[2].to_owned()))
    .collect::<Vec<_>>();
    assert!(
        cats.contains(&("wallet.cat.topup".into(), "100 V-Coin".into()))
            && cats.contains(&("wallet.cat.transfers".into(), "30 V-Coin".into())),
        "{cats:?}"
    );
    // Bộ lọc loại không có lựa chọn trùng; lọc "Chuyển" gồm cả V-Coin được cấp.
    let wallet_page = get(&g_browser, "/wallet").await;
    let options = Regex::new(r#"<option value="([a-z_]+)""#)
        .unwrap()
        .captures_iter(&wallet_page)
        .map(|c| c[1].to_owned())
        .collect::<Vec<_>>();
    assert!(
        options.iter().any(|o| o == "admin_transfer")
            && !options
                .iter()
                .any(|o| o == "admin_grant" || o == "withdrawal_paid"),
        "{options:?}"
    );
    let filtered = get(&g_browser, "/wallet?kind=admin_transfer").await;
    assert!(filtered.contains("30 V-Coin"), "{filtered}");

    // Scenario "Nạp khi ví bị khóa".
    wallet::set_frozen(&state, &finance_email, &g_email, true, "Kiểm tra giao dịch")
        .await
        .unwrap();
    let topups = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM wallet_topups WHERE subject = $1")
            .bind(g)
            .fetch_one(&db)
            .await
            .unwrap()
    };
    let topups_before = topups().await;
    let (status, page) = post(
        &g_browser,
        "/wallet/topup",
        &csrf_of(&wallet_page),
        &[("coins", "50")],
    )
    .await;
    assert_eq!(status, 423, "{page}");
    assert!(page.contains("đang bị khóa"), "{page}");
    assert_eq!(topups().await, topups_before);

    // Scenario "Cổng không trả lời một giao dịch".
    let broken = wallet::create_topup(&state, poor, &poor_email, 10)
        .await
        .unwrap();
    let broken_ref = start_payment(&poor_browser, broken.request, "zalopay:vietqr").await;
    fake.break_query(&broken_ref);
    let missing = wallet::create_topup(&state, poor, &poor_email, 20)
        .await
        .unwrap();
    let missing_ref = start_payment(&poor_browser, missing.request, "zalopay:vietqr").await;
    let _ = fake.pay(&missing_ref, 38, None); // cổng đã thu, webhook không tới
    let today = OffsetDateTime::now_utc()
        .to_offset(time::UtcOffset::from_hms(7, 0, 0).unwrap())
        .date();
    let mismatches = payments::reconcile(&state, today, OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert!(
        mismatches
            .iter()
            .any(|m| m.gateway_ref == broken_ref && m.kind == "query_failed"),
        "{mismatches:?}"
    );
    assert!(
        mismatches
            .iter()
            .any(|m| m.gateway_ref == missing_ref && m.kind == "missing_webhook"),
        "{mismatches:?}"
    );
    assert_eq!(
        balance_of(&db, poor).await,
        30,
        "giao dịch thiếu webhook vẫn được ghi nhận dù giao dịch trước lỗi"
    );
    let saved: Value =
        sqlx::query_scalar("SELECT mismatches FROM reconciliation_runs WHERE day = $1")
            .bind(today)
            .fetch_one(&db)
            .await
            .unwrap();
    assert!(saved.to_string().contains(&broken_ref), "{saved}");
    wait_mail(ADMIN_EMAIL, &format!("Đối soát ngày {today}")).await;

    assert!(wallet::check_ledger(&db).await.unwrap().ok());
}

/// Thay đổi hide-fcoin: scenario "Thanh trên cùng khi ẩn", "App có giá khi ẩn", "App đã mua khi
/// ẩn", "Dự án khi ẩn", "Bật lại". Máy chủ thứ hai chạy với V-Coin ẩn, dùng chung CSDL và Kratos
/// với máy chủ kiểm thử (cookie không phân biệt cổng nên phiên đăng nhập dùng được ở cả hai).
#[tokio::test]
async fn fcoin_hidden_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::{
        projects,
        roles::{self, PlatformRole},
        wallet,
    };
    let state = local_state();
    let db = state.db.clone();
    wallet::set_rate(&state, "e2e", 1000, "Đặt lại tỷ giá cho kiểm thử")
        .await
        .unwrap();
    wallet::set_fees(&state, "e2e", wallet::Fees::default())
        .await
        .unwrap();
    let mut hidden = local_state();
    hidden.fcoin_enabled = false;
    // Máy chủ thứ hai không có cổng thanh toán: app có giá hiện "Chưa mở bán".
    hidden.zalopay = None;
    hidden.vnpay = None;
    hidden.momo = None;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hidden_base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(
            listener,
            router(std::sync::Arc::new(hidden))
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });
    let at = |p: &str| format!("{hidden_base}{p}");

    let tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let paid = format!("an-gia-{tag}");
    let bought = format!("da-mua-{tag}");
    priced_app(&state, &paid, "Sổ Hẹn", 49, None).await;
    priced_app(&state, &bought, "Sổ Chi", 20, None).await;
    let (email, password) = unique("an-fcoin");
    let user = app_browser();
    register_in(&user, &email, &password, "Hà Ẩn Ví").await;
    let subject = subject_of(&email).await;
    topup_manual(&state, subject, &email, 20).await;
    wallet::purchase(&state, subject, &email, &bought, Some(20))
        .await
        .unwrap();

    // Thanh trên cùng khi ẩn: không có "Ví V-Coin"; /wallet trả 404.
    let home = get(&user, &at("/")).await;
    assert!(
        !home.contains("nav-wallet") && !home.contains("link-wallet"),
        "{home}"
    );
    assert!(!home.contains("fcoin-->"), "dấu đã được lọc");
    for path in ["/wallet", "/wallet/stats"] {
        let res = user.get(at(path)).send().await.unwrap();
        assert_eq!(res.status(), 404, "{path}");
    }
    // Bảng quản trị khi ẩn (hide-fcoin-admin): admin Tài chính không thấy mục Ví V-Coin và
    // /admin/wallet trả 404; máy chủ chính (V-Coin bật) vẫn có mục này.
    let (finance, _) =
        admin_with_passkey(&state, "an-tai-chinh", &[feco_server::admin::Role::Finance]).await;
    let admin_home = get(&finance, &at("/admin")).await;
    assert!(admin_home.contains(r#"id="admin-nav""#), "{admin_home}");
    assert!(!admin_home.contains("/admin/wallet"), "{admin_home}");
    for path in ["/admin/wallet", "/admin/wallet?q=NAP"] {
        let res = finance.get(at(path)).send().await.unwrap();
        assert_eq!(res.status(), 404, "{path}");
    }
    let res = finance
        .post(at("/admin/wallet/rate"))
        .form(&[("rate", "2000")])
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    let shown = get(&finance, "/admin").await;
    assert!(shown.contains(r#"href="/admin/wallet""#), "{shown}");

    let store = get(&user, &at("/store")).await;
    // Giá bằng ₫ (vnd-prices-and-device-licenses): bộ lọc giá vẫn hiện.
    assert!(store.contains(r#"name="price""#), "{store}");

    // App có giá khi ẩn: "Chưa mở bán", không giá, không nút Mua; mua qua API trả 404.
    let page = get(&user, &at(&format!("/store/{paid}"))).await;
    assert!(page.contains("not-for-sale-note"), "{page}");
    assert!(
        !page.contains("buy-form")
            && !page.contains(r#"id="pay-form""#)
            && !page.contains("49 V-Coin"),
        "{page}"
    );
    assert!(page.contains("49.000 ₫"), "giá bằng ₫ vẫn hiện: {page}");
    let res = user
        .post(at(&format!("/store/{paid}/buy")))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    let res = reqwest::Client::new()
        .post(at("/v1/wallet/purchases"))
        .json(&serde_json::json!({"app_id": paid, "expected_price": 49}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<Value>().await.unwrap()["error"], "fcoin_hidden");
    let catalog: Value = reqwest::get(at("/v1/catalog"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(catalog["fcoin"], false);

    // App đã mua khi ẩn: vẫn "Đã mua".
    let page = get(&user, &at(&format!("/store/{bought}"))).await;
    assert!(page.contains(r#"id="owned""#), "{page}");

    // Dự án khi ẩn: không có ký quỹ, số dư; có ghi chú; /fund trả 404.
    let by = roles::ChangedBy {
        subject: None,
        name: "e2e".into(),
    };
    let (lan, lan_email) = developer_user("an-nhan-viec", "Lan").await;
    let lan_subject = subject_of(&lan_email).await;
    projects::save_profile(
        &state,
        lan_subject,
        &lan_email,
        &format!("Lan Ẩn {tag}"),
        "App di động",
        "Flutter",
        true,
    )
    .await
    .unwrap();
    roles::set_role(
        &db,
        subject,
        &email,
        PlatformRole::BusinessCustomer,
        &[],
        &by,
        "Kiểm thử",
    )
    .await
    .unwrap();
    let id = projects::create(
        &state,
        subject,
        &email,
        lan_subject,
        "App ẩn ví",
        "Kiểm thử ẩn V-Coin",
        Some(300),
        Some(10),
    )
    .await
    .unwrap();
    projects::offer(&state, id, lan_subject, 300, 10, "")
        .await
        .unwrap();
    let offer: uuid::Uuid = sqlx::query_scalar(
        "SELECT id FROM project_offers WHERE project_id = $1 AND status = 'open'",
    )
    .bind(id)
    .fetch_one(&db)
    .await
    .unwrap();
    projects::accept_offer(&state, id, subject, offer)
        .await
        .unwrap();
    let _ = lan;
    let page = get(&user, &at(&format!("/projects/{id}"))).await;
    assert!(page.contains("fund-paused"), "{page}");
    assert!(
        !page.contains("fund-card")
            && !page.contains("project-escrow")
            && !page.contains("my-balance"),
        "{page}"
    );
    let res = user
        .post(at(&format!("/projects/{id}/fund")))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);

    // Bật lại: máy chủ kiểm thử chạy với FECO_FCOIN=true.
    let home = get(&user, "/account").await;
    assert!(home.contains("nav-wallet"), "{home}");
    let page = get(&user, &format!("/store/{paid}")).await;
    assert!(
        page.contains("buy-form") && !page.contains("not-for-sale"),
        "{page}"
    );
    let page = get(&user, &format!("/projects/{id}")).await;
    assert!(
        page.contains("fund-card") && !page.contains("fund-paused"),
        "{page}"
    );
    let catalog: Value = reqwest::get(format!("{BASE}/v1/catalog"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(catalog["fcoin"], true);
}

// ============ vnd-prices-and-device-licenses: giá bằng ₫, mua qua cổng, giấy phép theo máy ============

/// Xin giấy phép cài cho máy `device` (token của VietLauncher).
async fn license_api(token: &str, app: &str, device: &str, name: &str) -> (u16, Value) {
    let res = reqwest::Client::new()
        .post(format!("{BASE}/v1/licenses"))
        .bearer_auth(token)
        .json(&serde_json::json!({"app_id": app, "device": device, "device_name": name}))
        .send()
        .await
        .unwrap();
    (
        res.status().as_u16(),
        res.json().await.unwrap_or(Value::Null),
    )
}

/// App của máy `device` có giấy phép còn hiệu lực.
async fn licensed_apps(token: &str, device: &str) -> Vec<String> {
    let body: Value = reqwest::Client::new()
        .get(format!("{BASE}/v1/licenses?device={device}"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["apps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().to_owned())
        .collect()
}

/// Mã máy dùng trong kiểm thử.
const TEST_DEVICE: &str = "00000000000000000000000000e2e000";

/// Cấp giấy phép cài `app` cho máy kiểm thử.
async fn licensed(token: &str, app: &str) {
    let (status, body) = license_api(token, app, TEST_DEVICE, "Máy kiểm thử").await;
    assert_eq!(status, 201, "{body}");
}

/// Như `issue_launch_code`, kèm mã máy.
async fn launch_on(token: &str, client_id: &str, device: Option<&str>) -> (u16, Value) {
    let res = reqwest::Client::new()
        .post(format!("{BASE}/v1/launch-codes"))
        .bearer_auth(token)
        .json(&serde_json::json!({ "client_id": client_id, "device": device }))
        .send()
        .await
        .unwrap();
    (res.status().as_u16(), res.json().await.unwrap())
}

/// Bấm "Mua" trên trang app: trả id khoản phải thu của đơn mua app vừa tạo.
async fn pay_for_app(user: &reqwest::Client, app: &str, buyer: uuid::Uuid) -> uuid::Uuid {
    let page = get(user, &format!("/store/{app}")).await;
    assert!(page.contains(r#"id="pay-form""#), "{page}");
    let (status, pay) = post(user, &format!("/store/{app}/pay"), &csrf_of(&page), &[]).await;
    assert_eq!(status, 200, "{pay}");
    sqlx::query_scalar(
        "SELECT r.id FROM payment_requests r JOIN app_orders a ON a.id = r.app_order_id
         WHERE a.buyer = $1 AND a.app_id = $2 AND r.status = 'pending' ORDER BY a.created_at DESC LIMIT 1",
    )
    .bind(buyer)
    .bind(app)
    .fetch_one(&local_state().db)
    .await
    .unwrap()
}

/// Spec app-catalog "Giá app bằng ₫", "Mua app bằng ₫"; payments "Đơn mua app"; launcher "Cài
/// app cần đăng nhập", "Giấy phép theo máy".
#[tokio::test]
async fn vnd_purchase_and_device_licenses() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let state = local_state();
    let db = state.db.clone();
    let tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let (_, dev_email) = developer_user(&format!("ban-app-{tag}"), "Lan Studio").await;
    let dev = subject_of(&dev_email).await;
    let app = format!("so-hen-{tag}");
    let free = format!("mien-phi-{tag}");
    let name = format!("Sổ Hẹn {tag}");
    priced_app(&state, &app, &name, 49, Some(dev)).await;
    priced_app(&state, &free, &format!("Ghi Chú {tag}"), 0, None).await;
    // Client OAuth thật (Hydra) để cấp mã khởi chạy cho app.
    let client = create_app(&name, serde_json::json!({})).await;
    sqlx::query("UPDATE catalog_apps SET client_id = $2 WHERE id = $1")
        .bind(&app)
        .bind(&client)
        .execute(&db)
        .await
        .unwrap();
    state.catalog.clear();

    // Scenario "Giá app bằng ₫": danh sách và trang app hiện giá bằng ₫; khách thấy nút đăng nhập.
    let anon = get(&app_browser(), &format!("/store/{app}")).await;
    assert!(
        anon.contains("49.000 ₫") && anon.contains("Đăng nhập để mua"),
        "{anon}"
    );
    let list = get(&app_browser(), &format!("/store?q={tag}")).await;
    assert!(list.contains("49.000 ₫"), "{list}");
    let catalog: Value = reqwest::get(format!("{BASE}/v1/catalog?q={tag}"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let listed = catalog["apps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == app.as_str())
        .unwrap()
        .clone();
    assert_eq!(listed["price_vnd"], 49_000);
    assert!(catalog_ids(&format!("price=paid&q={tag}"))
        .await
        .contains(&app));
    assert!(catalog_ids(&format!("price=free&q={tag}"))
        .await
        .contains(&free));

    let (email, password) = unique("mua-vnd");
    let user = app_browser();
    register_in(&user, &email, &password, "Trần Mua").await;
    let buyer = subject_of(&email).await;
    let token = launcher_token_for(&user).await;
    let device_a = "0123456789abcdef0123456789abcdef";
    let device_b = "fedcba9876543210fedcba9876543210";

    // Scenario "Chưa trả xong thì chưa có app".
    let (status, body) = license_api(&token, &app, device_a, "Máy A").await;
    assert_eq!(
        (status, body["error"].as_str()),
        (402, Some("purchase_required")),
        "{body}"
    );
    let request = pay_for_app(&user, &app, buyer).await;
    let pay_page = get(&user, &format!("/payments/{request}/pay")).await;
    assert!(
        pay_page.contains(&format!("Mua app {name}")) && pay_page.contains("49.000 ₫"),
        "{pay_page}"
    );
    // Bấm Mua lần nữa khi chưa trả: dùng lại đơn đang chờ.
    assert_eq!(pay_for_app(&user, &app, buyer).await, request);
    let (status, _) = license_api(&token, &app, device_a, "Máy A").await;
    assert_eq!(status, 402);

    // Scenario "Mua qua cổng".
    let gateway_ref = start_payment(&user, request, "zalopay:vietqr").await;
    zp_callback(&ZALOPAY.get().unwrap().pay(&gateway_ref, 38, None)).await;
    let (code, status): (String, String) = sqlx::query_as(
        "SELECT code, status FROM app_orders WHERE buyer = $1 AND app_id = $2 AND status = 'paid'",
    )
    .bind(buyer)
    .bind(&app)
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(code.starts_with("MUA-") && status == "paid", "{code}");
    let (price_vnd, coin): (Option<i64>, i64) = sqlx::query_as(
        "SELECT price_vnd, price_coin FROM app_purchases WHERE app_id = $1 AND buyer = $2",
    )
    .bind(&app)
    .bind(buyer)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!((price_vnd, coin), (Some(49_000), 0));
    let source: String = sqlx::query_scalar(
        "SELECT source FROM entitlements WHERE client_id = $1 AND subject = $2 AND kind = 'license'",
    )
    .bind(&client)
    .bind(buyer)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(source, format!("vnd:{code}"));
    wait_mail(&email, &format!("Đã mua {name}")).await;
    let store = get(&user, &format!("/store/{app}")).await;
    assert!(
        store.contains(r#"id="owned""#) && !store.contains(r#"id="pay-form""#),
        "{store}"
    );
    let history = get(&user, "/payments").await;
    assert!(
        history.contains(&code) && history.contains(&format!("/store/{app}")),
        "{history}"
    );
    // Trang kết quả quay về trang app.
    let ret = get(&user, &format!("/payments/return?apptransid={gateway_ref}")).await;
    assert!(
        ret.contains("Về trang app") && ret.contains(&format!("/store/{app}")),
        "{ret}"
    );
    // Không mua lại được.
    let page = get(&user, &format!("/store/{app}")).await;
    let (_, again) = post(&user, &format!("/store/{app}/pay"), &csrf_of(&page), &[]).await;
    assert!(again.contains("Bạn đã mua app này."), "{again}");

    // Scenario "Giấy phép theo máy": cấp, ký đúng, chỉ máy đó mở được.
    let (status, lic) = license_api(&token, &app, device_a, "Máy A").await;
    assert_eq!(status, 201, "{lic}");
    let key: Value = reqwest::get(format!("{BASE}/v1/licenses/key"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(key["alg"], "Ed25519");
    assert_eq!(key["key"], lic["key"]);
    let payload = feco_server::licenses::verify(
        key["key"].as_str().unwrap(),
        lic["license"].as_str().unwrap(),
        lic["signature"].as_str().unwrap(),
    )
    .expect("chữ ký hợp lệ");
    assert_eq!(payload["app"], app.as_str());
    assert_eq!(payload["device"], device_a);
    assert_eq!(payload["sub"], buyer.to_string());
    // Giấy phép bị sửa (đổi máy) không còn hợp lệ.
    let forged = base64::Engine::encode(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD,
        payload.to_string().replace(device_a, device_b).as_bytes(),
    );
    assert!(feco_server::licenses::verify(
        key["key"].as_str().unwrap(),
        &forged,
        lic["signature"].as_str().unwrap()
    )
    .is_none());
    let (status, body) = launch_on(&token, &client, None).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (403, Some("license_required")),
        "{body}"
    );
    let (status, body) = launch_on(&token, &client, Some(device_b)).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (403, Some("license_required"))
    );
    let (status, body) = launch_on(&token, &client, Some(device_a)).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(licensed_apps(&token, device_a).await, vec![app.clone()]);
    assert!(licensed_apps(&token, device_b).await.is_empty());
    assert!(audit_actions(&client)
        .await
        .contains(&"launch_code.denied_no_license".to_owned()));
    // Mã máy sai định dạng.
    let (status, _) = license_api(&token, &app, "../../etc", "x").await;
    assert_eq!(status, 400);
    // App miễn phí: không cần mua, vẫn cần giấy phép theo máy.
    let (status, _) = license_api(&token, &free, device_b, "Máy B").await;
    assert_eq!(status, 201);
    // Không giới hạn số máy: máy thứ hai cũng được cấp.
    let (status, _) = license_api(&token, &app, device_b, "Máy B").await;
    assert_eq!(status, 201);

    // Scenario "Gỡ máy" trên trang Ứng dụng của tôi.
    let library = get(&user, "/library").await;
    assert!(
        library.contains("Máy A")
            && library.contains(&format!("/library/devices/{device_a}/revoke")),
        "{library}"
    );
    let (status, page) = post(
        &user,
        &format!("/library/devices/{device_a}/revoke"),
        &csrf_of(&library),
        &[],
    )
    .await;
    assert_eq!(status, 200);
    assert!(
        page.contains("Đã gỡ máy.") && !page.contains("Máy A"),
        "{page}"
    );
    assert!(licensed_apps(&token, device_a).await.is_empty());
    let (status, _) = launch_on(&token, &client, Some(device_a)).await;
    assert_eq!(status, 403);
    let (status, _) = launch_on(&token, &client, Some(device_b)).await;
    assert_eq!(status, 200, "máy B không bị ảnh hưởng");
    // Cài lại trên máy A: giấy phép mới.
    let (status, _) = license_api(&token, &app, device_a, "").await;
    assert_eq!(status, 201);
    let (status, _) = launch_on(&token, &client, Some(device_a)).await;
    assert_eq!(status, 200);

    // Scenario "Trả hai lần": người mua đã có app nhờ đơn khác thì khoản sau được hoàn.
    let (email2, password2) = unique("mua-hai-lan");
    let user2 = app_browser();
    register_in(&user2, &email2, &password2, "Lê Hai Lần").await;
    let buyer2 = subject_of(&email2).await;
    let request2 = pay_for_app(&user2, &app, buyer2).await;
    let ref2 = start_payment(&user2, request2, "zalopay:vietqr").await;
    // Trong lúc chờ cổng, người mua đã có app nhờ một đơn mua khác.
    let earlier = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO app_orders (id, code, app_id, buyer, email, price_vnd, seller, status, paid_at)
         VALUES ($1, $2, $3, $4, $5, 49000, $6, 'paid', now())",
    )
    .bind(earlier)
    .bind(format!("MUA-T{tag}"))
    .bind(&app)
    .bind(buyer2)
    .bind(&email2)
    .bind(dev)
    .execute(&db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO app_purchases (id, app_id, buyer, price_coin, price_vnd, seller, app_order_id) VALUES ($1, $2, $3, 0, 49000, $4, $5)",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(&app)
    .bind(buyer2)
    .bind(dev)
    .bind(earlier)
    .execute(&db)
    .await
    .unwrap();
    zp_callback(&ZALOPAY.get().unwrap().pay(&ref2, 38, None)).await;
    let tx = feco_server::payments::by_ref(&state, &ref2).await.unwrap();
    let refunds: i64 = sqlx::query_scalar("SELECT count(*) FROM refunds WHERE transaction_id = $1")
        .bind(tx.id)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(refunds, 1, "khoản trả thừa được hoàn");

    // --- Rà soát bảo mật thanh toán (12/12/2026).
    // Hoàn khoản trả thừa không thu lại app người mua đã có nhờ đơn khác.
    finish_refunds(&state, &[tx.id]).await;
    assert!(feco_server::apps_buy::owns(&state, buyer2, &app)
        .await
        .unwrap());

    // Hoàn đủ tiền đơn mua app: thu lại app, giấy phép cài theo máy và quyền `license`.
    let paid_tx = feco_server::payments::by_ref(&state, &gateway_ref)
        .await
        .unwrap();
    feco_server::payments::request_refund(
        &state,
        paid_tx.id,
        49_000,
        "Khách khiếu nại",
        feco_server::payments::Requester::Admin(format!("tai-chinh-{tag}")),
        None,
    )
    .await
    .unwrap();
    finish_refunds(&state, &[paid_tx.id]).await;
    assert!(!feco_server::apps_buy::owns(&state, buyer, &app)
        .await
        .unwrap());
    let order_status: String = sqlx::query_scalar("SELECT status FROM app_orders WHERE code = $1")
        .bind(&code)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(order_status, "refunded");
    let (status, body) = license_api(&token, &app, device_a, "Máy A").await;
    assert_eq!(
        (status, body["error"].as_str()),
        (402, Some("purchase_required")),
        "{body}"
    );
    assert!(licensed_apps(&token, device_a)
        .await
        .iter()
        .all(|a| a != &app));
    let entitled: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM entitlements WHERE client_id = $1 AND subject = $2
           AND kind = 'license' AND revoked_at IS NULL)",
    )
    .bind(&client)
    .bind(buyer)
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!entitled, "quyền license bị thu hồi");
    let (status, _) = launch_on(&token, &client, Some(device_a)).await;
    assert_ne!(status, 200, "không mở được app đã hoàn tiền");

    // Đơn chờ theo giá cũ không trả được sau khi nhà phát triển đổi giá.
    let (email3, password3) = unique("mua-gia-cu");
    let user3 = app_browser();
    register_in(&user3, &email3, &password3, "Phạm Giá Cũ").await;
    let buyer3 = subject_of(&email3).await;
    let request3 = pay_for_app(&user3, &app, buyer3).await;
    let pay_page = get(&user3, &format!("/payments/{request3}/pay")).await;
    sqlx::query("UPDATE catalog_apps SET price_vnd = 59000 WHERE id = $1")
        .bind(&app)
        .execute(&db)
        .await
        .unwrap();
    let (status, body) = post(
        &user3,
        &format!("/payments/{request3}/pay"),
        &csrf_of(&pay_page),
        &[("method", "zalopay:vietqr")],
    )
    .await;
    assert_eq!(status, 410, "{body}");
    assert!(
        body.contains("Giá hoặc trạng thái của app đã thay đổi"),
        "{body}"
    );
    let (order3, req3): (String, String) = sqlx::query_as(
        "SELECT a.status, r.status FROM payment_requests r JOIN app_orders a ON a.id = r.app_order_id WHERE r.id = $1",
    )
    .bind(request3)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!((order3.as_str(), req3.as_str()), ("cancelled", "cancelled"));
    sqlx::query("UPDATE catalog_apps SET price_vnd = 49000 WHERE id = $1")
        .bind(&app)
        .execute(&db)
        .await
        .unwrap();

    // Cổng đã thu nhưng lần ghi nhận dừng giữa chừng (MoMo không gửi lại IPN): worker làm nốt.
    let request4 = pay_for_app(&user3, &app, buyer3).await;
    let ref4 = start_payment(&user3, request4, "zalopay:vietqr").await;
    sqlx::query(
        "UPDATE payment_transactions SET status = 'succeeded', gateway_trans_id = 'e2e-gd',
             settled_at = now() - interval '5 minutes' WHERE gateway_ref = $1",
    )
    .bind(&ref4)
    .execute(&db)
    .await
    .unwrap();
    assert!(!feco_server::apps_buy::owns(&state, buyer3, &app)
        .await
        .unwrap());
    let report = feco_server::payments::process_due(&state, time::OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert!(report.repaired >= 1, "{report:?}");
    assert!(feco_server::apps_buy::owns(&state, buyer3, &app)
        .await
        .unwrap());
}

/// Chạy worker thanh toán tới khi lệnh hoàn của các giao dịch `transactions` không còn "Đang hoàn".
async fn finish_refunds(state: &AppState, transactions: &[uuid::Uuid]) {
    for _ in 0..20 {
        feco_server::payments::process_due(state, time::OffsetDateTime::now_utc())
            .await
            .unwrap();
        let processing: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM refunds WHERE status = 'processing' AND transaction_id = ANY($1)",
        )
        .bind(transactions)
        .fetch_one(&state.db)
        .await
        .unwrap();
        if processing == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    panic!("lệnh hoàn vẫn đang xử lý");
}

// ---------- AI tự host (spec local-ai, "API AI của máy chủ") ----------

/// Yêu cầu máy suy luận giả nhận được: header Authorization và nội dung.
type Seen = std::sync::Arc<std::sync::Mutex<Vec<(Option<String>, Value)>>>;

/// Máy suy luận giả dạng OpenAI: ghi lại yêu cầu và khóa nhận được; `fail` làm nó trả 503.
#[derive(Clone, Default)]
struct FakeInference {
    seen: Seen,
    fail: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

async fn fake_inference() -> (String, FakeInference) {
    use axum::{http::HeaderMap, response::IntoResponse};
    let fake = FakeInference::default();
    let f = fake.clone();
    let app = axum::Router::new().route(
        "/v1/chat/completions",
        axum::routing::post(move |headers: HeaderMap, body: axum::Json<Value>| {
            let f = f.clone();
            async move {
                let auth = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned);
                f.seen.lock().unwrap().push((auth, body.0.clone()));
                if f.fail.load(std::sync::atomic::Ordering::SeqCst) {
                    return (axum::http::StatusCode::SERVICE_UNAVAILABLE, "busy").into_response();
                }
                if body.0["stream"] == true {
                    let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"Xin \"}}]}\n\n\
                               data: {\"choices\":[{\"delta\":{\"content\":\"chào\"}}]}\n\n\
                               data: {\"choices\":[],\"usage\":{\"prompt_tokens\":7,\"completion_tokens\":2}}\n\n\
                               data: [DONE]\n\n";
                    return ([("content-type", "text/event-stream")], sse).into_response();
                }
                axum::Json(serde_json::json!({
                    "object": "chat.completion",
                    "model": "qwen-file.gguf",
                    "choices": [{"index": 0, "finish_reason": "stop",
                                 "message": {"role": "assistant", "content": "Hà Nội."}}],
                    "usage": {"prompt_tokens": 25, "completion_tokens": 4},
                }))
                .into_response()
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, fake)
}

async fn create_app_with_scope(name: &str, scope: &str, declared: Value) -> String {
    let body = serde_json::json!({
        "client_name": name,
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "scope": scope,
        "redirect_uris": [APP_CALLBACK],
        "token_endpoint_auth_method": "none",
        "subject_type": "pairwise",
        "policy_uri": "https://app.example/privacy",
        "metadata": {"developer": "Acme", "scopes": declared},
    });
    let res: Value = reqwest::Client::new()
        .post(format!("{HYDRA_ADMIN}/admin/clients"))
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    res["client_id"].as_str().expect("client_id").to_owned()
}

async fn ai_chat(base: &str, token: &str, body: Value) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("{base}/v1/ai/chat/completions"))
        .bearer_auth(token)
        .json(&body)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn local_ai_api_end_to_end() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (upstream, fake) = fake_inference().await;
    let mut vars = SERVER_VARS.get().cloned().unwrap();
    vars.insert("FECO_AI_UPSTREAM".into(), upstream);
    vars.insert("FECO_AI_UPSTREAM_KEY".into(), "khoa-may-suy-luan".into());
    vars.insert("FECO_AI_MAX_TOKENS".into(), "256".into());
    // Quản trị viên trong test chỉ có mật khẩu (như dev_admin_without_passkey).
    vars.insert("FECO_ADMIN_PASSKEY_OPTIONAL".into(), "true".into());
    let state =
        std::sync::Arc::new(AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap());
    let ai_state = state.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ai_base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(
            listener,
            router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap()
    });

    let (email, password) = unique("ai");
    let user = app_browser();
    register_in(&user, &email, &password, "Người dùng AI").await;
    let ai_app = create_app_with_scope(
        "AiApp",
        "openid offline_access profile ai",
        serde_json::json!({
            "profile": {"required": true},
            "ai": {"required": true, "purpose_vi": "Tóm tắt ghi chú", "purpose_en": "Summarise notes"},
        }),
    )
    .await;
    let plain_app = create_app_with_scope(
        "PlainApp",
        "openid offline_access profile",
        serde_json::json!({"profile": {"required": true}}),
    )
    .await;

    // Màn hình đồng ý hiện scope `ai` kèm mô tả và mục đích.
    let a = authorize(&user, &ai_app, "openid profile ai").await;
    let page = a.consent_page.clone().expect("màn hình đồng ý");
    assert!(page.contains("Dùng AI của V-Eco"), "{page}");
    assert!(page.contains("Tóm tắt ghi chú"), "{page}");
    let a = answer_consent(&user, a, "accept", &[]).await;
    let ai_token = exchange(&ai_app, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let a = authorize(&user, &plain_app, "openid profile").await;
    let a = answer_consent(&user, a, "accept", &[]).await;
    let plain_token = exchange(&plain_app, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let hi = serde_json::json!({"model": "gpt-4o", "messages": [{"role": "user", "content": "Thủ đô?"}],
                                "max_tokens": 100000});

    // Scenario "Thiếu scope".
    let res = ai_chat(&ai_base, &plain_token, hi.clone()).await;
    assert_eq!(res.status(), 403);
    assert_eq!(
        res.json::<Value>().await.unwrap()["error"],
        "insufficient_scope"
    );
    let res = ai_chat(&ai_base, "token-sai", hi.clone()).await;
    assert_eq!(res.status(), 401);

    // Danh sách mô hình.
    let models: Value = reqwest::Client::new()
        .get(format!("{ai_base}/v1/ai/models"))
        .bearer_auth(&ai_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(models["data"][0]["id"], "muse-glimmer-30b");

    // Scenario "App web hoặc di động": trả lời từ máy suy luận tự host.
    let res = ai_chat(&ai_base, &ai_token, hi.clone()).await;
    assert_eq!(res.status(), 200);
    let answer: Value = res.json().await.unwrap();
    assert_eq!(answer["choices"][0]["message"]["content"], "Hà Nội.");
    assert_eq!(answer["model"], "muse-glimmer-30b");
    {
        let seen = fake.seen.lock().unwrap();
        let (auth, body) = seen.last().unwrap();
        assert_eq!(auth.as_deref(), Some("Bearer khoa-may-suy-luan"));
        assert_eq!(
            body["model"], "muse-glimmer-30b",
            "app không chọn được mô hình khác"
        );
        assert_eq!(body["max_tokens"], 256, "trần FECO_AI_MAX_TOKENS");
        assert!(
            !body.to_string().contains(&ai_token),
            "token của app không đi tới máy suy luận"
        );
    }

    // Stream: chuyển nguyên SSE, máy chủ xin gói usage.
    let mut streamed = hi.clone();
    streamed["stream"] = Value::Bool(true);
    let res = ai_chat(&ai_base, &ai_token, streamed).await;
    assert_eq!(res.status(), 200);
    assert_eq!(res.headers()["content-type"], "text/event-stream");
    let text = res.text().await.unwrap();
    assert!(text.contains("chào") && text.contains("[DONE]"), "{text}");
    assert_eq!(
        fake.seen.lock().unwrap().last().unwrap().1["stream_options"]["include_usage"],
        true
    );

    // Số lượt: chỉ số token, không có nội dung.
    let db = local_state().db;
    let mut rows: Vec<(i64, i64)> = Vec::new();
    for _ in 0..40 {
        rows = sqlx::query_as(
            "SELECT prompt_tokens, completion_tokens FROM ai_usage WHERE client_id = $1 ORDER BY id",
        )
        .bind(&ai_app)
        .fetch_all(&db)
        .await
        .unwrap();
        if rows.len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(rows, [(25, 4), (7, 2)]);
    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::TEXT FROM information_schema.columns WHERE table_name = 'ai_usage'",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert!(
        columns.iter().all(|c| !c.contains("content")
            && !c.contains("message")
            && !c.contains("prompt_text")),
        "{columns:?}"
    );

    // Scenario "Máy suy luận bận": 503 ai_busy có Retry-After, không chuyển đi nơi khác.
    fake.fail.store(true, std::sync::atomic::Ordering::SeqCst);
    let res = ai_chat(&ai_base, &ai_token, hi.clone()).await;
    assert_eq!(res.status(), 503);
    assert!(res.headers().contains_key("retry-after"));
    assert_eq!(res.json::<Value>().await.unwrap()["error"], "ai_busy");
    fake.fail.store(false, std::sync::atomic::Ordering::SeqCst);

    // Nơi chạy AI theo tài khoản (thay đổi ai-cloud-or-local): mặc định đám mây.
    let pref = |token: String| {
        let url = format!("{ai_base}/v1/ai/preference");
        async move {
            reqwest::Client::new()
                .get(url)
                .bearer_auth(token)
                .send()
                .await
                .unwrap()
        }
    };
    let res = pref(ai_token.clone()).await;
    assert_eq!(res.status(), 200);
    let v: Value = res.json().await.unwrap();
    assert_eq!(
        (v["mode"].as_str(), v["model"].as_str()),
        (Some("cloud"), Some("muse-glimmer-30b"))
    );
    assert_eq!(
        pref(plain_token.clone()).await.status(),
        403,
        "cần scope ai"
    );
    // App con không đổi được lựa chọn của tài khoản (chỉ VietLauncher và trang web).
    let res = reqwest::Client::new()
        .put(format!("{ai_base}/v1/ai/preference"))
        .bearer_auth(&ai_token)
        .json(&serde_json::json!({"mode": "local"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 403);
    // Trang /account/ai: chọn "Trên máy này"; máy chủ không trả lời thay (409 ai_local_only).
    let page = user
        .get(format!("{ai_base}/account/ai"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(page.contains(r#"value="cloud" checked"#), "{page}");
    let res = user
        .post(format!("{ai_base}/account/ai"))
        .form(&[("feco_csrf", csrf_of(&page).as_str()), ("mode", "local")])
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert!(res
        .text()
        .await
        .unwrap()
        .contains(r#"value="local" checked"#));
    assert_eq!(
        pref(ai_token.clone()).await.json::<Value>().await.unwrap()["mode"],
        "local"
    );
    let before = fake.seen.lock().unwrap().len();
    let res = ai_chat(&ai_base, &ai_token, hi.clone()).await;
    assert_eq!(res.status(), 409);
    assert_eq!(res.json::<Value>().await.unwrap()["error"], "ai_local_only");
    assert_eq!(
        fake.seen.lock().unwrap().len(),
        before,
        "không gửi tới máy suy luận"
    );

    // Thay đổi hide-local-ai-and-binhai: máy chủ thứ hai với FECO_LOCAL_AI=false. Tài khoản đã
    // chọn "Trên máy này" vẫn dùng AI đám mây; trang /account/ai và liên kết tới nó biến mất;
    // VietLauncher không chọn được AI trên máy; lựa chọn đã lưu giữ nguyên.
    let mut hidden_vars = vars.clone();
    hidden_vars.insert("FECO_LOCAL_AI".into(), "false".into());
    let hidden_state = AppState::from_config(&Config::from_vars(&hidden_vars).unwrap()).unwrap();
    assert!(!hidden_state.local_ai_enabled);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hidden_base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(
            listener,
            router(std::sync::Arc::new(hidden_state))
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap()
    });
    let res = reqwest::Client::new()
        .get(format!("{hidden_base}/v1/ai/preference"))
        .bearer_auth(&ai_token)
        .send()
        .await
        .unwrap();
    assert_eq!(res.json::<Value>().await.unwrap()["mode"], "cloud");
    assert_eq!(
        ai_chat(&hidden_base, &ai_token, hi.clone()).await.status(),
        200,
        "trả lời bằng AI đám mây, không 409 ai_local_only"
    );
    let res = user
        .get(format!("{hidden_base}/account/ai"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    let home = get(&user, &format!("{hidden_base}/account")).await;
    assert!(home.contains("/account/export"), "{home}");
    assert!(
        !home.contains("/account/ai") && !home.contains("localai-->"),
        "{home}"
    );
    let launcher = LAUNCHER.get().unwrap().clone();
    let a = authorize(&user, &launcher, "openid offline_access profile").await;
    let launcher_token = exchange(&launcher, &a).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let res = reqwest::Client::new()
        .put(format!("{hidden_base}/v1/ai/preference"))
        .bearer_auth(&launcher_token)
        .json(&serde_json::json!({"mode": "local"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(
        res.json::<Value>().await.unwrap()["error"],
        "local_ai_hidden"
    );
    let catalog: Value = reqwest::Client::new()
        .get(format!("{hidden_base}/v1/catalog"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(catalog["local_ai"], false);
    assert!(catalog["hidden_apps"]
        .as_array()
        .unwrap()
        .contains(&Value::from("veco-local-ai-*")));
    // Máy chủ chính (Local AI bật): lựa chọn đã lưu vẫn là "local", trang tài khoản có liên kết.
    assert_eq!(
        pref(ai_token.clone()).await.json::<Value>().await.unwrap()["mode"],
        "local"
    );
    assert!(get(&user, &format!("{ai_base}/account"))
        .await
        .contains("/account/ai"));
    let page = user
        .get(format!("{ai_base}/account/ai"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let res = user
        .post(format!("{ai_base}/account/ai"))
        .form(&[("feco_csrf", csrf_of(&page).as_str()), ("mode", "cloud")])
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(ai_chat(&ai_base, &ai_token, hi.clone()).await.status(), 200);

    // Trang quản trị /admin/ai: chỉ Quản trị hệ thống; số lượt theo app; tắt rồi bật lại AI.
    let (support_email, support_pw) = unique("ai-ho-tro");
    let support = app_browser();
    register_in(&support, &support_email, &support_pw, "Hỗ trợ").await;
    verify_email(&support, &support_email).await;
    feco_server::admin::set_member(
        &local_state(),
        "khoi-tao",
        &support_email,
        &[feco_server::admin::Role::Support],
    )
    .await
    .unwrap();
    let res = support
        .get(format!("{ai_base}/admin/ai"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 403);
    let (admin_email, admin_pw) = unique("ai-qtv");
    let admin = app_browser();
    register_in(&admin, &admin_email, &admin_pw, "Quản trị AI").await;
    verify_email(&admin, &admin_email).await;
    feco_server::admin::set_member(
        &local_state(),
        "khoi-tao",
        &admin_email,
        &[feco_server::admin::Role::Sysadmin],
    )
    .await
    .unwrap();
    let page = admin
        .get(format!("{ai_base}/admin/ai"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(page.contains(r#"data-enabled="true""#), "{page}");
    assert!(
        page.contains(&format!(r#"data-client="{ai_app}""#)),
        "{page}"
    );
    assert!(
        !page.contains("khoa-may-suy-luan"),
        "không hiện khóa máy suy luận"
    );
    assert!(
        page.contains(r#"href="/admin/ai""#),
        "mục AI trong điều hướng"
    );
    let csrf = csrf_of(&page);
    let res = admin
        .post(format!("{ai_base}/admin/ai/off"))
        .form(&[("feco_csrf", csrf.as_str())])
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert!(res
        .text()
        .await
        .unwrap()
        .contains(r#"data-enabled="false""#));
    let res = ai_chat(&ai_base, &ai_token, hi.clone()).await;
    assert_eq!(res.status(), 503, "AI tắt thì trả ai_busy");
    let page = admin
        .get(format!("{ai_base}/admin/ai"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let res = admin
        .post(format!("{ai_base}/admin/ai/on"))
        .form(&[("feco_csrf", csrf_of(&page).as_str())])
        .send()
        .await
        .unwrap();
    assert!(res.text().await.unwrap().contains(r#"data-enabled="true""#));
    assert_eq!(ai_chat(&ai_base, &ai_token, hi.clone()).await.status(), 200);
    let logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action IN ('ai.disabled', 'ai.enabled') AND actor_id = $1",
    )
    .bind(&admin_email)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(logged, 2, "bật, tắt AI có trong nhật ký kiểm toán");
    ai_state.ai.forget_switch();

    // Máy chủ chưa cấu hình máy suy luận: ai_busy.
    let res = ai_chat(BASE, &ai_token, hi).await;
    assert_eq!(res.status(), 503);
    assert_eq!(res.json::<Value>().await.unwrap()["error"], "ai_busy");
}

/// Thay đổi blob-storage-for-distribution, task 2.3: bảng quản trị hàng đợi ký. Chỉ Quản trị hệ
/// thống vào được; hủy yêu cầu đang chờ ghi nhật ký kiểm toán; yêu cầu không còn chờ thì không
/// hủy được.
#[tokio::test]
async fn admin_cancels_signing_request() {
    if !e2e_ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    use feco_server::admin::Role;
    let state = local_state();
    let (finance, _) = admin_with_passkey(&state, "tai-chinh-ky", &[Role::Finance]).await;
    let (sysadmin, sysadmin_email) =
        admin_with_passkey(&state, "he-thong-ky", &[Role::Sysadmin]).await;

    // Yêu cầu chờ tới một giờ sau, để bộ xử lý của máy chủ không lấy trước khi bấm hủy.
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO tuf_jobs (kind, payload, requested_by, next_attempt_at)
         VALUES ('maintain', '{}', 'test', now() + interval '1 hour') RETURNING id",
    )
    .fetch_one(&state.db)
    .await
    .unwrap();

    let home = get(&finance, "/admin").await;
    assert!(
        !home.contains("/admin/tuf-jobs"),
        "Tài chính không thấy hàng đợi ký"
    );
    let status = finance
        .get(format!("{BASE}/admin/tuf-jobs"))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(status, 403);

    let home = get(&sysadmin, "/admin").await;
    assert!(home.contains("/admin/tuf-jobs"), "{home}");
    let page = get(&sysadmin, "/admin/tuf-jobs").await;
    assert!(page.contains("Hàng đợi ký"), "{page}");
    assert!(
        page.contains(&format!(r#"data-id="{id}" data-status="queued""#)),
        "{page}"
    );
    let path = format!("/admin/tuf-jobs/{id}/cancel");
    assert!(page.contains(&path), "{page}");

    let (status, body) = post(&sysadmin, &path, &csrf_of(&page), &[]).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("Đã hủy yêu cầu ký"), "{body}");
    assert!(
        body.contains(&format!(r#"data-id="{id}" data-status="cancelled""#)),
        "{body}"
    );
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'admin.tuf_job_cancel' AND actor_id = $1",
    )
    .bind(&sysadmin_email)
    .fetch_one(&state.db)
    .await
    .unwrap();
    assert_eq!(audited, 1);

    // Bấm lại: yêu cầu không còn chờ.
    let (status, body) = post(&sysadmin, &path, &csrf_of(&page), &[]).await;
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("không còn chờ"), "{body}");
}
