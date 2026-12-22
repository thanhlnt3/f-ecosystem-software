//! Gói và tệp riêng tư trên nơi lưu (thay đổi blob-storage-for-distribution, nhóm 5, design B5):
//! nộp gói bằng `v-dev`, tải lên bị ngắt, kiểm tra tự động (EICAR), phát hành bằng chép phía máy
//! chủ, và tệp riêng tư (mã nguồn, tệp đơn, đính kèm chat) không nằm cạnh bản tải về.
//!
//! Cần `FECO_E2E=1` và PostgreSQL (như `tuf_queue.rs`; không cần Kratos). Mỗi scenario chạy với
//! thư mục trên đĩa, và với Blob (Azurite) khi có `FECO_TEST_AZURITE=1` (`scripts/azurite.sh`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use feco_config::Config;
use feco_server::{chat, codesign::fixtures, developer, orders, review, scan, storage, AppState};
use feco_storage::Store;
use feco_tuf::{keys, Expiry, InitKeys};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

fn ready() -> bool {
    if std::env::var("FECO_E2E").is_err() {
        eprintln!("bỏ qua: đặt FECO_E2E=1 và chạy PostgreSQL để kiểm gói trên nơi lưu");
        return false;
    }
    true
}

fn azurite() -> Option<(String, String)> {
    if std::env::var("FECO_TEST_AZURITE").ok().as_deref() != Some("1") {
        eprintln!("bỏ qua: đặt FECO_TEST_AZURITE=1 (xem scripts/azurite.sh) để chạy với Blob");
        return None;
    }
    Some((
        std::env::var("FECO_TEST_BLOB_BASE_URL").expect("FECO_TEST_BLOB_BASE_URL"),
        std::env::var("FECO_TEST_BLOB_SAS_DIR").expect("FECO_TEST_BLOB_SAS_DIR"),
    ))
}

fn database_url() -> String {
    let base = std::env::var("FECO_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://feco:feco-dev-only@127.0.0.1:5432/feco".to_owned());
    let mut u = url::Url::parse(&base).expect("FECO_DATABASE_URL hợp lệ");
    u.set_path("/feco_blob_packages");
    u.to_string()
}

