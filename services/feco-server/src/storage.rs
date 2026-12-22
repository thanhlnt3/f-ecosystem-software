//! Nơi lưu kho phân phối và gói (thay đổi blob-storage-for-distribution, design B6, B7).
//!
//! `FECO_STORAGE=fs` (mặc định): kho TUF trong thư mục `FECO_TUF_REPO` như trước.
//! `FECO_STORAGE=blob`: bốn container Blob (`downloads`, `tuf`, `files`, `screenshots`) đọc SAS ngắn hạn từ
//! `FECO_BLOB_SAS_DIR`; máy chủ không có khóa tài khoản. Hạn SAS được kiểm định kỳ
//! ([`check_sas`]) và khi khởi động ở production ([`wait_for_sas`]).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use feco_config::{BlobConfig, StorageConfig};
use feco_storage::{BlobStore, ByteStream, FsStore, PutOptions, Sas, Source, Store};
use futures_util::TryStreamExt;
use jiff::{SignedDuration, Timestamp};
use serde_json::json;
use tokio::io::AsyncWriteExt;

use crate::AppState;

/// Còn ít hơn mức này thì cảnh báo: bộ làm mới (mỗi 30 phút, SAS hạn 3 giờ) đã dừng hơn 1,5 giờ.
pub const SAS_WARNING: SignedDuration = SignedDuration::from_hours(1);

/// Kind của cảnh báo quản trị khi SAS sắp hết hạn, đã hết hạn hay thiếu.
pub const SAS_ALERT: &str = "blob_sas_expiring";

/// Các container Blob của máy chủ.
pub struct BlobStores {
    pub config: BlobConfig,
    pub downloads: Arc<BlobStore>,
    pub tuf: Arc<BlobStore>,
    pub files: Arc<BlobStore>,
    /// Ảnh chụp màn hình của app (thay đổi screenshots-on-blob).
    pub screenshots: Arc<BlobStore>,
    /// Container đã được cảnh báo trong đợt SAS sắp hết hạn hiện tại.
    alerted: Mutex<HashSet<String>>,
}

impl BlobStores {
    /// `None` khi `FECO_STORAGE=fs`.
    pub fn from_config(storage: &StorageConfig) -> Result<Option<Self>, feco_storage::Error> {
        let StorageConfig::Blob(config) = storage else {
            return Ok(None);
        };
        let store = |container: &str| -> Result<Arc<BlobStore>, feco_storage::Error> {
            Ok(Arc::new(BlobStore::new(
                config.account_url.clone(),
                container,
                Sas::File(config.sas_file(container)),
            )?))
        };
        Ok(Some(Self {
            downloads: store(&config.downloads_container)?,
            tuf: store(&config.tuf_container)?,
            files: store(&config.files_container)?,
            screenshots: store(&config.screenshots_container)?,
            config: (**config).clone(),
            alerted: Mutex::new(HashSet::new()),
        }))
    }

    pub fn all(&self) -> [&Arc<BlobStore>; 4] {
        [&self.downloads, &self.tuf, &self.files, &self.screenshots]
    }

    /// Địa chỉ container kho TUF (cho `veco-tuf --repo`).
    pub fn tuf_url(&self) -> String {
        format!(
            "{}/{}",
            self.config.account_url.as_str().trim_end_matches('/'),
            self.config.tuf_container
        )
    }
}

/// Kho TUF của máy chủ: container `tuf` khi dùng Blob, thư mục `FECO_TUF_REPO` khi không. Gói
/// phát hành được chép từ [`packages_store`].
pub fn tuf_repo(state: &AppState, tuf: &feco_config::TufConfig) -> feco_tuf::Repo {
    let repo = match &state.blob {
        Some(blob) => feco_tuf::Repo::on_store(blob.tuf.clone()),
        None => feco_tuf::Repo::open(&tuf.repo),
    };
    repo.with_packages(packages_store(state))
}

