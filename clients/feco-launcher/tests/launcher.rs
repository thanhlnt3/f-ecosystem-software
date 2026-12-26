//! Scenario của spec launcher, chạy với kho TUF thật (veco-tuf + tough) trên đĩa và gói zip thật.

use feco_launcher::broker::{Broker, Issuer, LaunchCode};
use feco_launcher::events::EventLog;
use feco_launcher::launch::{command, LaunchEnv};
use feco_launcher::{AppStatus, Launcher, LauncherError, Paths, ISOLATION_NOTICE};
use feco_tuf::{keys, Client, Expiry, InitKeys, Repo, TargetMeta};
use jiff::{SignedDuration, Timestamp};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;
use tough::key_source::KeySource;

const PLATFORM: &str = "windows-x64";

struct Fixture {
    tmp: TempDir,
    repo: Repo,
    keys: Vec<PathBuf>,
}

fn signers(paths: &[PathBuf]) -> Vec<Box<dyn KeySource>> {
    paths.iter().map(|p| keys::source(p.as_path())).collect()
}

async fn public(path: &Path) -> feco_tuf::Key {
    keys::public_key(keys::source(path).as_ref()).await.unwrap()
}

fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
    make_zip_mode(path, files, 0o755)
}

/// `mode`: quyền Unix ghi trong zip (0o644: như zip tạo trên Windows, tệp chạy không có quyền chạy).
fn make_zip_mode(path: &Path, files: &[(&str, &[u8])], mode: u32) {
    let file = std::fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().unix_permissions(mode);
    for (name, data) in files {
        zip.start_file(*name, options).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

fn target(app: &str, version: &str) -> String {
    format!("{app}-{version}-{PLATFORM}.zip")
}

impl Fixture {
    async fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("keys");
        let mut paths = Vec::new();
        for name in [
            "root-1",
            "root-2",
            "root-3",
            "targets",
            "snapshot",
            "timestamp",
        ] {
            let p = dir.join(format!("{name}.pk8"));
            keys::generate(&p).await.unwrap();
            paths.push(p);
        }
        let repo = Repo::open(tmp.path().join("repo"));
        let init = InitKeys {
            root: vec![
                public(&paths[0]).await,
                public(&paths[1]).await,
                public(&paths[2]).await,
            ],
            root_threshold: 2,
            targets: vec![public(&paths[3]).await],
            snapshot: vec![public(&paths[4]).await],
            timestamp: vec![public(&paths[5]).await],
        };
        repo.init(
            &init,
            &signers(&[
                paths[0].clone(),
                paths[1].clone(),
                paths[3].clone(),
                paths[4].clone(),
                paths[5].clone(),
            ]),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
        Self {
            tmp,
            repo,
            keys: paths[3..].to_vec(),
        }
    }

    /// Ký một phiên bản app (gói zip có file chạy `bin/<app>.cmd`).
    async fn publish(&self, app: &str, version: &str, files: &[(&str, &[u8])]) -> String {
        self.publish_mode(app, version, files, 0o755).await
    }

    async fn publish_mode(
        &self,
        app: &str,
        version: &str,
        files: &[(&str, &[u8])],
        mode: u32,
    ) -> String {
        let name = target(app, version);
        let upload = self.tmp.path().join("uploads");
        std::fs::create_dir_all(&upload).unwrap();
        let file = upload.join(&name);
        make_zip_mode(&file, files, mode);
        let meta = TargetMeta {
            app: app.into(),
            version: version.into(),
            platform: PLATFORM.into(),
            title: Some(format!("{app} (tên hiển thị)")),
            entry: Some(format!("bin/{app}.cmd")),
            client_id: Some(format!("client-{app}")),
            // Quy ước của bộ kiểm thử: app có tên kết thúc bằng "-rieng" là app riêng tư.
            private: app.ends_with("-rieng"),
            ..Default::default()
        };
        self.repo
            .publish(
                &file,
                &name,
                &meta,
                &signers(&self.keys),
                Expiry::default(),
                Timestamp::now(),
            )
            .await
            .unwrap();
        name
    }

    async fn publish_app(&self, app: &str, version: &str) -> String {
        let exe = format!("bin/{app}.cmd");
        let content = format!("@echo {app} {version}");
        self.publish(
            app,
            version,
            &[(exe.as_str(), content.as_bytes()), ("README.txt", b"doc")],
        )
        .await
    }

    async fn revoke(&self, name: &str, reason: &str) {
        self.repo
            .revoke(
                name,
                reason,
                &signers(&self.keys),
                Expiry::default(),
                Timestamp::now(),
            )
            .await
            .unwrap();
    }

    fn paths(&self) -> Paths {
        Paths::new(self.tmp.path().join("launcher"))
    }

    async fn launcher(&self) -> Launcher {
        let paths = self.paths();
        let client =
            Client::for_local_repo(&self.repo, &self.repo.root_path(1), paths.tuf_datastore())
                .await
                .unwrap();
        Launcher::open(paths, client, PLATFORM).unwrap()
    }

    /// Launcher trỏ tới một máy chủ phân phối không tới được (mất mạng).
    async fn offline_launcher(&self) -> Launcher {
        let paths = self.paths();
        let client = Client::new(
            std::fs::read(self.repo.root_path(1)).unwrap(),
            url::Url::parse("http://127.0.0.1:9/metadata/").unwrap(),
            url::Url::parse("http://127.0.0.1:9/targets/").unwrap(),
            paths.tuf_datastore(),
        );
        Launcher::open(paths, client, PLATFORM).unwrap()
    }

    fn stored_target(&self, name: &str, sha: &str) -> PathBuf {
        self.repo.targets_dir().join(format!("{sha}.{name}"))
    }
}

fn entry(l: &Launcher, app: &str, version: &str) -> feco_launcher::CatalogEntry {
    l.state()
        .catalog
        .iter()
        .find(|e| e.app == app && e.version == version)
        .unwrap_or_else(|| panic!("không có {app} {version} trong danh mục"))
        .clone()
}

fn kinds(events: &EventLog) -> Vec<String> {
    events.read_all().into_iter().map(|e| e.kind).collect()
}

/// Scenario "Cài thành công": tải, xác minh, cài vào thư mục người dùng, mở được.
#[tokio::test]
async fn install_verified_package_and_open() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.1.0").await;
    f.publish_app("soundlab", "1.2.0").await;
    f.publish_app("paintbox", "0.9.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    assert!(l.is_online());
    let latest: Vec<(String, String)> = l
        .catalog_latest()
        .iter()
        .map(|e| (e.app.clone(), e.version.clone()))
        .collect();
    assert_eq!(
        latest,
        [
            ("paintbox".into(), "0.9.0".into()),
            ("soundlab".into(), "1.2.0".into())
        ]
    );

    l.install(&entry(&l, "soundlab", "1.2.0"), Timestamp::now())
        .await
        .unwrap();
    let plan = l.prepare_launch("soundlab").unwrap();
    assert_eq!(plan.version, "1.2.0");
    assert!(
        plan.program.ends_with("bin/soundlab.cmd") || plan.program.ends_with("bin\\soundlab.cmd")
    );
    assert_eq!(
        std::fs::read_to_string(&plan.program).unwrap(),
        "@echo soundlab 1.2.0"
    );
    assert!(
        plan.program.starts_with(f.paths().apps()),
        "cài trong thư mục của người dùng"
    );
    assert_eq!(plan.client_id.as_deref(), Some("client-soundlab"));
    assert!(plan.data_dir.is_dir());
    let mine = l.my_apps();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].status, AppStatus::Ready);
    assert!(mine[0].update.is_none());
    // Không còn file tạm.
    assert_eq!(std::fs::read_dir(f.paths().downloads()).unwrap().count(), 0);
    assert!(ISOLATION_NOTICE.contains("quyền như mọi ứng dụng khác"));
}

