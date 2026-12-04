//! Phía máy chủ phân phối: dựng kho, ký target sau kiểm duyệt, thu hồi, ký lại định kỳ, xoay khóa.

use crate::error::{io_err, Error, Result};
use aws_lc_rs::rand::SystemRandom;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use tough::editor::signed::SignedRole;
use tough::editor::RepositoryEditor;
use tough::key_source::KeySource;
use tough::schema::key::Key;
use tough::schema::{
    Hashes, KeyHolder, Metafile, RoleKeys, RoleType, Root, Signature, Signed, Target,
};
use tough::{
    ExpirationEnforcement, FilesystemTransport, IntoVec, Repository, RepositoryLoader, TargetName,
};
use url::Url;

/// Target chứa danh sách phiên bản đã bị thu hồi kèm lý do. Nó là một target bình thường nên
/// được bảo vệ bằng cùng chuỗi chữ ký với các gói cài đặt.
pub const REVOCATIONS_TARGET: &str = "feco-revocations.json";
const SPEC_VERSION: &str = "1.0.0";

/// Thời hạn hiệu lực của từng vai trò kể từ lúc ký.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expiry {
    pub root: SignedDuration,
    pub targets: SignedDuration,
    pub snapshot: SignedDuration,
    /// Giới hạn trên của cửa sổ tấn công "đóng băng": client từ chối metadata quá hạn này.
    pub timestamp: SignedDuration,
}

impl Default for Expiry {
    fn default() -> Self {
        const DAY: i64 = 24;
        Self {
            root: SignedDuration::from_hours(365 * DAY),
            targets: SignedDuration::from_hours(90 * DAY),
            snapshot: SignedDuration::from_hours(7 * DAY),
            timestamp: SignedDuration::from_hours(1),
        }
    }
}

/// Việc [`Repo::maintain`] đã làm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maintenance {
    /// Metadata còn đủ hạn.
    Nothing,
    /// Đã ký lại snapshot và timestamp.
    Refreshed,
    /// Đã ký lại targets, snapshot và timestamp.
    Resigned,
}

/// Thông tin của một phiên bản app, ghi vào trường `custom` của target và được ký cùng hash.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TargetMeta {
    pub app: String,
    pub version: String,
    pub platform: String,
    /// Tên hiển thị của app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Đường dẫn (trong gói) tới file chạy của app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    /// Client ID OAuth của app, để launcher xin mã khởi chạy đúng app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// App riêng tư (bản build bàn giao của đơn xây app): launcher chỉ hiện cho người dùng mà
    /// máy chủ liệt kê ở `GET /v1/catalog/private`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// Mô tả ngắn hiển thị trong launcher (từ `summary` của manifest).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Nhóm của app trong danh mục, ví dụ `productivity` (từ `category` của manifest).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Tên nhà phát triển (từ danh mục Store).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub developer: Option<String>,
    /// Địa chỉ mã nguồn (HTTPS), ví dụ kho GitHub của app mã nguồn mở.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// App chạy trong cửa sổ terminal (launcher mở terminal riêng cho app).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub terminal: bool,
    /// Giới thiệu chung (trang chi tiết trong launcher).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Các tính năng chính, mỗi dòng một tính năng.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
    /// Website của app (HTTPS).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    /// Các thay đổi trong phiên bản này.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_notes: Option<String>,
    /// Giấy phép (SPDX), ví dụ `MIT OR Apache-2.0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// Thời điểm phát hành (RFC 3339, UTC).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub released_at: Option<String>,
    /// Logo của app: ảnh PNG mã hóa base64 (tối đa [`MAX_ICON_BYTES`]), ký cùng target nên
    /// launcher tin được mà không cần tải thêm tệp (thay đổi fcoin-wallet-and-marketplace).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Địa chỉ của app web (target nền tảng [`WEB_PLATFORM`]); launcher mở địa chỉ này bằng
    /// trình duyệt (thay đổi launcher-sidebar-and-web-apps). Xem [`valid_web_url`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_url: Option<String>,
}