/// Nơi đọc kho TUF cho `/tuf/*`: container `tuf` khi dùng Blob (kể cả máy chỉ phục vụ, không có
/// khóa ký), thư mục `FECO_TUF_REPO` khi không; `None` nếu máy chủ không có kho.
pub fn tuf_store(state: &AppState) -> Option<Arc<dyn feco_storage::Store>> {
    if let Some(blob) = &state.blob {
        return Some(blob.tuf.clone());
    }
    let tuf = state.tuf.as_ref()?;
    Some(Arc::new(feco_storage::FsStore::new(&tuf.repo)))
}

/// Nơi lưu gói F-Store (design B5): container `downloads` khi dùng Blob, thư mục
/// `FECO_DEVELOPER_PACKAGE_DIR` khi không. Khóa: [`package_key`].
pub fn packages_store(state: &AppState) -> Arc<dyn Store> {
    match &state.blob {
        Some(blob) => blob.downloads.clone(),
        None => Arc::new(FsStore::new(&state.package_dir)),
    }
}

/// Nơi lưu tệp riêng tư (mã nguồn nộp kèm, tệp đơn xây app, đính kèm chat; design B5): container
/// `files` khi dùng Blob, thư mục `files/` trong `FECO_DEVELOPER_PACKAGE_DIR` khi không. Không bao
/// giờ là nơi lưu gói, để tệp riêng không nằm cạnh bản tải về.
pub fn files_store(state: &AppState) -> Arc<dyn Store> {
    match &state.blob {
        Some(blob) => blob.files.clone(),
        None => Arc::new(FsStore::new(state.package_dir.join("files"))),
    }
}

/// Nơi lưu ảnh chụp màn hình của app (thay đổi screenshots-on-blob): container `screenshots` khi
/// dùng Blob, thư mục `screenshots/` trong `FECO_DEVELOPER_PACKAGE_DIR` khi không. Khóa theo nội
/// dung: [`crate::upcoming::shot_key`].
pub fn screenshots_store(state: &AppState) -> Arc<dyn Store> {
    match &state.blob {
        Some(blob) => blob.screenshots.clone(),
        None => Arc::new(FsStore::new(state.package_dir.join("screenshots"))),
    }
}

/// Thư mục tệp tạm của máy chủ (tệp đang nhận, bản sao để kiểm tra): `.incoming/` trong
/// `FECO_DEVELOPER_PACKAGE_DIR`.
pub fn temp_dir(state: &AppState) -> PathBuf {
    state.package_dir.join(".incoming")
}

/// Tệp tạm trong [`temp_dir`]: bị xóa khi bỏ giá trị này, kể cả khi yêu cầu trả lỗi sớm hay bị
/// hủy giữa chừng (máy khách ngắt kết nối), để tệp tạm không chiếm đĩa.
#[derive(Debug)]
pub struct TempFile(PathBuf);

