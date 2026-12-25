//! [`BlobStore`]: một container Azure Blob Storage (design B1, B6).
//!
//! Xác thực bằng SAS của container do `deploy/blob-sas-refresh.sh` tạo bằng Azure CLI: máy chủ chỉ
//! đọc tệp SAS, không giữ khóa tài khoản. SAS được đọc lại khi tệp đổi. Phần chữ ký (`sig=`) không
//! bao giờ vào nhật ký hay thông báo lỗi.

use std::any::Any;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use azure_core::http::{RequestContent, StatusCode, Url};
use azure_storage_blob::models::{
    BlobClientDownloadOptions, BlobClientGetPropertiesResultHeaders,
    BlobClientSetPropertiesOptions, BlobClientStartCopyFromUrlOptions,
    BlobContainerClientListBlobsOptions, BlockBlobClientCommitBlockListOptions,
    BlockBlobClientUploadOptions, BlockLookupList, CopyStatus,
};
use azure_storage_blob::{BlobClient, BlobContainerClient};
use bytes::Bytes;
use futures::{StreamExt, TryStreamExt};
use jiff::Timestamp;

use crate::{
    copy_streaming, rechunk, redact, validate_path, validate_prefix, ByteStream, Error, Hasher,
    Meta, PutOptions, Result, Source, Store,
};

/// Kích thước một khối khi tải lên (Put Block).
const BLOCK_SIZE: usize = 4 * 1024 * 1024;
/// Chờ Copy Blob xong tối đa (gói tới 2 GiB, chép trong cùng tài khoản).
const COPY_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// Nguồn SAS của container.
#[derive(Debug, Clone)]
pub enum Sas {
    /// Tệp `<thư mục>/<container>.sas` do container `blob-sas` ghi; đọc lại khi tệp đổi.
    File(PathBuf),
    /// Chuỗi SAS cố định (test, `veco-tuf --sas-file` đọc một lần).
    Static(String),
}

struct Current {
    /// Thời điểm sửa của tệp SAS lúc đọc (chỉ với [`Sas::File`]).
    modified: Option<SystemTime>,
    expires: Option<Timestamp>,
    client: Arc<BlobContainerClient>,
}

/// Một container Blob. `account_url` là `https://<tài khoản>.blob.core.windows.net`, hoặc
/// `http://<máy>:10000/<tài khoản>` với Azurite.
pub struct BlobStore {
    account_url: Url,
    container: String,
    sas: Sas,
    current: Mutex<Option<Current>>,
}

impl std::fmt::Debug for BlobStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlobStore")
            .field("container", &self.describe())
            .finish()
    }
}

impl BlobStore {
    pub fn new(account_url: Url, container: impl Into<String>, sas: Sas) -> Result<Self> {
        let container = container.into();
        let valid = (3..=63).contains(&container.len())
            && container
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && !container.starts_with('-');
        if !valid {
            return Err(Error::InvalidPath(container));
        }
        Ok(Self {
            account_url,
            container,
            sas,
            current: Mutex::new(None),
        })
    }

    /// Địa chỉ tài khoản và tên container từ địa chỉ container, ví dụ
    /// `https://acct.blob.core.windows.net/downloads` → (`https://acct.blob.core.windows.net`,
    /// `downloads`).
    pub fn split_container_url(url: &str) -> Result<(Url, String)> {
        let bad = || Error::InvalidPath(redact(url));
        let url = Url::parse(url.trim_end_matches('/')).map_err(|_| bad())?;
        if url.query().is_some() {
            return Err(Error::Sas(
                "địa chỉ container không được kèm SAS; SAS đọc từ tệp riêng".into(),
            ));
        }
        let mut segments: Vec<&str> = url.path_segments().map(|s| s.collect()).unwrap_or_default();
        let container = segments
            .pop()
            .filter(|c| !c.is_empty())
            .ok_or_else(bad)?
            .to_owned();
        let mut account = url.clone();
        account.set_path(&segments.join("/"));
        Ok((account, container))
    }

    pub fn container(&self) -> &str {
        &self.container
    }

    pub fn account_url(&self) -> &Url {
        &self.account_url
    }