impl TargetMeta {
    /// Dựng từ cờ dòng lệnh của `feco-tuf publish` (không có dấu `--`): `app`, `version`,
    /// `platform` bắt buộc; `icon` là đường dẫn tới ảnh PNG. Dùng chung cho `feco-tuf publish` và
    /// `feco-catalog tuf-enqueue publish` (thay đổi blob-storage-for-distribution, B3.2).
    pub fn from_flags(
        flags: &HashMap<String, String>,
        now: Timestamp,
    ) -> std::result::Result<Self, String> {
        let need = |name: &str| {
            flags
                .get(name)
                .cloned()
                .ok_or_else(|| format!("thiếu --{name}"))
        };
        let opt = |name: &str| flags.get(name).cloned();
        let yes = |name: &str| flags.get(name).is_some_and(|v| v == "true");
        Ok(Self {
            app: need("app")?,
            version: need("version")?,
            platform: need("platform")?,
            title: opt("title"),
            entry: opt("entry"),
            client_id: opt("client-id"),
            private: yes("private"),
            summary: opt("summary"),
            category: opt("category"),
            developer: opt("developer"),
            source: opt("source"),
            terminal: yes("terminal"),
            description: opt("description"),
            features: flags
                .get("features")
                .map(|f| {
                    f.split('|')
                        .map(str::trim)
                        .filter(|x| !x.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            website: opt("website"),
            release_notes: opt("release-notes"),
            license: opt("license"),
            released_at: Some(opt("released-at").unwrap_or_else(|| now.to_string())),
            icon: match flags.get("icon") {
                Some(path) => Some(read_icon_file(path)?),
                None => None,
            },
            web_url: opt("web-url"),
        })
    }
}

/// Đọc logo PNG từ tệp và mã hóa như [`TargetMeta::icon`].
pub fn read_icon_file(path: &str) -> std::result::Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("không đọc được logo {path}: {e}"))?;
    icon_from_png(&bytes).map_err(|e| e.to_string())
}

/// Nền tảng của app web: chạy trong trình duyệt trên mọi hệ điều hành.
pub const WEB_PLATFORM: &str = "web";

/// Địa chỉ app web được chấp nhận: `https://`, hoặc `http://` chỉ với `localhost` và
/// `127.0.0.1` (môi trường dev); không chứa tên đăng nhập hay mật khẩu.
pub fn valid_web_url(s: &str) -> bool {
    let Ok(u) = url::Url::parse(s.trim()) else {
        return false;
    };
    if !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    match u.scheme() {
        "https" => u.host_str().is_some_and(|h| !h.is_empty()),
        "http" => matches!(u.host_str(), Some("localhost") | Some("127.0.0.1")),
        _ => false,
    }
}

/// Kiểm `web_url` và nền tảng của target trước khi ký.
fn check_web(meta: &TargetMeta) -> Result<()> {
    match (&meta.web_url, meta.platform == WEB_PLATFORM) {
        (Some(url), true) if valid_web_url(url) => Ok(()),
        (Some(url), true) => Err(Error::Invalid(format!(
            "địa chỉ app web không hợp lệ: {url} (cần https://, hoặc http://localhost, http://127.0.0.1)"
        ))),
        (None, true) => Err(Error::Invalid(
            "target nền tảng web cần địa chỉ app web (--web-url)".into(),
        )),
        (Some(_), false) => Err(Error::Invalid(format!(
            "chỉ target nền tảng {WEB_PLATFORM} mới có địa chỉ app web"
        ))),
        (None, false) => Ok(()),
    }
}

/// Kích thước tối đa của logo (byte, trước khi mã hóa base64).
pub const MAX_ICON_BYTES: usize = 64 * 1024;

/// Chiều rộng, chiều cao tối đa của logo (pixel). Launcher cũng từ chối ảnh lớn hơn.
pub const MAX_ICON_PX: u32 = 1024;

/// Đọc chiều rộng, chiều cao từ chunk IHDR (chunk đầu tiên) của một tệp PNG.
pub fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    let rest = bytes.strip_prefix(SIGNATURE)?;
    let be = |b: &[u8]| -> Option<u32> { Some(u32::from_be_bytes(b.try_into().ok()?)) };
    if rest.len() < 16 || be(&rest[0..4])? != 13 || &rest[4..8] != b"IHDR" {
        return None;
    }
    Some((be(&rest[8..12])?, be(&rest[12..16])?))
}

/// Kiểm tra một tệp PNG làm logo và trả về chuỗi base64 để ghi vào [`TargetMeta::icon`].
pub fn icon_from_png(bytes: &[u8]) -> Result<String> {
    use base64::Engine;
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if !bytes.starts_with(SIGNATURE) {
        return Err(Error::Invalid("logo phải là ảnh PNG".into()));
    }
    if bytes.len() > MAX_ICON_BYTES {
        return Err(Error::Invalid(format!(
            "logo lớn {} byte, tối đa {MAX_ICON_BYTES} byte",
            bytes.len()
        )));
    }
    // Ảnh khai kích thước khổng lồ làm launcher cạn bộ nhớ khi giải mã.
    match png_dimensions(bytes) {
        Some((w, h)) if (1..=MAX_ICON_PX).contains(&w) && (1..=MAX_ICON_PX).contains(&h) => {}
        Some((w, h)) => {
            return Err(Error::Invalid(format!(
                "logo {w}×{h} pixel, tối đa {MAX_ICON_PX}×{MAX_ICON_PX}"
            )))
        }
        None => return Err(Error::Invalid("logo PNG thiếu chunk IHDR hợp lệ".into())),
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// Một bản ghi thu hồi trong [`REVOCATIONS_TARGET`].
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Revocation {
    pub target: String,
    pub app: Option<String>,
    pub version: Option<String>,
    pub reason: String,
    pub revoked_at: Timestamp,
}

/// Trạng thái của một tên target trong kho.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TargetStatus {
    /// Chưa từng phát hành, hoặc đã gỡ bằng [`Repo::remove_app`].
    Absent,
    /// Đang phát hành, kèm thông tin đã ký.
    Published(Option<Box<TargetMeta>>),
    /// Đã có trong danh sách thu hồi.
    Revoked,
}

/// Một thay đổi kho trong [`Repo::apply`]. Lưu được dạng JSON (payload của hàng đợi ký).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case")]
// `Publish` mang cả metadata của target; một lô chỉ có vài thay đổi nên không cần đóng hộp.
#[allow(clippy::large_enum_variant)]
pub enum Change {
    /// Ký `file` thành target `name`. Đã có target cùng tên, cùng nội dung và cùng app, phiên
    /// bản, nền tảng thì coi là đã xong; khác nội dung, hay đã bị thu hồi, thì không hợp lệ.
    Publish {
        file: PathBuf,
        name: String,
        meta: TargetMeta,
    },
    /// Thu hồi target `name` (xem [`Repo::revoke`]). Đã thu hồi thì coi là đã xong. Với
    /// `only_app`, target đang thuộc app khác (tên trùng) được bỏ qua.
    Revoke {
        name: String,
        reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        only_app: Option<String>,
    },
    /// Gỡ mọi target của app (xem [`Repo::remove_app`]). Không còn target nào thì coi là đã xong.
    RemoveApp { app: String },
    /// Đặt logo cho mọi target của app (xem [`Repo::set_icon`]). Logo đã đúng thì coi là đã xong.
    SetIcon { app: String, icon: String },
}

/// Kết quả của một nhóm thay đổi trong [`Repo::apply`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Applied,
    AlreadyDone,
    Invalid(String),
}

/// Trạng thái kho đang mô phỏng trong [`Repo::apply`].
#[derive(Clone)]
struct BatchState {
    targets: HashMap<TargetName, Target>,
    revocations: Vec<Revocation>,
}