impl TempFile {
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl std::ops::Deref for TempFile {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for TempFile {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Tuổi để [`sweep_temp`] xóa một tệp tạm: không yêu cầu hay lần quét nào chạy lâu như vậy.
pub const TEMP_MAX_AGE: Duration = Duration::from_secs(24 * 3600);

/// Xóa tệp trong [`temp_dir`] cũ hơn `max_age`: tệp còn sót khi tiến trình dừng đột ngột (tắt
/// container, hết bộ nhớ) nên không kịp dọn. Trả số tệp đã xóa.
pub async fn sweep_temp(state: &AppState, max_age: Duration) -> std::io::Result<usize> {
    sweep_dir(&temp_dir(state), max_age, std::time::SystemTime::now()).await
}

/// Xóa tệp (không xóa thư mục con) trong `dir` có lần sửa cuối cách `now` từ `max_age` trở lên.
pub async fn sweep_dir(
    dir: &Path,
    max_age: Duration,
    now: std::time::SystemTime,
) -> std::io::Result<usize> {
    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    let mut removed = 0;
    while let Some(entry) = entries.next_entry().await? {
        let Ok(meta) = entry.metadata().await else {
            continue;
        };
        let old = meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .is_some_and(|age| age >= max_age);
        if meta.is_file() && old && tokio::fs::remove_file(entry.path()).await.is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Khóa của gói trong nơi lưu gói: `<app>/<v>/<app>-<v>-<nền tảng>.zip`, cùng thư mục phiên bản và
/// cách đặt tên với bản dựng của pipeline desktop trong `downloads`.
pub fn package_key(app_id: &str, version: &str, platform: &str) -> String {
    format!(
        "{app_id}/{version}/{}",
        crate::developer::target_name(app_id, version, platform)
    )
}

/// Một tệp đã lưu, theo giá trị cột `storage_path`/`path` trong CSDL: khóa trong một [`Store`]
/// (mọi tệp ghi từ thay đổi blob-storage-for-distribution), hay đường dẫn tuyệt đối trên đĩa (tệp
/// ghi trước đó, cho tới khi `storage-migrate` chuyển chúng).
#[derive(Clone)]
pub enum Stored {
    Disk(PathBuf),
    Key(Arc<dyn Store>, String),
}

impl Stored {
    /// `raw` tuyệt đối là tệp trên đĩa, không thì là khóa trong `store`.
    pub fn new(store: Arc<dyn Store>, raw: &str) -> Self {
        if Path::new(raw).is_absolute() {
            Self::Disk(PathBuf::from(raw))
        } else {
            Self::Key(store, raw.to_owned())
        }
    }

    /// Giá trị lưu vào CSDL.
    pub fn raw(&self) -> String {
        match self {
            Self::Disk(path) => path.to_string_lossy().into_owned(),
            Self::Key(_, key) => key.clone(),
        }
    }

    /// Nội dung dạng luồng; `None` khi không có tệp.
    pub async fn stream(&self) -> std::io::Result<Option<ByteStream>> {
        match self {
            Self::Disk(path) => match tokio::fs::File::open(path).await {
                Ok(f) => Ok(Some(Box::pin(feco_storage::file_stream(f)))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e),
            },
            Self::Key(store, key) => store.get_stream(key).await.map_err(std::io::Error::other),
        }
    }

    /// Toàn bộ nội dung (tệp nhỏ: đính kèm chat); `None` khi không có tệp.
    pub async fn read(&self) -> std::io::Result<Option<Vec<u8>>> {
        let Some(mut stream) = self.stream().await? else {
            return Ok(None);
        };
        let mut out = Vec::new();
        while let Some(chunk) = stream.try_next().await? {
            out.extend_from_slice(&chunk);
        }
        Ok(Some(out))
    }

    /// Một tệp trên đĩa có nội dung này, cho việc cần đọc ngẫu nhiên (zip: kiểm tra tự động, kiểm
    /// chữ ký mã). Tệp trên đĩa và khóa của [`FsStore`] dùng tại chỗ; khóa của Blob được tải theo
    /// luồng vào một tệp tạm trong `temp_dir`, xóa khi bỏ [`LocalCopy`].
    pub async fn local(&self, temp_dir: &Path) -> std::io::Result<LocalCopy> {
        let (store, key) = match self {
            Self::Disk(path) => return Ok(LocalCopy::borrowed(path.clone())),
            Self::Key(store, key) => (store, key),
        };
        if let Some(fs) = store.as_any().downcast_ref::<FsStore>() {
            return Ok(LocalCopy::borrowed(
                fs.file_path(key).map_err(std::io::Error::other)?,
            ));
        }
        let mut stream = store
            .get_stream(key)
            .await
            .map_err(std::io::Error::other)?
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("không có {}/{key}", store.describe()),
                )
            })?;
        tokio::fs::create_dir_all(temp_dir).await?;
        let copy = LocalCopy {
            path: temp_dir.join(format!("{}.tmp", uuid::Uuid::new_v4())),
            temp: true,
        };
        let mut file = tokio::fs::File::create(&copy.path).await?;
        while let Some(chunk) = stream.try_next().await? {
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        Ok(copy)
    }

    /// Xóa tệp (bỏ qua khi không có).
    pub async fn delete(&self) -> std::io::Result<()> {
        match self {
            Self::Disk(path) => match tokio::fs::remove_file(path).await {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
            Self::Key(store, key) => store
                .delete(key)
                .await
                .map(|_| ())
                .map_err(std::io::Error::other),
        }
    }
}

/// Tệp trên đĩa từ [`Stored::local`]; tệp tạm bị xóa khi bỏ giá trị này.
pub struct LocalCopy {
    path: PathBuf,
    temp: bool,
}

impl LocalCopy {
    fn borrowed(path: PathBuf) -> Self {
        Self { path, temp: false }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for LocalCopy {
    fn drop(&mut self) {
        if self.temp {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Lưu tệp tạm `temp` (đã nhận và kiểm) thành `key` trong `store`, thay tệp cũ cùng khóa, rồi xóa
/// tệp tạm. `sha256` là giá trị đã tính khi nhận: store kiểm lại khi ghi.
pub async fn save_upload(
    store: &Arc<dyn Store>,
    key: &str,
    temp: &Path,
    sha256: &str,
) -> Result<Stored, feco_storage::Error> {
    let result = store
        .put(
            key,
            Source::File(temp.to_path_buf()),
            &PutOptions {
                sha256: Some(sha256.to_owned()),
                ..Default::default()
            },
        )
        .await;
    let _ = tokio::fs::remove_file(temp).await;
    result.map(|_| Stored::Key(store.clone(), key.to_owned()))
}

/// Tình trạng SAS của một container lúc `now`: `Ok(còn lại)` hay lỗi (thiếu, hỏng, hết hạn).
/// Thông báo lỗi không chứa SAS.
fn sas_left(store: &BlobStore, now: Timestamp) -> Result<Option<SignedDuration>, String> {
    match store.sas_expires_at() {
        Ok(Some(expires)) if expires > now => Ok(Some(expires.duration_since(now))),
        Ok(Some(expires)) => Err(format!(
            "SAS của container `{}` đã hết hạn lúc {expires}",
            store.container()
        )),
        Ok(None) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Kiểm hạn SAS của từng container; container còn dưới [`SAS_WARNING`], đã hết hạn hay thiếu SAS
/// thì gửi cảnh báo [`SAS_ALERT`] **một lần** cho đợt đó. Hết đợt (SAS mới còn đủ hạn) thì lần sau
/// lại cảnh báo được. Trả số cảnh báo đã gửi.
pub async fn check_sas(state: &AppState, now: Timestamp) -> usize {
    let Some(blob) = &state.blob else {
        return 0;
    };
    let mut sent = 0;
    for store in blob.all() {
        let container = store.container().to_owned();
        let problem = match sas_left(store, now) {
            Ok(Some(left)) if left < SAS_WARNING => Some(format!(
                "SAS của container `{container}` chỉ còn {} phút",
                left.as_mins()
            )),
            Ok(_) => None,
            Err(e) => Some(e),
        };
        let Some(problem) = problem else {
            lock(&blob.alerted).remove(&container);
            continue;
        };
        tracing::warn!(container, "{problem}");
        if !lock(&blob.alerted).insert(container.clone()) {
            continue;
        }
        crate::review::admin_alert(
            state,
            SAS_ALERT,
            &format!("{problem}: kiểm tra container blob-sas (docker compose logs blob-sas)"),
            json!({ "container": container }),
        )
        .await;
        sent += 1;
    }
    sent
}

/// Production: chờ tới `timeout` cho tới khi cả ba container có SAS còn hạn (container `blob-sas`
/// có thể vừa khởi động). Hết thời gian thì trả lỗi nêu tệp cần sửa (không chứa SAS).
pub async fn wait_for_sas(blob: &BlobStores, timeout: Duration) -> Result<(), String> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let problems: Vec<String> = blob
            .all()
            .iter()
            .filter_map(|s| sas_left(s, Timestamp::now()).err())
            .collect();
        if problems.is_empty() {
            return Ok(());
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(format!(
                "{} (thư mục {})",
                problems.join("; "),
                blob.config.sas_dir.display()
            ));
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Kết quả [`migrate_tuf`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MigrateReport {
    /// Tệp đã chép.
    pub copied: usize,
    /// Tệp đích đã có và đúng nội dung (hay `timestamp.json` đích mới hơn): bỏ qua.
    pub skipped: usize,
    /// Số target đã xác minh trên kho đích.
    pub targets: usize,
}

const TIMESTAMP: &str = "metadata/timestamp.json";

async fn stream_sha256(store: &dyn feco_storage::Store, path: &str) -> Result<String, String> {
    use futures_util::TryStreamExt;
    use sha2::Digest;
    let mut stream = store
        .get_stream(path)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("{path} biến mất trong lúc chép"))?;
    let mut h = sha2::Sha256::new();
    while let Some(chunk) = stream
        .try_next()
        .await
        .map_err(|e| format!("{path}: {e}"))?
    {
        h.update(&chunk);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn timestamp_version(bytes: &[u8]) -> Result<u64, String> {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .and_then(|v| v["signed"]["version"].as_u64())
        .ok_or_else(|| format!("{TIMESTAMP} không đọc được phiên bản"))
}

/// Chép kho TUF từ `src` (thư mục trên đĩa) sang `dst` (container `tuf`) theo design B8:
/// `targets/` trước, rồi mọi `metadata/*` khác, `timestamp.json` sau cùng, nên launcher đọc `dst`
/// trong lúc chép vẫn thấy bộ cũ đầy đủ. Chạy lại an toàn: tệp đích đã có và đúng SHA-256 thì bỏ
/// qua; tệp có số phiên bản hay target đã có mà **khác** nội dung thì dừng với lỗi (không ghi
/// đè); `timestamp.json` chỉ thay khi bản ở `src` mới hơn (không lùi kho đã ký tiếp trên Blob).
/// Cuối cùng xác minh `dst` bằng client TUF với root 1 của `src` và so danh sách target.
pub async fn migrate_tuf(
    src: Arc<dyn feco_storage::Store>,
    dst: Arc<dyn feco_storage::Store>,
    mut progress: impl FnMut(&str),
) -> Result<MigrateReport, String> {
    use feco_storage::{PutOptions, CACHE_IMMUTABLE, CACHE_NO_CACHE};
    let err = |e: feco_storage::Error| e.to_string();
    let mut report = MigrateReport::default();

    if !src.exists(TIMESTAMP).await.map_err(err)? {
        return Err(format!("{} không có kho TUF ({TIMESTAMP})", src.describe()));
    }
    for path in src.list("targets/").await.map_err(err)? {
        let sha = stream_sha256(src.as_ref(), &path).await?;
        if let Some(meta) = dst.head(&path).await.map_err(err)? {
            let have = match meta.sha256 {
                Some(s) => s,
                None => stream_sha256(dst.as_ref(), &path).await?,
            };
            if have != sha {
                return Err(format!(
                    "{path} trên {} khác nội dung trên đĩa (SHA-256 {have}, cần {sha}); không ghi đè",
                    dst.describe()
                ));
            }
            report.skipped += 1;
            continue;
        }
        let opts = PutOptions {
            cache_control: Some(CACHE_IMMUTABLE.into()),
            sha256: Some(sha),
        };
        dst.copy_from(src.as_ref(), &path, &path, &opts)
            .await
            .map_err(err)?;
        report.copied += 1;
        progress(&path);
    }

    for path in src.list("metadata/").await.map_err(err)? {
        if path == TIMESTAMP {
            continue;
        }
        let bytes = src
            .get(&path)
            .await
            .map_err(err)?
            .ok_or_else(|| format!("{path} biến mất trong lúc chép"))?;
        match dst.get(&path).await.map_err(err)? {
            Some(have) if have == bytes => report.skipped += 1,
            Some(_) => {
                return Err(format!(
                    "{path} trên {} khác nội dung trên đĩa; không ghi đè",
                    dst.describe()
                ))
            }
            None => {
                let opts = PutOptions {
                    cache_control: Some(CACHE_IMMUTABLE.into()),
                    sha256: Some(crate::scan::sha256_hex(&bytes)),
                };
                dst.put_new(&path, bytes.into(), &opts).await.map_err(err)?;
                report.copied += 1;
                progress(&path);
            }
        }
    }

    let bytes = src
        .get(TIMESTAMP)
        .await
        .map_err(err)?
        .ok_or_else(|| format!("{TIMESTAMP} biến mất trong lúc chép"))?;
    let opts = PutOptions {
        cache_control: Some(CACHE_NO_CACHE.into()),
        sha256: None,
    };
    match dst.head(TIMESTAMP).await.map_err(err)? {
        None => {
            dst.put_new(TIMESTAMP, bytes.into(), &opts)
                .await
                .map_err(err)?;
            report.copied += 1;
            progress(TIMESTAMP);
        }
        Some(meta) => {
            let have = dst.get(TIMESTAMP).await.map_err(err)?.unwrap_or_default();
            if timestamp_version(&bytes)? > timestamp_version(&have)? {
                dst.put_replace(TIMESTAMP, bytes, &meta.etag, &opts)
                    .await
                    .map_err(err)?;
                report.copied += 1;
                progress(TIMESTAMP);
            } else {
                report.skipped += 1;
            }
        }
    }

    // Xác minh như `veco-tuf status`: chuỗi root, chữ ký, hạn; cùng target với kho trên đĩa.
    let root = src
        .get("metadata/1.root.json")
        .await
        .map_err(err)?
        .ok_or("kho trên đĩa không có metadata/1.root.json")?;
    let scratch = std::env::temp_dir().join(format!("feco-migrate-{}", uuid::Uuid::new_v4()));
    let sync = |repo: feco_tuf::Repo, name: &'static str| {
        let client = feco_tuf::Client::for_repo(&repo, root.to_vec(), scratch.join(name));
        async move { client.sync().await }
    };
    let src_repo = feco_tuf::Repo::on_store(src.clone());
    let result = async {
        let before = sync(src_repo, "src")
            .await
            .map_err(|e| format!("kho trên đĩa không xác minh được: {e}"))?;
        let after = sync(feco_tuf::Repo::on_store(dst.clone()), "dst")
            .await
            .map_err(|e| format!("kho trên {} không xác minh được: {e}", dst.describe()))?;
        let missing: Vec<String> = before
            .targets
            .values()
            .filter(|t| {
                after
                    .targets
                    .get(&t.name)
                    .is_none_or(|a| a.sha256 != t.sha256)
            })
            .map(|t| t.name.clone())
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "kho trên {} thiếu target: {}",
                dst.describe(),
                missing.join(", ")
            ));
        }
        Ok(after.targets.len())
    }
    .await;
    let _ = std::fs::remove_dir_all(&scratch);
    report.targets = result?;
    Ok(report)
}

/// Kết quả của [`migrate_files`].
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FilesReport {
    /// Tệp đã chép.
    pub copied: usize,
    /// Tệp đích đã có và cùng nội dung: không chép lại.
    pub skipped: usize,
    /// Tệp trong CSDL mà không còn trên đĩa (giữ nguyên dòng CSDL; đọc tệp đó vẫn báo lỗi).
    pub missing: Vec<String>,
}

/// Cách đổi dòng CSDL sang khóa mới sau khi chép.
enum Row {
    Package {
        version: uuid::Uuid,
        platform: String,
    },
    Source(uuid::Uuid),
    OrderFile(uuid::Uuid),
    Attachment(uuid::Uuid),
    /// Bàn giao cuối: không có dòng CSDL.
    None,
}

/// Một tệp cần chuyển: đường dẫn trên đĩa, nơi lưu và khóa đích, SHA-256 đã ghi nhận (nếu có).
struct Move {
    from: PathBuf,
    to: Arc<dyn Store>,
    key: String,
    sha256: Option<String>,
    row: Row,
}

/// Chép một tệp lên nơi lưu nếu chưa có. Đích đã có thì so SHA-256 (metadata, hoặc băm luồng với
/// blob do script cron cũ chép): cùng nội dung thì bỏ qua, khác thì lỗi (không ghi đè). `false`
/// khi tệp không còn trên đĩa.
async fn move_one(m: &Move, report: &mut FilesReport) -> Result<bool, String> {
    if !tokio::fs::try_exists(&m.from).await.unwrap_or(false) {
        report.missing.push(m.from.display().to_string());
        return Ok(false);
    }
    let expected = match &m.sha256 {
        Some(sha) => sha.to_ascii_lowercase(),
        None => {
            // Băm theo luồng (bàn giao cuối có thể lớn).
            let dir = FsStore::new(m.from.parent().unwrap_or(Path::new("/")));
            let name = m.from.file_name().and_then(|n| n.to_str()).unwrap_or("");
            stream_sha256(&dir, name).await?
        }
    };
    let at = format!("{}/{}", m.to.describe(), m.key);
    match m.to.head(&m.key).await.map_err(|e| e.to_string())? {
        Some(meta) => {
            let actual = match meta.sha256 {
                Some(sha) => sha.to_ascii_lowercase(),
                None => stream_sha256(m.to.as_ref(), &m.key).await?,
            };
            if actual != expected {
                return Err(format!(
                    "{at} đã có với nội dung khác {} (SHA-256 {actual}, cần {expected}); không ghi đè",
                    m.from.display()
                ));
            }
            report.skipped += 1;
        }
        None => {
            m.to.put_new(
                &m.key,
                Source::File(m.from.clone()),
                &PutOptions {
                    sha256: Some(expected),
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| format!("chép {} → {at}: {e}", m.from.display()))?;
            report.copied += 1;
        }
    }
    Ok(true)
}

/// Đổi dòng CSDL của `m` từ đường dẫn cũ sang khóa (chỉ khi dòng còn trỏ đường dẫn cũ).
async fn update_row(db: &crate::store::Db, m: &Move) -> sqlx::Result<()> {
    let old = m.from.to_string_lossy().into_owned();
    let q = match &m.row {
        Row::Package { version, platform } => sqlx::query(
            "UPDATE app_packages SET storage_path = $1
             WHERE storage_path = $2 AND version_id = $3 AND platform = $4",
        )
        .bind(&m.key)
        .bind(old)
        .bind(version)
        .bind(platform),
        Row::Source(version) => sqlx::query(
            "UPDATE source_submissions SET storage_path = $1
             WHERE storage_path = $2 AND version_id = $3",
        )
        .bind(&m.key)
        .bind(old)
        .bind(version),
        Row::OrderFile(id) => {
            sqlx::query("UPDATE order_files SET path = $1 WHERE path = $2 AND id = $3")
                .bind(&m.key)
                .bind(old)
                .bind(id)
        }
        Row::Attachment(id) => {
            sqlx::query("UPDATE chat_attachments SET path = $1 WHERE path = $2 AND id = $3")
                .bind(&m.key)
                .bind(old)
                .bind(id)
        }
        Row::None => return Ok(()),
    };
    q.execute(db).await.map(|_| ())
}

/// Điều kiện SQL chọn dòng còn giữ đường dẫn tuyệt đối trên đĩa (tệp ghi trước khi có nơi lưu):
/// `/...` trên Linux và macOS, `C:\...`, `C:/...` hoặc `\\máy\...` trên Windows. Khóa trong nơi
/// lưu là đường dẫn tương đối nên không khớp.
const LEGACY_PATH: &str = r"~ '^(/|[A-Za-z]:[\\/]|\\\\)'";

/// Chuyển gói và tệp riêng tư còn nằm trên đĩa (dòng CSDL có đường dẫn tuyệt đối, ghi trước thay
/// đổi blob-storage-for-distribution) lên nơi lưu của máy chủ, rồi đổi dòng CSDL sang khóa (design
/// B8): gói → [`packages_store`] (`<app>/<v>/<app>-<v>-<nền tảng>.zip`); mã nguồn, tệp đơn, bàn
/// giao cuối, đính kèm chat → [`files_store`]. Tệp trên đĩa được giữ (xóa volume sau khi chạy
/// ổn). Chạy lại an toàn: dòng đã là khóa không bị đụng, tệp đích đã có cùng nội dung được bỏ qua.
pub async fn migrate_files(
    state: &AppState,
    mut progress: impl FnMut(&str),
) -> Result<FilesReport, String> {
    let db = &state.db;
    let db_err = |e: sqlx::Error| e.to_string();
    let packages = packages_store(state);
    let files = files_store(state);
    let mut moves = Vec::new();

    let rows: Vec<(uuid::Uuid, String, String, String, String, String)> = sqlx::query_as(&format!(
        "SELECT p.version_id, p.platform, p.storage_path, p.sha256, v.app_id, v.version
         FROM app_packages p JOIN app_versions v ON v.id = p.version_id
         WHERE p.storage_path {LEGACY_PATH} ORDER BY v.app_id, v.version, p.platform",
    ))
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    for (version, platform, path, sha, app, v) in rows {
        moves.push(Move {
            from: PathBuf::from(path),
            to: packages.clone(),
            key: package_key(&app, &v, &platform),
            sha256: Some(sha),
            row: Row::Package { version, platform },
        });
    }
    let rows: Vec<(uuid::Uuid, String, Option<String>, String, String)> = sqlx::query_as(&format!(
        "SELECT s.version_id, s.storage_path, s.sha256, v.app_id, v.version
         FROM source_submissions s JOIN app_versions v ON v.id = s.version_id
         WHERE s.storage_path {LEGACY_PATH}",
    ))
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    for (version, path, sha, app, v) in rows {
        moves.push(Move {
            from: PathBuf::from(path),
            to: files.clone(),
            key: crate::source_scan::source_key(&app, &v),
            sha256: sha,
            row: Row::Source(version),
        });
    }
    let rows: Vec<(uuid::Uuid, uuid::Uuid, String, String)> = sqlx::query_as(&format!(
        "SELECT id, order_id, path, sha256 FROM order_files WHERE path {LEGACY_PATH}"
    ))
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    for (id, order, path, sha) in rows {
        moves.push(Move {
            from: PathBuf::from(path),
            to: files.clone(),
            key: crate::orders::file_key(order, id),
            sha256: Some(sha),
            row: Row::OrderFile(id),
        });
    }
    let rows: Vec<(uuid::Uuid, uuid::Uuid, String, String)> = sqlx::query_as(&format!(
        "SELECT a.id, m.conversation_id, a.path, a.sha256
         FROM chat_attachments a JOIN chat_messages m ON m.id = a.message_id
         WHERE a.path {LEGACY_PATH}",
    ))
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    for (id, conversation, path, sha) in rows {
        moves.push(Move {
            from: PathBuf::from(path),
            to: files.clone(),
            key: crate::chat::attachment_key(conversation, id),
            sha256: Some(sha),
            row: Row::Attachment(id),
        });
    }
    // Bàn giao cuối không có dòng CSDL: tìm ở chỗ cũ trên đĩa.
    let orders: Vec<uuid::Uuid> = sqlx::query_scalar("SELECT id FROM orders")
        .fetch_all(db)
        .await
        .map_err(db_err)?;
    for id in orders {
        let from = state
            .package_dir
            .join("orders")
            .join(id.to_string())
            .join("handover.zip");
        if tokio::fs::try_exists(&from).await.unwrap_or(false) {
            moves.push(Move {
                from,
                to: files.clone(),
                key: format!("orders/{id}/handover.zip"),
                sha256: None,
                row: Row::None,
            });
        }
    }

    let mut report = FilesReport::default();
    for m in &moves {
        if !move_one(m, &mut report).await? {
            continue;
        }
        update_row(db, m).await.map_err(db_err)?;
        progress(&format!(
            "{} → {}/{}",
            m.from.display(),
            m.to.describe(),
            m.key
        ));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temp_file_is_removed_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("upload");
        std::fs::write(&path, b"x").unwrap();
        let temp = TempFile::new(path.clone());
        assert_eq!(temp.path(), path);
        drop(temp);
        assert!(!path.exists());
        // Tệp đã được chuyển đi hay xóa trước: bỏ qua.
        drop(TempFile::new(path));
    }

    #[tokio::test]
    async fn sweep_removes_only_old_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("old"), b"x").unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let now = std::time::SystemTime::now();
        // Mọi tệp vừa tạo: chưa đủ tuổi.
        assert_eq!(sweep_dir(dir.path(), TEMP_MAX_AGE, now).await.unwrap(), 0);
        assert!(dir.path().join("old").exists());
        // 25 giờ sau: tệp bị xóa, thư mục con giữ nguyên.
        let later = now + Duration::from_secs(25 * 3600);
        assert_eq!(sweep_dir(dir.path(), TEMP_MAX_AGE, later).await.unwrap(), 1);
        assert!(!dir.path().join("old").exists());
        assert!(dir.path().join("sub").is_dir());
        // Thư mục chưa có: không lỗi.
        let missing = dir.path().join("missing");
        assert_eq!(sweep_dir(&missing, TEMP_MAX_AGE, later).await.unwrap(), 0);
    }
}
