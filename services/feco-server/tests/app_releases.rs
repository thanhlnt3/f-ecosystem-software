//! Thêm app và phát hành phiên bản từ bảng quản trị (thay đổi admin-app-releases).
//!
//! Cần PostgreSQL thật; chỉ chạy khi đặt `FECO_E2E=1`. GitHub API, Kratos (phiên quản trị) và Hydra
//! được thay bằng một máy chủ giả trên loopback. Mỗi test tạo lại CSDL `feco_app_releases_*` và kho
//! TUF riêng, và chạy lần lượt.

use std::{
    collections::{BTreeMap, HashMap},
    io::Write,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use axum::{
    body::Body,
    extract::State,
    http::{header, Request, StatusCode as S},
    response::{IntoResponse, Response},
    Router,
};
use feco_config::Config;
use feco_server::{
    app_releases::{self as releases, NewApp, VersionView},
    codesign::fixtures,
    router, store, tuf_queue, AppState,
};
use feco_tuf::{keys, Expiry, InitKeys, Repo};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
const ADMIN: &str = "00000000-0000-4000-8000-0000000000aa";
/// Token CSRF của biểu mẫu trong test.
const CSRF: &str = "00000000000000000000000000000000000000000000000000000000000000aa";
const APP: &str = "vietmeet";
const REPO: &str = "https://github.com/acme/vietmeet";

fn ready() -> bool {
    if std::env::var("FECO_E2E").is_err() {
        eprintln!("bỏ qua: đặt FECO_E2E=1 và chạy PostgreSQL để kiểm phát hành app");
        return false;
    }
    true
}

// ---------- GitHub, Kratos và Hydra giả ----------

#[derive(Default)]
struct Fake {
    base: String,
    releases: Vec<Value>,
    files: HashMap<String, Vec<u8>>,
    source: Vec<u8>,
    clients: usize,
    downloads: usize,
    /// Token bắt buộc (repo riêng tư).
    token: Option<String>,
}

type Shared = Arc<Mutex<Fake>>;

async fn fake(State(f): State<Shared>, req: Request<Body>) -> Response {
    let path = req.uri().path().to_owned();
    let auth = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let mut f = f.lock().unwrap();
    if path == "/sessions/whoami" {
        return axum::Json(json!({"active": true, "identity": {"id": ADMIN, "traits": {
            "email": "admin@f-eco.test", "name": "Quản trị"}}}))
        .into_response();
    }
    if path == "/admin/clients" {
        f.clients += 1;
        return axum::Json(json!({"client_id": format!("client-{}", f.clients)})).into_response();
    }
    if path.starts_with("/admin/clients/") {
        f.clients -= 1;
        return S::NO_CONTENT.into_response();
    }
    if f.token
        .as_ref()
        .is_some_and(|t| auth != format!("Bearer {t}"))
    {
        return S::NOT_FOUND.into_response();
    }
    if let Some(name) = path.strip_prefix("/files/") {
        f.downloads += 1;
        return match f.files.get(name) {
            Some(b) => b.clone().into_response(),
            None => S::NOT_FOUND.into_response(),
        };
    }
    match path.strip_prefix("/repos/acme/vietmeet/") {
        Some("releases") => axum::Json(Value::Array(f.releases.clone())).into_response(),
        Some(p) if p.starts_with("commits/") => {
            axum::Json(json!({"sha": "a".repeat(40)})).into_response()
        }
        Some(p) if p.starts_with("zipball/") => f.source.clone().into_response(),
        _ => S::NOT_FOUND.into_response(),
    }
}

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

fn zip_of(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut z = zip::ZipWriter::new(&mut buf);
    for (name, bytes) in files {
        z.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(bytes).unwrap();
    }
    z.finish().unwrap();
    buf.into_inner()
}

fn package(platform: &str, text: &str) -> Vec<u8> {
    let note = ("VietMeet/note.txt", text.as_bytes().to_vec());
    match platform {
        "windows-x64" => zip_of(&[("VietMeet/VietMeet.exe", fixtures::pe(false)), note]),
        "macos-arm64" => zip_of(&[
            (
                "VietMeet.app/Contents/MacOS/VietMeet",
                fixtures::macho(Some(4096)),
            ),
            note,
        ]),
        _ => zip_of(&[
            ("VietMeet/vietmeet", fixtures::elf(0x3e)),
            ("VietMeet/libav.so.1", fixtures::elf(0x3e)),
            note,
        ]),
    }
}

/// Thêm (hoặc thay) release `tag` với các tệp `(tên, nội dung)`.
fn release(f: &Shared, tag: &str, files: &[(String, Vec<u8>)]) {
    let mut f = f.lock().unwrap();
    let base = f.base.clone();
    let assets: Vec<Value> = files
        .iter()
        .map(|(name, bytes)| {
            f.files.insert(name.clone(), bytes.clone());
            let sha: String = Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            json!({"name": name, "url": format!("{base}/files/{name}"), "size": bytes.len(),
                   "digest": format!("sha256:{sha}")})
        })
        .collect();
    f.releases.retain(|r| r["tag_name"] != tag);
    f.releases.insert(
        0,
        json!({"tag_name": tag, "draft": false, "body": "## Mới\n- **Họp nhóm**",
               "published_at": "2026-12-28T08:00:00Z", "assets": assets}),
    );
}

fn files_for(version: &str, platforms: &[&str]) -> Vec<(String, Vec<u8>)> {
    platforms
        .iter()
        .map(|p| (format!("{APP}-{version}-{p}.zip"), package(p, version)))
        .collect()
}

// ---------- Máy chủ ----------

struct Server {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    state: Arc<AppState>,
}

async fn server(db: &str, fake: &str, extra: &[(&str, String)]) -> Server {
    use sqlx::Connection;
    let base = std::env::var("FECO_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://feco:feco-dev-only@127.0.0.1:5432/feco".to_owned());
    let mut url = url::Url::parse(&base).unwrap();
    url.set_path("/postgres");
    let mut conn = sqlx::PgConnection::connect(url.as_str()).await.unwrap();
    for sql in [
        format!("DROP DATABASE IF EXISTS {db} WITH (FORCE)"),
        format!("CREATE DATABASE {db}"),
    ] {
        sqlx::query(&sql).execute(&mut conn).await.unwrap();
    }
    url.set_path(&format!("/{db}"));

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let (mut paths, mut public) = (Vec::new(), Vec::new());
    for name in ["root", "targets", "snapshot", "timestamp"] {
        let path = dir.join("keys").join(format!("{name}.pk8"));
        keys::generate(&path).await.unwrap();
        public.push(
            keys::public_key(keys::source(&path).as_ref())
                .await
                .unwrap(),
        );
        paths.push(path);
    }
    let repo = Repo::open(dir.join("tuf"));
    let signers: Vec<_> = paths.iter().map(|p| keys::source(p)).collect();
    repo.init(
        &InitKeys {
            root: public[..1].to_vec(),
            root_threshold: 1,
            targets: vec![public[1].clone()],
            snapshot: vec![public[2].clone()],
            timestamp: vec![public[3].clone()],
        },
        &signers,
        Expiry::default(),
        jiff::Timestamp::now(),
    )
    .await
    .unwrap();
    let mut vars: HashMap<String, String> = [
        ("FECO_ENV", "dev".to_owned()),
        ("FECO_DATABASE_URL", url.to_string()),
        ("FECO_TUF_REPO", repo.dir().to_string_lossy().into_owned()),
        (
            "FECO_TUF_SIGN_KEYS",
            paths[1..]
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(","),
        ),
        (
            "FECO_PACKAGE_DIR",
            dir.join("packages").to_string_lossy().into_owned(),
        ),
        ("FECO_OSV", "off".to_owned()),
        ("FECO_ADMIN_PASSKEY_OPTIONAL", "true".to_owned()),
        ("FECO_GITHUB_API_URL", fake.to_owned()),
        ("FECO_REPO_ALLOW_LOOPBACK", "true".to_owned()),
        ("FECO_KRATOS_PUBLIC_URL", fake.to_owned()),
        ("FECO_KRATOS_ADMIN_URL", fake.to_owned()),
        ("FECO_HYDRA_ADMIN_URL", fake.to_owned()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    for (k, v) in extra {
        vars.insert((*k).to_owned(), v.clone());
    }
    let state = Arc::new(AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap());
    store::MIGRATOR.run(&state.db).await.expect("migration");
    sqlx::query(
        "INSERT INTO admin_members (subject, email, roles, added_by) VALUES ($1::uuid, 'admin@f-eco.test', '{reviewer}', 'test')",
    )
    .bind(ADMIN)
    .execute(&state.db)
    .await
    .unwrap();
    Server {
        _tmp: tmp,
        dir,
        state,
    }
}

async fn setup() -> (Shared, Server) {
    let shared: Shared = Arc::default();
    let base = serve(Router::new().fallback(fake).with_state(shared.clone())).await;
    {
        let mut f = shared.lock().unwrap();
        f.base = base.clone();
        f.source = zip_of(&[(
            "vietmeet-a/src/main.rs",
            b"fn main() { println!(\"xin chao\"); }\n".to_vec(),
        )]);
    }
    let s = server("feco_app_releases_dev", &base, &[]).await;
    (shared, s)
}

fn icon() -> Vec<u8> {
    include_bytes!("../../../assets/logos/upcoming/vietcalendar-128.png").to_vec()
}

fn new_app() -> NewApp {
    NewApp {
        id: APP.into(),
        name: "VietMeet".into(),
        summary: "Họp trực tuyến".into(),
        description: "Họp nhóm qua video.\n- Chia sẻ màn hình".into(),
        developer: "VietSoft".into(),
        license: "MIT".into(),
        category: "business".into(),
        price_vnd: String::new(),
        repo_url: REPO.into(),
        token: String::new(),
        icon: icon(),
    }
}

impl Server {
    /// Một lượt worker sau khi quản trị bấm "Kiểm tra ngay".
    async fn check(&self) {
        releases::check_now(&self.state, None).await.unwrap();
        releases::poll_due(&self.state).await.unwrap();
    }

    async fn sign(&self) -> tuf_queue::Round {
        tuf_queue::process(&self.state).await.unwrap()
    }

    async fn version(&self, version: &str) -> Option<VersionView> {
        releases::versions(&self.state, APP)
            .await
            .unwrap()
            .into_iter()
            .find(|v| v.version == version)
    }

    async fn states(&self, version: &str) -> Vec<&'static str> {
        self.version(version)
            .await
            .map(|v| v.cells.iter().map(|c| c.state).collect())
            .unwrap_or_default()
    }

    async fn publish(&self, version: &str) -> Result<Vec<String>, String> {
        releases::publish(
            &self.state,
            "admin@f-eco.test",
            APP,
            version,
            &BTreeMap::new(),
        )
        .await
        .map_err(|e| format!("{e:?}"))
    }

    async fn status(&self) -> String {
        sqlx::query_scalar("SELECT status FROM catalog_apps WHERE id = $1")
            .bind(APP)
            .fetch_one(&self.state.db)
            .await
            .unwrap()
    }

    fn packages(&self) -> Vec<String> {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), out);
                } else {
                    out.push(e.file_name().to_string_lossy().into_owned());
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.dir.join("packages"), &mut out);
        out.retain(|n| n.ends_with(".zip"));
        out.sort();
        out
    }

    async fn get(&self, path: &str) -> (S, String) {
        let req = Request::get(path)
            .header(header::COOKIE, "s=1")
            .header(header::ACCEPT_LANGUAGE, "en")
            .body(Body::empty())
            .unwrap();
        self.send(req).await
    }

    async fn post(&self, path: &str, body: &str) -> (S, String) {
        let req = Request::post(path)
            .header(header::COOKIE, format!("s=1; feco_csrf={CSRF}"))
            .header(header::ACCEPT_LANGUAGE, "en")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(format!("feco_csrf={CSRF}&{body}")))
            .unwrap();
        self.send(req).await
    }

    async fn send(&self, mut req: Request<Body>) -> (S, String) {
        req.extensions_mut()
            .insert(axum::extract::ConnectInfo(std::net::SocketAddr::from((
                [127, 0, 0, 1],
                5000,
            ))));
        let res = router(self.state.clone()).oneshot(req).await.unwrap();
        let status = res.status();
        let body = res.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }
}