impl BatchState {
    /// Áp một thay đổi. `Ok(true)`: trạng thái đổi; `Ok(false)`: đã có sẵn; `Err`: không hợp lệ.
    fn apply(
        &mut self,
        change: &Change,
        staged: Option<&Target>,
        now: Timestamp,
    ) -> std::result::Result<bool, String> {
        let app_targets = |targets: &HashMap<TargetName, Target>, app: &str| -> Vec<TargetName> {
            targets
                .iter()
                .filter(|(name, t)| {
                    name.raw() != REVOCATIONS_TARGET && target_meta(t).is_some_and(|m| m.app == app)
                })
                .map(|(name, _)| name.clone())
                .collect()
        };
        match change {
            Change::Publish { name, meta, .. } => {
                check_web(meta).map_err(|e| e.to_string())?;
                validate_target_name(name).map_err(|e| e.to_string())?;
                let target_name = TargetName::new(name).map_err(|e| e.to_string())?;
                if name == REVOCATIONS_TARGET || self.revocations.iter().any(|r| &r.target == name)
                {
                    return Err(format!(
                        "target {name} đã bị thu hồi; hãy phát hành phiên bản mới"
                    ));
                }
                let staged = staged.ok_or_else(|| format!("thiếu gói của target {name}"))?;
                if let Some(existing) = self.targets.get(&target_name) {
                    let same_release = target_meta(existing).is_some_and(|m| {
                        m.app == meta.app
                            && m.version == meta.version
                            && m.platform == meta.platform
                    });
                    if same_release
                        && existing.hashes.sha256 == staged.hashes.sha256
                        && existing.length == staged.length
                    {
                        return Ok(false);
                    }
                    return Err(format!(
                        "target {name} đã tồn tại với nội dung khác; hãy phát hành phiên bản mới"
                    ));
                }
                self.targets.insert(target_name, staged.clone());
                Ok(true)
            }
            Change::Revoke {
                name,
                reason,
                only_app,
            } => {
                if reason.trim().is_empty() {
                    return Err("thu hồi phải có lý do".into());
                }
                validate_target_name(name).map_err(|e| e.to_string())?;
                if name == REVOCATIONS_TARGET {
                    return Err(format!("không thu hồi được {name}"));
                }
                if self.revocations.iter().any(|r| &r.target == name) {
                    return Ok(false);
                }
                let target_name = TargetName::new(name).map_err(|e| e.to_string())?;
                let meta = self.targets.get(&target_name).and_then(target_meta);
                if let (Some(only), Some(m)) = (only_app, &meta) {
                    if &m.app != only {
                        return Ok(false);
                    }
                }
                self.targets.remove(&target_name);
                self.revocations.push(Revocation {
                    target: name.clone(),
                    app: meta.as_ref().map(|m| m.app.clone()),
                    version: meta.map(|m| m.version),
                    reason: reason.trim().to_owned(),
                    revoked_at: now,
                });
                Ok(true)
            }
            Change::RemoveApp { app } => {
                let names = app_targets(&self.targets, app);
                for name in &names {
                    self.targets.remove(name);
                }
                Ok(!names.is_empty())
            }
            Change::SetIcon { app, icon } => {
                let names = app_targets(&self.targets, app);
                if names.is_empty() {
                    return Err(format!("không có target nào của app {app}"));
                }
                let mut changed = false;
                for name in names {
                    let target = self.targets.get_mut(&name).expect("vừa liệt kê");
                    let value = Value::String(icon.clone());
                    if target.custom.get("icon") != Some(&value) {
                        target.custom.insert("icon".to_owned(), value);
                        changed = true;
                    }
                }
                Ok(changed)
            }
        }
    }
}

/// Tệp khóa trong thư mục kho: mọi thao tác ghi giữ khóa độc quyền trên tệp này.
const LOCK_FILE: &str = ".feco-tuf.lock";

/// Khóa độc quyền trên kho; nhả khi bị drop (đóng tệp).
#[derive(Debug)]
struct RepoLock {
    _file: std::fs::File,
}

/// Khóa công khai của từng vai trò khi dựng kho.
#[derive(Clone, Debug)]
pub struct InitKeys {
    pub root: Vec<Key>,
    pub root_threshold: u64,
    pub targets: Vec<Key>,
    pub snapshot: Vec<Key>,
    pub timestamp: Vec<Key>,
}

/// Thay toàn bộ khóa của một vai trò trong root mới.
#[derive(Clone, Debug)]
pub struct RootChange {
    pub role: RoleType,
    pub keys: Vec<Key>,
    pub threshold: u64,
}

/// Root mới đang chờ ký. Root mới chỉ được chấp nhận khi có đủ ngưỡng chữ ký của cả root cũ
/// lẫn root mới (TUF 5.3.4).
#[derive(Clone, Debug)]
pub struct RootDraft {
    previous: Root,
    next: Root,
}

impl RootDraft {
    pub fn previous(&self) -> &Root {
        &self.previous
    }

    pub fn next(&self) -> &Root {
        &self.next
    }

    /// Ký root mới bằng những khóa root (cũ và mới) có trong `signers`. Ở buổi ký thật, mỗi người
    /// giữ khóa ký trên máy ngoại tuyến của mình; hàm này không tự kiểm ngưỡng, xem [`Self::check`].
    pub async fn sign(&self, signers: &[Box<dyn KeySource>]) -> Result<Signed<Root>> {
        sign_root(&self.next, &[&self.previous, &self.next], signers).await
    }

    /// Kiểm root mới đã đủ ngưỡng chữ ký của root cũ và của chính nó.
    pub fn check(&self, signed: &Signed<Root>) -> Result<()> {
        self.previous.verify_role(signed).map_err(|e| {
            Error::Invalid(format!("root mới chưa đủ chữ ký theo root hiện tại: {e}"))
        })?;
        self.next
            .verify_role(signed)
            .map_err(|e| Error::Invalid(format!("root mới chưa đủ chữ ký theo chính nó: {e}")))?;
        Ok(())
    }
}

/// Kho TUF trên đĩa của máy chủ phân phối.
#[derive(Clone, Debug)]
pub struct Repo {
    dir: PathBuf,
}