    /// Hạn của SAS đang dùng (tham số `se=`), để máy chủ cảnh báo khi bộ làm mới SAS dừng.
    pub fn sas_expires_at(&self) -> Result<Option<Timestamp>> {
        self.refresh()?;
        Ok(self
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|c| c.expires))
    }

    fn sas_error(&self, why: &str) -> Error {
        let hint = match &self.sas {
            Sas::File(p) => format!(" (tệp {})", p.display()),
            Sas::Static(_) => String::new(),
        };
        Error::Sas(format!(
            "SAS của container `{}` thiếu hoặc hết hạn{hint}: {why}",
            self.container
        ))
    }

    /// Đọc (lại) SAS nếu chưa có hoặc tệp đã đổi, và kiểm hạn.
    fn refresh(&self) -> Result<Arc<BlobContainerClient>> {
        let mut cur = self.current.lock().unwrap_or_else(|e| e.into_inner());
        let modified = match &self.sas {
            Sas::File(p) => Some(
                std::fs::metadata(p)
                    .and_then(|m| m.modified())
                    .map_err(|e| self.sas_error(&e.to_string()))?,
            ),
            Sas::Static(_) => None,
        };
        let stale = match cur.as_ref() {
            None => true,
            Some(c) => c.modified != modified,
        };
        if stale {
            let raw = match &self.sas {
                Sas::File(p) => {
                    std::fs::read_to_string(p).map_err(|e| self.sas_error(&e.to_string()))?
                }
                Sas::Static(s) => s.clone(),
            };
            let sas = raw.trim().trim_start_matches('?').to_owned();
            if !sas.contains("sig=") {
                return Err(self.sas_error("không có chữ ký (sig=)"));
            }
            let expires = parse_expiry(&sas);
            let url = format!(
                "{}/{}?{sas}",
                self.account_url.as_str().trim_end_matches('/'),
                self.container
            );
            let url = Url::parse(&url).map_err(|_| self.sas_error("SAS không đọc được"))?;
            let client = BlobContainerClient::new(url, None, None)
                .map_err(|e| self.sas_error(&redact(&e.to_string())))?;
            *cur = Some(Current {
                modified,
                expires,
                client: Arc::new(client),
            });
        }
        let c = cur.as_ref().expect("vừa đặt");
        if let Some(expires) = c.expires {
            if expires <= Timestamp::now() {
                return Err(self.sas_error(&format!("đã hết hạn lúc {expires}")));
            }
        }
        Ok(c.client.clone())
    }

    fn blob(&self, path: &str) -> Result<BlobClient> {
        validate_path(path)?;
        Ok(self.refresh()?.blob_client(path))
    }

    fn remote(&self, path: &str, e: azure_core::Error) -> Error {
        Error::Remote {
            status: e.http_status().map(u16::from),
            path: format!("{}/{path}", self.container),
            message: redact(&e.to_string()),
        }
    }

    fn meta_from(
        &self,
        path: &str,
        props: &impl BlobClientGetPropertiesResultHeaders,
    ) -> Result<Meta> {
        let e = |e| self.remote(path, e);
        Ok(Meta {
            len: props.content_length().map_err(e)?.unwrap_or_default(),
            etag: props
                .etag()
                .map_err(e)?
                .map(String::from)
                .unwrap_or_default(),
            sha256: props.metadata().map_err(e)?.get("sha256").cloned(),
            cache_control: props.cache_control().map_err(e)?,
        })
    }

    /// Địa chỉ blob kèm SAS (nguồn của Copy Blob). Không ghi ra nhật ký.
    fn source_url(&self, path: &str) -> Result<Url> {
        Ok(self.blob(path)?.url().clone())
    }

    async fn copy_server_side(
        &self,
        src: &BlobStore,
        src_path: &str,
        dest: &str,
        opts: &PutOptions,
    ) -> Result<Meta> {
        let src_meta = src
            .head(src_path)
            .await?
            .ok_or_else(|| Error::NotFound(format!("{}/{src_path}", src.container)))?;
        if let (Some(expected), Some(actual)) = (&opts.sha256, &src_meta.sha256) {
            if !expected.eq_ignore_ascii_case(actual) {
                return Err(Error::Sha256Mismatch {
                    path: format!("{}/{src_path}", src.container),
                    expected: expected.clone(),
                    actual: actual.clone(),
                });
            }
        }
        let sha256 = opts.sha256.clone().or(src_meta.sha256);
        let blob = self.blob(dest)?;
        let source = src.source_url(src_path)?;
        blob.start_copy_from_url(
            source.as_str().to_owned(),
            Some(BlobClientStartCopyFromUrlOptions {
                if_none_match: Some("*".to_string().into()),
                metadata: sha256.map(|s| HashMap::from([("sha256".to_owned(), s)])),
                ..Default::default()
            }),
        )
        .await
        .map_err(|e| self.write_error(dest, e))?;
        let deadline = tokio::time::Instant::now() + COPY_TIMEOUT;
        loop {
            let props = blob
                .get_properties(None)
                .await
                .map_err(|e| self.remote(dest, e))?;
            let status = props.copy_status().map_err(|e| self.remote(dest, e))?;
            match status {
                Some(CopyStatus::Pending) if tokio::time::Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                Some(CopyStatus::Success) | None => break,
                other => {
                    return Err(Error::Remote {
                        status: None,
                        path: format!("{}/{dest}", self.container),
                        message: format!("Copy Blob không xong: {other:?}"),
                    })
                }
            }
        }
        if let Some(cache) = &opts.cache_control {
            blob.set_properties(Some(BlobClientSetPropertiesOptions {
                blob_cache_control: Some(cache.clone()),
                ..Default::default()
            }))
            .await
            .map_err(|e| self.remote(dest, e))?;
        }
        self.head(dest)
            .await?
            .ok_or_else(|| Error::NotFound(format!("{}/{dest}", self.container)))
    }

    /// Lỗi của một lần ghi chỉ khi chưa có: 409 hoặc 412 nghĩa là blob đã có.
    fn write_error(&self, path: &str, e: azure_core::Error) -> Error {
        match e.http_status() {
            Some(StatusCode::Conflict) | Some(StatusCode::PreconditionFailed) => {
                Error::AlreadyExists(format!("{}/{path}", self.container))
            }
            _ => self.remote(path, e),
        }
    }

    /// Ghi theo khối rồi ghi danh sách khối; `only_new` thì chỉ ghi khi blob chưa có.
    async fn upload(
        &self,
        path: &str,
        source: Source,
        opts: &PutOptions,
        only_new: bool,
    ) -> Result<Meta> {
        let blob = self.blob(path)?;
        let block_client = blob.block_blob_client();
        let stream = source.into_stream().await.map_err(|e| Error::io(path, e))?;
        let mut blocks = rechunk(stream, BLOCK_SIZE);
        let mut hasher = Hasher::default();
        let mut ids = Vec::new();
        // Mã khối dùng chung độ dài; khối chưa ghi danh sách thì Azure tự xóa sau 7 ngày.
        let run = format!("{:016x}", rand_id());
        while let Some(chunk) = blocks.next().await {
            let chunk = chunk.map_err(|e| Error::io(path, e))?;
            hasher.update(&chunk);
            let id = format!("{run}-{:08}", ids.len()).into_bytes();
            block_client
                .stage_block(
                    &id,
                    chunk.len() as u64,
                    RequestContent::from(chunk.to_vec()),
                    None,
                )
                .await
                .map_err(|e| self.remote(path, e))?;
            ids.push(id);
        }
        // Nội dung sai thì không ghi danh sách khối: blob không bao giờ hiện ra.
        let (sha, _) = hasher.finish(path, opts.sha256.as_deref())?;
        let lookup = BlockLookupList {
            latest: Some(ids),
            ..Default::default()
        };
        block_client
            .commit_block_list(
                RequestContent::try_from(lookup).map_err(|e| self.remote(path, e))?,
                Some(BlockBlobClientCommitBlockListOptions {
                    if_none_match: only_new.then(|| "*".to_string().into()),
                    blob_cache_control: opts.cache_control.clone(),
                    metadata: Some(HashMap::from([("sha256".to_owned(), sha.clone())])),
                    ..Default::default()
                }),
            )
            .await
            .map_err(|e| self.write_error(path, e))?;
        let mut meta = self
            .head(path)
            .await?
            .ok_or_else(|| Error::NotFound(format!("{}/{path}", self.container)))?;
        meta.sha256 = Some(sha);
        Ok(meta)
    }
}