async fn ensure_database(url: &str) {
    use sqlx::Connection;
    let parsed = url::Url::parse(url).unwrap();
    let name = parsed.path().trim_start_matches('/').to_owned();
    let mut admin = parsed.clone();
    admin.set_path("/postgres");
    let mut conn = sqlx::PgConnection::connect(admin.as_str())
        .await
        .expect("kết nối Postgres");
    let exists: Option<i32> = sqlx::query_scalar("SELECT 1 FROM pg_database WHERE datname = $1")
        .bind(&name)
        .fetch_optional(&mut conn)
        .await
        .unwrap();
    if exists.is_none() {
        sqlx::query(&format!("CREATE DATABASE \"{name}\""))
            .execute(&mut conn)
            .await
            .unwrap();
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    scan::sha256_hex(bytes)
}

/// Các test dùng chung CSDL và hàng đợi (kiểm duyệt, ký): chạy lần lượt.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Giải mã `%XX` trong đường dẫn URL.
fn percent_decode(s: &str) -> String {
    form_urlencoded::parse(format!("x={}", s.replace('+', "%2B")).as_bytes())
        .next()
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default()
}

fn stamp() -> String {
    (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
        % 1_000_000_000_000)
        .to_string()
}

/// Máy chủ kiểm thử: trạng thái, địa chỉ HTTP và nơi đọc SAS (khi dùng Blob).
struct Env {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    state: Arc<AppState>,
    base: String,
    blob: Option<(String, String)>,
}

impl Env {
    async fn new(blob: Option<(String, String)>) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let mut paths = Vec::new();
        let mut public = Vec::new();
        for name in ["root-1", "targets", "snapshot", "timestamp"] {
            let path = dir.join("keys").join(format!("{name}.pk8"));
            keys::generate(&path).await.unwrap();
            public.push(
                keys::public_key(keys::source(&path).as_ref())
                    .await
                    .unwrap(),
            );
            paths.push(path);
        }
        let url = database_url();
        ensure_database(&url).await;
        let clamd = scan::testing::serve_clamd("127.0.0.1:0").await.unwrap();
        // Hydra và Kratos admin giả: phát hành cập nhật OAuth client của app (đọc rồi ghi lại);
        // mở hội thoại chat đọc danh tính của khách hàng (email đã xác minh).
        let admin = {
            use axum::extract::Path as P;
            use axum::routing::get;
            let app = axum::Router::new()
                .route(
                    "/admin/clients/{id}",
                    get(|P(id): P<String>| async move {
                        axum::Json(serde_json::json!({ "client_id": id }))
                    })
                    .put(
                        |axum::Json(body): axum::Json<serde_json::Value>| async move {
                            axum::Json(body)
                        },
                    ),
                )
                .route(
                    "/admin/identities/{id}",
                    get(|P(id): P<String>| async move {
                        let email = format!("{id}@blob.test");
                        axum::Json(serde_json::json!({
                            "id": id,
                            "traits": { "email": email, "name": "Khách thử" },
                            "verifiable_addresses": [{ "value": email, "verified": true }],
                        }))
                    }),
                );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            format!("http://{addr}/")
        };
        let mut vars: HashMap<String, String> = [
            ("FECO_ENV", "dev".to_owned()),
            ("FECO_DATABASE_URL", url),
            ("FECO_CLAMD_ADDR", clamd.to_string()),
            ("FECO_HYDRA_ADMIN_URL", admin.clone()),
            ("FECO_KRATOS_ADMIN_URL", admin),
            (
                "FECO_PACKAGE_DIR",
                dir.join("packages").to_string_lossy().into_owned(),
            ),
            (
                "FECO_TUF_SIGN_KEYS",
                paths[1..]
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join(","),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        match &blob {
            None => {
                vars.insert(
                    "FECO_TUF_REPO".into(),
                    dir.join("tuf").to_string_lossy().into_owned(),
                );
            }
            Some((base, sas_dir)) => {
                // Kho TUF trong container `files` (SAS có quyền xóa, để dọn kho của lần chạy
                // trước); tệp riêng tư trong `tuf`. Vẫn là hai container khác `downloads`.
                for (k, v) in [
                    ("FECO_STORAGE", "blob".to_owned()),
                    ("FECO_DOWNLOADS_BASE_URL", format!("{base}/downloads")),
                    ("FECO_BLOB_TUF_CONTAINER", "files".to_owned()),
                    ("FECO_BLOB_FILES_CONTAINER", "tuf".to_owned()),
                    ("FECO_BLOB_SCREENSHOTS_CONTAINER", "tuf".to_owned()),
                    ("FECO_BLOB_SAS_DIR", sas_dir.clone()),
                ] {
                    vars.insert(k.into(), v);
                }
            }
        }
        let config = Config::from_vars(&vars).unwrap();
        let state = Arc::new(AppState::from_config(&config).unwrap());
        feco_server::store::MIGRATOR.run(&state.db).await.unwrap();
        // Yêu cầu còn lại của lần chạy trước trỏ tới nơi lưu đã xóa.
        for table in ["review_jobs", "tuf_jobs"] {
            sqlx::query(&format!("DELETE FROM {table}"))
                .execute(&state.db)
                .await
                .unwrap();
        }
        let tuf = state.tuf.clone().unwrap();
        let repo = storage::tuf_repo(&state, &tuf);
        if blob.is_some() {
            let store = repo.store().clone();
            for prefix in ["metadata/", "targets/"] {
                for path in store.list(prefix).await.unwrap() {
                    store.delete(&path).await.unwrap();
                }
            }
        }
        let signers: Vec<_> = paths.iter().map(keys::source).collect();
        repo.init(
            &InitKeys {
                root: vec![public[0].clone()],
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
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let app = feco_server::router(state.clone());
        tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .unwrap();
        });
        Env {
            _tmp: tmp,
            dir,
            state,
            base,
            blob,
        }
    }

    fn packages(&self) -> Arc<dyn Store> {
        storage::packages_store(&self.state)
    }

    fn files(&self) -> Arc<dyn Store> {
        storage::files_store(&self.state)
    }

    /// Tài khoản nhà phát triển có một app; trả (thành viên, token API, mã app).
    async fn developer(&self, name: &str) -> (developer::Membership, String, String) {
        let db = &self.state.db;
        let s = stamp();
        let subject = Uuid::new_v4();
        let account = developer::register(
            db,
            subject,
            &format!("{name}-{s}@blob.test"),
            &developer::Registration {
                organization: false,
                display_name: format!("{name} {s}"),
                legal_name: String::new(),
                business_id: String::new(),
                domain: String::new(),
                accept_agreement: true,
            },
        )
        .await
        .unwrap();
        let m = developer::membership(db, subject).await.unwrap().unwrap();
        developer::accept_agreement(db, &m).await.unwrap();
        // Vai trò Lập trình viên (API token kiểm ở mỗi lần gọi).
        sqlx::query(
            "INSERT INTO role_grants (subject, role, email, granted_by, reason)
             VALUES ($1, 'developer', $2, 'test', 'test')",
        )
        .bind(subject)
        .bind(&m.email)
        .execute(db)
        .await
        .unwrap();
        let m = developer::membership(db, subject).await.unwrap().unwrap();
        let token = developer::create_token(db, &m, "ci").await.unwrap();
        let app_id = format!("{name}-{s}");
        // App tạo thẳng trong CSDL: tạo qua cổng cần Hydra (OAuth client), không liên quan ở đây.
        sqlx::query(
            "INSERT INTO developer_apps (app_id, account_id, client_id, name, kind)
             VALUES ($1, $2, $3, $4, 'desktop')",
        )
        .bind(&app_id)
        .bind(account)
        .bind(format!("test-{}", Uuid::new_v4()))
        .bind(name)
        .execute(db)
        .await
        .unwrap();
        (m, token, app_id)
    }

    /// `v-dev publish`; trả mã phiên bản.
    async fn f_dev_publish(
        &self,
        token: &str,
        manifest: &str,
        dist: &Path,
        source: Option<&Path>,
    ) -> Uuid {
        let file = self.dir.join(format!("f-app-{}.toml", Uuid::new_v4()));
        std::fs::write(&file, manifest).unwrap();
        let mut args: Vec<String> = vec![
            "publish".into(),
            "--manifest".into(),
            file.to_string_lossy().into_owned(),
            "--package".into(),
            dist.to_string_lossy().into_owned(),
            "--server".into(),
            self.base.clone(),
            "--token".into(),
            token.into(),
        ];
        if let Some(src) = source {
            args.extend(["--source".into(), src.to_string_lossy().into_owned()]);
        }
        let out = f_dev::run(&args).await.expect("nộp phiên bản");
        out.rsplit("mã phiên bản: ")
            .next()
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }

    /// Mọi tệp `.zip` dưới thư mục dữ liệu của máy chủ (`FECO_PACKAGE_DIR`).
    fn zips_on_disk(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut dirs = vec![self.dir.join("packages")];
        while let Some(d) = dirs.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "zip") {
                    out.push(p);
                }
            }
        }
        out
    }

    /// Tệp trong thư mục tạm của máy chủ.
    fn temp_files(&self) -> Vec<PathBuf> {
        std::fs::read_dir(storage::temp_dir(&self.state))
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    }

    /// Tiêu đề của blob qua REST (với SAS của container): để thấy blob được tạo bằng Copy Blob.
    async fn blob_headers(&self, container: &str, path: &str) -> reqwest::header::HeaderMap {
        let (base, sas_dir) = self.blob.as_ref().unwrap();
        let sas =
            std::fs::read_to_string(Path::new(sas_dir).join(format!("{container}.sas"))).unwrap();
        let res = reqwest::Client::new()
            .head(format!("{base}/{container}/{path}?{}", sas.trim()))
            .send()
            .await
            .unwrap();
        assert!(res.status().is_success(), "{}", res.status());
        res.headers().clone()
    }

    async fn sign_queue(&self) {
        for _ in 0..10 {
            let round = feco_server::tuf_queue::process(&self.state).await.unwrap();
            assert_eq!((round.failed, round.retried), (0, 0), "{round:?}");
            if round.done == 0 && !round.busy {
                return;
            }
        }
    }
}

