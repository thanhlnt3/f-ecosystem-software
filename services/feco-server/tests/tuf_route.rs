//! `GET`/`HEAD /tuf/*` (thay đổi blob-storage-for-distribution, design B4): kho TUF qua máy chủ,
//! với thư mục trên đĩa (`FsStore`) và với Blob (Azurite, khi có `FECO_TEST_AZURITE=1`, xem
//! `scripts/azurite.sh`). Không cần PostgreSQL.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use feco_config::Config;
use feco_server::{router, AppState};
use feco_tuf::feco_storage::Store;
use feco_tuf::{keys, Change, Client, Expiry, InitKeys, Outcome, Repo, TargetMeta};
use http_body_util::BodyExt;
use tower::ServiceExt;

const APP_ZIP: &str = "route-1.0.0-windows-x64.zip";
const CONTENT: &[u8] = b"Route 1.0.0: noi dung goi";

/// Khóa ký và biến cấu hình chung.
struct Keys {
    paths: Vec<PathBuf>,
    public: Vec<feco_tuf::Key>,
}

async fn keys(dir: &Path) -> Keys {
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
    Keys { paths, public }
}

fn base_vars(dir: &Path, k: &Keys) -> HashMap<String, String> {
    let sign = k.paths[1..]
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(",");
    [
        ("FECO_ENV", "dev".to_owned()),
        ("FECO_TUF_SIGN_KEYS", sign),
        (
            "FECO_PACKAGE_DIR",
            dir.join("packages").to_string_lossy().into_owned(),
        ),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect()
}

/// Dựng kho và phát hành một gói.
async fn publish(repo: &Repo, dir: &Path, k: &Keys) {
    let signers: Vec<_> = k.paths.iter().map(keys::source).collect();
    repo.init(
        &InitKeys {
            root: vec![k.public[0].clone()],
            root_threshold: 1,
            targets: vec![k.public[1].clone()],
            snapshot: vec![k.public[2].clone()],
            timestamp: vec![k.public[3].clone()],
        },
        &signers,
        Expiry::default(),
        jiff::Timestamp::now(),
    )
    .await
    .unwrap();
    let file = dir.join("route.zip");
    std::fs::write(&file, CONTENT).unwrap();
    let change = Change::Publish {
        file,
        name: APP_ZIP.into(),
        meta: TargetMeta {
            app: "route".into(),
            version: "1.0.0".into(),
            platform: "windows-x64".into(),
            ..Default::default()
        },
        length: None,
        sha256: None,
        source: None,
    };
    let out = repo
        .apply(
            &[vec![change]],
            &signers,
            Expiry::default(),
            jiff::Timestamp::now(),
        )
        .await
        .unwrap();
    assert_eq!(out, vec![Outcome::Applied]);
}

async fn call(
    state: &Arc<AppState>,
    method: &str,
    uri: &str,
    inm: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(v) = inm {
        req = req.header(header::IF_NONE_MATCH, v);
    }
    let res = router(state.clone())
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, headers, body)
}

async fn call_range(
    state: &Arc<AppState>,
    uri: &str,
    range: &str,
    if_range: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut req = Request::builder()
        .method("GET")
        .uri(uri)
        .header(header::RANGE, range);
    if let Some(v) = if_range {
        req = req.header(header::IF_RANGE, v);
    }
    let res = router(state.clone())
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, headers, body)
}

