//! Kiểm chuỗi tin cậy đầu-cuối: máy chủ ký bằng `Repo`, launcher giả lập xác minh bằng `Client`
//! (cả hai dùng `tough`). Mỗi test dùng một kho riêng và chạy hai lần (thay đổi
//! blob-storage-for-distribution, design B9): kho trong thư mục tạm (`FsStore`, module `fs_store`),
//! và kho trên Blob (Azurite, container `tuf`, module `azurite`) khi có `FECO_TEST_AZURITE=1`
//! (`scripts/azurite.sh up` in các biến cần đặt).

use bytes::Bytes;
use feco_storage::{sha256_hex, Fault, FaultyStore, PutOptions, Source, Store};
use feco_tuf::client::SYNC_INTERVAL;
use feco_tuf::{
    keys, Client, Error, Expiry, InitKeys, Key, Repo, RoleType, RootChange, TargetMeta,
};
use jiff::{SignedDuration, Timestamp};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;
use tough::key_source::KeySource;

/// Nơi lưu kho của một test.
#[derive(Clone, Copy, Debug)]
enum Backend {
    /// Thư mục tạm, mở bằng `Repo::open` (có khóa tệp, như CLI và máy dev).
    Fs,
    /// Một vùng riêng trong container Azurite đã cho, mở bằng `Repo::on_store` (như máy chủ).
    Azurite(&'static str),
}

impl Backend {
    /// Cùng loại lưu trữ, container khác (chỉ có nghĩa với Azurite).
    fn in_container(self, container: &'static str) -> Self {
        match self {
            Backend::Fs => Backend::Fs,
            Backend::Azurite(_) => Backend::Azurite(container),
        }
    }
}

fn azurite_enabled() -> bool {
    let on = std::env::var("FECO_TEST_AZURITE").ok().as_deref() == Some("1");
    if !on {
        eprintln!("bỏ qua: đặt FECO_TEST_AZURITE=1 (xem scripts/azurite.sh) để chạy với Blob");
    }
    on
}

/// Tiền tố riêng cho mỗi kho trong container dùng chung.
fn unique(name: &str) -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!(
        "tuf-test-{nanos}-{}-{}/{name}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}

#[cfg(feature = "blob")]
fn azurite_store(container: &str, name: &str) -> Arc<dyn Store> {
    use feco_storage::{BlobStore, PrefixedStore, Sas};
    let base = std::env::var("FECO_TEST_BLOB_BASE_URL").expect("FECO_TEST_BLOB_BASE_URL");
    let dir = std::env::var("FECO_TEST_BLOB_SAS_DIR").expect("FECO_TEST_BLOB_SAS_DIR");
    let blob = BlobStore::new(
        url::Url::parse(&base).expect("FECO_TEST_BLOB_BASE_URL"),
        container,
        Sas::File(PathBuf::from(dir).join(format!("{container}.sas"))),
    )
    .expect("BlobStore");
    Arc::new(PrefixedStore::new(Arc::new(blob), unique(name)).expect("vùng riêng"))
}

#[cfg(not(feature = "blob"))]
fn azurite_store(_container: &str, _name: &str) -> Arc<dyn Store> {
    unreachable!("test Azurite cần tính năng blob")
}

/// Kho mới, rỗng.
fn new_repo(backend: Backend, tmp: &Path, name: &str) -> Repo {
    match backend {
        Backend::Fs => Repo::open(tmp.join(name)),
        Backend::Azurite(container) => Repo::on_store(azurite_store(container, name)),
    }
}

struct Fixture {
    tmp: TempDir,
    repo: Repo,
    root: [PathBuf; 3],
    targets: PathBuf,
    snapshot: PathBuf,
    timestamp: PathBuf,
}

async fn new_key(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join("keys").join(format!("{name}.pk8"));
    keys::generate(&path).await.expect("tạo khóa");
    path
}

async fn public(path: &Path) -> Key {
    keys::public_key(keys::source(path).as_ref())
        .await
        .expect("khóa công khai")
}

fn signers(paths: &[&PathBuf]) -> Vec<Box<dyn KeySource>> {
    paths.iter().map(|p| keys::source(p.as_path())).collect()
}

impl Fixture {
    async fn new(backend: Backend) -> Self {
        let tmp = tempfile::tempdir().expect("thư mục tạm");
        let dir = tmp.path().to_path_buf();
        let root = [
            new_key(&dir, "root-1").await,
            new_key(&dir, "root-2").await,
            new_key(&dir, "root-3").await,
        ];
        let targets = new_key(&dir, "targets").await;
        let snapshot = new_key(&dir, "snapshot").await;
        let timestamp = new_key(&dir, "timestamp").await;
        let repo = new_repo(backend, &dir, "repo");
        let fixture = Self {
            tmp,
            repo,
            root,
            targets,
            snapshot,
            timestamp,
        };
        let init_keys = fixture.init_keys().await;
        // Buổi ký root đầu tiên: chỉ 2 trong 3 người giữ khóa root có mặt.
        fixture
            .repo
            .init(
                &init_keys,
                &signers(&[
                    &fixture.root[0],
                    &fixture.root[1],
                    &fixture.targets,
                    &fixture.snapshot,
                    &fixture.timestamp,
                ]),
                Expiry::default(),
                Timestamp::now(),
            )
            .await
            .expect("dựng kho");
        fixture
    }

    async fn init_keys(&self) -> InitKeys {
        InitKeys {
            root: vec![
                public(&self.root[0]).await,
                public(&self.root[1]).await,
                public(&self.root[2]).await,
            ],
            root_threshold: 2,
            targets: vec![public(&self.targets).await],
            snapshot: vec![public(&self.snapshot).await],
            timestamp: vec![public(&self.timestamp).await],
        }
    }

    /// Khóa của dịch vụ phát hành: targets (KMS) cùng snapshot và timestamp (trực tuyến).
    fn release_keys(&self) -> Vec<Box<dyn KeySource>> {
        signers(&[&self.targets, &self.snapshot, &self.timestamp])
    }

    fn online_keys(&self) -> Vec<Box<dyn KeySource>> {
        signers(&[&self.snapshot, &self.timestamp])
    }

    /// Launcher mới cài, tin `1.root.json` của kho, đọc thẳng store của kho.
    async fn client(&self, name: &str) -> Client {
        let root = self.raw("metadata/1.root.json").await;
        Client::for_repo(
            &self.repo,
            root.to_vec(),
            self.tmp.path().join("clients").join(name),
        )
    }

    async fn package(&self, name: &str, content: &[u8]) -> PathBuf {
        let dir = self.tmp.path().join("uploads");
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let path = dir.join(name);
        tokio::fs::write(&path, content).await.unwrap();
        path
    }

    async fn publish(&self, name: &str, app: &str, version: &str, content: &[u8]) {
        let file = self.package(name, content).await;
        self.repo
            .publish(
                &file,
                name,
                &meta(app, version),
                &self.release_keys(),
                Expiry::default(),
                Timestamp::now(),
            )
            .await
            .expect("phát hành target");
    }

    /// Nội dung một tệp của kho.
    async fn raw(&self, path: &str) -> Bytes {
        self.repo
            .store()
            .get(path)
            .await
            .unwrap()
            .unwrap_or_else(|| panic!("{path} không có trong kho"))
    }

    async fn exists(&self, path: &str) -> bool {
        self.repo.store().exists(path).await.unwrap()
    }

    /// Kẻ chiếm nơi lưu ghi thẳng một tệp (thay nếu đã có).
    async fn overwrite(&self, path: &str, bytes: impl Into<Bytes>) {
        let store = self.repo.store();
        let opts = PutOptions::default();
        match store.head(path).await.unwrap() {
            Some(m) => store.put_replace(path, bytes.into(), &m.etag, &opts).await,
            None => {
                store
                    .put_new(path, Source::Bytes(bytes.into()), &opts)
                    .await
            }
        }
        .unwrap();
    }

    /// Mọi tệp metadata hiện có.
    async fn metadata_files(&self) -> BTreeMap<String, Bytes> {
        let mut out = BTreeMap::new();
        for path in self.repo.store().list("metadata/").await.unwrap() {
            let bytes = self.raw(&path).await;
            out.insert(path, bytes);
        }
        out
    }
}

fn meta(app: &str, version: &str) -> TargetMeta {
    TargetMeta {
        app: app.into(),
        version: version.into(),
        platform: "windows-x64".into(),
        ..Default::default()
    }
}

fn tuf_error(err: &Error) -> String {
    match err.tuf() {
        Some(e) => format!("{e:?}"),
        None => format!("{err:?}"),
    }
}

/// Mỗi test chạy một lần với thư mục (`fs_store::…`) và một lần với Azurite (`azurite::…`).
macro_rules! on_both_stores {
    ($($name:ident),* $(,)?) => {
        mod fs_store {
            $(
                #[tokio::test]
                async fn $name() {
                    super::$name(super::Backend::Fs).await
                }
            )*
        }

        #[cfg(feature = "blob")]
        mod azurite {
            $(
                #[tokio::test]
                async fn $name() {
                    if !super::azurite_enabled() {
                        return;
                    }
                    super::$name(super::Backend::Azurite("tuf")).await
                }
            )*
        }
    };
}

on_both_stores!(
    listing_changes_keep_the_signed_file,
    init_requires_two_of_three_root_keys,
    published_target_is_verified_and_downloaded,
    tampered_package_is_rejected,
    tampered_or_foreign_metadata_is_rejected,
    rollback_to_older_metadata_is_rejected,
    frozen_metadata_expires_within_one_hour,
    revocation_reaches_client_on_next_hourly_sync,
    targets_key_rotation_drill,
    root_key_rotation_drill_needs_two_of_three,
    removed_app_leaves_the_catalog_without_a_revocation,
    app_icon_is_signed_with_its_targets,
    web_app_url_is_signed_and_checked,
    revoking_a_removed_target_still_blocks_it,
    maintain_renews_metadata_before_it_expires,
    batch_signs_once_and_rerun_is_harmless,
    interrupted_release_keeps_the_old_metadata,
    interrupted_root_rotation_can_be_resumed,
    publish_with_known_digest,
    publish_from_package_store,
    signing_keys_never_reach_the_store,
    older_version_stays_available_after_a_new_release,
    published_lists_live_targets_without_revoked_ones,
);

/// `Repo::published` (trang tải VietLauncher): liệt kê target đang phát hành kèm độ dài, SHA-256
/// đã ký và `custom`; bỏ target đã thu hồi và danh sách thu hồi.
async fn published_lists_live_targets_without_revoked_ones(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    assert!(fixture.repo.published().await.unwrap().is_empty());
    let old = "vietlauncher-0.0.9-windows-x64.zip";
    let new = "vietlauncher-0.0.10-windows-x64.zip";
    fixture
        .publish(old, "feco-launcher", "0.0.9", b"L 0.0.9")
        .await;
    fixture
        .publish(new, "feco-launcher", "0.0.10", b"L 0.0.10")
        .await;

    let mut all = fixture.repo.published().await.unwrap();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(all.len(), 2);
    let p = all.iter().find(|p| p.name == new).unwrap();
    assert_eq!(p.length, 8);
    assert_eq!(p.sha256, sha256_hex(b"L 0.0.10"));
    assert_eq!(p.meta, meta("feco-launcher", "0.0.10"));
    // Đường dẫn trả về trỏ đúng tệp trong kho.
    assert_eq!(&fixture.raw(&p.key()).await[..], b"L 0.0.10");

    fixture
        .repo
        .revoke(
            new,
            "Lỗi nghiêm trọng",
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    let names: Vec<_> = fixture
        .repo
        .published()
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, [old]);
}

const SOUNDLAB: &str = "soundlab-1.2.0-windows-x64.zip";

async fn init_requires_two_of_three_root_keys(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    let other = new_repo(backend, fixture.tmp.path(), "other");
    let err = other
        .init(
            &fixture.init_keys().await,
            &signers(&[
                &fixture.root[0],
                &fixture.targets,
                &fixture.snapshot,
                &fixture.timestamp,
            ]),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .expect_err("1/3 khóa root không đủ để dựng kho");
    assert!(err.to_string().contains("chưa đủ chữ ký"), "{err}");
    // Ký trước khi tải lên: lần dựng kho thất bại không để lại tệp nào.
    assert!(other.store().list("").await.unwrap().is_empty());

    let root = fixture.raw("metadata/1.root.json").await;
    let root: serde_json::Value = serde_json::from_slice(&root).unwrap();
    assert_eq!(root["signed"]["roles"]["root"]["threshold"], 2);
    assert_eq!(
        root["signed"]["roles"]["root"]["keyids"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(root["signatures"].as_array().unwrap().len(), 2);
    for role in ["targets", "snapshot", "timestamp"] {
        assert_eq!(root["signed"]["roles"][role]["threshold"], 1, "{role}");
    }
}

async fn published_target_is_verified_and_downloaded(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;

    let client = fixture.client("launcher").await;
    let state = client.sync().await.expect("đồng bộ");
    assert_eq!(state.root_version, 1);
    assert_eq!(state.targets_version, 2);
    let info = &state.targets[SOUNDLAB];
    assert_eq!(info.length, 14);
    assert_eq!(info.meta, Some(meta("soundlab", "1.2.0")));
    assert!(state.revocations.is_empty());
    assert_eq!(client.download(SOUNDLAB).await.unwrap(), b"SoundLab 1.2.0");

    // Không thay được nội dung của một phiên bản đã phát hành.
    let file = fixture.package("again.zip", b"khac").await;
    let err = fixture
        .repo
        .publish(
            &file,
            SOUNDLAB,
            &meta("soundlab", "1.2.0"),
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .expect_err("trùng tên target");
    assert!(err.to_string().contains("đã tồn tại"), "{err}");

    // Tên target có thư mục con hoặc ký tự lạ bị từ chối.
    let err = fixture
        .repo
        .publish(
            &file,
            "../evil.zip",
            &meta("evil", "1"),
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .expect_err("tên target không hợp lệ");
    assert!(err.to_string().contains("không hợp lệ"), "{err}");

    // Thiếu khóa targets thì không phát hành được.
    let err = fixture
        .repo
        .publish(
            &file,
            "soundlab-1.3.0-windows-x64.zip",
            &meta("soundlab", "1.3.0"),
            &fixture.online_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .expect_err("thiếu khóa targets");
    assert!(err.to_string().contains("thiếu khóa targets"), "{err}");
}

async fn tampered_package_is_rejected(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let client = fixture.client("launcher").await;
    let info = client.sync().await.unwrap().targets[SOUNDLAB].clone();
    let stored = Repo::target_key(SOUNDLAB, &info.sha256);

    // Cùng độ dài, khác nội dung: sai SHA-256.
    fixture.overwrite(&stored, &b"SoundLab 6.6.6"[..]).await;
    let err = client.download(SOUNDLAB).await.expect_err("sai hash");
    assert!(tuf_error(&err).contains("HashMismatch"), "{err:?}");

    // Dài hơn độ dài đã ký.
    fixture
        .overwrite(&stored, &b"SoundLab 1.2.0 + malware"[..])
        .await;
    client.download(SOUNDLAB).await.expect_err("vượt độ dài");

    // Tải thẳng vào file: file không khớp bị xóa.
    let dest = fixture.tmp.path().join("download.zip");
    client
        .download_to(SOUNDLAB, &dest)
        .await
        .expect_err("gói bị sửa");
    assert!(!dest.exists(), "file không khớp phải bị xóa");
    fixture.overwrite(&stored, &b"SoundLab 1.2.0"[..]).await;
    assert_eq!(client.download_to(SOUNDLAB, &dest).await.unwrap(), 14);
    assert_eq!(std::fs::read(&dest).unwrap(), b"SoundLab 1.2.0");
}

async fn tampered_or_foreign_metadata_is_rejected(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let targets_path = "metadata/2.targets.json";
    let original = String::from_utf8(fixture.raw(targets_path).await.to_vec()).unwrap();

    // Sửa độ dài trong targets.json đã ký.
    let edited = original.replace("\"length\": 14", "\"length\": 15");
    assert_ne!(edited, original);
    fixture.overwrite(targets_path, edited).await;
    let err = fixture
        .client("a")
        .await
        .sync()
        .await
        .expect_err("metadata bị sửa");
    // snapshot.json ghi SHA-256 của targets.json, nên bản bị sửa không khớp hash.
    assert!(tuf_error(&err).contains("HashMismatch"), "{err:?}");
    fixture.overwrite(targets_path, original).await;
    fixture.client("b").await.sync().await.expect("khôi phục");

    // Kẻ tấn công dựng kho riêng bằng khóa của mình rồi thay metadata (trừ root).
    let attacker = Fixture::new(backend).await;
    attacker
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 6.6.6")
        .await;
    for file in ["2.targets.json", "2.snapshot.json", "timestamp.json"] {
        let path = format!("metadata/{file}");
        fixture.overwrite(&path, attacker.raw(&path).await).await;
    }
    let err = fixture
        .client("c")
        .await
        .sync()
        .await
        .expect_err("chữ ký lạ");
    let detail = tuf_error(&err);
    assert!(detail.contains("Verify"), "{detail}");
}

async fn rollback_to_older_metadata_is_rejected(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let backup = fixture.metadata_files().await;

    fixture
        .publish(
            "soundlab-1.2.1-windows-x64.zip",
            "soundlab",
            "1.2.1",
            b"SoundLab 1.2.1",
        )
        .await;
    let client = fixture.client("launcher").await;
    assert_eq!(client.sync().await.unwrap().targets_version, 3);

    // Máy chủ bị chiếm phục vụ lại metadata cũ (hợp lệ chữ ký, chưa hết hạn).
    for (path, bytes) in backup {
        fixture.overwrite(&path, bytes).await;
    }
    let err = client.sync().await.expect_err("rollback");
    assert!(tuf_error(&err).contains("OlderMetadata"), "{err:?}");
}

async fn frozen_metadata_expires_within_one_hour(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let now = Timestamp::now();
    let state = fixture.client("fresh").await.sync().await.unwrap();
    assert!(state.expires <= now + SignedDuration::from_hours(1) + SignedDuration::from_mins(1));

    // Metadata được ký lần cuối cách đây 2 giờ và không được làm mới (bị "đóng băng").
    fixture
        .repo
        .refresh(
            &fixture.online_keys(),
            Expiry::default(),
            now - SignedDuration::from_hours(2),
        )
        .await
        .unwrap();
    let err = fixture
        .client("frozen")
        .await
        .sync()
        .await
        .expect_err("metadata hết hạn");
    assert!(tuf_error(&err).contains("ExpiredMetadata"), "{err:?}");

    // Ký lại timestamp bằng khóa trực tuyến (không cần khóa targets) là hết lỗi.
    fixture
        .repo
        .refresh(&fixture.online_keys(), Expiry::default(), Timestamp::now())
        .await
        .unwrap();
    let state = fixture.client("frozen").await.sync().await.unwrap();
    assert_eq!(state.targets_version, 2);
    assert_eq!(state.timestamp_version, 4);

    // Gia hạn targets khi không có phát hành mới: cần khóa targets, nội dung giữ nguyên.
    fixture
        .repo
        .resign(&fixture.online_keys(), Expiry::default(), Timestamp::now())
        .await
        .expect_err("thiếu khóa targets");
    fixture
        .repo
        .resign(&fixture.release_keys(), Expiry::default(), Timestamp::now())
        .await
        .unwrap();
    let state = fixture.client("frozen").await.sync().await.unwrap();
    assert_eq!(state.targets_version, 3);
    assert!(state.targets.contains_key(SOUNDLAB));
}

async fn revocation_reaches_client_on_next_hourly_sync(backend: Backend) {
    assert_eq!(SYNC_INTERVAL.as_secs(), 3600);
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let client = fixture.client("launcher").await;
    assert!(client.sync().await.unwrap().targets.contains_key(SOUNDLAB));

    let revocation = fixture
        .repo
        .revoke(
            SOUNDLAB,
            "Phát hiện mã độc",
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    assert_eq!(revocation.app.as_deref(), Some("soundlab"));
    assert_eq!(revocation.version.as_deref(), Some("1.2.0"));

    // Lần đồng bộ kế tiếp (tối đa SYNC_INTERVAL sau khi thu hồi).
    let state = client.sync().await.unwrap();
    assert!(!state.targets.contains_key(SOUNDLAB));
    let seen = state.revocation(SOUNDLAB).expect("lý do thu hồi");
    assert_eq!(seen.reason, "Phát hiện mã độc");
    let err = client.download(SOUNDLAB).await.expect_err("đã thu hồi");
    assert!(err.to_string().contains("thu hồi"), "{err}");

    // Không phát hành lại được cùng tên, không thu hồi lại được.
    let file = fixture.package("x.zip", b"x").await;
    fixture
        .repo
        .publish(
            &file,
            SOUNDLAB,
            &meta("soundlab", "1.2.0"),
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .expect_err("tên đã thu hồi");
    fixture
        .repo
        .revoke(
            SOUNDLAB,
            "lần hai",
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .expect_err("đã thu hồi rồi");
}

async fn targets_key_rotation_drill(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let client = fixture.client("launcher").await;
    client.sync().await.unwrap();

    let new_targets = new_key(fixture.tmp.path(), "targets-2").await;
    let draft = fixture
        .repo
        .draft_root_update(
            &[RootChange {
                role: RoleType::Targets,
                keys: vec![public(&new_targets).await],
                threshold: 1,
            }],
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    let signed = draft
        .sign(&signers(&[&fixture.root[0], &fixture.root[2]]))
        .await
        .unwrap();
    fixture
        .repo
        .rotate(
            &draft,
            &signed,
            &signers(&[&new_targets, &fixture.snapshot, &fixture.timestamp]),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .expect("xoay khóa targets");

    let state = client.sync().await.expect("client theo root mới");
    assert_eq!(state.root_version, 2);
    assert!(state.targets.contains_key(SOUNDLAB));
    assert_eq!(client.download(SOUNDLAB).await.unwrap(), b"SoundLab 1.2.0");

    // Khóa targets cũ hết hiệu lực; khóa mới phát hành được.
    let file = fixture.package("n.zip", b"SoundLab 1.3.0").await;
    let name = "soundlab-1.3.0-windows-x64.zip";
    fixture
        .repo
        .publish(
            &file,
            name,
            &meta("soundlab", "1.3.0"),
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .expect_err("khóa targets cũ");
    fixture
        .repo
        .publish(
            &file,
            name,
            &meta("soundlab", "1.3.0"),
            &signers(&[&new_targets, &fixture.snapshot, &fixture.timestamp]),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .expect("khóa targets mới");
    assert!(client.sync().await.unwrap().targets.contains_key(name));
    // Launcher mới cài (chỉ có 1.root.json) vẫn đi theo chuỗi root lên phiên bản 2.
    let fresh = fixture.client("fresh-install").await.sync().await.unwrap();
    assert_eq!(fresh.root_version, 2);
}

async fn root_key_rotation_drill_needs_two_of_three(backend: Backend) {
    let fixture = Fixture::new(backend.in_container("files")).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let client = fixture.client("launcher").await;
    client.sync().await.unwrap();

    // Khóa root-3 bị lộ: thay bằng root-4, giữ ngưỡng 2/3.
    let root4 = new_key(fixture.tmp.path(), "root-4").await;
    let new_root_keys = vec![
        public(&fixture.root[0]).await,
        public(&fixture.root[1]).await,
        public(&root4).await,
    ];
    let draft = fixture
        .repo
        .draft_root_update(
            &[RootChange {
                role: RoleType::Root,
                keys: new_root_keys,
                threshold: 2,
            }],
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    assert_eq!(draft.next().keys.len(), 6);

    // Chỉ một khóa root hiện tại (kể cả khi có thêm khóa mới): bị từ chối.
    let weak = draft
        .sign(&signers(&[&fixture.root[0], &root4]))
        .await
        .unwrap();
    let err = draft.check(&weak).expect_err("1/3 khóa root cũ");
    assert!(err.to_string().contains("root hiện tại"), "{err}");
    fixture
        .repo
        .rotate(
            &draft,
            &weak,
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .expect_err("máy chủ không phát hành root thiếu chữ ký");
    assert!(!fixture.exists("metadata/2.root.json").await);

    // Kẻ tấn công tự đặt root thiếu chữ ký lên máy chủ: client từ chối.
    fixture
        .overwrite(
            "metadata/2.root.json",
            serde_json::to_vec_pretty(&weak).unwrap(),
        )
        .await;
    let err = client.sync().await.expect_err("root thiếu chữ ký");
    assert!(tuf_error(&err).contains("Verify"), "{err:?}");
    // Dọn root giả (cần quyền xóa: test này dùng container `files` trên Azurite).
    assert!(fixture
        .repo
        .store()
        .delete("metadata/2.root.json")
        .await
        .unwrap());

    // Hai người giữ khóa root hiện tại ký: hợp lệ.
    let signed = draft
        .sign(&signers(&[&fixture.root[0], &fixture.root[1], &root4]))
        .await
        .unwrap();
    draft.check(&signed).unwrap();
    fixture
        .repo
        .rotate(
            &draft,
            &signed,
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .expect("xoay khóa root");
    let state = client.sync().await.unwrap();
    assert_eq!(state.root_version, 2);
    assert!(state.targets.contains_key(SOUNDLAB));

    // Khóa root-3 đã bị loại không còn được tính.
    let draft = fixture
        .repo
        .draft_root_update(&[], Expiry::default(), Timestamp::now())
        .await
        .unwrap();
    let with_old = draft
        .sign(&signers(&[&fixture.root[1], &fixture.root[2]]))
        .await
        .unwrap();
    draft.check(&with_old).expect_err("root-3 đã bị loại");
    let ok = draft
        .sign(&signers(&[&fixture.root[1], &root4]))
        .await
        .unwrap();
    draft.check(&ok).unwrap();
}

/// platform-roles (design R7): gỡ app thử nghiệm khỏi danh mục mà không thu hồi.
async fn removed_app_leaves_the_catalog_without_a_revocation(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let other = "notes-1.0.0-windows-x64.zip";
    fixture.publish(other, "notes", "1.0.0", b"Notes").await;
    let client = fixture.client("launcher").await;
    assert!(client.sync().await.unwrap().targets.contains_key(SOUNDLAB));

    let removed = fixture
        .repo
        .remove_app(
            "soundlab",
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    assert_eq!(removed, [SOUNDLAB]);
    let state = client.sync().await.unwrap();
    assert!(!state.targets.contains_key(SOUNDLAB));
    assert!(state.targets.contains_key(other), "app khác giữ nguyên");
    assert!(state.revocation(SOUNDLAB).is_none(), "không phải thu hồi");
    assert!(fixture
        .repo
        .remove_app(
            "soundlab",
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now()
        )
        .await
        .is_err());
}

/// Logo của app được ký cùng target: launcher đọc được qua `TargetMeta::icon` sau khi xác minh;
/// tệp không phải PNG hoặc quá lớn bị từ chối (thay đổi launcher-logos-and-updates).
async fn app_icon_is_signed_with_its_targets(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let other = "notes-1.0.0-windows-x64.zip";
    fixture.publish(other, "notes", "1.0.0", b"Notes").await;
    let png = include_bytes!("../../../assets/logos/f-launcher-128.png");
    let icon = feco_tuf::repo::icon_from_png(png).unwrap();
    assert!(feco_tuf::repo::icon_from_png(b"GIF89a").is_err());
    let mut big = png.to_vec();
    big.resize(feco_tuf::repo::MAX_ICON_BYTES + 1, 0);
    assert!(feco_tuf::repo::icon_from_png(&big).is_err());
    let n = fixture
        .repo
        .set_icon(
            "soundlab",
            &icon,
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    assert_eq!(n, 1);
    let client = fixture.client("launcher").await;
    let state = client.sync().await.unwrap();
    let meta = state.targets[SOUNDLAB].meta.as_ref().unwrap();
    assert_eq!(meta.icon.as_deref(), Some(icon.as_str()));
    assert_eq!(meta.version, "1.2.0", "thông tin khác giữ nguyên");
    assert!(state.targets[other].meta.as_ref().unwrap().icon.is_none());
}

/// App web: địa chỉ được ký cùng target nền tảng `web`; địa chỉ không an toàn bị từ chối và kho
/// không đổi (launcher-sidebar-and-web-apps, scenario "Địa chỉ không an toàn").
async fn web_app_url_is_signed_and_checked(backend: Backend) {
    use feco_tuf::repo::{valid_web_url, WEB_PLATFORM};
    assert!(valid_web_url("https://thesisai.example.edu.vn/auth/feco"));
    assert!(valid_web_url("http://localhost:3000/auth/feco"));
    assert!(valid_web_url("http://127.0.0.1:3000/"));
    for bad in [
        "http://example.com/app",
        "javascript:alert(1)",
        "file:///C:/Windows",
        "https://user:pass@example.com/",
        "ftp://example.com/",
        "localhost:3000",
        "",
    ] {
        assert!(!valid_web_url(bad), "{bad}");
    }

    let fixture = Fixture::new(backend).await;
    let name = "thesisai-0.1.0-web.zip";
    let file = fixture.package(name, b"webapp.json").await;
    let web = |url: Option<&str>, platform: &str| TargetMeta {
        app: "thesisai".into(),
        version: "0.1.0".into(),
        platform: platform.into(),
        web_url: url.map(str::to_owned),
        ..Default::default()
    };
    for bad in [
        web(Some("http://example.com/app"), WEB_PLATFORM),
        web(None, WEB_PLATFORM),
        web(Some("https://thesisai.example/"), "windows-x64"),
    ] {
        let err = fixture
            .repo
            .publish(
                &file,
                name,
                &bad,
                &fixture.release_keys(),
                Expiry::default(),
                Timestamp::now(),
            )
            .await
            .unwrap_err();
        assert!(format!("{err}").contains("web"), "{err}");
    }
    let client = fixture.client("launcher").await;
    assert!(
        !client.sync().await.unwrap().targets.contains_key(name),
        "kho không đổi"
    );

    let good = web(Some("http://localhost:3000/auth/feco"), WEB_PLATFORM);
    fixture
        .repo
        .publish(
            &file,
            name,
            &good,
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    let state = client.sync().await.unwrap();
    let meta = state.targets[name].meta.as_ref().unwrap();
    assert_eq!(meta.platform, "web");
    assert_eq!(
        meta.web_url.as_deref(),
        Some("http://localhost:3000/auth/feco")
    );
}

/// Thu hồi khẩn cấp một target đã gỡ khỏi danh mục (`remove`) vẫn ghi vào danh sách thu hồi, để
/// launcher đã cài nó chặn mở; thu hồi lần hai và tên không hợp lệ bị từ chối.
async fn revoking_a_removed_target_still_blocks_it(backend: Backend) {
    use feco_tuf::TargetStatus;
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let client = fixture.client("launcher").await;
    assert!(client.sync().await.unwrap().targets.contains_key(SOUNDLAB));
    assert!(matches!(
        fixture.repo.target_status(SOUNDLAB).await.unwrap(),
        TargetStatus::Published(Some(m)) if m.app == "soundlab" && m.version == "1.2.0"
    ));
    fixture
        .repo
        .remove_app(
            "soundlab",
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    assert_eq!(
        fixture.repo.target_status(SOUNDLAB).await.unwrap(),
        TargetStatus::Absent
    );

    let revocation = fixture
        .repo
        .revoke(
            SOUNDLAB,
            "Phát hiện mã độc",
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .expect("thu hồi target đã gỡ");
    assert_eq!(revocation.target, SOUNDLAB);
    let state = client.sync().await.unwrap();
    assert_eq!(
        state.revocation(SOUNDLAB).map(|r| r.reason.as_str()),
        Some("Phát hiện mã độc")
    );
    assert_eq!(
        fixture.repo.target_status(SOUNDLAB).await.unwrap(),
        TargetStatus::Revoked
    );
    for (name, why) in [
        (SOUNDLAB, "đã thu hồi rồi"),
        ("../soundlab.zip", "tên không hợp lệ"),
        (feco_tuf::REVOCATIONS_TARGET, "danh sách thu hồi"),
    ] {
        fixture
            .repo
            .revoke(
                name,
                "lần hai",
                &fixture.release_keys(),
                Expiry::default(),
                Timestamp::now(),
            )
            .await
            .expect_err(why);
    }
}

/// Các thao tác ghi chạy cùng lúc trên một kho (như máy chủ và CLI, mỗi bên một `Repo`) đều có
/// mặt trong metadata cuối cùng nhờ khóa tệp của kho (chỉ kho trong thư mục; kho trên Blob xem
/// `writers_without_lock_fail_instead_of_overwriting`).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_mutations_are_serialized() {
    let fixture = Fixture::new(Backend::Fs).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let dir = fixture.repo.dir().to_path_buf();
    let keys = [
        fixture.targets.clone(),
        fixture.snapshot.clone(),
        fixture.timestamp.clone(),
    ];
    let names: Vec<String> = (0..4)
        .map(|i| format!("notes-1.0.{i}-windows-x64.zip"))
        .collect();
    let mut tasks = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let file = fixture.package(name, name.as_bytes()).await;
        let (repo, name, keys) = (Repo::open(&dir), name.clone(), keys.clone());
        tasks.push(tokio::spawn(async move {
            repo.publish(
                &file,
                &name,
                &meta("notes", &format!("1.0.{i}")),
                &signers(&[&keys[0], &keys[1], &keys[2]]),
                Expiry::default(),
                Timestamp::now(),
            )
            .await
        }));
    }
    let (repo, revoke_keys) = (Repo::open(&dir), keys.clone());
    tasks.push(tokio::spawn(async move {
        repo.revoke(
            SOUNDLAB,
            "Phát hiện mã độc",
            &signers(&[&revoke_keys[0], &revoke_keys[1], &revoke_keys[2]]),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .map(|_| ())
    }));
    for task in tasks {
        task.await.unwrap().expect("thao tác ghi");
    }
    let state = fixture.client("launcher").await.sync().await.unwrap();
    for name in &names {
        assert!(state.targets.contains_key(name), "{name}");
    }
    assert!(!state.targets.contains_key(SOUNDLAB));
    assert!(state.revocation(SOUNDLAB).is_some());
}

/// Ảnh PNG khai kích thước khổng lồ (hoặc 0) trong IHDR bị từ chối làm logo.
#[test]
fn icon_with_huge_dimensions_is_rejected() {
    use feco_tuf::repo::{icon_from_png, png_dimensions};
    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        b.extend_from_slice(&13u32.to_be_bytes());
        b.extend_from_slice(b"IHDR");
        b.extend_from_slice(&w.to_be_bytes());
        b.extend_from_slice(&h.to_be_bytes());
        b.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        b
    }
    assert_eq!(png_dimensions(&png(65535, 65535)), Some((65535, 65535)));
    for (w, h) in [(65535, 65535), (1025, 16), (16, 0), (0, 16)] {
        let err = icon_from_png(&png(w, h)).unwrap_err();
        assert!(err.to_string().contains("pixel"), "{err}");
    }
    assert!(icon_from_png(b"\x89PNG\r\n\x1a\n").is_err(), "thiếu IHDR");
    assert!(icon_from_png(&png(1024, 64)).is_ok());
}

/// Thay đổi distribution-upkeep-and-real-email: scenario "Timestamp sắp hết hạn" và "Máy chủ tắt
/// nhiều ngày". `maintain` chỉ ký lại khi cần, và sửa được metadata đã hết hạn.
async fn maintain_renews_metadata_before_it_expires(backend: Backend) {
    use feco_tuf::Maintenance;
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let now = Timestamp::now();
    // Vừa phát hành: còn đủ hạn, không làm gì.
    assert_eq!(
        fixture
            .repo
            .maintain(&fixture.release_keys(), Expiry::default(), now)
            .await
            .unwrap(),
        Maintenance::Nothing
    );
    // 40 phút sau, timestamp (hạn 1 giờ) còn 20 phút: ký lại snapshot và timestamp.
    let later = now + SignedDuration::from_mins(40);
    assert_eq!(
        fixture
            .repo
            .maintain(&fixture.online_keys(), Expiry::default(), later)
            .await
            .unwrap(),
        Maintenance::Refreshed
    );
    assert_eq!(
        fixture
            .repo
            .maintain(&fixture.online_keys(), Expiry::default(), later)
            .await
            .unwrap(),
        Maintenance::Nothing,
        "vừa ký lại thì không ký nữa"
    );

    // Máy chủ tắt 3 ngày: timestamp đã hết hạn, client từ chối.
    fixture
        .repo
        .refresh(
            &fixture.online_keys(),
            Expiry::default(),
            now - SignedDuration::from_hours(72),
        )
        .await
        .unwrap();
    let err = fixture
        .client("after-downtime")
        .await
        .sync()
        .await
        .expect_err("metadata hết hạn");
    assert!(tuf_error(&err).contains("ExpiredMetadata"), "{err:?}");
    // Khởi động lại: maintain ký lại, client đồng bộ được.
    assert_eq!(
        fixture
            .repo
            .maintain(&fixture.online_keys(), Expiry::default(), Timestamp::now())
            .await
            .unwrap(),
        Maintenance::Refreshed
    );
    let state = fixture.client("after-downtime").await.sync().await.unwrap();
    assert!(state.targets.contains_key(SOUNDLAB));

    // Targets còn dưới 1/3 thời hạn (90 ngày): ký lại cả targets (cần khóa targets).
    let near_end = Timestamp::now() + SignedDuration::from_hours(70 * 24);
    fixture
        .repo
        .maintain(&fixture.online_keys(), Expiry::default(), near_end)
        .await
        .expect_err("thiếu khóa targets");
    assert_eq!(
        fixture
            .repo
            .maintain(&fixture.release_keys(), Expiry::default(), near_end)
            .await
            .unwrap(),
        Maintenance::Resigned
    );
}

/// Hàng đợi ký (thay đổi blob-storage-for-distribution, design B3): nhiều yêu cầu được ký chung
/// một lần; yêu cầu không hợp lệ bị tách ra mà không kéo cả lô; chạy lại một lô đã ký không gây
/// hại và không ký phiên bản metadata mới.
async fn batch_signs_once_and_rerun_is_harmless(backend: Backend) {
    use feco_tuf::{Change, Outcome};
    let fixture = Fixture::new(backend).await;
    let other = "notes-1.0.0-windows-x64.zip";
    fixture.publish(other, "notes", "1.0.0", b"Notes").await;
    let client = fixture.client("launcher").await;
    let before = client.sync().await.unwrap().targets_version;

    let soundlab = fixture.package(SOUNDLAB, b"SoundLab 1.2.0").await;
    let paint = "paint-2.0.0-windows-x64.zip";
    let paint_file = fixture.package(paint, b"Paint 2.0.0").await;
    let publish = |file: &PathBuf, name: &str, app: &str, version: &str| Change::Publish {
        file: file.clone(),
        name: name.into(),
        meta: meta(app, version),
        length: None,
        sha256: None,
        source: None,
    };
    let png = include_bytes!("../../../assets/logos/f-launcher-128.png");
    let icon = feco_tuf::repo::icon_from_png(png).unwrap();
    let groups = vec![
        vec![publish(&soundlab, SOUNDLAB, "soundlab", "1.2.0")],
        // Không hợp lệ: tên target của notes đã có với nội dung khác.
        vec![publish(&paint_file, other, "notes", "1.0.0")],
        vec![publish(&paint_file, paint, "paint", "2.0.0")],
        vec![Change::Revoke {
            name: other.into(),
            reason: "Lỗi bảo mật".into(),
            only_app: Some("notes".into()),
        }],
        vec![Change::SetIcon {
            app: "soundlab".into(),
            icon: icon.clone(),
        }],
    ];
    let outcomes = fixture
        .repo
        .apply(
            &groups,
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    assert_eq!(outcomes[0], Outcome::Applied);
    assert!(
        matches!(&outcomes[1], Outcome::Invalid(m) if m.contains("đã tồn tại")),
        "{:?}",
        outcomes[1]
    );
    assert_eq!(
        outcomes[2..],
        [Outcome::Applied, Outcome::Applied, Outcome::Applied]
    );

    let state = client.sync().await.unwrap();
    assert_eq!(state.targets_version, before + 1, "cả lô chỉ ký một lần");
    assert_eq!(client.download(SOUNDLAB).await.unwrap(), b"SoundLab 1.2.0");
    assert_eq!(client.download(paint).await.unwrap(), b"Paint 2.0.0");
    assert!(!state.targets.contains_key(other));
    assert_eq!(state.revocation(other).unwrap().reason, "Lỗi bảo mật");
    let icon_meta = state.targets[SOUNDLAB].meta.as_ref().unwrap();
    assert_eq!(icon_meta.icon.as_deref(), Some(icon.as_str()));

    // Chạy lại các yêu cầu đã ký (máy chủ chết trước khi đánh dấu xong): không ký thêm.
    let mut rerun = groups.clone();
    rerun.remove(1);
    rerun.push(vec![Change::RemoveApp {
        app: "khong-co".into(),
    }]);
    let outcomes = fixture
        .repo
        .apply(
            &rerun,
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    assert!(
        outcomes.iter().all(|o| *o == Outcome::AlreadyDone),
        "{outcomes:?}"
    );
    assert_eq!(client.sync().await.unwrap().targets_version, before + 1);

    // Thu hồi rồi phát hành lại cùng tên: không hợp lệ, kho không đổi.
    let again = fixture.package("again.zip", b"Notes").await;
    let outcomes = fixture
        .repo
        .apply(
            &[vec![publish(&again, other, "notes", "1.0.0")]],
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    assert!(matches!(&outcomes[0], Outcome::Invalid(m) if m.contains("thu hồi")));

    // Gỡ app qua lô: target biến mất, không thành thu hồi.
    let outcomes = fixture
        .repo
        .apply(
            &[vec![Change::RemoveApp {
                app: "paint".into(),
            }]],
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    assert_eq!(outcomes, [Outcome::Applied]);
    let state = client.sync().await.unwrap();
    assert!(!state.targets.contains_key(paint));
    assert!(state.revocation(paint).is_none());

    // Payload của hàng đợi: Change đi và về qua JSON.
    let json = serde_json::to_string(&groups[3][0]).unwrap();
    assert!(json.contains("\"op\":\"revoke\""), "{json}");
    assert_eq!(serde_json::from_str::<Change>(&json).unwrap(), groups[3][0]);
}

/// Scenario "Phát hành bị ngắt giữa chừng" (blob-storage-for-distribution, design B2): ghi theo thứ
/// tự target → `N.targets.json` → `N.snapshot.json` → `timestamp.json`, nên dừng ở bất kỳ bước
/// nào trước `timestamp.json` thì launcher vẫn xác minh được kho và thấy danh sách cũ. Lần ký sau
/// dùng số phiên bản lớn hơn mọi tệp mồ côi.
async fn interrupted_release_keeps_the_old_metadata(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let faulty = Arc::new(FaultyStore::new(fixture.repo.store().clone(), Fault::None));
    let repo = Repo::on_store(faulty.clone());
    let client = fixture.client("launcher").await;
    let before = client.sync().await.unwrap();

    let paint = "paint-2.0.0-windows-x64.zip";
    let file = fixture.package(paint, b"Paint 2.0.0").await;
    let paint_meta = meta("paint", "2.0.0");
    let keys = fixture.release_keys();
    let publish = || {
        repo.publish(
            &file,
            paint,
            &paint_meta,
            &keys,
            Expiry::default(),
            Timestamp::now(),
        )
    };
    let next_targets = format!("metadata/{}.targets.json", before.targets_version + 1);
    let next_snapshot = format!("metadata/{}.snapshot.json", before.snapshot_version + 1);
    // (số lần ghi thành công, tệp phải có sau lần bị ngắt). Target đã tải lên thì lần sau không
    // tải lại, nên các lần ghi sau đó bắt đầu từ `N.targets.json`.
    let steps = [
        (0, None),
        (1, None),
        (1, Some(next_targets.as_str())),
        // Đã tải target và metadata targets, snapshot mới; dừng trước `timestamp.json`.
        (2, Some(next_snapshot.as_str())),
    ];
    for (ok, written) in steps {
        faulty.set_fault(Fault::AfterWrites(ok));
        let err = publish().await.expect_err("lỗi giả");
        assert!(
            matches!(&err, Error::Storage(e) if e.is_transient()),
            "{err:?}"
        );
        if let Some(path) = written {
            assert!(fixture.exists(path).await, "{path}");
        }
        let state = client.sync().await.expect("vẫn xác minh được kho");
        assert_eq!(state.targets_version, before.targets_version);
        assert_eq!(state.timestamp_version, before.timestamp_version);
        assert!(!state.targets.contains_key(paint));
        assert!(state.targets.contains_key(SOUNDLAB));
    }
    let target = format!("targets/{}.{paint}", sha256_hex(b"Paint 2.0.0"));
    assert!(fixture.exists(&target).await, "{target}");

    // Thử lại (hàng đợi ký): xong, với số phiên bản mới.
    faulty.set_fault(Fault::None);
    publish().await.expect("thử lại");
    let state = client.sync().await.unwrap();
    assert!(state.targets.contains_key(paint));
    assert!(state.targets_version > before.targets_version + 1);
    assert_eq!(client.download(paint).await.unwrap(), b"Paint 2.0.0");

    // Ký lại snapshot và timestamp bị ngắt rồi chạy lại cũng không đụng tệp mồ côi.
    faulty.set_fault(Fault::AfterWrites(1));
    repo.refresh(&fixture.online_keys(), Expiry::default(), Timestamp::now())
        .await
        .expect_err("lỗi giả ở timestamp.json");
    faulty.set_fault(Fault::None);
    repo.refresh(&fixture.online_keys(), Expiry::default(), Timestamp::now())
        .await
        .unwrap();
    let after = client.sync().await.unwrap();
    assert_eq!(after.targets_version, state.targets_version);
    assert!(after.snapshot_version > state.snapshot_version + 1);
}

/// Xoay khóa bị ngắt sau khi đã tải root mới lên: chạy lại với cùng root đã ký thì hoàn tất; root
/// khác cùng phiên bản không thay được root đã tải lên.
async fn interrupted_root_rotation_can_be_resumed(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let client = fixture.client("launcher").await;
    client.sync().await.unwrap();

    let faulty = Arc::new(FaultyStore::new(
        fixture.repo.store().clone(),
        Fault::AfterWrites(1),
    ));
    let repo = Repo::on_store(faulty.clone());
    let new_targets = new_key(fixture.tmp.path(), "targets-2").await;
    let draft = repo
        .draft_root_update(
            &[RootChange {
                role: RoleType::Targets,
                keys: vec![public(&new_targets).await],
                threshold: 1,
            }],
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    let signed = draft
        .sign(&signers(&[&fixture.root[0], &fixture.root[1]]))
        .await
        .unwrap();
    let keys = || signers(&[&new_targets, &fixture.snapshot, &fixture.timestamp]);
    repo.rotate(
        &draft,
        &signed,
        &keys(),
        Expiry::default(),
        Timestamp::now(),
    )
    .await
    .expect_err("lỗi giả sau khi tải root mới");
    assert!(fixture.exists("metadata/2.root.json").await);

    faulty.set_fault(Fault::None);
    let other = draft
        .sign(&signers(&[&fixture.root[1], &fixture.root[2]]))
        .await
        .unwrap();
    let err = repo
        .rotate(&draft, &other, &keys(), Expiry::default(), Timestamp::now())
        .await
        .expect_err("root khác cùng phiên bản");
    assert!(err.to_string().contains("đã cũ"), "{err}");

    repo.rotate(
        &draft,
        &signed,
        &keys(),
        Expiry::default(),
        Timestamp::now(),
    )
    .await
    .expect("chạy lại với cùng root");
    let state = client.sync().await.unwrap();
    assert_eq!(state.root_version, 2);
    assert!(state.targets.contains_key(SOUNDLAB));
    assert_eq!(client.download(SOUNDLAB).await.unwrap(), b"SoundLab 1.2.0");
}

/// Kho trên Blob không có khóa (design B1): hai bên ghi cùng lúc thì bên đến sau thất bại
/// (`N.*.json` đã có, hay `If-Match` của `timestamp.json`) thay vì ghi đè; thử lại thì xong, và mọi
/// thay đổi đều có trong metadata cuối cùng. `FsStore` không có `If-Match` nguyên tử, nên kho
/// trong thư mục dùng khóa tệp (`concurrent_mutations_are_serialized`).
#[cfg(feature = "blob")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn writers_without_lock_fail_instead_of_overwriting() {
    if !azurite_enabled() {
        return;
    }
    let fixture = Fixture::new(Backend::Azurite("tuf")).await;
    let keys = [
        fixture.targets.clone(),
        fixture.snapshot.clone(),
        fixture.timestamp.clone(),
    ];
    let names: Vec<String> = (0..4)
        .map(|i| format!("notes-1.0.{i}-windows-x64.zip"))
        .collect();
    let mut tasks = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let file = fixture.package(name, name.as_bytes()).await;
        let (repo, name, keys) = (fixture.repo.clone(), name.clone(), keys.clone());
        tasks.push(tokio::spawn(async move {
            let mut conflicts = 0;
            loop {
                let result = repo
                    .publish(
                        &file,
                        &name,
                        &meta("notes", &format!("1.0.{i}")),
                        &signers(&[&keys[0], &keys[1], &keys[2]]),
                        Expiry::default(),
                        Timestamp::now(),
                    )
                    .await;
                match result {
                    Ok(()) => return conflicts,
                    Err(e) if e.is_conflict() && conflicts < 20 => conflicts += 1,
                    Err(e) => panic!("{name}: {e}"),
                }
            }
        }));
    }
    let mut conflicts = 0;
    for task in tasks {
        conflicts += task.await.unwrap();
    }
    eprintln!("số lần ghi bị bên khác ghi trước: {conflicts}");
    let state = fixture.client("launcher").await.sync().await.unwrap();
    for name in &names {
        assert!(state.targets.contains_key(name), "{name}");
    }
}

/// `publish` nhận độ dài và SHA-256 có sẵn (máy chủ đã tính khi nhận gói, B2): target dùng đúng các
/// giá trị đó; tệp khác độ dài làm yêu cầu không hợp lệ, khác nội dung thì không được tải lên.
async fn publish_with_known_digest(backend: Backend) {
    use feco_tuf::{Change, Outcome};
    let fixture = Fixture::new(backend).await;
    let client = fixture.client("launcher").await;
    let content = b"Paint 2.0.0";
    let sha = sha256_hex(content);
    let file = fixture.package("paint.zip", content).await;
    let change = |name: &str, length: u64, sha256: &str| Change::Publish {
        file: file.clone(),
        name: name.into(),
        meta: meta("paint", "2.0.0"),
        length: Some(length),
        sha256: Some(sha256.into()),
        source: None,
    };
    let fx = &fixture;
    let apply = move |groups: Vec<Vec<Change>>| async move {
        fx.repo
            .apply(
                &groups,
                &fx.release_keys(),
                Expiry::default(),
                Timestamp::now(),
            )
            .await
    };

    // Độ dài khác tệp, hay SHA-256 sai dạng: không hợp lệ.
    let outcomes = apply(vec![
        vec![change("a.zip", 99, &sha)],
        vec![change("b.zip", content.len() as u64, "abc")],
    ])
    .await
    .unwrap();
    assert!(
        matches!(&outcomes[0], Outcome::Invalid(m) if m.contains("độ dài")),
        "{outcomes:?}"
    );
    assert!(
        matches!(&outcomes[1], Outcome::Invalid(m) if m.contains("SHA-256")),
        "{outcomes:?}"
    );

    // Cùng độ dài, SHA-256 của nội dung khác: kho từ chối khi tải lên, không ký gì.
    let wrong = sha256_hex(b"Paint 6.6.6");
    let err = apply(vec![vec![change("c.zip", content.len() as u64, &wrong)]])
        .await
        .expect_err("nội dung khác SHA-256");
    assert!(err.to_string().contains("SHA-256"), "{err}");
    assert!(!fixture.exists(&format!("targets/{wrong}.c.zip")).await);
    assert_eq!(client.sync().await.unwrap().targets_version, 1);

    let name = "paint-2.0.0-windows-x64.zip";
    let outcomes = apply(vec![vec![change(name, content.len() as u64, &sha)]])
        .await
        .unwrap();
    assert_eq!(outcomes, [Outcome::Applied]);
    let state = client.sync().await.unwrap();
    assert_eq!(state.targets[name].sha256, sha);
    assert_eq!(state.targets[name].length, content.len() as u64);
    assert_eq!(client.download(name).await.unwrap(), content);
}

/// `publish` với `source` (B5): gói nằm trong nơi lưu gói (`downloads`), được chép thẳng sang
/// `targets/` mà không đọc `file`; thiếu gói, sai độ dài hay kho không có nơi lưu gói thì không hợp
/// lệ; SHA-256 khác nội dung thì không ký gì.
async fn publish_from_package_store(backend: Backend) {
    use feco_tuf::{Change, Outcome};
    let fixture = Fixture::new(backend).await;
    let packages: Arc<dyn Store> = match backend {
        Backend::Fs => Arc::new(feco_storage::FsStore::new(fixture.tmp.path().join("pkgs"))),
        Backend::Azurite(_) => azurite_store("downloads", "pkgs"),
    };
    let repo = fixture.repo.clone().with_packages(packages.clone());
    let client = fixture.client("launcher").await;
    let content = b"Paint 3.0.0 from downloads";
    let sha = sha256_hex(content);
    let key = "paint/3.0.0/paint-3.0.0-windows-x64.zip";
    packages
        .put(
            key,
            feco_storage::Source::from(content.to_vec()),
            &feco_storage::PutOptions::default(),
        )
        .await
        .unwrap();
    let change = |name: &str, source: &str, length: u64, sha256: &str| Change::Publish {
        file: PathBuf::new(),
        name: name.into(),
        meta: meta("paint", "3.0.0"),
        length: Some(length),
        sha256: Some(sha256.into()),
        source: Some(source.into()),
    };
    let len = content.len() as u64;
    let apply = |repo: Repo, groups: Vec<Vec<Change>>| {
        let keys = fixture.release_keys();
        async move {
            repo.apply(&groups, &keys, Expiry::default(), Timestamp::now())
                .await
        }
    };

    let outcomes = apply(
        repo.clone(),
        vec![
            vec![change("a.zip", "paint/3.0.0/khong-co.zip", len, &sha)],
            vec![change("b.zip", key, len + 1, &sha)],
        ],
    )
    .await
    .unwrap();
    assert!(
        matches!(&outcomes[0], Outcome::Invalid(m) if m.contains("không có gói")),
        "{outcomes:?}"
    );
    assert!(
        matches!(&outcomes[1], Outcome::Invalid(m) if m.contains("độ dài")),
        "{outcomes:?}"
    );
    let outcomes = apply(
        fixture.repo.clone(),
        vec![vec![change("c.zip", key, len, &sha)]],
    )
    .await
    .unwrap();
    assert!(
        matches!(&outcomes[0], Outcome::Invalid(m) if m.contains("nơi lưu gói")),
        "{outcomes:?}"
    );

    // SHA-256 khác nội dung (cùng độ dài): store từ chối khi chép, không ký gì.
    let wrong = sha256_hex(b"something else entirely!!");
    let err = apply(repo.clone(), vec![vec![change("d.zip", key, len, &wrong)]])
        .await
        .expect_err("nội dung khác SHA-256");
    assert!(err.to_string().contains("SHA-256"), "{err}");
    assert!(!fixture.exists(&format!("targets/{wrong}.d.zip")).await);
    assert_eq!(client.sync().await.unwrap().targets_version, 1);

    let name = "paint-3.0.0-windows-x64.zip";
    let outcomes = apply(repo.clone(), vec![vec![change(name, key, len, &sha)]])
        .await
        .unwrap();
    assert_eq!(outcomes, [Outcome::Applied]);
    assert!(fixture.exists(&format!("targets/{sha}.{name}")).await);
    let state = client.sync().await.unwrap();
    assert_eq!(state.targets[name].sha256, sha);
    assert_eq!(client.download(name).await.unwrap(), content);
    // Gói gốc vẫn nằm trong nơi lưu gói.
    assert_eq!(packages.get(key).await.unwrap().unwrap(), &content[..]);
}

/// Scenario "Khóa ký không rời máy chủ": sau khi phát hành, thu hồi và ký lại, kho chỉ có
/// `metadata/` và `targets/`, và không tệp nào chứa khóa riêng (PKCS#8, hay khóa Ed25519 dạng thô,
/// hex, base64).
async fn signing_keys_never_reach_the_store(backend: Backend) {
    use base64::Engine;
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let (release, online) = (fixture.release_keys(), fixture.online_keys());
    let now = Timestamp::now();
    fixture
        .repo
        .refresh(&online, Expiry::default(), now)
        .await
        .unwrap();
    fixture
        .repo
        .resign(&release, Expiry::default(), now)
        .await
        .unwrap();
    fixture
        .repo
        .revoke(SOUNDLAB, "Thử", &release, Expiry::default(), now)
        .await
        .unwrap();

    let files = fixture.repo.store().list("").await.unwrap();
    assert!(
        files
            .iter()
            .all(|p| p.starts_with("metadata/") || p.starts_with("targets/")),
        "{files:?}"
    );
    let mut secrets: Vec<Vec<u8>> = Vec::new();
    let keys = [
        &fixture.root[0],
        &fixture.root[1],
        &fixture.root[2],
        &fixture.targets,
        &fixture.snapshot,
        &fixture.timestamp,
    ];
    for key in keys {
        let der = std::fs::read(key).unwrap();
        // PKCS#8 của Ed25519: 32 byte khóa riêng bắt đầu ở vị trí 16.
        let seed = der[16..48].to_vec();
        for raw in [der, seed] {
            secrets.push(hex::encode(&raw).into_bytes());
            secrets.push(
                base64::engine::general_purpose::STANDARD
                    .encode(&raw)
                    .into_bytes(),
            );
            secrets.push(raw);
        }
    }
    for path in &files {
        let bytes = fixture.raw(path).await;
        for secret in &secrets {
            assert!(
                !bytes.windows(secret.len()).any(|w| w == secret.as_slice()),
                "{path} chứa khóa riêng"
            );
        }
    }
}

/// Thay đổi repo-linked-submission, task 7.1: phát hành bản mới (cả `publish` lẫn `apply` mà
/// hàng đợi ký của máy chủ dùng) không gỡ target của bản cũ, nên quản trị quay app về bản trước
/// mà không cần ký lại: launcher vẫn tải và xác minh được 1.2.0.
async fn older_version_stays_available_after_a_new_release(backend: Backend) {
    use feco_tuf::{Change, Outcome};
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let v130 = "soundlab-1.3.0-windows-x64.zip";
    fixture
        .publish(v130, "soundlab", "1.3.0", b"SoundLab 1.3.0")
        .await;
    let v140 = "soundlab-1.4.0-windows-x64.zip";
    let file = fixture.package(v140, b"SoundLab 1.4.0").await;
    let outcomes = fixture
        .repo
        .apply(
            &[vec![Change::Publish {
                file,
                name: v140.into(),
                meta: meta("soundlab", "1.4.0"),
                length: None,
                sha256: None,
                source: None,
            }]],
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    assert_eq!(outcomes, [Outcome::Applied]);

    let client = fixture.client("launcher").await;
    let state = client.sync().await.expect("đồng bộ");
    for (name, version) in [(SOUNDLAB, "1.2.0"), (v130, "1.3.0"), (v140, "1.4.0")] {
        assert_eq!(
            state.targets[name].meta,
            Some(meta("soundlab", version)),
            "{name}"
        );
    }
    assert!(state.revocations.is_empty());
    assert_eq!(client.download(SOUNDLAB).await.unwrap(), b"SoundLab 1.2.0");
    assert_eq!(client.download(v130).await.unwrap(), b"SoundLab 1.3.0");
}

/// Đổi tên hiển thị sau khi phát hành (thay đổi local-ai-model-choice, "VietLauncher AI" thành
/// "Local AI"): hash và độ dài giữ nguyên, launcher thấy tên mới; trường khác bị từ chối.
async fn listing_changes_keep_the_signed_file(backend: Backend) {
    let fixture = Fixture::new(backend).await;
    fixture
        .publish(SOUNDLAB, "soundlab", "1.2.0", b"SoundLab 1.2.0")
        .await;
    let client = fixture.client("launcher").await;
    let before = client.sync().await.unwrap().targets[SOUNDLAB].clone();
    let fields = std::collections::HashMap::from([
        ("title".to_owned(), serde_json::json!("Local AI")),
        ("features".to_owned(), serde_json::json!(["Chạy trên máy"])),
    ]);
    let n = fixture
        .repo
        .set_listing(
            "soundlab",
            fields,
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    assert_eq!(n, 1);
    let after = client.sync().await.unwrap().targets[SOUNDLAB].clone();
    let meta = after.meta.as_ref().unwrap();
    assert_eq!(meta.title.as_deref(), Some("Local AI"));
    assert_eq!(meta.features, ["Chạy trên máy"]);
    assert_eq!(meta.version, "1.2.0");
    assert_eq!(
        after.sha256, before.sha256,
        "tệp không đổi: máy đã cài không tải lại"
    );
    assert_eq!(after.length, before.length);

    let bad = std::collections::HashMap::from([("version".to_owned(), serde_json::json!("9.9.9"))]);
    assert!(fixture
        .repo
        .set_listing(
            "soundlab",
            bad,
            &fixture.release_keys(),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .is_err());
}