/// Scenario "Thêm app mới", "App mới chưa có phiên bản", "Tìm thấy phiên bản mới", "Phát hành phiên
/// bản đầu tiên", "Thiếu gói cho một nền tảng", "Gói thêm sau".
#[tokio::test]
async fn add_check_and_publish() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (gh, s) = setup().await;
    releases::add_app(&s.state, "admin@f-eco.test", &new_app())
        .await
        .unwrap();
    assert_eq!(s.status().await, "upcoming");
    assert_eq!(gh.lock().unwrap().clients, 1);
    // Cửa hàng: trang app "Sắp ra mắt" có logo đã tải lên.
    let (status, page) = s.get("/upcoming/vietmeet").await;
    assert_eq!(status, S::OK);
    assert!(page.contains("VietMeet") && page.contains("/store/vietmeet/icon.png"));
    assert_eq!(s.get("/store/vietmeet/icon.png").await.0, S::OK);

    release(
        &gh,
        "v1.0.0",
        &files_for("1.0.0", &["windows-x64", "macos-arm64"]),
    );
    s.check().await;
    assert_eq!(s.states("1.0.0").await, ["ready", "ready", "missing"]);
    let v = s.version("1.0.0").await.unwrap();
    assert_eq!((v.scan.as_str(), v.can_publish()), ("passed", true));
    assert_eq!(v.notes, "Mới\n• Họp nhóm");
    assert_eq!(v.cells[0].entry, "VietMeet/VietMeet.exe");
    assert_eq!(
        s.status().await,
        "upcoming",
        "chép về chưa phải là phát hành"
    );
    let (status, page) = s.get("/manage-apps/vietmeet").await;
    assert_eq!(status, S::OK);
    assert!(
        page.contains("No file for <strong>Linux</strong>"),
        "{page}"
    );

    let (status, _) = s
        .post("/manage-apps/vietmeet/publish", "version=1.0.0")
        .await;
    assert_eq!(status, S::SEE_OTHER);
    assert_eq!(
        s.states("1.0.0").await,
        ["publishing", "publishing", "missing"]
    );
    assert!(s.publish("1.0.0").await.is_err(), "bấm hai lần");
    let round = s.sign().await;
    assert_eq!((round.done, round.failed), (2, 0), "{round:?}");
    assert_eq!(
        s.states("1.0.0").await,
        ["published", "published", "missing"]
    );
    assert_eq!(s.status().await, "listed");
    let audit: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action LIKE 'store_app.%'")
            .fetch_one(&s.state.db)
            .await
            .unwrap();
    assert_eq!(audit, 2, "thêm và phát hành");

    // Nhóm app thêm gói Linux vào cùng release: chỉ nền tảng này được phát hành thêm.
    release(
        &gh,
        "v1.0.0",
        &files_for("1.0.0", &["windows-x64", "macos-arm64", "linux-x64"]),
    );
    s.check().await;
    assert_eq!(s.states("1.0.0").await, ["published", "published", "ready"]);
    assert_eq!(s.publish("1.0.0").await.unwrap(), ["linux-x64"]);
    s.sign().await;
    assert_eq!(s.states("1.0.0").await, ["published"; 3]);
}