/// Các kiểm tra chung cho một máy chủ có kho đã phát hành [`APP_ZIP`] trong `store`.
async fn check_route(state: Arc<AppState>, store: Arc<dyn Store>, dir: &Path) {
    // Metadata: đúng nội dung đang lưu, có ETag, timestamp không cache.
    let stored = store.get("metadata/timestamp.json").await.unwrap().unwrap();
    let (status, h, body) = call(&state, "GET", "/tuf/metadata/timestamp.json", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, stored.to_vec());
    assert_eq!(h[header::CONTENT_LENGTH], stored.len().to_string().as_str());
    assert_eq!(h[header::CACHE_CONTROL], "no-cache");
    assert_eq!(h[header::CONTENT_TYPE], "application/json");
    let etag = h[header::ETAG].to_str().unwrap().to_owned();
    assert!(etag.starts_with('"'), "{etag}");

    // If-None-Match khớp: 304 không có nội dung.
    let (status, h, body) = call(&state, "GET", "/tuf/metadata/timestamp.json", Some(&etag)).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
    assert_eq!(h[header::ETAG].to_str().unwrap(), etag);
    let (status, ..) = call(
        &state,
        "GET",
        "/tuf/metadata/timestamp.json",
        Some("\"khac\""),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Metadata có số phiên bản: không bao giờ đổi.
    let (status, h, _) = call(&state, "GET", "/tuf/metadata/1.root.json", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(h[header::CACHE_CONTROL]
        .to_str()
        .unwrap()
        .contains("immutable"));

    // Target: HEAD có độ dài, không nội dung; GET đúng nội dung.
    let target = store
        .list("targets/")
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.ends_with(APP_ZIP))
        .expect("target đã phát hành");
    let uri = format!("/tuf/{target}");
    let (status, h, body) = call(&state, "HEAD", &uri, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        h[header::CONTENT_LENGTH],
        CONTENT.len().to_string().as_str()
    );
    assert!(body.is_empty());
    let (status, h, body) = call(&state, "GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, CONTENT);
    assert_eq!(h[header::ACCEPT_RANGES], "bytes");
    let etag = h[header::ETAG].to_str().unwrap().to_owned();

    // Tải tiếp sau khi bị ngắt (lỗi "Đang ngoại tuyến … TimedOut" khi tải gói 100 MB): `Range`
    // trả đúng phần còn thiếu với 206.
    let len = CONTENT.len();
    let (status, h, body) = call_range(&state, &uri, "bytes=6-", None).await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body, &CONTENT[6..]);
    assert_eq!(
        h[header::CONTENT_RANGE],
        format!("bytes 6-{}/{len}", len - 1).as_str()
    );
    assert_eq!(h[header::CONTENT_LENGTH], (len - 6).to_string().as_str());
    let (status, _, body) = call_range(&state, &uri, "bytes=0-4", Some(&etag)).await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body, &CONTENT[..5]);
    // Tệp đã đổi so với phần client đang có (`If-Range` khác): cả tệp.
    let (status, _, body) = call_range(&state, &uri, "bytes=6-", Some("\"khac\"")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, CONTENT);
    let (status, h, body) = call_range(&state, &uri, &format!("bytes={len}-"), None).await;
    assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(h[header::CONTENT_RANGE], format!("bytes */{len}").as_str());
    assert!(body.is_empty());
    // Metadata không nhận `Range`.
    let (status, h, _) =
        call_range(&state, "/tuf/metadata/timestamp.json", "bytes=1-", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(h.get(header::ACCEPT_RANGES).is_none());

    // Không có, hay đường dẫn lạ: 404, không liệt kê.
    for uri in [
        "/tuf/metadata/99.root.json",
        "/tuf/metadata/",
        "/tuf/targets/",
        "/tuf/",
        "/tuf/metadata/..%2F..%2Fkeys%2Froot-1.pk8",
        "/tuf/metadata/../../keys/root-1.pk8",
        "/tuf/.feco-tuf.lock",
        "/tuf/keys/root-1.pk8",
        "/tuf/metadata/a/b.json",
    ] {
        let (status, ..) = call(&state, "GET", uri, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }

    // Scenario "Launcher đồng bộ qua máy chủ": client TUF của launcher đọc qua HTTP.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(state).into_make_service_with_connect_info::<std::net::SocketAddr>();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let base = format!("http://{addr}/tuf");
    let root = store.get("metadata/1.root.json").await.unwrap().unwrap();
    let client = Client::new(
        root.to_vec(),
        url::Url::parse(&format!("{base}/metadata/")).unwrap(),
        url::Url::parse(&format!("{base}/targets/")).unwrap(),
        dir.join("launcher"),
    );
    let synced = client.sync().await.unwrap();
    assert!(synced.targets.contains_key(APP_ZIP));
    let dest = dir.join("downloaded.zip");
    client.download_to(APP_ZIP, &dest).await.unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), CONTENT);
    server.abort();
}

#[tokio::test]
async fn serves_the_repo_from_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let k = keys(dir).await;
    let repo = Repo::open(dir.join("tuf"));
    publish(&repo, dir, &k).await;
    let mut vars = base_vars(dir, &k);
    vars.insert(
        "FECO_TUF_REPO".into(),
        dir.join("tuf").to_string_lossy().into_owned(),
    );
    let state = Arc::new(AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap());
    // Tệp khóa của kho trên đĩa không được phục vụ.
    assert!(dir.join("tuf").join(".feco-tuf.lock").exists());
    check_route(state, repo.store().clone(), dir).await;
}