/// Hạn `se=` của SAS: `2026-12-04T10:00Z` (Azure CLI) hoặc có giây.
fn parse_expiry(sas: &str) -> Option<Timestamp> {
    let se = url::form_urlencoded::parse(sas.as_bytes())
        .find(|(k, _)| k == "se")
        .map(|(_, v)| v.into_owned())?;
    se.parse::<Timestamp>().ok().or_else(|| {
        let with_seconds = se.strip_suffix('Z').map(|s| format!("{s}:00Z"))?;
        with_seconds.parse().ok()
    })
}

#[async_trait]
impl Store for BlobStore {
    async fn get_stream(&self, path: &str) -> Result<Option<ByteStream>> {
        self.get_stream_from(path, 0).await
    }

    async fn get_stream_from(&self, path: &str, offset: u64) -> Result<Option<ByteStream>> {
        let blob = self.blob(path)?;
        // Từ byte `offset`: Blob chỉ gửi phần đó (`x-ms-range`), không tải lại phần đầu.
        let options = (offset > 0).then(|| BlobClientDownloadOptions {
            range: Some((offset..).into()),
            ..Default::default()
        });
        match blob.download(options).await {
            Ok(result) => {
                let container = self.container.clone();
                let path = path.to_owned();
                Ok(Some(Box::pin(result.body.map_err(move |e| {
                    std::io::Error::other(format!(
                        "đọc {container}/{path}: {}",
                        redact(&e.to_string())
                    ))
                }))))
            }
            Err(e) if e.http_status() == Some(StatusCode::NotFound) => Ok(None),
            Err(e) => Err(self.remote(path, e)),
        }
    }