/// Scenario "Dữ liệu sai", "Mã app đã có", "Repo riêng tư".
#[tokio::test]
async fn add_errors_and_private_repo() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (gh, s) = setup().await;
    sqlx::query(
        "INSERT INTO catalog_apps (id, client_id, name, developer, license, search_text)
         VALUES ('vietpdf', 'c', 'VietPDF', 'VietSoft', 'MIT', '')",
    )
    .execute(&s.state.db)
    .await
    .unwrap();
    for (code, change) in [
        ("name", (|a: &mut NewApp| a.name.clear()) as fn(&mut NewApp)),
        ("app_id", |a| a.id = "Viet Meet".into()),
        ("app_id", |a| a.id = "feco-launcher".into()),
        ("app_id", |a| a.id = "vietpdf".into()),
        ("price", |a| a.price_vnd = "-1".into()),
        ("icon", |a| a.icon = b"khong phai anh".to_vec()),
        ("repo_url", |a| {
            a.repo_url = "https://gitlab.com/acme/vietmeet".into()
        }),
        ("repo_url", |a| {
            a.repo_url = "https://github.com/acme/khong-co".into()
        }),
    ] {
        let mut a = new_app();
        change(&mut a);
        match releases::add_app(&s.state, "admin@f-eco.test", &a).await {
            Err(feco_server::developer::DevError::Problem(p)) => assert_eq!(p.code, code),
            other => panic!("{code}: {other:?}"),
        }
    }
    assert_eq!(gh.lock().unwrap().clients, 0, "không để lại OAuth client");

    gh.lock().unwrap().token = Some("bi-mat".into());
    assert!(releases::add_app(&s.state, "a", &new_app()).await.is_err());
    let mut a = new_app();
    a.token = "bi-mat".into();
    releases::add_app(&s.state, "admin@f-eco.test", &a)
        .await
        .unwrap();
    let link = releases::link(&s.state, APP).await.unwrap().unwrap();
    assert!(!link.token_enc.unwrap().contains("bi-mat"));
    release(&gh, "v1.0.0", &files_for("1.0.0", &["linux-x64"]));
    s.check().await;
    assert_eq!(s.states("1.0.0").await, ["missing", "missing", "ready"]);
}