/// Scenario "Gói bị sửa": xóa gói, báo "Gói cài đặt không hợp lệ", ghi sự kiện bảo mật.
#[tokio::test]
async fn tampered_package_is_deleted_and_reported() {
    let f = Fixture::new().await;
    let name = f.publish_app("soundlab", "1.2.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    let e = entry(&l, "soundlab", "1.2.0");
    // Máy chủ phân phối (hoặc kẻ đứng giữa) thay nội dung gói, giữ nguyên tên.
    let stored = f.stored_target(&name, &e.sha256);
    let mut bytes = std::fs::read(&stored).unwrap();
    let last = bytes.len() - 30;
    bytes[last] ^= 0xff;
    std::fs::write(&stored, &bytes).unwrap();

    let err = l.install(&e, Timestamp::now()).await.unwrap_err();
    assert!(matches!(err, LauncherError::InvalidPackage(_)), "{err:?}");
    assert_eq!(err.to_string(), "Gói cài đặt không hợp lệ");
    assert!(l.state().apps.is_empty());
    assert_eq!(
        std::fs::read_dir(f.paths().downloads()).unwrap().count(),
        0,
        "gói bị xóa"
    );
    assert!(!f.paths().version("soundlab", "1.2.0").exists());
    assert!(kinds(l.events()).contains(&"invalid_package".to_owned()));
}

/// Gói có đường dẫn thoát ra ngoài thư mục cài đặt bị từ chối, dù đã được ký.
#[tokio::test]
async fn package_with_path_traversal_is_rejected() {
    let f = Fixture::new().await;
    f.publish(
        "evil",
        "1.0.0",
        &[("bin/evil.cmd", b"x"), ("../../outside.txt", b"pwned")],
    )
    .await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    let err = l
        .install(&entry(&l, "evil", "1.0.0"), Timestamp::now())
        .await
        .unwrap_err();
    assert!(matches!(err, LauncherError::InvalidPackage(_)), "{err:?}");
    assert!(!f.tmp.path().join("outside.txt").exists());
    assert!(!f.paths().root().join("outside.txt").exists());
    assert!(!f.paths().apps().join("outside.txt").exists());
}

/// Thay đổi distribution-upkeep-and-real-email: scenario "Metadata hết hạn" và "Máy chủ đã gia
/// hạn". Metadata hết hạn không làm VietLauncher báo ngoại tuyến; ký lại thì hết thông báo.
#[tokio::test]
async fn expired_metadata_is_not_offline_and_clears_after_renewal() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    let signers: Vec<_> = f.keys.iter().map(feco_tuf::keys::source).collect();
    // Máy chủ không ký lại timestamp suốt 2 giờ.
    f.repo
        .refresh(
            &signers,
            feco_tuf::Expiry::default(),
            Timestamp::now() - jiff::SignedDuration::from_hours(2),
        )
        .await
        .unwrap();
    let err = l.sync(Timestamp::now()).await.unwrap_err();
    assert!(matches!(err, LauncherError::ExpiredMetadata(_)), "{err:?}");
    assert!(l.is_online(), "không phải ngoại tuyến");
    let notice = l.distribution_error().expect("có thông báo").to_owned();
    assert!(
        notice.starts_with("Dữ liệu phân phối của máy chủ đã hết hạn"),
        "{notice}"
    );
    assert!(
        !notice.contains("ExpiredMetadata") && !notice.contains("Tuf"),
        "{notice}"
    );
    assert_eq!(err.to_string(), notice);
    assert!(
        err.detail().contains("ExpiredMetadata"),
        "chi tiết vẫn có trong nhật ký"
    );
    assert!(kinds(l.events()).contains(&"expired_metadata".to_owned()));
    assert!(!l.state().catalog.is_empty(), "danh mục cũ vẫn giữ");
    // Máy chủ ký lại (việc định kỳ): đồng bộ được, thông báo biến mất.
    f.repo
        .maintain(&signers, feco_tuf::Expiry::default(), Timestamp::now())
        .await
        .unwrap();
    l.sync(Timestamp::now()).await.unwrap();
    assert_eq!(l.distribution_error(), None);
}

/// Scenario "Manifest giả": metadata không có chữ ký hợp lệ của nền tảng bị từ chối.
#[tokio::test]
async fn fake_manifest_is_rejected() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    let before = l.state().catalog.clone();

    // Kẻ tấn công ký danh mục bằng khóa của mình (gói "1.2.0" khác) và thay lên máy chủ.
    let attacker = Fixture::new().await;
    attacker.publish_app("soundlab", "1.2.0").await;
    attacker.publish_app("soundlab", "6.6.6").await;
    for file in [
        "2.targets.json",
        "2.snapshot.json",
        "3.targets.json",
        "3.snapshot.json",
        "timestamp.json",
    ] {
        std::fs::copy(
            attacker.repo.metadata_dir().join(file),
            f.repo.metadata_dir().join(file),
        )
        .unwrap();
    }
    let err = l.sync(Timestamp::now()).await.unwrap_err();
    assert!(matches!(err, LauncherError::InvalidMetadata(_)), "{err:?}");
    // Vẫn kết nối được máy chủ: không phải ngoại tuyến, thông báo không có chi tiết kỹ thuật.
    assert!(l.is_online());
    let notice = l.distribution_error().expect("có thông báo");
    assert!(
        notice.contains("không hợp lệ") && !notice.contains("Tuf"),
        "{notice}"
    );
    assert_eq!(
        l.state().catalog,
        before,
        "danh mục giữ nguyên bản đã xác minh"
    );
    assert!(kinds(l.events()).contains(&"invalid_metadata".to_owned()));
}