impl Repo {
    pub fn open(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn metadata_dir(&self) -> PathBuf {
        self.dir.join("metadata")
    }

    pub fn targets_dir(&self) -> PathBuf {
        self.dir.join("targets")
    }

    pub fn root_path(&self, version: u64) -> PathBuf {
        self.metadata_dir().join(format!("{version}.root.json"))
    }

    pub fn metadata_url(&self) -> Result<Url> {
        dir_url(&self.metadata_dir())
    }

    pub fn targets_url(&self) -> Result<Url> {
        dir_url(&self.targets_dir())
    }

    /// Phiên bản root mới nhất có trong kho.
    pub async fn latest_root_version(&self) -> Result<u64> {
        let dir = self.metadata_dir();
        let mut entries = tokio::fs::read_dir(&dir).await.map_err(io_err(&dir))?;
        let mut latest = 0;
        while let Some(entry) = entries.next_entry().await.map_err(io_err(&dir))? {
            let version = entry
                .file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".root.json"))
                .and_then(|n| n.parse::<u64>().ok());
            latest = latest.max(version.unwrap_or(0));
        }
        if latest == 0 {
            return Err(Error::Invalid(format!(
                "{} chưa có root.json, hãy chạy init",
                dir.display()
            )));
        }
        Ok(latest)
    }

    /// Dựng kho mới: root phiên bản 1 (ký bởi ít nhất `root_threshold` khóa root), cùng targets,
    /// snapshot và timestamp ban đầu với danh sách thu hồi rỗng.
    pub async fn init(
        &self,
        keys: &InitKeys,
        signers: &[Box<dyn KeySource>],
        expiry: Expiry,
        now: Timestamp,
    ) -> Result<()> {
        let _lock = self.lock().await?;
        let first = self.root_path(1);
        if tokio::fs::try_exists(&first)
            .await
            .map_err(io_err(&first))?
        {
            return Err(Error::Invalid(format!(
                "{} đã có root.json",
                self.dir.display()
            )));
        }
        let mut root = Root {
            spec_version: SPEC_VERSION.to_owned(),
            consistent_snapshot: true,
            version: NonZeroU64::MIN,
            expires: after(now, expiry.root)?,
            keys: HashMap::new(),
            roles: HashMap::new(),
            _extra: HashMap::new(),
        };
        set_role(&mut root, RoleType::Root, &keys.root, keys.root_threshold)?;
        set_role(&mut root, RoleType::Targets, &keys.targets, 1)?;
        set_role(&mut root, RoleType::Snapshot, &keys.snapshot, 1)?;
        set_role(&mut root, RoleType::Timestamp, &keys.timestamp, 1)?;
        let signed = sign_root(&root, &[&root], signers).await?;
        root.verify_role(&signed)
            .map_err(|e| Error::Invalid(format!("root.json chưa đủ chữ ký: {e}")))?;
        write_root(&first, &signed).await?;

        let result = async {
            let mut editor = RepositoryEditor::new(&first).await?;
            let (name, target) = self.stage_revocations(&[]).await?;
            editor.add_target(name, target)?;
            set_versions(&mut editor, [1, 1, 1], expiry, now)?;
            self.finish(editor, signers).await
        }
        .await;
        if result.is_err() {
            let _ = tokio::fs::remove_file(&first).await;
        }
        result
    }

    /// Đọc kho hiện tại và xác minh toàn bộ chữ ký (bắt đầu từ root phiên bản 1). Không kiểm hạn,
    /// vì máy chủ phải ký lại được cả khi metadata đã hết hạn.
    pub async fn load(&self) -> Result<Repository> {
        let first = self.root_path(1);
        let root = tokio::fs::read(&first).await.map_err(io_err(&first))?;
        Ok(
            RepositoryLoader::new(&root, self.metadata_url()?, self.targets_url()?)
                .transport(FilesystemTransport)
                .expiration_enforcement(ExpirationEnforcement::Unsafe)
                .load()
                .await?,
        )
    }

    /// Ký một phiên bản app đã qua kiểm duyệt thành target mới. Tên target là duy nhất và không
    /// được thay nội dung sau khi phát hành (kể cả sau khi bị thu hồi).
    pub async fn publish(
        &self,
        file: &Path,
        name: &str,
        meta: &TargetMeta,
        signers: &[Box<dyn KeySource>],
        expiry: Expiry,
        now: Timestamp,
    ) -> Result<()> {
        check_web(meta)?;
        let _lock = self.lock().await?;
        let repo = self.load().await?;
        let target_name = TargetName::new(name)?;
        let revoked = read_revocations(&repo).await?;
        if name == REVOCATIONS_TARGET
            || repo.targets().signed.targets.contains_key(&target_name)
            || revoked.iter().any(|r| r.target == name)
        {
            return Err(Error::Invalid(format!(
                "target {name} đã tồn tại hoặc đã bị thu hồi; hãy phát hành phiên bản mới"
            )));
        }
        let custom = serde_json::from_value(serde_json::to_value(meta)?)?;
        let (target_name, target) = self.stage_target(name, file, custom).await?;
        let mut editor = self.editor_from(repo, None, expiry, now).await?;
        editor.add_target(target_name, target)?;
        self.finish(editor, signers).await
    }

    /// Thu hồi một target: phát hành metadata mới không còn target đó, và ghi lý do vào
    /// [`REVOCATIONS_TARGET`]. Target đã bị gỡ khỏi danh mục (hoặc chưa phát hành) vẫn được ghi
    /// vào danh sách thu hồi, để launcher đã cài nó chặn mở và tên đó không phát hành lại được.
    pub async fn revoke(
        &self,
        name: &str,
        reason: &str,
        signers: &[Box<dyn KeySource>],
        expiry: Expiry,
        now: Timestamp,
    ) -> Result<Revocation> {
        if reason.trim().is_empty() {
            return Err(Error::Invalid("thu hồi phải có lý do".into()));
        }
        validate_target_name(name)?;
        if name == REVOCATIONS_TARGET {
            return Err(Error::Invalid(format!("không thu hồi được {name}")));
        }
        let _lock = self.lock().await?;
        let repo = self.load().await?;
        let target_name = TargetName::new(name)?;
        let mut list = read_revocations(&repo).await?;
        if list.iter().any(|r| r.target == name) {
            return Err(Error::Invalid(format!("target {name} đã bị thu hồi")));
        }
        let listed = repo.targets().signed.targets.get(&target_name).cloned();
        let meta = listed.as_ref().and_then(target_meta);
        let revocation = Revocation {
            target: name.to_owned(),
            app: meta.as_ref().map(|m| m.app.clone()),
            version: meta.map(|m| m.version),
            reason: reason.trim().to_owned(),
            revoked_at: now,
        };
        list.push(revocation.clone());
        let (list_name, list_target) = self.stage_revocations(&list).await?;
        let mut editor = self.editor_from(repo, None, expiry, now).await?;
        if listed.is_some() {
            editor.remove_target(&target_name)?;
        }
        editor.add_target(list_name, list_target)?;
        self.finish(editor, signers).await?;
        Ok(revocation)
    }

    /// Trạng thái hiện tại của target `name` (đang phát hành, đã thu hồi, hay không có).
    pub async fn target_status(&self, name: &str) -> Result<TargetStatus> {
        let repo = self.load().await?;
        let revoked = read_revocations(&repo).await?;
        if revoked.iter().any(|r| r.target == name) {
            return Ok(TargetStatus::Revoked);
        }
        let target_name = TargetName::new(name)?;
        Ok(match repo.targets().signed.targets.get(&target_name) {
            Some(t) if name != REVOCATIONS_TARGET => {
                TargetStatus::Published(target_meta(t).map(Box::new))
            }
            _ => TargetStatus::Absent,
        })
    }

    /// Gỡ mọi phiên bản của một app khỏi danh mục (thay đổi platform-roles, design R7): khác với
    /// thu hồi, không thêm vào danh sách thu hồi nên máy đã cài vẫn mở được app. Dùng để dọn app
    /// thử nghiệm; app có vấn đề an toàn phải dùng [`Repo::revoke`]. Trả tên các target đã gỡ.
    pub async fn remove_app(
        &self,
        app: &str,
        signers: &[Box<dyn KeySource>],
        expiry: Expiry,
        now: Timestamp,
    ) -> Result<Vec<String>> {
        let _lock = self.lock().await?;
        let repo = self.load().await?;
        let names: Vec<TargetName> = repo
            .targets()
            .signed
            .targets
            .iter()
            .filter(|(name, t)| {
                name.raw() != REVOCATIONS_TARGET && target_meta(t).is_some_and(|m| m.app == app)
            })
            .map(|(name, _)| name.clone())
            .collect();
        if names.is_empty() {
            return Err(Error::Invalid(format!("không có target nào của app {app}")));
        }
        let mut editor = self.editor_from(repo, None, expiry, now).await?;
        for name in &names {
            editor.remove_target(name)?;
        }
        self.finish(editor, signers).await?;
        Ok(names.iter().map(|n| n.raw().to_owned()).collect())
    }

    /// Đặt logo cho mọi phiên bản đang có của một app (ký lại targets, snapshot, timestamp).
    pub async fn set_icon(
        &self,
        app: &str,
        icon: &str,
        signers: &[Box<dyn KeySource>],
        expiry: Expiry,
        now: Timestamp,
    ) -> Result<usize> {
        let _lock = self.lock().await?;
        let repo = self.load().await?;
        let items: Vec<(TargetName, Target)> = repo
            .targets()
            .signed
            .targets
            .iter()
            .filter(|(name, t)| {
                name.raw() != REVOCATIONS_TARGET && target_meta(t).is_some_and(|m| m.app == app)
            })
            .map(|(name, t)| (name.clone(), t.clone()))
            .collect();
        if items.is_empty() {
            return Err(Error::Invalid(format!("không có target nào của app {app}")));
        }
        let mut editor = self.editor_from(repo, None, expiry, now).await?;
        for (name, mut target) in items.iter().cloned() {
            target
                .custom
                .insert("icon".to_owned(), Value::String(icon.to_owned()));
            editor.remove_target(&name)?;
            editor.add_target(name, target)?;
        }
        self.finish(editor, signers).await?;
        Ok(items.len())
    }

    /// Áp nhiều nhóm thay đổi rồi ký **một lần** (hàng đợi ký của máy chủ, thay đổi
    /// blob-storage-for-distribution, design B3). Mỗi nhóm là một yêu cầu của hàng đợi và có một
    /// kết quả:
    /// - [`Outcome::Invalid`]: một thay đổi của nhóm không hợp lệ; cả nhóm bị bỏ, các nhóm khác
    ///   vẫn được ký;
    /// - [`Outcome::AlreadyDone`]: kho đã có mọi thay đổi của nhóm (chạy lại sau khi máy chủ chết
    ///   giữa chừng không gây hại);
    /// - [`Outcome::Applied`]: nhóm có ít nhất một thay đổi mới.
    ///
    /// Không nhóm nào có thay đổi mới thì không ký phiên bản metadata mới. `Err` là lỗi tạm thời
    /// (đọc, ghi, ký): không thay đổi nào được ghi và hàng đợi thử lại cả lô.
    pub async fn apply(
        &self,
        groups: &[Vec<Change>],
        signers: &[Box<dyn KeySource>],
        expiry: Expiry,
        now: Timestamp,
    ) -> Result<Vec<Outcome>> {
        let _lock = self.lock().await?;
        let repo = self.load().await?;
        let initial = BatchState {
            targets: repo.targets().signed.targets.clone(),
            revocations: read_revocations(&repo).await?,
        };

        // Hash của gói chỉ tính một lần cho mỗi thay đổi Publish; tệp không đọc được làm nhóm đó
        // không hợp lệ.
        let mut staged: HashMap<(usize, usize), Target> = HashMap::new();
        let mut unreadable: HashMap<usize, String> = HashMap::new();
        for (g, changes) in groups.iter().enumerate() {
            for (c, change) in changes.iter().enumerate() {
                if let Change::Publish { file, meta, .. } = change {
                    match Target::from_path(file).await {
                        Ok(mut target) => {
                            target.custom = serde_json::from_value(serde_json::to_value(meta)?)?;
                            staged.insert((g, c), target);
                        }
                        Err(e) => {
                            unreadable.entry(g).or_insert_with(|| {
                                format!("không đọc được {}: {e}", file.display())
                            });
                        }
                    }
                }
            }
        }

        // Mô phỏng lần lượt; nhóm không hợp lệ bị loại rồi mô phỏng lại từ đầu, vì thay đổi của
        // nó có thể đã ảnh hưởng nhóm sau.
        let mut outcomes: Vec<Option<Outcome>> = vec![None; groups.len()];
        for (g, msg) in &unreadable {
            outcomes[*g] = Some(Outcome::Invalid(msg.clone()));
        }
        let state = loop {
            let mut state = initial.clone();
            let mut rejected = None;
            let mut results = Vec::new();
            for (g, changes) in groups.iter().enumerate() {
                if outcomes[g].is_some() {
                    continue;
                }
                let mut next = state.clone();
                let mut applied = false;
                let mut invalid = None;
                for (c, change) in changes.iter().enumerate() {
                    match next.apply(change, staged.get(&(g, c)), now) {
                        Ok(changed) => applied |= changed,
                        Err(msg) => {
                            invalid = Some(msg);
                            break;
                        }
                    }
                }
                if let Some(msg) = invalid {
                    rejected = Some((g, msg));
                    break;
                }
                state = next;
                results.push((
                    g,
                    if applied {
                        Outcome::Applied
                    } else {
                        Outcome::AlreadyDone
                    },
                ));
            }
            match rejected {
                Some((g, msg)) => outcomes[g] = Some(Outcome::Invalid(msg)),
                None => {
                    for (g, o) in results {
                        outcomes[g] = Some(o);
                    }
                    break state;
                }
            }
        };
        let outcomes: Vec<Outcome> = outcomes
            .into_iter()
            .map(|o| o.expect("mọi nhóm đều có kết quả"))
            .collect();
        if !outcomes.contains(&Outcome::Applied) {
            return Ok(outcomes);
        }

        // Ghi: target mới trước (B2), rồi metadata.
        let mut editor = self.editor_from(repo, None, expiry, now).await?;
        for name in initial.targets.keys() {
            if !state.targets.contains_key(name) {
                editor.remove_target(name)?;
            }
        }
        let files: HashMap<&str, &Path> = groups
            .iter()
            .flatten()
            .filter_map(|c| match c {
                Change::Publish { file, name, .. } => Some((name.as_str(), file.as_path())),
                _ => None,
            })
            .collect();
        for (name, target) in &state.targets {
            if name.raw() == REVOCATIONS_TARGET || initial.targets.get(name) == Some(target) {
                continue;
            }
            if !initial.targets.contains_key(name) {
                if let Some(file) = files.get(name.raw()) {
                    self.copy_target(name.raw(), file, target).await?;
                }
            } else {
                editor.remove_target(name)?;
            }
            editor.add_target(name.clone(), target.clone())?;
        }
        if state.revocations != initial.revocations {
            let (list_name, list_target) = self.stage_revocations(&state.revocations).await?;
            if initial.targets.contains_key(&list_name) {
                editor.remove_target(&list_name)?;
            }
            editor.add_target(list_name, list_target)?;
        }
        self.finish(editor, signers).await?;
        Ok(outcomes)
    }

    /// Ký lại snapshot và timestamp bằng khóa trực tuyến (không cần khóa targets). Máy chủ chạy
    /// việc này định kỳ, thường hơn nhiều so với thời hạn của timestamp.
    pub async fn refresh(
        &self,
        signers: &[Box<dyn KeySource>],
        expiry: Expiry,
        now: Timestamp,
    ) -> Result<()> {
        let _lock = self.lock().await?;
        let repo = self.load().await?;
        let holder = KeyHolder::Root(repo.root().signed.clone());
        let rng = SystemRandom::new();

        let mut snapshot = repo.snapshot().signed.clone();
        snapshot.version = next_version(snapshot.version)?;
        snapshot.expires = after(now, expiry.snapshot)?;
        let snapshot = SignedRole::new(snapshot, &holder, signers, &rng).await?;

        let mut timestamp = repo.timestamp().signed.clone();
        timestamp.version = next_version(timestamp.version)?;
        timestamp.expires = after(now, expiry.timestamp)?;
        timestamp.meta.insert(
            "snapshot.json".to_owned(),
            Metafile {
                length: Some(*snapshot.length()),
                hashes: Some(Hashes {
                    sha256: snapshot.sha256().to_vec().into(),
                    _extra: HashMap::new(),
                }),
                version: snapshot.signed().signed.version,
                _extra: HashMap::new(),
            },
        );
        let timestamp = SignedRole::new(timestamp, &holder, signers, &rng).await?;

        let dir = self.metadata_dir();
        snapshot.write(&dir, true).await?;
        timestamp.write(&dir, true).await?;
        Ok(())
    }

    /// Ký lại trước khi metadata hết hạn (thay đổi distribution-upkeep-and-real-email, design D1).
    /// Máy chủ gọi định kỳ (mỗi 5 phút):
    /// - `targets` còn dưới 1/3 thời hạn: [`Repo::resign`] (cần khóa targets);
    /// - `snapshot` hoặc `timestamp` còn dưới 1/2 thời hạn: [`Repo::refresh`];
    /// - còn lại: không làm gì.
    ///
    /// Metadata đã hết hạn (máy chủ tắt lâu) có thời gian còn lại âm nên cũng được ký lại.
    pub async fn maintain(
        &self,
        signers: &[Box<dyn KeySource>],
        expiry: Expiry,
        now: Timestamp,
    ) -> Result<Maintenance> {
        let repo = self.load().await?;
        let left = |expires: Timestamp| expires.duration_since(now);
        if left(repo.targets().signed.expires) < expiry.targets / 3 {
            self.resign(signers, expiry, now).await?;
            return Ok(Maintenance::Resigned);
        }
        if left(repo.snapshot().signed.expires) < expiry.snapshot / 2
            || left(repo.timestamp().signed.expires) < expiry.timestamp / 2
        {
            self.refresh(signers, expiry, now).await?;
            return Ok(Maintenance::Refreshed);
        }
        Ok(Maintenance::Nothing)
    }

    /// Ký lại targets, snapshot và timestamp mà không đổi nội dung, để gia hạn targets (cần khóa
    /// targets). Chạy định kỳ, ví dụ mỗi tháng, khi không có phiên bản mới nào được phát hành.
    pub async fn resign(
        &self,
        signers: &[Box<dyn KeySource>],
        expiry: Expiry,
        now: Timestamp,
    ) -> Result<()> {
        let _lock = self.lock().await?;
        let repo = self.load().await?;
        let editor = self.editor_from(repo, None, expiry, now).await?;
        self.finish(editor, signers).await
    }

    /// Chuẩn bị root mới (phiên bản kế tiếp) với các thay đổi khóa đã cho.
    pub async fn draft_root_update(
        &self,
        changes: &[RootChange],
        expiry: Expiry,
        now: Timestamp,
    ) -> Result<RootDraft> {
        let version = self.latest_root_version().await?;
        let path = self.root_path(version);
        let bytes = tokio::fs::read(&path).await.map_err(io_err(&path))?;
        let previous = serde_json::from_slice::<Signed<Root>>(&bytes)?.signed;
        let mut next = previous.clone();
        next.version = next_version(previous.version)?;
        next.expires = after(now, expiry.root)?;
        for change in changes {
            set_role(&mut next, change.role, &change.keys, change.threshold)?;
        }
        let used: HashSet<_> = next
            .roles
            .values()
            .flat_map(|r| r.keyids.iter().cloned())
            .collect();
        next.keys.retain(|id, _| used.contains(id));
        Ok(RootDraft { previous, next })
    }

    /// Phát hành root mới đã ký đủ ngưỡng, rồi ký lại targets, snapshot và timestamp theo root
    /// mới (`signers` phải có khóa targets, snapshot, timestamp đang hiệu lực theo root mới).
    pub async fn rotate(
        &self,
        draft: &RootDraft,
        signed_root: &Signed<Root>,
        signers: &[Box<dyn KeySource>],
        expiry: Expiry,
        now: Timestamp,
    ) -> Result<()> {
        draft.check(signed_root)?;
        let _lock = self.lock().await?;
        let version = draft.next.version.get();
        if version != self.latest_root_version().await? + 1 {
            return Err(Error::Invalid(
                "bản nháp root đã cũ: kho đã có root mới hơn".into(),
            ));
        }
        let repo = self.load().await?;
        let path = self.root_path(version);
        write_root(&path, signed_root).await?;
        let result = async {
            let editor = self.editor_from(repo, Some(version), expiry, now).await?;
            self.finish(editor, signers).await
        }
        .await;
        if result.is_err() {
            let _ = tokio::fs::remove_file(&path).await;
        }
        result
    }

    /// Giữ khóa độc quyền của hệ điều hành trên tệp khóa trong thư mục kho, suốt chu trình đọc →
    /// ký → ghi, để máy chủ, CLI và việc ký lại định kỳ (tiến trình khác) không ghi đè lẫn nhau.
    async fn lock(&self) -> Result<RepoLock> {
        let dir = self.dir.clone();
        tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&dir).map_err(io_err(&dir))?;
            let path = dir.join(LOCK_FILE);
            let file = std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&path)
                .map_err(io_err(&path))?;
            file.lock().map_err(io_err(&path))?;
            Ok(RepoLock { _file: file })
        })
        .await
        .map_err(|e| Error::Invalid(format!("không khóa được kho: {e}")))?
    }

    async fn editor_from(
        &self,
        repo: Repository,
        root_version: Option<u64>,
        expiry: Expiry,
        now: Timestamp,
    ) -> Result<RepositoryEditor> {
        let root_version = match root_version {
            Some(v) => v,
            None => self.latest_root_version().await?,
        };
        let versions = [
            repo.targets().signed.version.get() + 1,
            repo.snapshot().signed.version.get() + 1,
            repo.timestamp().signed.version.get() + 1,
        ];
        let mut editor = RepositoryEditor::from_repo(self.root_path(root_version), repo).await?;
        set_versions(&mut editor, versions, expiry, now)?;
        Ok(editor)
    }

    async fn finish(&self, editor: RepositoryEditor, signers: &[Box<dyn KeySource>]) -> Result<()> {
        let signed = editor.sign(signers).await.map_err(|e| match e {
            tough::error::Error::SigningKeysNotFound { .. } => Error::Invalid(format!(
                "thiếu khóa targets, snapshot hoặc timestamp hợp lệ theo root hiện tại ({e})"
            )),
            other => other.into(),
        })?;
        signed.write(self.metadata_dir()).await?;
        Ok(())
    }

    /// Chép file vào `targets/<sha256>.<tên>` và tạo target tương ứng.
    async fn stage_target(
        &self,
        name: &str,
        source: &Path,
        custom: HashMap<String, Value>,
    ) -> Result<(TargetName, Target)> {
        validate_target_name(name)?;
        let mut target = Target::from_path(source).await?;
        target.custom = custom;
        self.copy_target(name, source, &target).await?;
        Ok((TargetName::new(name)?, target))
    }

    /// Chép `source` (hash đã tính trong `target`) vào `targets/<sha256>.<tên>` nếu chưa có.
    async fn copy_target(&self, name: &str, source: &Path, target: &Target) -> Result<()> {
        let dir = self.targets_dir();
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(io_err(&dir))?;
        let dest = dir.join(format!("{}.{name}", hex::encode(&target.hashes.sha256)));
        if !tokio::fs::try_exists(&dest).await.map_err(io_err(&dest))? {
            let tmp = dest.with_extension("partial");
            tokio::fs::copy(source, &tmp)
                .await
                .map_err(io_err(source))?;
            tokio::fs::rename(&tmp, &dest)
                .await
                .map_err(io_err(&dest))?;
        }
        Ok(())
    }

    async fn stage_revocations(&self, list: &[Revocation]) -> Result<(TargetName, Target)> {
        let mut bytes = serde_json::to_vec_pretty(list)?;
        bytes.push(b'\n');
        tokio::fs::create_dir_all(&self.dir)
            .await
            .map_err(io_err(&self.dir))?;
        let tmp = self.dir.join(format!(".staging.{REVOCATIONS_TARGET}"));
        tokio::fs::write(&tmp, &bytes).await.map_err(io_err(&tmp))?;
        let staged = self
            .stage_target(REVOCATIONS_TARGET, &tmp, HashMap::new())
            .await;
        let _ = tokio::fs::remove_file(&tmp).await;
        staged
    }
}