/// Scenario "Tên tệp sai quy tắc", "Gói là bộ cài", "Bản nháp", "Mã nguồn có khóa bí mật", "Mã nguồn có dấu
/// hiệu độc hại", "Tệp bị đổi sau khi phát hành", "Dọn bản không phát hành", "Không hạ phiên bản".
#[tokio::test]
async fn warnings_blocks_and_cleanup() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (gh, s) = setup().await;
    releases::add_app(&s.state, "admin@f-eco.test", &new_app())
        .await
        .unwrap();
    let mut files = files_for("1.0.0", &["windows-x64"]);
    files.push(("VietMeet-Setup.exe".into(), b"MZ".to_vec()));
    files.push((
        "vietmeet-1.0.0-linux-x64.zip".into(),
        zip_of(&[("vietmeet-setup", fixtures::elf(0x3e))]),
    ));
    release(&gh, "v1.0.0", &files);
    release(&gh, "v9.0.0", &files_for("9.0.0", &["windows-x64"]));
    gh.lock().unwrap().releases[0]["draft"] = json!(true);
    s.check().await;
    let v = s.version("1.0.0").await.unwrap();
    assert_eq!(v.odd_files, ["VietMeet-Setup.exe"]);
    assert_eq!(s.states("1.0.0").await, ["ready", "missing", "failed"]);
    assert!(
        v.cells[2].error.en.contains("installer"),
        "{:?}",
        v.cells[2]
    );
    assert!(s.version("9.0.0").await.is_none(), "bản nháp");
    s.publish("1.0.0").await.unwrap();
    s.sign().await;

    // GitHub thay tệp đã phát hành: báo, không thay.
    release(
        &gh,
        "v1.0.0",
        &[(
            "vietmeet-1.0.0-windows-x64.zip".into(),
            package("windows-x64", "khac"),
        )],
    );
    s.check().await;
    let v = s.version("1.0.0").await.unwrap();
    assert!(v.cells[0].changed && v.cells[0].state == "published");

    // Hai bản mới; phát hành bản cao hơn thì gói của bản thấp bị dọn.
    release(&gh, "v1.1.0", &files_for("1.1.0", &["windows-x64"]));
    release(&gh, "v1.2.0", &files_for("1.2.0", &["windows-x64"]));
    s.check().await;
    let before = gh.lock().unwrap().downloads;
    s.check().await;
    assert_eq!(
        gh.lock().unwrap().downloads,
        before,
        "không tải lại gói đã có"
    );
    assert!(s.packages().iter().any(|p| p.contains("1.1.0")));
    s.publish("1.2.0").await.unwrap();
    s.sign().await;
    assert!(s.publish("1.1.0").await.is_err(), "không hạ phiên bản");
    s.check().await;
    assert!(s.version("1.1.0").await.is_none());
    assert!(!s.packages().iter().any(|p| p.contains("1.1.0")));
    assert!(s.packages().iter().any(|p| p.contains("1.2.0")));

    // Khóa bí mật trong mã nguồn: cảnh báo kèm tệp, vẫn phát hành được.
    let source = |name: &str, text: String| {
        gh.lock().unwrap().source = zip_of(&[(&format!("vietmeet-a/{name}"), text.into_bytes())]);
    };
    let key = format!("AKIA{}", "Q7XMPLR2TNVBWZ4K");
    source("src/config.py", format!("aws_access_key_id = \"{key}\"\n"));
    release(&gh, "v1.3.0", &files_for("1.3.0", &["windows-x64"]));
    s.check().await;
    let v = s.version("1.3.0").await.unwrap();
    assert_eq!((v.scan.as_str(), v.can_publish()), ("review", true));
    assert!(v.scan_note.en.contains("src/config.py:1"), "{v:?}");
    assert!(!v.scan_note.en.contains(&key));

    // Mã tắt Windows Defender: chặn.
    source(
        "setup.ps1",
        "Set-MpPreference -DisableRealtimeMonitoring $true\n".into(),
    );
    release(&gh, "v1.4.0", &files_for("1.4.0", &["windows-x64"]));
    s.check().await;
    let v = s.version("1.4.0").await.unwrap();
    assert!(v.blocked() && !v.can_publish(), "{v:?}");
    assert!(s.publish("1.4.0").await.is_err());
}