/// Scenario "Cập nhật lỗi giữa chừng" và "Quay lại bản trước".
#[tokio::test]
async fn interrupted_update_keeps_old_version_and_rollback_needs_no_download() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.1.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    l.install(&entry(&l, "soundlab", "1.1.0"), Timestamp::now())
        .await
        .unwrap();

    let name = f.publish_app("soundlab", "1.2.0").await;
    l.sync(Timestamp::now()).await.unwrap();
    let update = l.my_apps()[0].update.clone().expect("có bản cập nhật");
    assert_eq!(update.version, "1.2.0");

    // Mất kết nối khi tải: gói không tới được.
    let stored = f.stored_target(&name, &update.sha256);
    let hidden = stored.with_extension("hidden");
    std::fs::rename(&stored, &hidden).unwrap();
    let err = l.install(&update, Timestamp::now()).await.unwrap_err();
    assert!(!matches!(err, LauncherError::InvalidPackage(_)), "{err:?}");
    let plan = l.prepare_launch("soundlab").expect("bản cũ vẫn mở được");
    assert_eq!(plan.version, "1.1.0");
    let leftovers: Vec<String> = std::fs::read_dir(f.paths().app("soundlab"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(leftovers, ["1.1.0"], "không còn thư mục tạm");

    // Lần kiểm tra sau có mạng: cập nhật thành công, bản cũ được giữ để quay lại.
    std::fs::rename(&hidden, &stored).unwrap();
    let results = l.update_all(Timestamp::now(), &Default::default()).await;
    assert!(results.iter().all(|(_, r)| r.is_ok()), "{results:?}");
    assert_eq!(l.prepare_launch("soundlab").unwrap().version, "1.2.0");
    assert_eq!(l.my_apps()[0].previous_version.as_deref(), Some("1.1.0"));
    assert!(!l.due_for_update_check(Timestamp::now()));
    assert!(l.due_for_update_check(Timestamp::now() + SignedDuration::from_hours(6)));

    // "Quay lại 1.1.0" khi không có mạng: không cần tải lại.
    std::fs::remove_dir_all(f.repo.dir()).unwrap();
    l.rollback("soundlab").unwrap();
    let plan = l.prepare_launch("soundlab").unwrap();
    assert_eq!(plan.version, "1.1.0");
    assert_eq!(
        std::fs::read_to_string(plan.program).unwrap(),
        "@echo soundlab 1.1.0"
    );
    assert_eq!(l.my_apps()[0].previous_version.as_deref(), Some("1.2.0"));
}

/// Scenario "Cập nhật tất cả bỏ qua bản đã bỏ qua" (thay đổi app-update-notices): bản người dùng
/// đã bỏ qua không được cài bằng "Cập nhật tất cả" hay tự cập nhật; bản mới hơn nữa thì có.
#[tokio::test]
async fn update_all_leaves_skipped_versions() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.0.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    l.install(&entry(&l, "soundlab", "1.0.0"), Timestamp::now())
        .await
        .unwrap();
    f.publish_app("soundlab", "2.0.0").await;
    l.sync(Timestamp::now()).await.unwrap();
    let skipped: std::collections::BTreeMap<String, String> =
        [("soundlab".to_owned(), "2.0.0".to_owned())].into();
    assert!(l.update_all(Timestamp::now(), &skipped).await.is_empty());
    assert_eq!(l.prepare_launch("soundlab").unwrap().version, "1.0.0");
    // Bản 2.1.0 chưa bị bỏ qua: được cập nhật.
    f.publish_app("soundlab", "2.1.0").await;
    l.sync(Timestamp::now()).await.unwrap();
    let results = l.update_all(Timestamp::now(), &skipped).await;
    assert_eq!(results.len(), 1);
    assert!(results[0].1.is_ok(), "{results:?}");
    assert_eq!(l.prepare_launch("soundlab").unwrap().version, "2.1.0");
}

/// Scenario "Phát hành 10%" phía launcher: thiết bị ngoài nhóm vẫn ở bản cũ; vào nhóm thì
/// được đề nghị bản mới.
#[tokio::test]
async fn staged_rollout_limits_offered_update() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    l.install(&entry(&l, "soundlab", "1.2.0"), Timestamp::now())
        .await
        .unwrap();
    f.publish_app("soundlab", "1.3.0").await;
    l.sync(Timestamp::now()).await.unwrap();

    let device = l.device_id().unwrap();
    assert_eq!(device.len(), 32);
    assert_eq!(l.device_id().unwrap(), device, "mã thiết bị không đổi");
    // Máy chủ: thiết bị này vẫn ở 1.2.0 (ngoài 10%).
    l.set_rollout("soundlab", Some("1.2.0".into())).unwrap();
    assert!(l.my_apps()[0].update.is_none());
    assert!(l
        .update_all(Timestamp::now(), &Default::default())
        .await
        .is_empty());
    // Máy chủ: thiết bị này được nhận 1.3.0.
    l.set_rollout("soundlab", Some("1.3.0".into())).unwrap();
    assert_eq!(l.my_apps()[0].update.as_ref().unwrap().version, "1.3.0");
    // Không có thông tin phát hành dần (app không qua danh mục): nhận bản mới nhất đã ký.
    l.set_rollout("soundlab", None).unwrap();
    assert_eq!(l.update_for("soundlab").unwrap().version, "1.3.0");
}

/// Scenario "Không có mạng": "App của tôi" vẫn hiện và mở được; danh mục báo ngoại tuyến.
#[tokio::test]
async fn offline_start_keeps_my_apps_usable() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    {
        let mut l = f.launcher().await;
        l.sync(Timestamp::now()).await.unwrap();
        l.install(&entry(&l, "soundlab", "1.2.0"), Timestamp::now())
            .await
            .unwrap();
        l.set_user_name(Some("Lan".into())).unwrap();
    }
    // Khởi động lại launcher khi đã ngắt mạng.
    let mut l = f.offline_launcher().await;
    let err = l.sync(Timestamp::now()).await.unwrap_err();
    assert!(matches!(err, LauncherError::Offline(_)), "{err:?}");
    assert!(err.to_string().starts_with("Đang ngoại tuyến"));
    assert!(!l.is_online());
    assert_eq!(l.my_apps().len(), 1);
    assert_eq!(l.prepare_launch("soundlab").unwrap().version, "1.2.0");
    assert_eq!(l.state().user_name.as_deref(), Some("Lan"));
    assert!(!kinds(l.events()).contains(&"invalid_metadata".to_owned()));
}

/// Ngoại tuyến quá 7 ngày kể từ lần đồng bộ thành công gần nhất thì không mở app nữa (danh sách
/// thu hồi có thể đã cũ); trong 7 ngày vẫn mở được.
#[tokio::test]
async fn launch_needs_a_sync_within_seven_days() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    let synced = Timestamp::now();
    {
        let mut l = f.launcher().await;
        l.sync(synced).await.unwrap();
        l.install(&entry(&l, "soundlab", "1.2.0"), synced)
            .await
            .unwrap();
    }
    let mut l = f.offline_launcher().await;
    assert!(l.sync(Timestamp::now()).await.is_err());
    let day = SignedDuration::from_hours(24);
    assert_eq!(
        l.prepare_launch_at("soundlab", synced + day * 6)
            .unwrap()
            .version,
        "1.2.0"
    );
    let err = l
        .prepare_launch_at("soundlab", synced + day * 8)
        .unwrap_err();
    assert!(matches!(err, LauncherError::StaleSync), "{err:?}");
    assert!(err.to_string().contains("đồng bộ"), "{err}");
    // Đồng bộ lại được thì mở bình thường.
    let mut l = f.launcher().await;
    l.sync(synced + day * 8).await.unwrap();
    assert!(l.prepare_launch_at("soundlab", synced + day * 8).is_ok());
}