    async fn head(&self, path: &str) -> Result<Option<Meta>> {
        let blob = self.blob(path)?;
        match blob.get_properties(None).await {
            Ok(props) => Ok(Some(self.meta_from(path, &props)?)),
            Err(e) if e.http_status() == Some(StatusCode::NotFound) => Ok(None),
            Err(e) => Err(self.remote(path, e)),
        }
    }

    async fn put_new(&self, path: &str, source: Source, opts: &PutOptions) -> Result<Meta> {
        self.upload(path, source, opts, true).await
    }

    async fn put(&self, path: &str, source: Source, opts: &PutOptions) -> Result<Meta> {
        self.upload(path, source, opts, false).await
    }

    async fn put_replace(
        &self,
        path: &str,
        bytes: Bytes,
        etag: &str,
        opts: &PutOptions,
    ) -> Result<Meta> {
        let blob = self.blob(path)?;
        let mut hasher = Hasher::default();
        hasher.update(&bytes);
        let (sha, _) = hasher.finish(path, opts.sha256.as_deref())?;
        let result = blob
            .upload(
                RequestContent::from(bytes.to_vec()),
                Some(BlockBlobClientUploadOptions {
                    if_match: Some(etag.to_owned().into()),
                    blob_cache_control: opts.cache_control.clone(),
                    metadata: Some(HashMap::from([("sha256".to_owned(), sha.clone())])),
                    ..Default::default()
                }),
            )
            .await;
        match result {
            Ok(_) => {}
            Err(e) if e.http_status() == Some(StatusCode::PreconditionFailed) => {
                return Err(Error::Changed(format!("{}/{path}", self.container)))
            }
            Err(e) if e.http_status() == Some(StatusCode::NotFound) => {
                return Err(Error::NotFound(format!("{}/{path}", self.container)))
            }
            Err(e) => return Err(self.remote(path, e)),
        }
        let mut meta = self
            .head(path)
            .await?
            .ok_or_else(|| Error::NotFound(format!("{}/{path}", self.container)))?;
        meta.sha256 = Some(sha);
        Ok(meta)
    }