/// Scenario "Máy prod chỉ thấy bản đã ở dev", "Nhập app từ dev", "Cửa hàng dev không trả lời".
#[tokio::test]
async fn prod_takes_versions_from_dev() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (gh, dev) = setup().await;
    releases::add_app(&dev.state, "admin@f-eco.test", &new_app())
        .await
        .unwrap();
    release(
        &gh,
        "v1.0.0",
        &files_for("1.0.0", &["windows-x64", "linux-x64"]),
    );
    dev.check().await;
    let dev_url = serve(router(dev.state.clone())).await;
    let base = gh.lock().unwrap().base.clone();
    let prod = server(
        "feco_app_releases_prod",
        &base,
        &[("FECO_APP_RELEASES_FROM", dev_url.clone())],
    )
    .await;
    prod.check().await;
    assert!(
        releases::imports(&prod.state).await.unwrap().is_empty(),
        "1.0.0 chưa phát hành ở dev"
    );

    dev.publish("1.0.0").await.unwrap();
    dev.sign().await;
    prod.check().await;
    let (_, _, error) = releases::source_status(&prod.state).await.unwrap();
    assert_eq!(error, None);
    let list = releases::imports(&prod.state).await.unwrap();
    assert_eq!((list.len(), list[0].app.as_str()), (1, APP));
    let (status, page) = prod.get("/manage-apps?import=vietmeet").await;
    assert_eq!(status, S::OK);
    assert!(page.contains("value=\"VietMeet\"") && page.contains("Chia sẻ màn hình"));

    let mut a = new_app();
    a.repo_url = String::new();
    releases::add_app(&prod.state, "admin@f-eco.test", &a)
        .await
        .unwrap();
    prod.check().await;
    assert_eq!(prod.states("1.0.0").await, ["ready", "missing", "ready"]);
    prod.publish("1.0.0").await.unwrap();
    prod.sign().await;
    assert_eq!(prod.status().await, "listed");
    // Đúng tệp đã phát hành ở dev.
    let sha = |st: &AppState| {
        let db = st.db.clone();
        async move {
            sqlx::query_scalar::<_, String>(
                "SELECT sha256 FROM app_release_files WHERE platform = 'windows-x64'",
            )
            .fetch_one(&db)
            .await
            .unwrap()
        }
    };
    assert_eq!(sha(&prod.state).await, sha(&dev.state).await);

    let down = server(
        "feco_app_releases_prod",
        &base,
        &[("FECO_APP_RELEASES_FROM", "http://127.0.0.1:9".into())],
    )
    .await;
    down.check().await;
    let (_, _, error) = releases::source_status(&down.state).await.unwrap();
    assert!(error.is_some());
    assert!(down
        .get("/manage-apps")
        .await
        .1
        .contains("The last check had a problem"));
}