/// Gói có hai mục trùng nhau trên NTFS (khác hoa thường hoặc có `./`) bị từ chối, dù đã được ký:
/// tệp được quét có thể không phải tệp được chạy.
#[tokio::test]
async fn package_with_colliding_entries_is_rejected() {
    let f = Fixture::new().await;
    f.publish(
        "clash",
        "1.0.0",
        &[
            ("bin/clash.cmd", b"@echo sach"),
            ("./bin/CLASH.cmd", b"@echo doc"),
        ],
    )
    .await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    let err = l
        .install(&entry(&l, "clash", "1.0.0"), Timestamp::now())
        .await
        .unwrap_err();
    assert!(
        matches!(&err, LauncherError::InvalidPackage(d) if d.contains("trùng")),
        "{err:?}"
    );
    assert!(l.state().apps.is_empty());
}

/// File chạy có ký tự đặc biệt của `cmd.exe` bị từ chối khi cài (app terminal mở qua `cmd /C`).
#[tokio::test]
async fn entry_with_shell_metacharacters_is_rejected() {
    let f = Fixture::new().await;
    let name = target("kibi", "0.3.3");
    let upload = f.tmp.path().join("uploads");
    std::fs::create_dir_all(&upload).unwrap();
    let file = upload.join(&name);
    make_zip(&file, &[("kibi.exe&calc.exe", b"x"), ("kibi.exe", b"y")]);
    let meta = TargetMeta {
        app: "kibi".into(),
        version: "0.3.3".into(),
        platform: PLATFORM.into(),
        entry: Some("kibi.exe&calc.exe".into()),
        terminal: true,
        ..Default::default()
    };
    f.repo
        .publish(
            &file,
            &name,
            &meta,
            &signers(&f.keys),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    let err = l
        .install(&entry(&l, "kibi", "0.3.3"), Timestamp::now())
        .await
        .unwrap_err();
    assert!(matches!(err, LauncherError::InvalidPackage(_)), "{err:?}");
    assert!(l.state().apps.is_empty());
}

/// Scenario "Phiên bản bị thu hồi": sau lần đồng bộ kế tiếp không cho mở, hiện lý do.
#[tokio::test]
async fn revoked_version_is_blocked_after_next_sync() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.1.0").await;
    let bad = f.publish_app("soundlab", "1.2.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    l.install(&entry(&l, "soundlab", "1.1.0"), Timestamp::now())
        .await
        .unwrap();
    l.install(&entry(&l, "soundlab", "1.2.0"), Timestamp::now())
        .await
        .unwrap();

    f.revoke(&bad, "Phát hiện mã độc").await;
    assert!(l.prepare_launch("soundlab").is_ok(), "chưa đồng bộ");
    l.sync(Timestamp::now()).await.unwrap();
    let err = l.prepare_launch("soundlab").unwrap_err();
    assert!(matches!(err, LauncherError::Revoked { .. }), "{err:?}");
    assert!(err.to_string().contains("Phát hiện mã độc"), "{err}");
    assert_eq!(
        l.my_apps()[0].status,
        AppStatus::Revoked {
            reason: "Phát hiện mã độc".into()
        }
    );
    // Trạng thái thu hồi được lưu: khởi động lại khi ngoại tuyến vẫn chặn.
    let offline = f.offline_launcher().await;
    assert!(offline.prepare_launch("soundlab").is_err());
    // Đề xuất: quay lại bản an toàn (hoặc gỡ).
    l.rollback("soundlab").unwrap();
    assert_eq!(l.prepare_launch("soundlab").unwrap().version, "1.1.0");
    // Không cài lại được bản đã thu hồi.
    assert!(l.state().catalog.iter().all(|e| e.version != "1.2.0"));
}

/// Scenario "Gỡ app": xóa thư mục cài đặt và dữ liệu cục bộ, app khác không bị ảnh hưởng.
#[tokio::test]
async fn uninstall_removes_only_that_app() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    f.publish_app("paintbox", "0.9.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    for (app, v) in [("soundlab", "1.2.0"), ("paintbox", "0.9.0")] {
        l.install(&entry(&l, app, v), Timestamp::now())
            .await
            .unwrap();
        let data = l.prepare_launch(app).unwrap().data_dir;
        std::fs::write(data.join("settings.json"), b"{}").unwrap();
    }

    l.uninstall("soundlab", true).unwrap();
    assert!(!f.paths().app("soundlab").exists());
    assert!(!f.paths().app_data("soundlab").exists());
    assert!(l.prepare_launch("paintbox").is_ok());
    assert!(f
        .paths()
        .app_data("paintbox")
        .join("settings.json")
        .exists());

    // Mặc định giữ dữ liệu cục bộ.
    l.uninstall("paintbox", false).unwrap();
    assert!(!f.paths().app("paintbox").exists());
    assert!(f
        .paths()
        .app_data("paintbox")
        .join("settings.json")
        .exists());
    assert!(l.my_apps().is_empty());
    assert!(matches!(
        l.uninstall("paintbox", false),
        Err(LauncherError::NotInstalled(_))
    ));
}

/// Mở app: chỉ truyền mã khởi chạy và thông tin của chính app đó, không truyền biến của launcher.
#[tokio::test]
async fn launch_command_passes_only_app_specific_values() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    l.install(&entry(&l, "soundlab", "1.2.0"), Timestamp::now())
        .await
        .unwrap();
    let plan = l.prepare_launch("soundlab").unwrap();
    let cmd = command(
        &plan,
        &LaunchEnv {
            launch_code: Some("ma-mot-lan".into()),
            server_url: "http://127.0.0.1:8080/".into(),
            issuer_url: "http://127.0.0.1:4444/".into(),
            broker_url: Some("http://127.0.0.1:5000/".into()),
            broker_secret: Some("bi-mat".into()),
            ai_url: Some("http://127.0.0.1:5001/v1".into()),
            ai_key: Some("khoa-ai".into()),
            ai_mode: Some("local".into()),
        },
    );
    let envs: std::collections::HashMap<String, Option<String>> = cmd
        .get_envs()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.map(|v| v.to_string_lossy().into_owned()),
            )
        })
        .collect();
    assert_eq!(envs["FECO_LAUNCH_CODE"].as_deref(), Some("ma-mot-lan"));
    assert_eq!(envs["FECO_CLIENT_ID"].as_deref(), Some("client-soundlab"));
    assert_eq!(envs["FECO_LAUNCHER_SECRET"].as_deref(), Some("bi-mat"));
    assert_eq!(
        envs["FECO_AI_URL"].as_deref(),
        Some("http://127.0.0.1:5001/v1")
    );
    assert_eq!(envs["FECO_AI_KEY"].as_deref(), Some("khoa-ai"));
    assert_eq!(envs["FECO_AI_MODE"].as_deref(), Some("local"));
    assert_eq!(cmd.get_program(), plan.program.as_os_str());
}