#[tokio::test]
async fn no_repo_is_not_found() {
    let vars: HashMap<String, String> = [("FECO_ENV", "dev")]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    let state = Arc::new(AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap());
    let (status, ..) = call(&state, "GET", "/tuf/metadata/timestamp.json", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// `Store` lỗi (ở đây: SAS đã hết hạn): 503, không lộ SAS.
#[tokio::test]
async fn store_errors_are_unavailable() {
    let tmp = tempfile::tempdir().unwrap();
    for c in ["downloads", "tuf", "files"] {
        std::fs::write(
            tmp.path().join(format!("{c}.sas")),
            "sv=2022-11-02&se=2020-01-01T00%3A00Z&sp=r&sig=bimat",
        )
        .unwrap();
    }
    let vars: HashMap<String, String> = [
        ("FECO_ENV", "dev"),
        ("FECO_STORAGE", "blob"),
        (
            "FECO_DOWNLOADS_BASE_URL",
            "https://acct.blob.core.windows.net/downloads",
        ),
        ("FECO_BLOB_SAS_DIR", tmp.path().to_str().unwrap()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect();
    let state = Arc::new(AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap());
    let (status, h, body) = call(&state, "GET", "/tuf/metadata/timestamp.json", None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(h.contains_key(header::RETRY_AFTER));
    let body = String::from_utf8(body).unwrap();
    assert!(!body.contains("bimat") && !body.contains("sas"), "{body}");
}

/// Kho trên Blob (gốc container `files` của Azurite, container xóa được nên test dọn được).
#[tokio::test]
async fn serves_the_repo_from_blob() {
    if std::env::var("FECO_TEST_AZURITE").ok().as_deref() != Some("1") {
        eprintln!("bỏ qua: đặt FECO_TEST_AZURITE=1 (xem scripts/azurite.sh) để chạy với Blob");
        return;
    }
    let base = std::env::var("FECO_TEST_BLOB_BASE_URL").expect("FECO_TEST_BLOB_BASE_URL");
    let sas_dir = std::env::var("FECO_TEST_BLOB_SAS_DIR").expect("FECO_TEST_BLOB_SAS_DIR");
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let k = keys(dir).await;
    let mut vars = base_vars(dir, &k);
    for (key, v) in [
        ("FECO_STORAGE", "blob".to_owned()),
        ("FECO_DOWNLOADS_BASE_URL", format!("{base}/downloads")),
        ("FECO_BLOB_TUF_CONTAINER", "files".to_owned()),
        ("FECO_BLOB_FILES_CONTAINER", "tuf".to_owned()),
        ("FECO_BLOB_SCREENSHOTS_CONTAINER", "tuf".to_owned()),
        ("FECO_BLOB_SAS_DIR", sas_dir),
    ] {
        vars.insert(key.into(), v);
    }
    let state = Arc::new(AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap());
    let store: Arc<dyn Store> = state.blob.as_ref().unwrap().tuf.clone();
    let clean = || async {
        for prefix in ["metadata/", "targets/"] {
            for path in store.list(prefix).await.unwrap() {
                store.delete(&path).await.unwrap();
            }
        }
    };
    clean().await;
    let repo = Repo::on_store(store.clone());
    publish(&repo, dir, &k).await;
    // Blob lưu Cache-Control khi ghi.
    let (_, h, _) = call(&state, "GET", "/tuf/metadata/timestamp.json", None).await;
    assert_eq!(h[header::CACHE_CONTROL], "no-cache");
    check_route(state, store.clone(), dir).await;
    clean().await;
}

/// Scenario "Chuyển kho đang dùng" và "Chạy lại lệnh chuyển" (`veco-catalog storage-migrate tuf`,
/// design B8) từ kho trên đĩa sang `dst`.
async fn check_migrate(dst: Arc<dyn Store>, dir: &Path) {
    use feco_server::storage::migrate_tuf;
    let k = keys(dir).await;
    let disk = Repo::open(dir.join("tuf"));
    publish(&disk, dir, &k).await;
    let src: Arc<dyn Store> = disk.store().clone();

    let mut copied = Vec::new();
    let first = migrate_tuf(src.clone(), dst.clone(), |p| copied.push(p.to_owned()))
        .await
        .unwrap();
    assert_eq!(first.skipped, 0);
    assert_eq!(
        first.targets, 1,
        "gói đã phát hành (không tính danh sách thu hồi)"
    );
    assert_eq!(
        copied.last().unwrap(),
        "metadata/timestamp.json",
        "timestamp sau cùng"
    );
    let first_meta = copied
        .iter()
        .position(|p| p.starts_with("metadata/"))
        .unwrap();
    assert!(
        copied[..first_meta]
            .iter()
            .all(|p| p.starts_with("targets/")),
        "target trước metadata"
    );
    assert_eq!(first.copied, copied.len());
    for path in &copied {
        assert_eq!(
            dst.get(path).await.unwrap().unwrap(),
            src.get(path).await.unwrap().unwrap(),
            "{path}"
        );
    }
    // Kho trên Blob dùng được: client đồng bộ và tải gói.
    let root = src.get("metadata/1.root.json").await.unwrap().unwrap();
    let client = Client::for_repo(&Repo::on_store(dst.clone()), root.to_vec(), dir.join("c1"));
    assert!(client.sync().await.unwrap().targets.contains_key(APP_ZIP));
    assert_eq!(client.download(APP_ZIP).await.unwrap(), CONTENT);

    // Chạy lại: không chép gì.
    let again = migrate_tuf(src.clone(), dst.clone(), |_| {}).await.unwrap();
    assert_eq!((again.copied, again.skipped), (0, first.copied));

    // Kho trên Blob đã được ký tiếp: chạy lại không lùi timestamp.json.
    let signers: Vec<_> = k.paths.iter().map(keys::source).collect();
    let blob_repo = Repo::on_store(dst.clone());
    blob_repo
        .refresh(&signers, Expiry::default(), jiff::Timestamp::now())
        .await
        .unwrap();
    let newer = dst.get("metadata/timestamp.json").await.unwrap().unwrap();
    let after = migrate_tuf(src.clone(), dst.clone(), |_| {}).await.unwrap();
    assert_eq!(after.copied, 0);
    assert_eq!(
        dst.get("metadata/timestamp.json").await.unwrap().unwrap(),
        newer
    );
}

#[tokio::test]
async fn migrate_to_another_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let dst_dir = dir.join("dst");
    let dst: Arc<dyn Store> = Arc::new(feco_tuf::feco_storage::FsStore::new(&dst_dir));
    check_migrate(dst.clone(), dir).await;

    // Target trên đích khác nội dung: dừng với lỗi, không ghi đè.
    let target = dst
        .list("targets/")
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.ends_with(APP_ZIP))
        .unwrap();
    std::fs::write(dst_dir.join(&target), b"khac").unwrap();
    let src: Arc<dyn Store> = Repo::open(dir.join("tuf")).store().clone();
    let err = feco_server::storage::migrate_tuf(src, dst, |_| {})
        .await
        .unwrap_err();
    assert!(err.contains("không ghi đè"), "{err}");
    assert_eq!(std::fs::read(dst_dir.join(&target)).unwrap(), b"khac");
}

#[tokio::test]
async fn migrate_to_blob() {
    if std::env::var("FECO_TEST_AZURITE").ok().as_deref() != Some("1") {
        eprintln!("bỏ qua: đặt FECO_TEST_AZURITE=1 (xem scripts/azurite.sh) để chạy với Blob");
        return;
    }
    use feco_tuf::feco_storage::{BlobStore, PrefixedStore, Sas};
    let base = std::env::var("FECO_TEST_BLOB_BASE_URL").expect("FECO_TEST_BLOB_BASE_URL");
    let sas_dir = std::env::var("FECO_TEST_BLOB_SAS_DIR").expect("FECO_TEST_BLOB_SAS_DIR");
    // Container `tuf` thật (racwl, không xóa): mỗi lần chạy một thư mục con riêng.
    let blob: Arc<dyn Store> = Arc::new(
        BlobStore::new(
            url::Url::parse(&base).unwrap(),
            "tuf",
            Sas::File(Path::new(&sas_dir).join("tuf.sas")),
        )
        .unwrap(),
    );
    let prefix = format!("migrate-{}", uuid::Uuid::new_v4().simple());
    let dst: Arc<dyn Store> = Arc::new(PrefixedStore::new(blob, &prefix).unwrap());
    let tmp = tempfile::tempdir().unwrap();
    check_migrate(dst.clone(), tmp.path()).await;
    // Blob lưu SHA-256 và Cache-Control khi chép.
    let target = dst
        .list("targets/")
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.ends_with(APP_ZIP))
        .unwrap();
    let meta = dst.head(&target).await.unwrap().unwrap();
    assert!(meta.sha256.is_some());
    assert!(meta.cache_control.unwrap().contains("immutable"));
}

/// Phát hành thêm một bản VietLauncher vào kho đã dựng.
async fn publish_launcher(
    repo: &Repo,
    dir: &Path,
    k: &Keys,
    version: &str,
    content: &[u8],
) -> String {
    let signers: Vec<_> = k.paths.iter().map(keys::source).collect();
    let name = format!("vietlauncher-{version}-windows-x64.zip");
    let file = dir.join(&name);
    std::fs::write(&file, content).unwrap();
    let change = Change::Publish {
        file,
        name: name.clone(),
        meta: TargetMeta {
            app: "feco-launcher".into(),
            version: version.into(),
            platform: "windows-x64".into(),
            ..Default::default()
        },
        length: None,
        sha256: None,
        source: None,
    };
    let out = repo
        .apply(
            &[vec![change]],
            &signers,
            Expiry::default(),
            jiff::Timestamp::now(),
        )
        .await
        .unwrap();
    assert_eq!(out, vec![Outcome::Applied]);
    name
}

/// Scenario "Bản mới nhất trong kho phân phối" (thay đổi launcher-open-from-web, QUESTIONS 222):
/// `/download/windows` tải bản VietLauncher mới nhất trong kho TUF của máy chủ, không cần cấu
/// hình địa chỉ; phát hành bản mới thì trang tải đổi theo ngay; nền tảng chưa có bản
/// thì chuyển về `/download`.
#[tokio::test]
async fn download_page_serves_the_latest_launcher_from_the_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let k = keys(dir).await;
    let repo = Repo::open(dir.join("tuf"));
    publish(&repo, dir, &k).await;
    publish_launcher(&repo, dir, &k, "0.0.9", b"VietLauncher 0.0.9").await;
    let mut vars = base_vars(dir, &k);
    vars.insert(
        "FECO_TUF_REPO".into(),
        dir.join("tuf").to_string_lossy().into_owned(),
    );
    let state = Arc::new(AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap());

    let file_url = |name: &str, content: &[u8]| {
        format!(
            "/tuf/targets/{}.{name}",
            feco_tuf::feco_storage::sha256_hex(content)
        )
    };
    let started = |body: &[u8]| String::from_utf8(body.to_vec()).unwrap();

    let (status, _, body) = call(&state, "GET", "/download/windows", None).await;
    assert_eq!(status, StatusCode::OK);
    let url = file_url("vietlauncher-0.0.9-windows-x64.zip", b"VietLauncher 0.0.9");
    assert!(
        started(&body).contains(&format!(r#"content="1;url={url}""#)),
        "{}",
        started(&body)
    );
    let (status, h, file) = call(&state, "GET", &url, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(file, b"VietLauncher 0.0.9");
    // Trình duyệt lưu tệp bằng tên gốc, không kèm mã băm.
    assert_eq!(
        h[header::CONTENT_DISPOSITION],
        "attachment; filename=\"vietlauncher-0.0.9-windows-x64.zip\""
    );
    let (_, h, _) = call(&state, "GET", "/tuf/metadata/timestamp.json", None).await;
    assert!(h.get(header::CONTENT_DISPOSITION).is_none());

    // Bản mới (0.0.10 mới hơn 0.0.9 theo semver) có trên trang tải ngay sau khi ký.
    publish_launcher(&repo, dir, &k, "0.0.10", b"VietLauncher 0.0.10").await;
    let (_, _, body) = call(&state, "GET", "/download/windows", None).await;
    let url = file_url(
        "vietlauncher-0.0.10-windows-x64.zip",
        b"VietLauncher 0.0.10",
    );
    assert!(started(&body).contains(&format!(r#"content="1;url={url}""#)));

    // Chọn đúng nền tảng trong danh sách bản (`/download/{nền tảng}`).
    let (status, _, body) = call(&state, "GET", "/download/windows-x64", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(started(&body).contains(&format!(r#"content="1;url={url}""#)));
    let (status, _, _) = call(&state, "GET", "/download/macos-x64", None).await;
    assert_eq!(status, StatusCode::SEE_OTHER);

    // Chưa có bản Linux: về trang chọn.
    let (status, h, _) = call(&state, "GET", "/download/linux", None).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(h[header::LOCATION], "/download");
}