/// Scenario "App đang có": chỉ thêm liên kết còn thiếu, không đổi liên kết quản trị đã đặt; máy prod
/// không thêm.
#[tokio::test]
async fn existing_apps_are_linked_at_startup() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (gh, s) = setup().await;
    let links = |db: sqlx::PgPool| async move {
        sqlx::query_as::<_, (String, String)>(
            "SELECT app_id, repository FROM app_release_links ORDER BY app_id",
        )
        .fetch_all(&db)
        .await
        .unwrap()
    };
    let add = |db: sqlx::PgPool| async move {
        for (id, status) in [
            ("vietmail", "listed"),
            ("vietpdf", "listed"),
            ("vietword", "removed"),
        ] {
            sqlx::query(
                "INSERT INTO catalog_apps (id, client_id, name, developer, license, search_text, status)
                 VALUES ($1, 'c-' || $1, $1, 'VietSoft', 'MIT', '', $2)
                 ON CONFLICT (id) DO UPDATE SET status = $2",
            )
            .bind(id)
            .bind(status)
            .execute(&db)
            .await
            .unwrap();
        }
    };
    add(s.state.db.clone()).await;
    sqlx::query(
        "INSERT INTO app_release_links (app_id, repository, created_by)
         VALUES ('vietmail', 'https://github.com/khac/mail', 'test')",
    )
    .execute(&s.state.db)
    .await
    .unwrap();
    assert_eq!(releases::link_known_apps(&s.state).await.unwrap(), 1);
    assert_eq!(releases::link_known_apps(&s.state).await.unwrap(), 0);
    let want = [
        ("vietmail", "https://github.com/khac/mail"),
        ("vietpdf", "https://github.com/Qaci-Vietsoft/VietPDF"),
    ]
    .map(|(a, r)| (a.to_owned(), r.to_owned()));
    assert_eq!(links(s.state.db.clone()).await, want);

    let base = gh.lock().unwrap().base.clone();
    let prod = server(
        "feco_app_releases_prod",
        &base,
        &[("FECO_APP_RELEASES_FROM", base.clone())],
    )
    .await;
    add(prod.state.db.clone()).await;
    assert_eq!(releases::link_known_apps(&prod.state).await.unwrap(), 0);
}

