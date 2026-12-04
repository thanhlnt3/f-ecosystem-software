//! Nơi lưu kho phân phối và gói (thay đổi blob-storage-for-distribution, design B6, B7).
//!
//! `FECO_STORAGE=fs` (mặc định): kho TUF trong thư mục `FECO_TUF_REPO` như trước.
//! `FECO_STORAGE=blob`: ba container Blob (`downloads`, `tuf`, `files`) đọc SAS ngắn hạn từ
//! `FECO_BLOB_SAS_DIR`; máy chủ không có khóa tài khoản. Hạn SAS được kiểm định kỳ
//! ([`check_sas`]) và khi khởi động ở production ([`wait_for_sas`]).

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use feco_config::{BlobConfig, StorageConfig};
use feco_storage::{BlobStore, Sas};
use jiff::{SignedDuration, Timestamp};
use serde_json::json;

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
            config: config.clone(),
            alerted: Mutex::new(HashSet::new()),
        }))
    }

    pub fn all(&self) -> [&Arc<BlobStore>; 3] {
        [&self.downloads, &self.tuf, &self.files]
    }

    /// Địa chỉ container kho TUF (cho `feco-tuf --repo`).
    pub fn tuf_url(&self) -> String {
        format!(
            "{}/{}",
            self.config.account_url.as_str().trim_end_matches('/'),
            self.config.tuf_container
        )
    }
}

/// Kho TUF của máy chủ: container `tuf` khi dùng Blob, thư mục `FECO_TUF_REPO` khi không.
pub fn tuf_repo(state: &AppState, tuf: &feco_config::TufConfig) -> feco_tuf::Repo {
    match &state.blob {
        Some(blob) => feco_tuf::Repo::on_store(blob.tuf.clone()),
        None => feco_tuf::Repo::open(&tuf.repo),
    }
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

    // Xác minh như `feco-tuf status`: chuỗi root, chữ ký, hạn; cùng target với kho trên đĩa.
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