/// Scenario "App xin token của app khác": API cục bộ từ chối client ID không khớp.
#[tokio::test]
async fn broker_refuses_codes_for_other_apps() {
    let tmp = tempfile::tempdir().unwrap();
    let events = EventLog::new(tmp.path().join("events.jsonl"));
    let issuer: Issuer = Arc::new(|client_id: String| {
        Box::pin(async move {
            Ok(LaunchCode {
                code: format!("ma-cho-{client_id}"),
                expires_in: 60,
            })
        })
    });
    let broker = Broker::new(issuer, events.clone());
    let addr = broker.serve().await.unwrap();
    let secret_a = broker.register("client-a");
    let http = reqwest::Client::new();
    let ask = |secret: &str, client: &str| {
        http.post(format!("http://{addr}/v1/launch-code"))
            .bearer_auth(secret)
            .json(&serde_json::json!({ "client_id": client }))
            .send()
    };

    let res = ask(&secret_a, "client-b").await.unwrap();
    assert_eq!(res.status(), 403);
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(body["error"], "client_mismatch");
    assert!(kinds(&events).contains(&"token_request_for_other_app".to_owned()));

    let res = ask("bi-mat-doan-bua", "client-a").await.unwrap();
    assert_eq!(res.status(), 401);

    let res = ask(&secret_a, "client-a").await.unwrap();
    assert_eq!(res.status(), 200);
    let code: LaunchCode = res.json().await.unwrap();
    assert_eq!(code.code, "ma-cho-client-a");

    // App đã thoát: bí mật của lần chạy đó bị hủy.
    broker.unregister(&secret_a);
    let res = ask(&secret_a, "client-a").await.unwrap();
    assert_eq!(res.status(), 401);
}

/// Spec custom-build-orders, "Bàn giao mốc và nghiệm thu": bản build bàn giao là app riêng tư,
/// chỉ hiện trong launcher của người dùng mà máy chủ liệt kê (`GET /v1/catalog/private`).
#[tokio::test]
async fn private_apps_show_only_for_their_customer() {
    let f = Fixture::new().await;
    f.publish_app("paintbox", "0.9.0").await;
    f.publish_app("kho-rieng", "0.1.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    let apps = |l: &Launcher| -> Vec<String> {
        l.catalog_latest().iter().map(|e| e.app.clone()).collect()
    };
    assert_eq!(apps(&l), ["paintbox"], "chưa đăng nhập: app riêng tư bị ẩn");
    assert!(
        entry(&l, "kho-rieng", "0.1.0").private,
        "cờ riêng tư đi theo chữ ký TUF"
    );
    l.set_private_apps(["kho-rieng".to_owned()].into()).unwrap();
    assert_eq!(apps(&l), ["kho-rieng", "paintbox"]);
    // Danh sách được lưu cùng trạng thái, và xóa khi người dùng đăng xuất.
    let l2 = f.launcher().await;
    assert_eq!(apps(&l2), ["kho-rieng", "paintbox"]);
    l.set_private_apps(Default::default()).unwrap();
    assert_eq!(apps(&l), ["paintbox"]);
}

/// launcher-sidebar-and-web-apps, scenario "App web trên Windows", "Mở app web": target nền tảng
/// `web` hiện trên mọi nền tảng; app có gói cho máy này thì dùng gói đó; "Thêm" tải và kiểm gói
/// nhỏ; mở app web trả địa chỉ đã ký, không cần tệp chạy.
#[tokio::test]
async fn web_apps_show_everywhere_and_open_their_url() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    let upload = f.tmp.path().join("uploads");
    std::fs::create_dir_all(&upload).unwrap();
    for (app, url) in [
        ("thesisai", "http://localhost:3000/auth/feco"),
        // App vừa có gói Windows vừa có bản web: launcher trên Windows dùng gói Windows.
        ("soundlab", "https://soundlab.example/"),
    ] {
        let name = format!("{app}-web.zip");
        let file = upload.join(&name);
        make_zip(&file, &[("webapp.json", b"{}"), ("NOTICE.txt", b"web")]);
        let meta = TargetMeta {
            app: app.into(),
            version: if app == "soundlab" { "1.2.0" } else { "0.1.0" }.into(),
            platform: "web".into(),
            title: Some("ThesisAI".into()),
            entry: Some("webapp.json".into()),
            client_id: Some(format!("client-{app}")),
            web_url: Some(url.into()),
            ..Default::default()
        };
        f.repo
            .publish(
                &file,
                &name,
                &meta,
                &signers(&f.keys),
                Expiry::default(),
                Timestamp::now(),
            )
            .await
            .unwrap();
    }
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    let latest: Vec<(String, String)> = l
        .catalog_latest()
        .iter()
        .map(|e| (e.app.clone(), e.platform.clone()))
        .collect();
    assert_eq!(
        latest,
        [
            ("soundlab".into(), PLATFORM.into()),
            ("thesisai".into(), "web".into())
        ]
    );
    let web = entry(&l, "thesisai", "0.1.0");
    assert!(web.is_web() && web.info.web);
    assert_eq!(
        web.info.web_url.as_deref(),
        Some("http://localhost:3000/auth/feco")
    );
    assert_eq!(web.platforms, ["web"]);

    l.install(&web, Timestamp::now()).await.unwrap();
    let plan = l.prepare_launch("thesisai").unwrap();
    assert_eq!(
        plan.web_url.as_deref(),
        Some("http://localhost:3000/auth/feco")
    );
    assert!(!plan.terminal);
    assert_eq!(l.my_apps().len(), 1);
    // App desktop vẫn chạy tệp trong gói.
    l.install(&entry(&l, "soundlab", "1.2.0"), Timestamp::now())
        .await
        .unwrap();
    assert!(l.prepare_launch("soundlab").unwrap().web_url.is_none());
}