/// Đọc danh sách thu hồi đã được xác minh từ kho.
pub(crate) async fn read_revocations(repo: &Repository) -> Result<Vec<Revocation>> {
    let name = TargetName::new(REVOCATIONS_TARGET)?;
    match repo.read_target(&name).await? {
        Some(stream) => Ok(serde_json::from_slice(&stream.into_vec().await?)?),
        None => Ok(Vec::new()),
    }
}

pub(crate) fn target_meta(target: &Target) -> Option<TargetMeta> {
    let map = target.custom.clone().into_iter().collect();
    serde_json::from_value(Value::Object(map)).ok()
}

/// Tên target chỉ gồm chữ, số, `.`, `-`, `_` (không có thư mục con), ví dụ
/// `soundlab-1.2.0-windows-x64.zip`.
pub fn validate_target_name(name: &str) -> Result<()> {
    let valid = !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if valid {
        Ok(())
    } else {
        Err(Error::Invalid(format!(
            "tên target không hợp lệ: {name:?} (chỉ dùng chữ, số, '.', '-', '_')"
        )))
    }
}

fn set_role(root: &mut Root, role: RoleType, keys: &[Key], threshold: u64) -> Result<()> {
    let mut keyids = Vec::new();
    for key in keys {
        let id = key.key_id()?;
        root.keys.insert(id.clone(), key.clone());
        if !keyids.contains(&id) {
            keyids.push(id);
        }
    }
    let threshold = NonZeroU64::new(threshold)
        .filter(|t| t.get() <= keyids.len() as u64)
        .ok_or_else(|| {
            Error::Invalid(format!(
                "ngưỡng {threshold} không hợp lệ cho {} khóa của vai trò {role:?}",
                keyids.len()
            ))
        })?;
    root.roles.insert(
        role,
        RoleKeys {
            keyids,
            threshold,
            _extra: HashMap::new(),
        },
    );
    Ok(())
}

