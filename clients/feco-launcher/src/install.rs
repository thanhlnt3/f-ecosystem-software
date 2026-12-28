//! Cài, cập nhật, quay lại, gỡ và chuẩn bị mở app con (spec launcher: "Cài đặt có xác minh",
//! "Cập nhật app con", "Gỡ app con", "Gỡ khẩn cấp"; design D4).
//!
//! Cập nhật nguyên tử: gói được tải vào `downloads/` và xác minh bằng TUF (độ dài, SHA-256,
//! chữ ký của nền tảng), giải nén vào thư mục tạm cạnh thư mục app, đổi tên thành thư mục
//! phiên bản, và chỉ khi đó mới ghi `state.json`. Lỗi ở bất kỳ bước nào trước đó thì trạng thái
//! cũ giữ nguyên và bản cũ vẫn mở được. Bản ngay trước được giữ lại trên đĩa để quay lại.

use crate::bundled::{self, BundledApp};
use crate::catalog::{self, CatalogEntry};
use crate::events::EventLog;
use crate::paths::{safe_component, safe_relative, Paths};
use crate::state::{InstalledApp, InstalledVersion, LocalState};
use feco_tuf::{Client, Revocation};
use jiff::{SignedDuration, Timestamp};
use serde_json::json;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Kiểm tra bản cập nhật mỗi 6 giờ (spec launcher, "Cập nhật app con").
pub const UPDATE_CHECK_INTERVAL: SignedDuration = SignedDuration::from_hours(6);

/// Thời gian tối đa từ lần đồng bộ thành công gần nhất mà app đã cài vẫn mở được khi ngoại tuyến.
pub const MAX_OFFLINE: SignedDuration = SignedDuration::from_hours(7 * 24);

/// Mã app dành riêng cho gói của chính VietLauncher trong kho phân phối (thay đổi
/// launcher-self-update). Gói này không hiện trong Cửa hàng hay Thư viện.
pub const SELF_APP: &str = "feco-launcher";

/// Thông báo khi metadata phân phối hết hạn (tiếng Việt; giao diện dịch bằng `i18n::t`).
pub const EXPIRED_METADATA_NOTICE: &str = "Dữ liệu phân phối của máy chủ đã hết hạn nên danh mục chưa cập nhật được. Các app đã cài vẫn mở được; VietLauncher sẽ tự thử lại. Nếu giờ trên máy tính đang sai, hãy chỉnh lại giờ.";
/// Thông báo khi metadata phân phối không hợp lệ.
pub const INVALID_METADATA_NOTICE: &str = "Dữ liệu phân phối từ máy chủ không hợp lệ nên đã bị từ chối. Danh mục chưa cập nhật được; các app đã cài vẫn mở được.";

#[derive(Debug, thiserror::Error)]
pub enum LauncherError {
    #[error("Đang ngoại tuyến ({0})")]
    Offline(String),
    #[error("Gói cài đặt không hợp lệ")]
    InvalidPackage(String),
    /// Tải gói bị ngắt giữa chừng (quá thời gian, mất kết nối khi đang nhận). Máy vẫn có mạng nên
    /// không báo "ngoại tuyến"; chi tiết chỉ dùng cho nhật ký.
    #[error("Tải gói bị gián đoạn vì mạng chậm hoặc chập chờn. Hãy thử lại.")]
    DownloadInterrupted(String),
    /// Metadata bị từ chối (chữ ký sai, phiên bản cũ...). Chi tiết chỉ dùng cho nhật ký.
    #[error("{}", INVALID_METADATA_NOTICE)]
    InvalidMetadata(String),
    /// Metadata quá hạn (máy chủ chưa ký lại, hoặc giờ của máy tính sai). Chi tiết chỉ dùng cho
    /// nhật ký (thay đổi distribution-upkeep-and-real-email, design D3).
    #[error("{}", EXPIRED_METADATA_NOTICE)]
    ExpiredMetadata(String),
    #[error("{title} {version} đã bị thu hồi: {reason}")]
    Revoked {
        title: String,
        version: String,
        reason: String,
    },
    #[error("App {0} chưa được cài")]
    NotInstalled(String),
    #[error("Không có bản trước để quay lại")]
    NoPrevious,
    #[error("Đã hơn 7 ngày chưa đồng bộ với máy chủ. Hãy kết nối mạng và đồng bộ để mở app.")]
    StaleSync,
    #[error("Lỗi đọc/ghi {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{0}")]
    Other(String),
}