/// Thay đổi launcher-self-update: scenario "Có bản launcher mới", "Gói bị sửa", "Không hiện trong
/// Cửa hàng". Gói VietLauncher được tải qua kho phân phối, kiểm tra, chờ cài, rồi thay tệp đang chạy
/// lúc khởi động lại.
#[tokio::test]
async fn self_update_downloads_verifies_and_installs_on_restart() {
    use feco_launcher::install::SELF_APP;
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    let name = f.publish_app(SELF_APP, "99.0.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();

    // Không hiện trong Cửa hàng.
    assert!(l.catalog_latest().iter().all(|e| e.app != SELF_APP));
    assert!(l.catalog_latest().iter().any(|e| e.app == "soundlab"));
    assert!(l.self_update("99.0.0").is_none(), "đang chạy bản mới nhất");
    let update = l
        .self_update("1.17.0")
        .cloned()
        .expect("có bản VietLauncher mới");
    assert_eq!(update.version, "99.0.0");

    // Gói bị sửa sau khi ký: từ chối, không có gì chờ cài, ghi sự kiện bảo mật.
    let stored = f.stored_target(&name, &update.sha256);
    let original = std::fs::read(&stored).unwrap();
    std::fs::write(&stored, b"goi bi sua").unwrap();
    let err = l.stage_self_update(&update).await.unwrap_err();
    assert!(matches!(err, LauncherError::InvalidPackage(_)), "{err:?}");
    assert_eq!(l.pending_self_update(), None);
    assert!(kinds(l.events()).contains(&"invalid_package".to_owned()));

    // Gói đúng: tải, kiểm tra, chờ cài.
    std::fs::write(&stored, original).unwrap();
    let exe = l.stage_self_update(&update).await.unwrap();
    assert_eq!(
        std::fs::read_to_string(&exe).unwrap(),
        "@echo feco-launcher 99.0.0"
    );
    assert_eq!(l.pending_self_update().as_deref(), Some("99.0.0"));
    assert!(kinds(l.events()).contains(&"self_update_staged".to_owned()));

    // Khởi động lại: bản chờ thay tệp đang chạy.
    let current = f.tmp.path().join("cai-dat").join("feco-launcher.cmd");
    std::fs::create_dir_all(current.parent().unwrap()).unwrap();
    std::fs::write(&current, "@echo feco-launcher 1.17.0").unwrap();
    let installed =
        feco_launcher::selfupdate::apply_pending(&f.paths().self_update(), &current, "1.17.0")
            .unwrap();
    assert_eq!(installed.as_deref(), Some("99.0.0"));
    assert_eq!(
        std::fs::read_to_string(&current).unwrap(),
        "@echo feco-launcher 99.0.0"
    );
    assert_eq!(l.pending_self_update(), None);

    // Bản bị thu hồi không được đề nghị.
    f.revoke(&name, "Lỗi nghiêm trọng").await;
    l.sync(Timestamp::now()).await.unwrap();
    assert!(l.self_update("1.17.0").is_none());
}

/// Gói `app` đóng kèm VietLauncher.app: tệp zip thật và mục danh sách như lúc dựng.
fn bundle(f: &Fixture, app: &str, version: &str) -> feco_launcher::bundled::BundledApp {
    use sha2::Digest;
    let dir = f
        .tmp
        .path()
        .join("VietLauncher.app/Contents/Resources/apps");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(target(app, version));
    let program = format!("{app}.app/Contents/MacOS/{app}");
    make_zip(&file, &[(program.as_str(), b"dong kem")]);
    let bytes = std::fs::read(&file).unwrap();
    let manifest = serde_json::json!([{
        "app": app, "title": app, "version": version, "platform": PLATFORM,
        "target": target(app, version), "length": bytes.len(),
        "sha256": hex::encode(sha2::Sha256::digest(&bytes)), "entry": program,
    }]);
    feco_launcher::bundled::load(&manifest.to_string(), &dir, PLATFORM)
        .unwrap()
        .remove(0)
}

/// Thay đổi launcher-macos-app-bundle: scenario "Cài app đóng kèm", "Gói đóng kèm bị sửa", "Kho có bản
/// mới hơn". App không có trong kho vẫn hiện, cài và mở được không cần giấy phép; bản mới lấy từ kho thì
/// cần giấy phép như mọi app.
#[tokio::test]
async fn bundled_app_installs_from_the_app_bundle_and_updates_from_the_store() {
    const DEVICE: &str = "0123456789abcdef0123456789abcdef";
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    let kit = bundle(&f, "vietmeet", "0.1.1");
    let mut l = f.launcher().await;
    l.set_app_bundle(vec![kit.clone()]);
    l.sync(Timestamp::now()).await.unwrap();
    let shown: Vec<&str> = l.catalog_latest().iter().map(|e| e.app.as_str()).collect();
    assert_eq!(shown, ["soundlab", "vietmeet"]);
    let meet = entry(&l, "vietmeet", "0.1.1");
    assert!(l.is_bundled(&meet) && !l.is_bundled(&entry(&l, "soundlab", "1.2.0")));

    // Gói bị sửa (cùng độ dài) sau khi dựng: từ chối, ghi sự kiện bảo mật.
    let original = std::fs::read(&kit.path).unwrap();
    std::fs::write(&kit.path, vec![0u8; original.len()]).unwrap();
    let err = l.install(&meet, Timestamp::now()).await.unwrap_err();
    assert!(matches!(err, LauncherError::InvalidPackage(_)), "{err:?}");
    assert!(kinds(l.events()).contains(&"invalid_package".to_owned()));
    std::fs::write(&kit.path, original).unwrap();

    l.install(&meet, Timestamp::now()).await.unwrap();
    let plan = l.prepare_launch("vietmeet").unwrap();
    assert_eq!(std::fs::read(&plan.program).unwrap(), b"dong kem");
    assert!(l.unlicensed(DEVICE).is_empty());
    assert!(!l.update_needs_license("vietmeet", DEVICE));

    // Kho có bản mới hơn: được đề nghị cập nhật, và phải xin giấy phép trước.
    f.publish_app("vietmeet", "0.2.0").await;
    l.sync(Timestamp::now()).await.unwrap();
    assert_eq!(l.update_for("vietmeet").unwrap().version, "0.2.0");
    assert!(l.update_needs_license("vietmeet", DEVICE));
    let update = entry(&l, "vietmeet", "0.2.0");
    l.install(&update, Timestamp::now()).await.unwrap();
    assert_eq!(l.unlicensed(DEVICE), ["vietmeet"]);

    // VietLauncher không đóng kèm gói đó thì cờ trong state.json không bỏ qua được giấy phép.
    drop(l);
    let other = f.launcher().await;
    assert_eq!(other.unlicensed(DEVICE), ["vietmeet"]);
}

/// Scenario "DMG không phải bản cập nhật": `publish-launcher.sh` ký DMG cùng mã app và phiên bản, với
/// nền tảng riêng và không có tệp chạy; VietLauncher đã cài vẫn chọn gói zip.
#[tokio::test]
async fn dmg_in_the_store_is_not_an_update() {
    use feco_launcher::install::SELF_APP;
    let f = Fixture::new().await;
    let zip = f.publish_app(SELF_APP, "99.0.0").await;
    let name = format!("{SELF_APP}-99.0.0-{PLATFORM}.dmg");
    let file = f.tmp.path().join(&name);
    std::fs::write(&file, b"dmg").unwrap();
    let meta = TargetMeta {
        app: SELF_APP.into(),
        version: "99.0.0".into(),
        platform: format!("{PLATFORM}-dmg"),
        title: Some("VietLauncher".into()),
        ..Default::default()
    };
    f.repo
        .publish(
            &file,
            &name,
            &meta,
            &signers(&f.keys),
            Expiry::default(),
            Timestamp::now(),
        )
        .await
        .unwrap();
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    assert_eq!(l.self_update("1.26.5").unwrap().target, zip);
    assert!(l.state().catalog.iter().all(|e| e.target != name));
}

/// Chạy từ gói `.app`: gói VietLauncher chỉ có tệp chạy (pipeline cũ) không được đề nghị.
#[tokio::test]
async fn app_bundle_ignores_updates_without_an_app_bundle() {
    use feco_launcher::install::SELF_APP;
    let f = Fixture::new().await;
    f.publish_app(SELF_APP, "99.0.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    assert!(l.self_update("1.26.2").is_some());
    l.set_app_bundle(Vec::new());
    assert!(l.self_update("1.26.2").is_none());
}

/// Giấy phép do máy chủ kiểm thử ký cho (app, máy).
fn signed_license(
    kp: &ring::signature::Ed25519KeyPair,
    app: &str,
    device: &str,
) -> feco_launcher::license::InstallLicense {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let body =
        serde_json::json!({"v": 1, "sub": "u", "app": app, "device": device, "issued_at": 1})
            .to_string();
    feco_launcher::license::InstallLicense {
        license: b64.encode(body.as_bytes()),
        signature: b64.encode(kp.sign(body.as_bytes()).as_ref()),
    }
}

/// Scenario "Giấy phép theo máy" (vnd-prices-and-device-licenses): bản cài chỉ có giá trị trên máy
/// có giấy phép; trạng thái chép sang máy khác không mở được; gỡ máy trên web bỏ giấy phép.
#[tokio::test]
async fn install_license_binds_to_machine() {
    use base64::Engine;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    f.publish_app("paintbox", "0.9.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    for (app, v) in [("soundlab", "1.2.0"), ("paintbox", "0.9.0")] {
        l.install(&entry(&l, app, v), Timestamp::now())
            .await
            .unwrap();
    }
    let kp = Ed25519KeyPair::from_seed_unchecked(&[9u8; 32]).unwrap();
    let key = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(kp.public_key().as_ref());
    let (a, b) = (
        "0123456789abcdef0123456789abcdef",
        "fedcba9876543210fedcba9876543210",
    );
    assert_eq!(l.machine(), None, "trạng thái cũ chưa ghi mã máy");
    assert_eq!(l.unlicensed(a).len(), 2);
    l.set_license("soundlab", signed_license(&kp, "soundlab", a), &key)
        .unwrap();
    l.set_machine(a).unwrap();
    assert!(l.license_ok("soundlab", a));
    assert_eq!(l.unlicensed(a), ["paintbox"]);
    // Cùng thư mục dữ liệu trên máy khác: không giấy phép nào hợp lệ.
    assert!(!l.license_ok("soundlab", b));
    assert_eq!(l.unlicensed(b).len(), 2);
    // Giấy phép của app khác không dùng được cho app này.
    l.set_license("paintbox", signed_license(&kp, "soundlab", a), &key)
        .unwrap();
    assert!(!l.license_ok("paintbox", a));
    // Giấy phép và mã máy được lưu lại.
    drop(l);
    let mut l = f.launcher().await;
    assert_eq!(l.machine(), Some(a));
    assert!(l.license_ok("soundlab", a));
    // Máy bị gỡ trên web: máy chủ không còn liệt kê app → bỏ giấy phép.
    l.keep_licenses(&Default::default()).unwrap();
    assert!(!l.license_ok("soundlab", a));
    // Gỡ app thì bỏ luôn giấy phép.
    l.set_license("soundlab", signed_license(&kp, "soundlab", a), &key)
        .unwrap();
    l.uninstall("soundlab", false).unwrap();
    assert!(!l.license_ok("soundlab", a));
}

/// Spec local-ai, scenario "Gói mô hình bị sửa": gói AI tại chỗ đi qua TUF như app khác; gói bị
/// sửa bị từ chối và xóa, launcher không cấp `FECO_AI_*` (app dùng AI của máy chủ). Gói đúng
/// thì AI tại chỗ dùng được và mỗi lần mở app có khóa riêng.
#[tokio::test]
async fn local_ai_bundle_goes_through_tuf_and_tampering_is_refused() {
    use feco_launcher::local_ai::{Hardware, LocalAi, Status, APP_ID};
    let bundle =
        br#"{"runtime":"llama-server.exe","models":[{"id":"qwen3.5-9b","name":"Qwen3.5 9B",
        "file":"models/qwen.gguf","license":"Apache-2.0","min_ram_gb":12}]}"#;
    let files: [(&str, &[u8]); 4] = [
        ("bin/veco-local-ai.cmd", b"@echo khong mo truc tiep"),
        ("local-ai.json", bundle),
        ("llama-server.exe", b"runtime"),
        ("models/qwen.gguf", b"GGUF mo hinh"),
    ];
    let f = Fixture::new().await;
    let name = f.publish(APP_ID, "1.0.0", &files).await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    let e = entry(&l, APP_ID, "1.0.0");
    let stored = f.stored_target(&name, &e.sha256);
    let mut bytes = std::fs::read(&stored).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xff;
    std::fs::write(&stored, &bytes).unwrap();

    let ai = LocalAi::new(
        f.tmp.path().join("local-ai"),
        Hardware {
            ram_gb: 32,
            vram_gb: 0,
        },
        true,
        l.events().clone(),
    );
    let err = l.install(&e, Timestamp::now()).await.unwrap_err();
    assert!(matches!(err, LauncherError::InvalidPackage(_)), "{err:?}");
    assert!(!f.paths().version(APP_ID, "1.0.0").exists(), "gói bị xóa");
    ai.set_bundle(l.prepare_launch(APP_ID).ok().map(|p| p.working_dir));
    assert_eq!(ai.status(), Status::NotInstalled);
    assert!(
        ai.register("notes").is_none(),
        "không có AI tại chỗ: app dùng máy chủ"
    );

    f.publish(APP_ID, "1.0.1", &files).await;
    l.sync(Timestamp::now()).await.unwrap();
    l.install(&entry(&l, APP_ID, "1.0.1"), Timestamp::now())
        .await
        .unwrap();
    ai.set_bundle(l.prepare_launch(APP_ID).ok().map(|p| p.working_dir));
    assert_eq!(
        ai.status(),
        Status::Ready {
            model: "Qwen3.5 9B".into()
        }
    );
    let (a, b) = (ai.register("notes").unwrap(), ai.register("paint").unwrap());
    assert_ne!(a, b, "mỗi lần mở app có khóa riêng");
}