    async fn copy_from(
        &self,
        src: &dyn Store,
        src_path: &str,
        dest: &str,
        opts: &PutOptions,
    ) -> Result<Meta> {
        validate_path(src_path)?;
        validate_path(dest)?;
        if let Some(blob_src) = src.as_any().downcast_ref::<BlobStore>() {
            if blob_src.account_url == self.account_url {
                return self.copy_server_side(blob_src, src_path, dest, opts).await;
            }
        }
        copy_streaming(self, src, src_path, dest, opts).await
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>> {
        validate_prefix(prefix)?;
        let client = self.refresh()?;
        let mut pages = client
            .list_blobs(Some(BlobContainerClientListBlobsOptions {
                prefix: (!prefix.is_empty()).then(|| prefix.to_owned()),
                ..Default::default()
            }))
            .map_err(|e| self.remote(prefix, e))?
            .into_pages();
        let mut out = Vec::new();
        while let Some(page) = pages.try_next().await.map_err(|e| self.remote(prefix, e))? {
            let page = page.into_model().map_err(|e| self.remote(prefix, e))?;
            for item in page.blob_items {
                if let Some(name) = item.name {
                    out.push(name);
                }
            }
        }
        out.sort();
        Ok(out)
    }

    async fn delete(&self, path: &str) -> Result<bool> {
        let blob = self.blob(path)?;
        match blob.delete(None).await {
            Ok(_) => Ok(true),
            Err(e) if e.http_status() == Some(StatusCode::NotFound) => Ok(false),
            Err(e) => Err(self.remote(path, e)),
        }
    }

    fn describe(&self) -> String {
        format!(
            "{}/{}",
            self.account_url.as_str().trim_end_matches('/'),
            self.container
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Số ngẫu nhiên đủ để hai lần tải lên cùng blob không dùng chung mã khối.
fn rand_id() -> u64 {
    use std::hash::{BuildHasher, Hasher as _};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default(),
    );
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_container_url() {
        let (account, container) =
            BlobStore::split_container_url("https://acct.blob.core.windows.net/downloads").unwrap();
        assert_eq!(account.as_str(), "https://acct.blob.core.windows.net/");
        assert_eq!(container, "downloads");
        let (account, container) =
            BlobStore::split_container_url("http://127.0.0.1:10000/devstoreaccount1/tuf/").unwrap();
        assert_eq!(account.as_str(), "http://127.0.0.1:10000/devstoreaccount1");
        assert_eq!(container, "tuf");
        assert!(
            BlobStore::split_container_url("https://acct.blob.core.windows.net/d?sig=x").is_err()
        );
    }

    #[test]
    fn reads_expiry() {
        let t = parse_expiry("sv=2022-11-02&se=2026-12-04T10%3A00Z&sp=racwl&sig=abc").unwrap();
        assert_eq!(t.to_string(), "2026-12-04T10:00:00Z");
        let t = parse_expiry("se=2026-12-04T10:00:30Z&sig=abc").unwrap();
        assert_eq!(t.to_string(), "2026-12-04T10:00:30Z");
        assert!(parse_expiry("sig=abc").is_none());
    }

    #[test]
    fn missing_or_expired_sas_is_a_clear_error() {
        let account = Url::parse("https://acct.blob.core.windows.net").unwrap();
        let store = BlobStore::new(
            account.clone(),
            "tuf",
            Sas::File("/khong/co/tuf.sas".into()),
        )
        .unwrap();
        let e = store.blob("timestamp.json").err().expect("phải lỗi");
        assert!(
            e.to_string()
                .contains("SAS của container `tuf` thiếu hoặc hết hạn"),
            "{e}"
        );
        assert!(e.is_transient());
        let store = BlobStore::new(
            account,
            "tuf",
            Sas::Static("se=2020-01-01T00%3A00Z&sp=r&sig=SECRET".into()),
        )
        .unwrap();
        let e = store.blob("timestamp.json").err().expect("phải lỗi");
        assert!(e.to_string().contains("đã hết hạn"), "{e}");
        assert!(!e.to_string().contains("SECRET"), "{e}");
        assert!(BlobStore::new(
            Url::parse("https://a.example").unwrap(),
            "Bad_Name",
            Sas::Static(String::new())
        )
        .is_err());
    }
}