impl LauncherError {
    /// Chi tiết kỹ thuật (để ghi nhật ký), ngoài thông báo cho người dùng.
    pub fn detail(&self) -> String {
        match self {
            LauncherError::InvalidPackage(d)
            | LauncherError::DownloadInterrupted(d)
            | LauncherError::InvalidMetadata(d)
            | LauncherError::ExpiredMetadata(d) => d.clone(),
            other => other.to_string(),
        }
    }
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> LauncherError + '_ {
    move |source| LauncherError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Phân loại lỗi của chuỗi tin cậy: lỗi toàn vẹn (sai hash, sai chữ ký, metadata cũ hoặc hết
/// hạn) khác với lỗi mạng.
fn classify(e: feco_tuf::Error, package: bool) -> LauncherError {
    // Bỏ backtrace khỏi chuỗi lỗi: tên hàm trong backtrace (ví dụ `CanonicalFormatter` của
    // olpc-cjson) có thể trùng các từ khóa bên dưới và biến lỗi mạng thành "metadata giả".
    let full = format!("{e:?}");
    let detail = full
        .split_once(", backtrace: Backtrace [")
        .map_or(full.as_str(), |(head, _)| head)
        .to_owned();
    const INTEGRITY: [&str; 9] = [
        "HashMismatch",
        "MaxSize",
        "Verify",
        "SignatureThreshold",
        "OlderMetadata",
        "ExpiredMetadata",
        "VersionMismatch",
        "ParseMetadata",
        "Canonical",
    ];
    if detail.contains("ExpiredMetadata") {
        LauncherError::ExpiredMetadata(detail)
    } else if INTEGRITY.iter().any(|m| detail.contains(m)) {
        if package && !detail.contains("Metadata") {
            LauncherError::InvalidPackage(detail)
        } else {
            LauncherError::InvalidMetadata(detail)
        }
    } else if matches!(e, feco_tuf::Error::Invalid(_)) {
        LauncherError::Other(e.to_string())
    } else if package && interrupted(&detail) {
        LauncherError::DownloadInterrupted(detail)
    } else {
        LauncherError::Offline(detail)
    }
}

/// Lỗi của reqwest khi lần tải đã bắt đầu nhưng không xong: quá thời gian (`TimedOut`) hoặc ngắt
/// khi đang nhận nội dung (`kind: Body`, `kind: Decode`).
fn interrupted(detail: &str) -> bool {
    ["TimedOut", "timed out", "kind: Body", "kind: Decode"]
        .iter()
        .any(|m| detail.contains(m))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppStatus {
    Ready,
    Revoked { reason: String },
}

/// Một dòng trong "App của tôi".
#[derive(Clone, Debug)]
pub struct MyApp {
    pub app: String,
    pub title: String,
    pub version: String,
    pub previous_version: Option<String>,
    pub status: AppStatus,
    /// Bản mới hơn trong danh mục (nếu có).
    pub update: Option<CatalogEntry>,
    /// Thông tin hiển thị: của bản mới nhất trong danh mục nếu có, không thì của bản đã cài.
    pub info: crate::catalog::AppInfo,
    pub installed_at: Timestamp,
    pub last_opened: Option<Timestamp>,
}

/// Những gì cần để mở một app con.
#[derive(Clone, Debug)]
pub struct LaunchPlan {
    pub app: String,
    pub title: String,
    pub version: String,
    pub program: PathBuf,
    pub working_dir: PathBuf,
    pub data_dir: PathBuf,
    pub client_id: Option<String>,
    /// Mở trong cửa sổ terminal riêng (xem [`crate::launch::command`]).
    pub terminal: bool,
    /// App web: mở địa chỉ này bằng trình duyệt thay vì chạy `program`.
    pub web_url: Option<String>,
}

pub struct Launcher {
    paths: Paths,
    tuf: Client,
    platform: String,
    state: LocalState,
    events: EventLog,
    online: bool,
    /// Lý do lần đồng bộ gần nhất bị từ chối dù kết nối được máy chủ (metadata hết hạn hoặc
    /// không hợp lệ); `None` sau lần đồng bộ thành công.
    distribution_error: Option<&'static str>,
    /// Đang chạy từ gói `.app` (macOS): chỉ nhận bản tự cập nhật cũng là gói `.app`.
    in_app_bundle: bool,
    /// App đóng kèm `VietLauncher.app`.
    bundled: Vec<BundledApp>,
}

/// Kết quả một lần chuyển app về bản quản trị chỉ định.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downgrade {
    pub app: String,
    pub title: String,
    pub version: String,
    /// Dùng lại bản trên máy, không tải.
    pub reused: bool,
    /// Lần đầu chuyển về bản này: báo người dùng.
    pub notify: bool,
}

impl Launcher {
    pub fn open(
        paths: Paths,
        tuf: Client,
        platform: impl Into<String>,
    ) -> Result<Self, LauncherError> {
        std::fs::create_dir_all(paths.root()).map_err(io(paths.root()))?;
        let state = LocalState::load(&paths.state_file()).map_err(io(&paths.state_file()))?;
        let events = EventLog::new(paths.events_file());
        Ok(Self {
            paths,
            tuf,
            platform: platform.into(),
            state,
            events,
            online: false,
            distribution_error: None,
            in_app_bundle: false,
            bundled: Vec::new(),
        })
    }

    /// VietLauncher chạy từ gói `.app`, có thể đóng kèm app (thay đổi launcher-macos-app-bundle).
    pub fn set_app_bundle(&mut self, bundled: Vec<BundledApp>) {
        self.in_app_bundle = true;
        self.bundled = bundled;
        // Trước lần đồng bộ đầu: giữ client OAuth đã biết từ lần trước.
        let clients = client_ids(
            self.state
                .catalog
                .iter()
                .map(|e| (&e.app, e.client_id.as_ref())),
        );
        bundled::merge(&mut self.state.catalog, &self.bundled, &clients);
    }

    /// Gói đóng kèm ứng với SHA-256 này. So với danh sách nhúng trong chương trình, không tin cờ
    /// `bundled` trong `state.json`.
    fn bundled_package(&self, sha256: &str) -> Option<&BundledApp> {
        self.bundled.iter().find(|b| b.entry.sha256 == sha256)
    }

    /// `entry` là gói đóng kèm VietLauncher này.
    pub fn is_bundled(&self, entry: &CatalogEntry) -> bool {
        self.bundled_package(&entry.sha256).is_some()
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    pub fn state(&self) -> &LocalState {
        &self.state
    }

    pub fn events(&self) -> &EventLog {
        &self.events
    }

    /// Lần đồng bộ gần nhất có thành công không.
    pub fn is_online(&self) -> bool {
        self.online
    }

    /// Thông báo cho người dùng khi metadata phân phối bị từ chối (không phải mất mạng).
    pub fn distribution_error(&self) -> Option<&'static str> {
        self.distribution_error
    }

    fn save(&self) -> Result<(), LauncherError> {
        let path = self.paths.state_file();
        self.state.save(&path).map_err(io(&path))
    }

    /// Đồng bộ metadata TUF. Lỗi thì giữ nguyên danh mục và danh sách thu hồi cũ: "App của tôi"
    /// vẫn dùng được. Chỉ lỗi mạng mới là ngoại tuyến; metadata giả, cũ hoặc hết hạn bị từ chối,
    /// ghi sự kiện bảo mật và giữ thông báo trong [`Launcher::distribution_error`].
    pub async fn sync(&mut self, now: Timestamp) -> Result<(), LauncherError> {
        match self.tuf.sync().await {
            Ok(synced) => {
                self.state.catalog = catalog::build(&synced, &self.platform);
                let clients = client_ids(
                    synced
                        .targets
                        .values()
                        .filter_map(|t| t.meta.as_ref())
                        .map(|m| (&m.app, m.client_id.as_ref())),
                );
                bundled::merge(&mut self.state.catalog, &self.bundled, &clients);
                self.state.revocations = synced.revocations;
                self.state.last_sync = Some(now);
                self.online = true;
                self.distribution_error = None;
                self.save()
            }
            Err(e) => {
                let err = classify(e, false);
                match &err {
                    LauncherError::InvalidMetadata(detail)
                    | LauncherError::ExpiredMetadata(detail) => {
                        // Kết nối được máy chủ nhưng metadata bị từ chối: không phải ngoại tuyến.
                        self.online = true;
                        let (kind, notice) = if matches!(err, LauncherError::ExpiredMetadata(_)) {
                            ("expired_metadata", EXPIRED_METADATA_NOTICE)
                        } else {
                            ("invalid_metadata", INVALID_METADATA_NOTICE)
                        };
                        self.distribution_error = Some(notice);
                        self.events.record(kind, json!({ "detail": detail }));
                    }
                    _ => self.online = false,
                }
                Err(err)
            }
        }
    }

    /// Bản mới nhất của từng app trong danh mục. App riêng tư chỉ hiện khi máy chủ đã liệt kê nó
    /// cho người dùng đang đăng nhập ([`Launcher::set_private_apps`]).
    pub fn catalog_latest(&self) -> Vec<&CatalogEntry> {
        catalog::latest(&self.state.catalog)
            .into_iter()
            .filter(|e| e.app != SELF_APP)
            .filter(|e| !e.private || self.state.private_apps.contains(&e.app))
            .filter(|e| !self.is_hidden(&e.app))
            .collect()
    }

    /// App máy chủ đang tạm ẩn (thay đổi hide-local-ai-and-binhai): không hiện trong Cửa hàng và
    /// Thư viện. `*` ở cuối mẫu là tiền tố.
    pub fn is_hidden(&self, app: &str) -> bool {
        self.state
            .hidden_apps
            .iter()
            .any(|p| match p.strip_suffix('*') {
                Some(prefix) => app.starts_with(prefix),
                None => app == p,
            })
    }

    /// Mẫu app bị ẩn theo `GET /v1/catalog`; lưu vào trạng thái khi đổi.
    pub fn set_hidden_apps(&mut self, apps: Vec<String>) -> Result<(), LauncherError> {
        if self.state.hidden_apps == apps {
            return Ok(());
        }
        self.state.hidden_apps = apps;
        self.save()
    }

    /// Bản VietLauncher mới hơn `current` cho nền tảng của máy, trong kho phân phối đã ký (thay đổi
    /// launcher-self-update, design S1). Bản đã thu hồi không tính.
    pub fn self_update(&self, current: &str) -> Option<&CatalogEntry> {
        self.state
            .catalog
            .iter()
            .filter(|e| e.app == SELF_APP && e.platform == self.platform)
            .filter(|e| compare(&e.version, current) == Ordering::Greater)
            .filter(|e| self.revocation(&e.target).is_none())
            // Gói chỉ có tệp chạy không thay được gói `.app` (hỏng chữ ký, mất app đóng kèm).
            .filter(|e| !self.in_app_bundle || crate::selfupdate::is_app_entry(&e.entry))
            .max_by(|a, b| compare(&a.version, &b.version))
    }

    /// Phiên bản VietLauncher đã tải xong, chờ cài khi khởi động lại.
    pub fn pending_self_update(&self) -> Option<String> {
        crate::selfupdate::read_pending(&self.paths.self_update()).map(|p| p.version)
    }

    /// Tải bản VietLauncher mới qua kho phân phối (chữ ký, hash, độ dài), giải nén vào
    /// `self-update/<phiên bản>/` và ghi `pending.json` (design S2). Trả tệp chạy của bản mới.
    pub async fn stage_self_update(
        &mut self,
        entry: &CatalogEntry,
    ) -> Result<PathBuf, LauncherError> {
        if entry.app != SELF_APP || !safe_component(&entry.version) || !safe_relative(&entry.entry)
        {
            let err = LauncherError::InvalidPackage(format!(
                "không phải gói VietLauncher hợp lệ: {entry:?}"
            ));
            self.events.record(
                "invalid_package",
                json!({ "target": entry.target, "detail": err.detail() }),
            );
            return Err(err);
        }
        if let Some(err) = self.revoked_error(&entry.title, &entry.version, &entry.target) {
            return Err(err);
        }
        let dir = self.paths.self_update();
        std::fs::create_dir_all(&dir).map_err(io(&dir))?;
        let downloads = self.paths.downloads();
        std::fs::create_dir_all(&downloads).map_err(io(&downloads))?;
        let partial = downloads.join(format!("{}.partial", entry.target));
        let staging = dir.join(format!(
            ".staging-{}-{}",
            entry.version,
            crate::random_hex(4)
        ));
        let result = self.download_and_extract(entry, &partial, &staging).await;
        let _ = std::fs::remove_file(&partial);
        if let Err(err) = result {
            let _ = std::fs::remove_dir_all(&staging);
            if let LauncherError::InvalidPackage(detail) = &err {
                self.events.record(
                    "invalid_package",
                    json!({ "target": entry.target, "detail": detail }),
                );
            }
            return Err(err);
        }
        let final_dir = dir.join(&entry.version);
        if final_dir.exists() {
            std::fs::remove_dir_all(&final_dir).map_err(io(&final_dir))?;
        }
        if let Err(e) = std::fs::rename(&staging, &final_dir) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(io(&final_dir)(e));
        }
        crate::selfupdate::write_pending(
            &dir,
            &crate::selfupdate::Pending {
                version: entry.version.clone(),
                entry: entry.entry.clone(),
            },
        )
        .map_err(io(&dir))?;
        self.events.record(
            "self_update_staged",
            json!({ "target": entry.target, "version": entry.version }),
        );
        Ok(final_dir.join(&entry.entry))
    }

    /// App riêng tư người dùng đang đăng nhập được thấy; rỗng khi chưa đăng nhập.
    pub fn set_private_apps(
        &mut self,
        apps: std::collections::BTreeSet<String>,
    ) -> Result<(), LauncherError> {
        if self.state.private_apps == apps {
            return Ok(());
        }
        self.state.private_apps = apps;
        self.save()
    }

    /// Phần mềm sắp ra mắt máy chủ đang giới thiệu (thay đổi launcher-store-sync).
    pub fn set_upcoming(
        &mut self,
        apps: Vec<crate::auth::UpcomingApp>,
    ) -> Result<(), LauncherError> {
        if self.state.upcoming == apps {
            return Ok(());
        }
        self.state.upcoming = apps;
        self.save()
    }

    pub fn revocation(&self, target: &str) -> Option<&Revocation> {
        self.state
            .revocations
            .iter()
            .rev()
            .find(|r| r.target == target)
    }

    /// Bản mới hơn bản đang cài, nếu có.
    pub fn update_for(&self, app: &str) -> Option<&CatalogEntry> {
        let current = &self.state.apps.get(app)?.current;
        // Phát hành dần: nếu máy chủ đã cho biết thiết bị này nhận bản nào thì chỉ đề nghị tới
        // bản đó; app không có thông tin phát hành dần thì nhận bản mới nhất đã ký.
        let limit = self.state.rollout.get(app);
        self.state
            .catalog
            .iter()
            .filter(|e| e.app == app)
            .filter(|e| compare(&e.version, &current.version) == Ordering::Greater)
            .filter(|e| limit.is_none_or(|l| compare(&e.version, l) != Ordering::Greater))
            .max_by(|a, b| compare(&a.version, &b.version))
    }

    /// Mã thiết bị dùng cho phát hành dần (tạo một lần, lưu trong `state.json`).
    pub fn device_id(&mut self) -> Result<String, LauncherError> {
        if let Some(id) = &self.state.device_id {
            return Ok(id.clone());
        }
        let id = crate::random_hex(16);
        self.state.device_id = Some(id.clone());
        self.save()?;
        Ok(id)
    }

    /// Ghi phiên bản máy chủ cho phép thiết bị này nhận (`None`: không có thông tin).
    pub fn set_rollout(&mut self, app: &str, version: Option<String>) -> Result<(), LauncherError> {
        match version {
            Some(v) => self.state.rollout.insert(app.to_owned(), v),
            None => self.state.rollout.remove(app),
        };
        self.save()
    }

    /// Máy chủ báo bản đang cài của `app` đã bị quản trị rút (`rollback: true`): ghi phiên bản đích
    /// để chuyển về ở lần kiểm tra cập nhật kế tiếp; `None` thì bỏ ghi (thay đổi
    /// repo-linked-submission, spec launcher "Quay về phiên bản do quản trị chỉ định").
    pub fn set_rollback(&mut self, app: &str, target: Option<String>) -> Result<(), LauncherError> {
        if self.state.rollback.get(app) == target.as_ref() {
            return Ok(());
        }
        match target {
            Some(v) => self.state.rollback.insert(app.to_owned(), v),
            None => self.state.rollback.remove(app),
        };
        self.save()
    }

    /// Bản đích đã ký mà `app` phải chuyển về: chỉ khi máy chủ đã báo `rollback` và bản đích nhỏ
    /// hơn bản đang cài. Không bao giờ hạ phiên bản vì lý do khác.
    pub fn downgrade_for(&self, app: &str) -> Option<&CatalogEntry> {
        let target = self.state.rollback.get(app)?;
        let current = &self.state.apps.get(app)?.current;
        if compare(target, &current.version) != Ordering::Less {
            return None;
        }
        self.state
            .catalog
            .iter()
            .find(|e| e.app == app && &e.version == target)
    }

    /// Chuyển `app` về bản đích quản trị chỉ định: dùng lại bản trước trên máy nếu đúng bản đó và
    /// còn tệp, nếu không thì tải và xác minh qua TUF như cài thường (nguyên tử: lỗi thì bản đang
    /// cài vẫn mở được, lần kiểm tra sau thử lại). Dữ liệu cục bộ của app giữ nguyên.
    pub async fn downgrade(
        &mut self,
        app: &str,
        now: Timestamp,
    ) -> Result<Downgrade, LauncherError> {
        let entry = self
            .downgrade_for(app)
            .cloned()
            .ok_or_else(|| LauncherError::Other(format!("{app} không có bản cần chuyển về")))?;
        let installed = self
            .state
            .apps
            .get(app)
            .cloned()
            .ok_or_else(|| LauncherError::NotInstalled(app.to_owned()))?;
        let from = installed.current.version.clone();
        let reused = installed.previous.as_ref().is_some_and(|p| {
            p.version == entry.version
                && self.paths.version(app, &p.version).join(&p.entry).is_file()
        });
        if reused {
            self.rollback(app)?;
        } else {
            self.install(&entry, now).await?;
        }
        self.state.rollback.remove(app);
        let notify = self
            .state
            .downgrade_notices
            .insert(format!("{app}@{}", entry.version));
        self.save()?;
        self.events.record(
            "downgraded",
            json!({ "app": app, "from": from, "to": entry.version, "reused": reused }),
        );
        Ok(Downgrade {
            app: app.to_owned(),
            title: entry.title.clone(),
            version: entry.version.clone(),
            reused,
            notify,
        })
    }

    /// Chuyển mọi app có bản đích quản trị chỉ định, trừ app đang chạy (`running`): chúng được
    /// chuyển sau khi đóng. Không phụ thuộc tự động cập nhật.
    pub async fn downgrade_all(
        &mut self,
        now: Timestamp,
        running: &std::collections::BTreeSet<String>,
    ) -> Vec<(String, Result<Downgrade, LauncherError>)> {
        // Đã ở bản đích (hoặc nhỏ hơn): không còn gì để làm.
        let done: Vec<String> = self
            .state
            .rollback
            .iter()
            .filter(|(app, target)| {
                self.state
                    .apps
                    .get(*app)
                    .is_none_or(|a| compare(target, &a.current.version) != Ordering::Less)
            })
            .map(|(app, _)| app.clone())
            .collect();
        if !done.is_empty() {
            for app in &done {
                self.state.rollback.remove(app);
            }
            let _ = self.save();
        }
        let apps: Vec<String> = self
            .state
            .rollback
            .keys()
            .filter(|app| !running.contains(*app))
            .filter(|app| self.downgrade_for(app).is_some())
            .cloned()
            .collect();
        let mut out = Vec::new();
        for app in apps {
            let result = self.downgrade(&app, now).await;
            out.push((app, result));
        }
        out
    }

    /// Các app đã cài cùng phiên bản hiện tại.
    pub fn installed(&self) -> Vec<(String, String)> {
        self.state
            .apps
            .values()
            .map(|a| (a.current.app.clone(), a.current.version.clone()))
            .collect()
    }

    pub fn my_apps(&self) -> Vec<MyApp> {
        self.state
            .apps
            .values()
            .filter(|a| !self.is_hidden(&a.current.app))
            .map(|a| MyApp {
                app: a.current.app.clone(),
                title: a.current.title.clone(),
                version: a.current.version.clone(),
                previous_version: a.previous.as_ref().map(|p| p.version.clone()),
                status: match self.revocation(&a.current.target) {
                    Some(r) => AppStatus::Revoked {
                        reason: r.reason.clone(),
                    },
                    None => AppStatus::Ready,
                },
                update: self.update_for(&a.current.app).cloned(),
                info: self
                    .state
                    .catalog
                    .iter()
                    .filter(|e| e.app == a.current.app)
                    .max_by(|x, y| compare(&x.version, &y.version))
                    .map(|e| e.info.clone())
                    .filter(|i| *i != crate::catalog::AppInfo::default())
                    .unwrap_or_else(|| a.current.info.clone()),
                installed_at: a.current.installed_at,
                last_opened: a.last_opened,
            })
            .collect()
    }

    /// Ghi lần mở gần nhất của app (sắp xếp "Mở gần đây").
    pub fn mark_opened(&mut self, app: &str, now: Timestamp) -> Result<(), LauncherError> {
        let Some(installed) = self.state.apps.get_mut(app) else {
            return Err(LauncherError::NotInstalled(app.to_owned()));
        };
        installed.last_opened = Some(now);
        self.save()
    }

    fn revoked_error(&self, title: &str, version: &str, target: &str) -> Option<LauncherError> {
        self.revocation(target).map(|r| LauncherError::Revoked {
            title: title.to_owned(),
            version: version.to_owned(),
            reason: r.reason.clone(),
        })
    }

    /// Cài hoặc cập nhật lên phiên bản `entry`.
    pub async fn install(
        &mut self,
        entry: &CatalogEntry,
        now: Timestamp,
    ) -> Result<(), LauncherError> {
        if !safe_component(&entry.app)
            || !safe_component(&entry.version)
            || !safe_relative(&entry.entry)
        {
            let err = LauncherError::InvalidPackage(format!(
                "tên app, phiên bản hoặc file chạy không an toàn: {entry:?}"
            ));
            self.events.record(
                "invalid_package",
                json!({ "target": entry.target, "detail": err.detail() }),
            );
            return Err(err);
        }
        if let Some(err) = self.revoked_error(&entry.title, &entry.version, &entry.target) {
            return Err(err);
        }
        if self
            .state
            .apps
            .get(&entry.app)
            .is_some_and(|a| a.current.version == entry.version)
        {
            return Ok(());
        }

        let downloads = self.paths.downloads();
        std::fs::create_dir_all(&downloads).map_err(io(&downloads))?;
        let partial = downloads.join(format!("{}.partial", entry.target));
        let staging = self.paths.app(&entry.app).join(format!(
            ".staging-{}-{}",
            entry.version,
            crate::random_hex(4)
        ));
        let result = self.download_and_extract(entry, &partial, &staging).await;
        let _ = std::fs::remove_file(&partial);
        if let Err(err) = result {
            let _ = std::fs::remove_dir_all(&staging);
            if let LauncherError::InvalidPackage(detail) = &err {
                self.events.record(
                    "invalid_package",
                    json!({ "target": entry.target, "detail": detail }),
                );
            }
            return Err(err);
        }

        let final_dir = self.paths.version(&entry.app, &entry.version);
        if final_dir.exists() {
            // Thư mục cùng phiên bản còn lại từ trước (bản "trước" sau khi quay lại).
            std::fs::remove_dir_all(&final_dir).map_err(io(&final_dir))?;
        }
        if let Err(e) = std::fs::rename(&staging, &final_dir) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(io(&final_dir)(e));
        }

        let new = InstalledVersion {
            app: entry.app.clone(),
            version: entry.version.clone(),
            title: entry.title.clone(),
            target: entry.target.clone(),
            sha256: entry.sha256.clone(),
            entry: entry.entry.clone(),
            client_id: entry.client_id.clone(),
            installed_at: now,
            info: entry.info.clone(),
        };
        let before = self.state.apps.get(&entry.app).cloned();
        self.state.apps.insert(
            entry.app.clone(),
            InstalledApp {
                current: new,
                previous: before.as_ref().map(|a| a.current.clone()),
                last_opened: before.as_ref().and_then(|a| a.last_opened),
            },
        );
        if let Err(e) = self.save() {
            match before {
                Some(b) => self.state.apps.insert(entry.app.clone(), b),
                None => self.state.apps.remove(&entry.app),
            };
            return Err(e);
        }
        self.prune(&entry.app);
        Ok(())
    }