async fn sign_root(
    root: &Root,
    holders: &[&Root],
    signers: &[Box<dyn KeySource>],
) -> Result<Signed<Root>> {
    let rng = SystemRandom::new();
    let mut signatures: Vec<Signature> = Vec::new();
    for holder in holders {
        let holder = KeyHolder::Root((*holder).clone());
        let signed = SignedRole::new(root.clone(), &holder, signers, &rng).await?;
        for signature in &signed.signed().signatures {
            if !signatures.iter().any(|s| s.keyid == signature.keyid) {
                signatures.push(signature.clone());
            }
        }
    }
    Ok(Signed {
        signed: root.clone(),
        signatures,
    })
}

async fn write_root(path: &Path, signed: &Signed<Root>) -> Result<()> {
    if tokio::fs::try_exists(path).await.map_err(io_err(path))? {
        return Err(Error::Invalid(format!(
            "{} đã tồn tại; root đã phát hành không được ghi đè",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(io_err(parent))?;
    }
    let mut bytes = serde_json::to_vec_pretty(signed)?;
    bytes.push(b'\n');
    let tmp = path.with_extension("partial");
    tokio::fs::write(&tmp, &bytes).await.map_err(io_err(&tmp))?;
    tokio::fs::rename(&tmp, path).await.map_err(io_err(path))
}

fn set_versions(
    editor: &mut RepositoryEditor,
    [targets, snapshot, timestamp]: [u64; 3],
    expiry: Expiry,
    now: Timestamp,
) -> Result<()> {
    editor
        .targets_version(non_zero(targets)?)?
        .targets_expires(after(now, expiry.targets)?)?;
    editor
        .snapshot_version(non_zero(snapshot)?)
        .snapshot_expires(after(now, expiry.snapshot)?)
        .timestamp_version(non_zero(timestamp)?)
        .timestamp_expires(after(now, expiry.timestamp)?);
    Ok(())
}

fn non_zero(v: u64) -> Result<NonZeroU64> {
    NonZeroU64::new(v).ok_or_else(|| Error::Invalid("phiên bản metadata phải lớn hơn 0".into()))
}

fn next_version(v: NonZeroU64) -> Result<NonZeroU64> {
    v.checked_add(1)
        .ok_or_else(|| Error::Invalid("phiên bản metadata bị tràn".into()))
}

fn after(now: Timestamp, duration: SignedDuration) -> Result<Timestamp> {
    now.checked_add(duration)
        .map_err(|e| Error::Invalid(format!("thời điểm hết hạn không hợp lệ: {e}")))
}

fn dir_url(path: &Path) -> Result<Url> {
    let absolute = std::path::absolute(path).map_err(io_err(path))?;
    Url::from_directory_path(&absolute)
        .map_err(|()| Error::Invalid(format!("không đổi được {} thành URL", absolute.display())))
}

#[cfg(test)]
mod tests {
    use super::TargetMeta;

    /// Metadata của bản 1.0 (chưa có thông tin hiển thị) vẫn đọc được; trường mới đi và về
    /// nguyên vẹn, trường rỗng không được ghi ra.
    #[test]
    fn display_fields_are_optional() {
        let old: TargetMeta = serde_json::from_str(
            r#"{"app":"a","version":"1.0.0","platform":"windows-x64","title":"A","entry":"a.exe"}"#,
        )
        .unwrap();
        assert_eq!(old.summary, None);
        assert!(!old.terminal);
        let json = serde_json::to_string(&old).unwrap();
        assert!(
            !json.contains("summary") && !json.contains("terminal") && !json.contains("features"),
            "{json}"
        );

        let new = TargetMeta {
            summary: Some("Soạn thảo văn bản".into()),
            category: Some("tools".into()),
            developer: Some("Ilaï Deutel".into()),
            source: Some("https://github.com/ilai-deutel/kibi".into()),
            terminal: true,
            description: Some("Trình soạn thảo".into()),
            features: vec!["Tô màu cú pháp".into(), "Tìm kiếm".into()],
            website: Some("https://example.org/kibi".into()),
            release_notes: Some("Sửa lỗi".into()),
            license: Some("MIT OR Apache-2.0".into()),
            released_at: Some("2026-11-13T10:00:00Z".into()),
            ..old
        };
        let back: TargetMeta = serde_json::from_str(&serde_json::to_string(&new).unwrap()).unwrap();
        assert_eq!(back, new);
    }
}