// ---------- Thay đổi repo-linked-submission: quay về phiên bản do quản trị chỉ định ----------

/// Scenario "Có sẵn bản trước trên máy": dùng lại 1.2.0 mà không tải, báo một lần, giữ dữ liệu.
#[tokio::test]
async fn admin_rollback_reuses_the_previous_version_on_disk() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    l.install(&entry(&l, "soundlab", "1.2.0"), Timestamp::now())
        .await
        .unwrap();
    f.publish_app("soundlab", "1.3.0").await;
    l.sync(Timestamp::now()).await.unwrap();
    l.update_all(Timestamp::now(), &Default::default()).await;
    assert_eq!(l.prepare_launch("soundlab").unwrap().version, "1.3.0");
    let data = f.paths().app_data("soundlab");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("ghi-am.json"), "{}").unwrap();

    // Máy chủ: 1.3.0 đã rút, về 1.2.0. Không có mạng tới kho: vẫn chuyển được (không tải).
    l.set_rollout("soundlab", Some("1.2.0".into())).unwrap();
    l.set_rollback("soundlab", Some("1.2.0".into())).unwrap();
    std::fs::remove_dir_all(f.repo.dir()).unwrap();
    let results = l.downgrade_all(Timestamp::now(), &Default::default()).await;
    assert_eq!(results.len(), 1);
    let d = results[0].1.as_ref().expect("chuyển được");
    assert_eq!(
        (d.version.as_str(), d.reused, d.notify),
        ("1.2.0", true, true)
    );
    let plan = l.prepare_launch("soundlab").unwrap();
    assert_eq!(plan.version, "1.2.0");
    assert_eq!(
        std::fs::read_to_string(plan.program).unwrap(),
        "@echo soundlab 1.2.0"
    );
    assert!(
        data.join("ghi-am.json").is_file(),
        "dữ liệu cục bộ giữ nguyên"
    );
    assert!(kinds(l.events()).contains(&"downgraded".to_owned()));
    // Không chuyển lần hai, không báo lần hai; bản đã rút không được đề nghị như bản cập nhật.
    assert!(l
        .downgrade_all(Timestamp::now(), &Default::default())
        .await
        .is_empty());
    assert!(l.update_for("soundlab").is_none());
    assert!(l.state().rollback.is_empty());
    assert!(l.state().downgrade_notices.contains("soundlab@1.2.0"));
}