    async fn download_and_extract(
        &self,
        entry: &CatalogEntry,
        partial: &Path,
        staging: &Path,
    ) -> Result<(), LauncherError> {
        if let Some(b) = self.bundled_package(&entry.sha256) {
            // Gói đóng kèm: chép từ `VietLauncher.app`, rồi kiểm SHA-256 như gói tải về.
            std::fs::copy(&b.path, partial).map_err(io(&b.path))?;
        } else {
            self.tuf
                .download_to(&entry.target, partial)
                .await
                .map_err(|e| classify(e, true))?;
        }
        // Thêm một lớp: gói phải khớp đúng bản trong danh mục người dùng đã chọn.
        let sha = sha256_file(partial)?;
        if sha != entry.sha256 {
            return Err(LauncherError::InvalidPackage(format!(
                "SHA-256 {sha} khác danh mục {}",
                entry.sha256
            )));
        }
        let (archive, dest, program) = (
            partial.to_path_buf(),
            staging.to_path_buf(),
            entry.entry.clone(),
        );
        tokio::task::spawn_blocking(move || {
            extract_zip(&archive, &dest)?;
            let path = dest.join(&program);
            if !path.is_file() {
                return Err(LauncherError::InvalidPackage(format!(
                    "gói không có file chạy {program}"
                )));
            }
            // Zip tạo trên Windows không mang quyền Unix: tệp chạy chính vẫn phải chạy được
            // (linux-app-packages). Không cấp quyền ghi cho nhóm hay người khác.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                    .map_err(io(&path))?;
            }
            Ok(())
        })
        .await
        .map_err(|e| LauncherError::Other(e.to_string()))?
    }

    /// Xóa các thư mục phiên bản không còn là bản hiện tại hay bản trước.
    fn prune(&self, app: &str) {
        let Some(installed) = self.state.apps.get(app) else {
            return;
        };
        let keep: Vec<&str> = std::iter::once(installed.current.version.as_str())
            .chain(installed.previous.as_ref().map(|p| p.version.as_str()))
            .collect();
        let dir = self.paths.app(app);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !keep.contains(&name.as_str()) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    /// Cập nhật mọi app có bản mới, trừ phiên bản người dùng đã bỏ qua (`skipped`: app → phiên
    /// bản); trả kết quả từng app.
    pub async fn update_all(
        &mut self,
        now: Timestamp,
        skipped: &std::collections::BTreeMap<String, String>,
    ) -> Vec<(String, Result<(), LauncherError>)> {
        let updates: Vec<CatalogEntry> = self
            .state
            .apps
            .keys()
            .filter_map(|app| self.update_for(app).cloned())
            .filter(|e| skipped.get(&e.app) != Some(&e.version))
            .collect();
        let mut out = Vec::new();
        for entry in updates {
            let result = self.install(&entry, now).await;
            out.push((entry.app.clone(), result));
        }
        self.state.last_update_check = Some(now);
        let _ = self.save();
        out
    }

    pub fn due_for_update_check(&self, now: Timestamp) -> bool {
        self.state
            .last_update_check
            .is_none_or(|last| now.duration_since(last) >= UPDATE_CHECK_INTERVAL)
    }

    pub fn set_auto_update(&mut self, on: bool) -> Result<(), LauncherError> {
        self.state.auto_update = on;
        self.save()
    }

    pub fn set_user_name(&mut self, name: Option<String>) -> Result<(), LauncherError> {
        self.state.user_name = name;
        if self.state.user_name.is_none() {
            self.state.account_role = None;
        }
        self.save()
    }

    /// Ghi vai trò nền tảng lấy từ máy chủ (None khi đăng xuất).
    pub fn set_account_role(
        &mut self,
        role: Option<crate::auth::AccountRole>,
    ) -> Result<(), LauncherError> {
        if self.state.account_role == role {
            return Ok(());
        }
        self.state.account_role = role;
        self.save()
    }

    /// Quay lại bản ngay trước đó (không cần tải lại).
    pub fn rollback(&mut self, app: &str) -> Result<(), LauncherError> {
        let installed = self
            .state
            .apps
            .get(app)
            .cloned()
            .ok_or_else(|| LauncherError::NotInstalled(app.to_owned()))?;
        let previous = installed
            .previous
            .clone()
            .ok_or(LauncherError::NoPrevious)?;
        if let Some(err) = self.revoked_error(&previous.title, &previous.version, &previous.target)
        {
            return Err(err);
        }
        let program = self
            .paths
            .version(app, &previous.version)
            .join(&previous.entry);
        if !program.is_file() {
            return Err(LauncherError::Other(format!(
                "bản {} không còn trên máy, hãy cài lại",
                previous.version
            )));
        }
        self.state.apps.insert(
            app.to_owned(),
            InstalledApp {
                current: previous,
                previous: Some(installed.current.clone()),
                last_opened: installed.last_opened,
            },
        );
        if let Err(e) = self.save() {
            self.state.apps.insert(app.to_owned(), installed);
            return Err(e);
        }
        Ok(())
    }

    /// Gỡ app. Dữ liệu cục bộ chỉ bị xóa khi `delete_data`; đồng ý dữ liệu trên máy chủ không bị
    /// thu hồi (người dùng thu hồi ở trang "Ứng dụng đã kết nối").
    pub fn uninstall(&mut self, app: &str, delete_data: bool) -> Result<(), LauncherError> {
        if !self.state.apps.contains_key(app) || !safe_component(app) {
            return Err(LauncherError::NotInstalled(app.to_owned()));
        }
        remove_dir_if_exists(&self.paths.app(app))?;
        if delete_data {
            remove_dir_if_exists(&self.paths.app_data(app))?;
        }
        self.state.apps.remove(app);
        self.state.licenses.remove(app);
        self.save()
    }

    // ---- Giấy phép cài theo máy (vnd-prices-and-device-licenses, design D4).

    /// Lưu giấy phép cài của `app` và khóa công khai đã kiểm tra nó.
    pub fn set_license(
        &mut self,
        app: &str,
        license: crate::license::InstallLicense,
        key: &str,
    ) -> Result<(), LauncherError> {
        self.state.licenses.insert(app.to_owned(), license);
        self.state.license_key = Some(key.to_owned());
        self.save()
    }

    /// Bỏ giấy phép của các app mà máy chủ không còn liệt kê cho máy này (máy đã bị gỡ trên web).
    pub fn keep_licenses(
        &mut self,
        valid: &std::collections::BTreeSet<String>,
    ) -> Result<(), LauncherError> {
        let before = self.state.licenses.len();
        self.state.licenses.retain(|app, _| valid.contains(app));
        if self.state.licenses.len() == before {
            return Ok(());
        }
        self.save()
    }

    /// Giấy phép của `app` có chữ ký đúng, cho đúng máy `device`.
    pub fn license_ok(&self, app: &str, device: &str) -> bool {
        match (&self.state.license_key, self.state.licenses.get(app)) {
            (Some(key), Some(l)) => l.valid_for(key, app, device),
            _ => false,
        }
    }

    /// Mã máy đã ghi cho trạng thái này (`None`: trạng thái từ bản launcher trước giấy phép).
    pub fn machine(&self) -> Option<&str> {
        self.state.machine.as_deref()
    }

    pub fn set_machine(&mut self, device: &str) -> Result<(), LauncherError> {
        self.state.machine = Some(device.to_owned());
        self.save()
    }

    /// App desktop đã cài (không phải app web) chưa có giấy phép hợp lệ cho máy `device`. Bản cài từ
    /// gói đóng kèm không cần giấy phép: gói đi cùng VietLauncher, máy chủ có thể chưa có app đó.
    pub fn unlicensed(&self, device: &str) -> Vec<String> {
        self.state
            .apps
            .iter()
            .filter(|(app, a)| {
                !self.is_web_app(app)
                    && self.bundled_package(&a.current.sha256).is_none()
                    && !self.license_ok(app, device)
            })
            .map(|(app, _)| app.clone())
            .collect()
    }

    /// Bản cập nhật của `app` lấy từ kho nhưng máy này chưa có giấy phép: phải xin trước khi cài, nếu
    /// không bản mới không mở được (app đang cài từ gói đóng kèm, hoặc chép từ máy khác).
    pub fn update_needs_license(&self, app: &str, device: &str) -> bool {
        !self.is_web_app(app)
            && !self.license_ok(app, device)
            && self.update_for(app).is_some_and(|e| !self.is_bundled(e))
    }

    fn is_web_app(&self, app: &str) -> bool {
        self.state.apps.get(app).is_some_and(|a| a.current.info.web)
    }

    /// Kiểm tra trước khi mở: phiên bản bị thu hồi thì không cho mở.
    pub fn prepare_launch(&self, app: &str) -> Result<LaunchPlan, LauncherError> {
        self.prepare_launch_at(app, Timestamp::now())
    }

    /// Như [`Launcher::prepare_launch`] tại thời điểm `now`. Lần đồng bộ thành công gần nhất quá
    /// [`MAX_OFFLINE`] thì không cho mở: danh sách thu hồi có thể đã cũ.
    pub fn prepare_launch_at(
        &self,
        app: &str,
        now: Timestamp,
    ) -> Result<LaunchPlan, LauncherError> {
        let installed = self
            .state
            .apps
            .get(app)
            .ok_or_else(|| LauncherError::NotInstalled(app.to_owned()))?;
        let current = &installed.current;
        if let Some(err) = self.revoked_error(&current.title, &current.version, &current.target) {
            return Err(err);
        }
        let fresh = self
            .state
            .last_sync
            .is_some_and(|last| now.duration_since(last) <= MAX_OFFLINE);
        if !fresh {
            return Err(LauncherError::StaleSync);
        }
        let working_dir = self.paths.version(app, &current.version);
        let program = working_dir.join(&current.entry);
        let data_dir = self.paths.app_data(app);
        if current.info.web {
            // App web (launcher-sidebar-and-web-apps): không chạy tệp nào trong gói.
            let url = current.info.web_url.clone().ok_or_else(|| {
                LauncherError::Other(format!(
                    "địa chỉ của app web {} {} không hợp lệ",
                    current.title, current.version
                ))
            })?;
            return Ok(LaunchPlan {
                app: app.to_owned(),
                title: current.title.clone(),
                version: current.version.clone(),
                program,
                working_dir,
                data_dir,
                client_id: current.client_id.clone(),
                terminal: false,
                web_url: Some(url),
            });
        }
        // Đường dẫn file chạy có ký tự lạ (`& ^ %`...) có thể chèn lệnh khi mở qua `cmd.exe`.
        if !safe_relative(&current.entry) {
            return Err(LauncherError::InvalidPackage(format!(
                "file chạy không an toàn: {:?}",
                current.entry
            )));
        }
        if !program.is_file() {
            return Err(LauncherError::Other(format!(
                "không thấy file chạy của {} {}, hãy cài lại",
                current.title, current.version
            )));
        }
        std::fs::create_dir_all(&data_dir).map_err(io(&data_dir))?;
        Ok(LaunchPlan {
            app: app.to_owned(),
            title: current.title.clone(),
            version: current.version.clone(),
            program,
            working_dir,
            data_dir,
            client_id: current.client_id.clone(),
            terminal: current.info.terminal,
            web_url: None,
        })
    }
}