fn manifest(app_id: &str, version: &str) -> String {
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
"#
    )
}

/// Thư mục gói với các tệp cho trước.
fn dist(root: &Path, name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let dir = root.join(name);
    for (file, bytes) in files {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    dir
}

async fn version_state(st: &AppState, id: Uuid) -> (String, Option<String>, String) {
    let (status, stage, note): (String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT status, review_stage, review_note FROM app_versions WHERE id = $1")
            .bind(id)
            .fetch_one(&st.db)
            .await
            .unwrap();
    (status, stage, note.unwrap_or_default())
}

/// Gửi gói lên API nhưng đóng kết nối giữa chừng (khai `Content-Length` lớn hơn phần đã gửi).
async fn interrupted_upload(base: &str, token: &str, version: Uuid, platform: &str) {
    let addr = base
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_owned();
    let mut conn = tokio::net::TcpStream::connect(&addr).await.unwrap();
    let head = format!(
        "PUT /v1/dev/versions/{version}/packages/{platform} HTTP/1.1\r\nHost: {addr}\r\n\
         Authorization: Bearer {token}\r\nContent-Length: 1000000\r\n\r\n"
    );
    conn.write_all(head.as_bytes()).await.unwrap();
    conn.write_all(&[b'P'; 4096]).await.unwrap();
    conn.flush().await.unwrap();
    drop(conn);
    // Máy chủ nhận phần đã gửi rồi gặp kết nối đóng.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
}

async fn scenarios(env: Env) {
    let db = &env.state.db;
    let work = tempfile::tempdir().unwrap();
    let signed_exe = || ("SoundLab.exe", fixtures::pe(true));
    let (m, token, app) = env.developer("blobapp").await;

    // --- Scenario "Tải lên bị ngắt": không có gói dở dang nào, tải lại được.
    let http = reqwest::Client::new();
    let res = http
        .post(format!("{}v1/dev/apps/{app}/versions", env.base))
        .bearer_auth(&token)
        .header("content-type", "text/plain; charset=utf-8")
        .body(manifest(&app, "0.9.0"))
        .send()
        .await
        .unwrap();
    assert!(res.status().is_success(), "{}", res.text().await.unwrap());
    let draft: Uuid = res.json::<serde_json::Value>().await.unwrap()["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    interrupted_upload(&env.base, &token, draft, "windows-x64").await;
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM app_packages WHERE version_id = $1")
        .bind(draft)
        .fetch_one(db)
        .await
        .unwrap();
    assert_eq!(rows, 0, "gói dở dang không được ghi nhận");
    let draft_key = storage::package_key(&app, "0.9.0", "windows-x64");
    assert!(!env.packages().exists(&draft_key).await.unwrap());
    assert!(env.temp_files().is_empty(), "{:?}", env.temp_files());
    // Tải lại (hai lần: lần sau thay gói của lần trước, phiên bản còn nháp).
    for extra in [&b"lan 1"[..], &b"lan 2, khac noi dung"[..]] {
        let zip = work.path().join("draft.zip");
        {
            use std::io::Write;
            let mut z = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("SoundLab.exe", opts).unwrap();
            z.write_all(&fixtures::pe(true)).unwrap();
            z.start_file("data/extra.txt", opts).unwrap();
            z.write_all(extra).unwrap();
            z.finish().unwrap();
        }
        let bytes = std::fs::read(&zip).unwrap();
        let res = http
            .put(format!(
                "{}v1/dev/versions/{draft}/packages/windows-x64",
                env.base
            ))
            .bearer_auth(&token)
            .header("x-feco-sha256", sha256_hex(&bytes))
            .body(bytes.clone())
            .send()
            .await
            .unwrap();
        assert!(res.status().is_success(), "{}", res.text().await.unwrap());
        let (sha, path): (String, String) =
            sqlx::query_as("SELECT sha256, storage_path FROM app_packages WHERE version_id = $1")
                .bind(draft)
                .fetch_one(db)
                .await
                .unwrap();
        assert_eq!(sha, sha256_hex(&bytes));
        assert_eq!(path, draft_key);
        assert_eq!(
            env.packages().get(&draft_key).await.unwrap().unwrap(),
            bytes
        );
    }

    // --- Scenario "Nộp bằng CLI" và "Tệp riêng tư không nằm cạnh bản tải về" (mã nguồn).
    let package = dist(work.path(), "dist", &[signed_exe()]);
    let source = dist(
        work.path(),
        "src",
        &[(
            "src/main.rs",
            b"fn main() { println!(\"SoundLab\"); }\n".to_vec(),
        )],
    );
    let id = env
        .f_dev_publish(&token, &manifest(&app, "1.0.0"), &package, Some(&source))
        .await;
    let key = format!("{app}/1.0.0/{app}-1.0.0-windows-x64.zip");
    let (sha, size, path): (String, i64, String) = sqlx::query_as(
        "SELECT sha256, size_bytes, storage_path FROM app_packages WHERE version_id = $1",
    )
    .bind(id)
    .fetch_one(db)
    .await
    .unwrap();
    assert_eq!(path, key);
    let bytes = env
        .packages()
        .get(&key)
        .await
        .unwrap()
        .expect("gói trong downloads");
    assert_eq!(
        (sha256_hex(&bytes), bytes.len() as i64),
        (sha.clone(), size)
    );
    if env.blob.is_some() {
        let meta = env.packages().head(&key).await.unwrap().unwrap();
        assert_eq!(
            meta.sha256.as_deref(),
            Some(sha.as_str()),
            "SHA-256 trong metadata"
        );
        assert!(
            env.zips_on_disk().is_empty(),
            "đĩa máy chủ còn gói: {:?}",
            env.zips_on_disk()
        );
    }
    assert!(env.temp_files().is_empty(), "{:?}", env.temp_files());
    let source_key = format!("source/{app}/1.0.0/source.zip");
    let stored: String =
        sqlx::query_scalar("SELECT storage_path FROM source_submissions WHERE version_id = $1")
            .bind(id)
            .fetch_one(db)
            .await
            .unwrap();
    assert_eq!(stored, source_key);
    assert!(env.files().exists(&source_key).await.unwrap());
    assert!(!env.packages().exists(&source_key).await.unwrap());
    assert_eq!(
        env.packages().list(&format!("{app}/")).await.unwrap(),
        [draft_key.clone(), key.clone()],
        "downloads chỉ có gói"
    );

    // --- Scenario "Phát hành không tải gói qua máy chủ".
    review::process_due(&env.state).await.unwrap();
    let (status, stage, note) = version_state(&env.state, id).await;
    assert_eq!(
        (status.as_str(), stage.as_deref()),
        ("pending_review", Some("manual")),
        "{note}"
    );
    review::approve(&env.state, id, "reviewer@vietsoft.test", "ok")
        .await
        .unwrap();
    developer::release(&env.state, id, "nguoi-duyet@vietsoft.test")
        .await
        .unwrap();
    env.sign_queue().await;
    assert_eq!(version_state(&env.state, id).await.0, "released");
    let name = format!("{app}-1.0.0-windows-x64.zip");
    let tuf = storage::tuf_repo(&env.state, env.state.tuf.as_ref().unwrap());
    let target = format!("targets/{sha}.{name}");
    let copied = tuf.store().get(&target).await.unwrap().expect("target");
    assert_eq!(sha256_hex(&copied), sha, "target cùng SHA-256 với gói");
    if env.blob.is_some() {
        // Blob tạo bằng Copy Blob phía máy chủ: máy chủ không tải gói về rồi tải lên lại.
        let h = env.blob_headers("files", &target).await;
        assert_eq!(h["x-ms-copy-status"], "success");
        // Nguồn là gói trong `downloads` (khóa được mã hóa URL; không in SAS).
        let source = url::Url::parse(h["x-ms-copy-source"].to_str().unwrap()).unwrap();
        let source_path = percent_decode(source.path());
        assert!(
            source_path.ends_with(&format!("/downloads/{key}")),
            "{source_path}"
        );
        assert!(env.zips_on_disk().is_empty(), "{:?}", env.zips_on_disk());
    }
    assert!(env.temp_files().is_empty(), "{:?}", env.temp_files());

    // --- Scenario "Tệp riêng tư không nằm cạnh bản tải về": tệp đơn và đính kèm chat.
    let customer = Uuid::new_v4();
    let order = orders::create_draft(
        &env.state,
        customer,
        "khach@blob.test",
        &orders::NewOrder {
            title: "App thử".into(),
            description: "Mô tả".into(),
            platforms: vec!["windows".into()],
            wanted_by: None,
            budget_vnd: None,
        },
    )
    .await
    .unwrap();
    let spec = b"spec cua khach".to_vec();
    let tmp = storage::temp_dir(&env.state);
    std::fs::create_dir_all(&tmp).unwrap();
    let tmp_file = tmp.join("order-upload");
    std::fs::write(&tmp_file, &spec).unwrap();
    orders::keep_files(
        &env.state,
        order.id,
        None,
        vec![(
            "spec.pdf".into(),
            storage::TempFile::new(tmp_file.clone()),
            sha256_hex(&spec),
            spec.len() as u64,
        )],
    )
    .await
    .unwrap();
    assert!(!tmp_file.exists(), "tệp tạm đã xóa");
    let order_path: String = sqlx::query_scalar("SELECT path FROM order_files WHERE order_id = $1")
        .bind(order.id)
        .fetch_one(db)
        .await
        .unwrap();
    assert!(
        order_path.starts_with(&format!("orders/{}/files/", order.id)),
        "{order_path}"
    );
    assert_eq!(env.files().get(&order_path).await.unwrap().unwrap(), spec);
    assert!(!env.packages().exists(&order_path).await.unwrap());

    let (conversation, _) =
        chat::start_direct(&env.state, customer, chat::Target::Developer(m.subject))
            .await
            .unwrap();
    let attachment = b"anh chup man hinh".to_vec();
    let (_, att) = chat::send(
        &env.state,
        conversation.id,
        customer,
        "Gửi bạn ảnh lỗi",
        Some(chat::Upload {
            name: "loi.png".into(),
            bytes: attachment.clone(),
        }),
    )
    .await
    .unwrap();
    let (att_id, _) = att.unwrap();
    let chat_path: String = sqlx::query_scalar("SELECT path FROM chat_attachments WHERE id = $1")
        .bind(att_id)
        .fetch_one(db)
        .await
        .unwrap();
    assert_eq!(chat_path, chat::attachment_key(conversation.id, att_id));
    assert_eq!(
        env.files().get(&chat_path).await.unwrap().unwrap(),
        attachment
    );
    assert!(!env.packages().exists(&chat_path).await.unwrap());
    // Quét đính kèm đọc lại từ nơi lưu tệp riêng tư.
    chat::scan_attachment(&env.state, att_id).await;
    let scanned: String =
        sqlx::query_scalar("SELECT scan_status FROM chat_attachments WHERE id = $1")
            .bind(att_id)
            .fetch_one(db)
            .await
            .unwrap();
    assert_eq!(scanned, "clean");

    // --- `storage-migrate files` (design B8): tệp ghi trước thay đổi này nằm trên đĩa, dòng CSDL
    // giữ đường dẫn tuyệt đối. Chép lên nơi lưu, đổi CSDL sang khóa; chạy lại không chép gì.
    let legacy = env.dir.join("packages");
    let write = |rel: &str, bytes: &[u8]| {
        let p = legacy.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        p.to_string_lossy().into_owned()
    };
    let res = http
        .post(format!("{}v1/dev/apps/{app}/versions", env.base))
        .bearer_auth(&token)
        .header("content-type", "text/plain; charset=utf-8")
        .body(manifest(&app, "1.1.0"))
        .send()
        .await
        .unwrap();
    let old_version: Uuid = res.json::<serde_json::Value>().await.unwrap()["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let old_zip = b"PK goi cu tren dia".to_vec();
    let old_zip_path = write(&format!("{app}/1.1.0/windows-x64.zip"), &old_zip);
    sqlx::query(
        "INSERT INTO app_packages (version_id, platform, sha256, size_bytes, storage_path)
         VALUES ($1, 'windows-x64', $2, $3, $4)",
    )
    .bind(old_version)
    .bind(sha256_hex(&old_zip))
    .bind(old_zip.len() as i64)
    .bind(&old_zip_path)
    .execute(db)
    .await
    .unwrap();
    let old_spec = b"tep don cu".to_vec();
    let old_spec_path = write(&format!("orders/{}/files/cu", order.id), &old_spec);
    let old_file = orders::add_file(
        db,
        order.id,
        None,
        "cu.txt",
        &old_spec_path,
        old_spec.len() as u64,
        &sha256_hex(&old_spec),
    )
    .await
    .unwrap();
    let old_att_path = write(&format!("chat/{}/{att_id}", conversation.id), &attachment);
    sqlx::query("UPDATE chat_attachments SET path = $2 WHERE id = $1")
        .bind(att_id)
        .bind(&old_att_path)
        .execute(db)
        .await
        .unwrap();
    let handover = b"PK ban giao cu".to_vec();
    write(&format!("orders/{}/handover.zip", order.id), &handover);

    let first = storage::migrate_files(&env.state, |_| {}).await.unwrap();
    assert!(
        first.copied >= 3 && first.copied + first.skipped >= 4,
        "{first:?}"
    );
    let old_key = storage::package_key(&app, "1.1.0", "windows-x64");
    let path: String =
        sqlx::query_scalar("SELECT storage_path FROM app_packages WHERE version_id = $1")
            .bind(old_version)
            .fetch_one(db)
            .await
            .unwrap();
    assert_eq!(path, old_key);
    assert_eq!(
        env.packages().get(&old_key).await.unwrap().unwrap(),
        old_zip
    );
    let path: String = sqlx::query_scalar("SELECT path FROM order_files WHERE id = $1")
        .bind(old_file)
        .fetch_one(db)
        .await
        .unwrap();
    assert_eq!(path, orders::file_key(order.id, old_file));
    assert_eq!(env.files().get(&path).await.unwrap().unwrap(), old_spec);
    let path: String = sqlx::query_scalar("SELECT path FROM chat_attachments WHERE id = $1")
        .bind(att_id)
        .fetch_one(db)
        .await
        .unwrap();
    assert_eq!(path, chat::attachment_key(conversation.id, att_id));
    let order_row = orders::get(db, order.id).await.unwrap();
    assert_eq!(
        env.files()
            .get(&orders::handover_key(&order_row))
            .await
            .unwrap()
            .unwrap(),
        handover
    );
    // Tệp trên đĩa còn nguyên (xóa volume sau khi chạy ổn).
    assert!(Path::new(&old_zip_path).exists());
    let again = storage::migrate_files(&env.state, |_| {}).await.unwrap();
    assert_eq!(again.copied, 0, "{again:?}");

    // --- Scenario "Kiểm tra tự động đọc từ Blob" (EICAR): tài khoản riêng, vì mã độc khóa tài
    // khoản nhà phát triển.
    let (_, bad_token, bad_app) = env.developer("blobbad").await;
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
    let bad = env
        .f_dev_publish(&bad_token, &manifest(&bad_app, "1.0.0"), &infected, None)
        .await;
    let bad_key = format!("{bad_app}/1.0.0/{bad_app}-1.0.0-windows-x64.zip");
    assert!(env.packages().exists(&bad_key).await.unwrap());
    review::process_due(&env.state).await.unwrap();
    let (status, _, note) = version_state(&env.state, bad).await;
    assert_eq!(status, "rejected");
    assert!(
        note.starts_with("Bị từ chối: mã độc") && note.contains("data/eicar.com"),
        "{note}"
    );
    assert!(env.temp_files().is_empty(), "{:?}", env.temp_files());
}

#[tokio::test]
async fn packages_and_private_files_on_disk() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    scenarios(Env::new(None).await).await;
}

#[tokio::test]
async fn packages_and_private_files_on_blob() {
    if !ready() {
        return;
    }
    let Some(blob) = azurite() else {
        return;
    };
    let _serial = SERIAL.lock().await;
    scenarios(Env::new(Some(blob)).await).await;
}

#[tokio::test]
async fn platform_app_ids_are_reserved() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let env = Env::new(None).await;
    let (m, _, _) = env.developer("reserved").await;
    for id in ["vietlauncher", "f-launcher", "f-devkit"] {
        let err = developer::create_app(&env.state, &m, id, "Trùng", false, "")
            .await
            .err()
            .expect("mã app dành cho nền tảng");
        assert!(format!("{err:?}").contains("dành cho bản dựng"), "{err:?}");
    }
}