/// Scenario "Cài mới ở bản đã rút": máy không có 1.2.0 thì tải và xác minh qua TUF; lỗi giữa
/// chừng thì bản đang cài vẫn mở được và lần sau thử lại.
#[tokio::test]
async fn admin_rollback_downloads_the_target_when_not_on_disk() {
    let f = Fixture::new().await;
    let older = f.publish_app("soundlab", "1.2.0").await;
    f.publish_app("soundlab", "1.3.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    l.install(&entry(&l, "soundlab", "1.3.0"), Timestamp::now())
        .await
        .unwrap();
    l.set_rollback("soundlab", Some("1.2.0".into())).unwrap();

    // Gói 1.2.0 không tới được: giữ 1.3.0, còn chờ chuyển.
    let target = entry(&l, "soundlab", "1.2.0");
    let stored = f.stored_target(&older, &target.sha256);
    let hidden = stored.with_extension("hidden");
    std::fs::rename(&stored, &hidden).unwrap();
    let results = l.downgrade_all(Timestamp::now(), &Default::default()).await;
    assert!(results[0].1.is_err(), "{results:?}");
    assert_eq!(l.prepare_launch("soundlab").unwrap().version, "1.3.0");
    assert_eq!(
        l.state().rollback.get("soundlab").map(String::as_str),
        Some("1.2.0")
    );

    std::fs::rename(&hidden, &stored).unwrap();
    let results = l.downgrade_all(Timestamp::now(), &Default::default()).await;
    let d = results[0].1.as_ref().expect("chuyển được");
    assert_eq!(
        (d.version.as_str(), d.reused, d.notify),
        ("1.2.0", false, true)
    );
    let plan = l.prepare_launch("soundlab").unwrap();
    assert_eq!(plan.version, "1.2.0");
    assert_eq!(
        std::fs::read_to_string(plan.program).unwrap(),
        "@echo soundlab 1.2.0"
    );
}

/// Scenario "App đang chạy": 1.3.0 tiếp tục chạy, chuyển sau khi app đóng.
#[tokio::test]
async fn admin_rollback_waits_for_the_app_to_close() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    f.publish_app("soundlab", "1.3.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    l.install(&entry(&l, "soundlab", "1.3.0"), Timestamp::now())
        .await
        .unwrap();
    l.set_rollback("soundlab", Some("1.2.0".into())).unwrap();
    let running: std::collections::BTreeSet<String> = ["soundlab".to_owned()].into();
    assert!(l.downgrade_all(Timestamp::now(), &running).await.is_empty());
    let plan = l.prepare_launch("soundlab").unwrap();
    assert_eq!(plan.version, "1.3.0");
    assert!(plan.program.is_file(), "tệp của bản đang chạy còn nguyên");
    // App đóng.
    let results = l.downgrade_all(Timestamp::now(), &Default::default()).await;
    assert_eq!(results.len(), 1);
    assert_eq!(l.prepare_launch("soundlab").unwrap().version, "1.2.0");
}

/// Không có `rollback` thì không bao giờ hạ phiên bản, kể cả khi máy chủ trả bản nhỏ hơn.
#[tokio::test]
async fn no_downgrade_without_rollback() {
    let f = Fixture::new().await;
    f.publish_app("soundlab", "1.2.0").await;
    f.publish_app("soundlab", "1.3.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    l.install(&entry(&l, "soundlab", "1.3.0"), Timestamp::now())
        .await
        .unwrap();
    l.set_rollout("soundlab", Some("1.2.0".into())).unwrap();
    l.set_rollback("soundlab", None).unwrap();
    assert!(l.downgrade_for("soundlab").is_none());
    assert!(l
        .downgrade_all(Timestamp::now(), &Default::default())
        .await
        .is_empty());
    assert!(l
        .update_all(Timestamp::now(), &Default::default())
        .await
        .is_empty());
    assert_eq!(l.prepare_launch("soundlab").unwrap().version, "1.3.0");
    // `rollback` trỏ tới bản không nhỏ hơn bản đang cài: bỏ qua và xóa.
    l.set_rollback("soundlab", Some("1.3.0".into())).unwrap();
    assert!(l
        .downgrade_all(Timestamp::now(), &Default::default())
        .await
        .is_empty());
    assert!(l.state().rollback.is_empty());
    assert_eq!(l.prepare_launch("soundlab").unwrap().version, "1.3.0");
}

/// linux-app-packages 3.1, scenario "Zip không mang quyền Unix": tệp chạy chính được đặt quyền
/// 0755 sau khi giải nén; tệp khác giữ quyền trong zip.
#[cfg(unix)]
#[tokio::test]
async fn entry_gets_exec_bit_when_zip_has_none() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new().await;
    f.publish_mode(
        "soundlab",
        "1.0.0",
        &[
            (
                "bin/soundlab.cmd",
                b"#!/bin/sh
echo hi
",
            ),
            ("README.txt", b"doc"),
        ],
        0o644,
    )
    .await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    l.install(&entry(&l, "soundlab", "1.0.0"), Timestamp::now())
        .await
        .unwrap();
    let plan = l.prepare_launch("soundlab").unwrap();
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&plan.program), 0o755);
    assert_eq!(
        mode(
            &plan
                .program
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("README.txt")
        ),
        0o644
    );
}

/// Thay đổi hide-local-ai-and-binhai, "Tạm ẩn app khỏi Cửa hàng": app máy chủ ẩn (`hidden_apps`
/// của `GET /v1/catalog`) không có trong Cửa hàng và Thư viện, kể cả khi đã cài; danh sách được
/// lưu cùng trạng thái; bỏ ẩn thì app hiện lại.
#[tokio::test]
async fn hidden_apps_leave_store_and_library() {
    let f = Fixture::new().await;
    f.publish_app("paintbox", "0.9.0").await;
    f.publish_app("binhai-office", "1.0.0").await;
    f.publish_app("veco-local-ai-qwen", "1.0.0").await;
    let mut l = f.launcher().await;
    l.sync(Timestamp::now()).await.unwrap();
    l.install(&entry(&l, "binhai-office", "1.0.0"), Timestamp::now())
        .await
        .unwrap();
    let store = |l: &Launcher| -> Vec<String> {
        l.catalog_latest().iter().map(|e| e.app.clone()).collect()
    };
    let library =
        |l: &Launcher| -> Vec<String> { l.my_apps().into_iter().map(|a| a.app).collect() };
    assert_eq!(
        store(&l),
        ["binhai-office", "paintbox", "veco-local-ai-qwen"]
    );
    assert_eq!(library(&l), ["binhai-office"]);
    l.set_hidden_apps(vec!["binhai-office".into(), "veco-local-ai-*".into()])
        .unwrap();
    assert_eq!(store(&l), ["paintbox"]);
    assert!(library(&l).is_empty(), "app đã cài bị ẩn khỏi Thư viện");
    assert_eq!(l.installed().len(), 1, "app vẫn còn trên máy");
    let l2 = f.launcher().await;
    assert_eq!(store(&l2), ["paintbox"], "danh sách ẩn được lưu");
    l.set_hidden_apps(Vec::new()).unwrap();
    assert_eq!(library(&l), ["binhai-office"]);
}