/// Scenario "Chưa đăng nhập bằng passkey": trang và biểu mẫu đều bị từ chối, có hướng dẫn.
#[tokio::test]
async fn passkey_is_required_unless_dev_opts_out() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let fake = serve(Router::new().fallback(fake).with_state(Shared::default())).await;
    let s = server(
        "feco_apprel_key",
        &fake,
        &[("FECO_ADMIN_PASSKEY_OPTIONAL", "false".to_owned())],
    )
    .await;
    let (status, page) = s.get("/manage-apps").await;
    assert_eq!(status, S::FORBIDDEN);
    assert!(page.contains("id=\"need-passkey\"") && page.contains("href=\"/settings\""));
    assert!(!page.contains("id=\"add-open\"") && !page.contains("id=\"apps\""));
    assert_eq!(
        s.post("/manage-apps/vietpdf/publish", "version=1.0.0")
            .await
            .0,
        S::FORBIDDEN
    );
}

/// Scenario "Sai vai trò", "Lối vào", và biểu mẫu thiếu token CSRF.
#[tokio::test]
async fn only_reviewers() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let (_gh, s) = setup().await;
    let (status, page) = s.get("/manage-apps").await;
    assert_eq!(status, S::OK);
    // Mục trên header hiện với Người duyệt (không còn trong chú thích HTML).
    assert!(page.contains("id=\"nav-manage-apps\""));
    assert!(!page.contains("<!--feco-reviewer"));
    let role = s.get("/account/role").await.1;
    assert!(role.contains("nav-manage-apps") && !role.contains("feco-reviewer"));
    let req = Request::post("/manage-apps/check")
        .header(header::COOKIE, "s=1")
        .body(Body::empty())
        .unwrap();
    assert_eq!(s.send(req).await.0, S::FORBIDDEN);
    sqlx::query("UPDATE admin_members SET roles = '{support}'")
        .execute(&s.state.db)
        .await
        .unwrap();
    assert_eq!(s.get("/manage-apps").await.0, S::FORBIDDEN);
    assert!(s.get("/account/role").await.1.contains("<!--feco-reviewer"));
    assert_eq!(
        s.post("/manage-apps/vietpdf/check", "").await.0,
        S::FORBIDDEN
    );
}