/// Client OAuth theo app (bỏ app không có).
fn client_ids<'a>(
    apps: impl Iterator<Item = (&'a String, Option<&'a String>)>,
) -> HashMap<String, String> {
    apps.filter_map(|(app, id)| Some((app.clone(), id?.clone())))
        .collect()
}

fn compare(a: &str, b: &str) -> Ordering {
    catalog::compare_versions(a, b)
}

fn remove_dir_if_exists(path: &Path) -> Result<(), LauncherError> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io(path)(e)),
    }
}

fn sha256_file(path: &Path) -> Result<String, LauncherError> {
    use sha2::Digest;
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(io(path))?;
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(io(path))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Giải nén gói zip; từ chối đường dẫn thoát ra ngoài thư mục đích và liên kết tượng trưng.
fn extract_zip(archive: &Path, dest: &Path) -> Result<(), LauncherError> {
    let invalid = |e: String| LauncherError::InvalidPackage(e);
    let file = std::fs::File::open(archive).map_err(io(archive))?;
    let mut zip =
        zip::ZipArchive::new(file).map_err(|e| invalid(format!("không đọc được gói zip: {e}")))?;
    std::fs::create_dir_all(dest).map_err(io(dest))?;
    // Mục trùng nhau trên NTFS/APFS (`SoundLab.exe`, `soundlab.exe`, `./SoundLab.exe`) ghi đè
    // nhau khi giải nén, nên tệp được quét ở máy chủ có thể không phải tệp được chạy.
    let mut seen = std::collections::HashMap::new();
    for i in 0..zip.len() {
        let mut item = zip
            .by_index(i)
            .map_err(|e| invalid(format!("mục {i} trong gói hỏng: {e}")))?;
        let name = item.name().map(|n| n.into_owned()).unwrap_or_default();
        if item.is_symlink() {
            return Err(invalid(format!("gói chứa liên kết tượng trưng: {name}")));
        }
        let Some(relative) = item.enclosed_name() else {
            return Err(invalid(format!(
                "đường dẫn không an toàn trong gói: {name}"
            )));
        };
        if let Some(first) = seen.insert(feco_manifest::package_path_key(&name), name.clone()) {
            return Err(invalid(format!(
                "gói có hai mục trùng đường dẫn khi giải nén: {first} và {name}"
            )));
        }
        let out = dest.join(relative);
        if item.is_dir() {
            std::fs::create_dir_all(&out).map_err(io(&out))?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(io(parent))?;
        }
        let mut file = std::fs::File::create(&out).map_err(io(&out))?;
        std::io::copy(&mut item, &mut file).map_err(io(&out))?;
        #[cfg(unix)]
        if let Some(mode) = item.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode & 0o755))
                .map_err(io(&out))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn io_error(kind: std::io::ErrorKind) -> feco_tuf::Error {
        feco_tuf::Error::Io {
            path: PathBuf::from("vietpdf-0.2.3-windows-x64.zip"),
            source: std::io::Error::new(kind, "mạng"),
        }
    }

    /// Gói 100 MB bị cắt sau 30 giây (ảnh chụp lỗi của VietPDF 0.2.3): báo tải bị gián đoạn, không
    /// báo ngoại tuyến kèm cả cấu trúc lỗi.
    #[test]
    fn interrupted_package_download_is_not_reported_as_offline() {
        let seen = "Tuf(Transport { url: Url { scheme: \"https\" }, source: TransportError { \
                    kind: Other, source: Some(reqwest::Error { kind: Decode, source: \
                    reqwest::Error { kind: Body, source: TimedOut } }) })";
        assert!(interrupted(seen));

        let err = classify(io_error(std::io::ErrorKind::TimedOut), true);
        assert!(
            matches!(err, LauncherError::DownloadInterrupted(_)),
            "{err:?}"
        );
        assert!(!err.to_string().contains("TimedOut"), "{err}");
        assert!(err.detail().contains("TimedOut"));

        // Không kết nối được: vẫn là ngoại tuyến.
        let err = classify(io_error(std::io::ErrorKind::ConnectionRefused), true);
        assert!(matches!(err, LauncherError::Offline(_)), "{err:?}");
        // Đồng bộ metadata quá thời gian: thanh trên cùng báo ngoại tuyến như trước.
        let err = classify(io_error(std::io::ErrorKind::TimedOut), false);
        assert!(matches!(err, LauncherError::Offline(_)), "{err:?}");
    }
}
