//! Lớp lưu trữ của V-Eco (thay đổi blob-storage-for-distribution, design B1).
//!
//! Một [`Store`] là một vùng chứa tệp theo đường dẫn tương đối dùng `/`: một thư mục cục bộ
//! ([`FsStore`], dev và test) hoặc một container Azure Blob Storage ([`BlobStore`], máy chủ). Kho
//! TUF và gói Store dùng chung lớp này.
//!
//! - [`Store::put_new`] chỉ ghi khi đường dẫn chưa có, và tệp chỉ hiện ra khi đã ghi đủ: tải lên
//!   bị ngắt không bao giờ để lại một tệp dở.
//! - [`Store::put_replace`] chỉ thay khi ETag còn khớp, nên hai bên cùng ghi thì bên đến sau thất
//!   bại thay vì ghi đè.
//! - Mỗi lần ghi tính SHA-256 của nội dung; [`PutOptions::sha256`] cho trước thì nội dung khác
//!   bị từ chối trước khi tệp hiện ra.
//!
//! `Store` không có khóa: trên máy chủ chỉ bộ xử lý hàng đợi ký ghi kho (design B3).

use std::any::Any;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use futures::{Stream, StreamExt, TryStreamExt};
use sha2::{Digest, Sha256};

#[cfg(feature = "blob")]
mod blob;
mod fs;
mod prefixed;

#[cfg(feature = "blob")]
pub use blob::{BlobStore, Sas};
pub use fs::FsStore;
pub use prefixed::PrefixedStore;

/// Luồng nội dung một tệp.
pub type ByteStream = Pin<Box<dyn Stream<Item = io::Result<Bytes>> + Send>>;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("đường dẫn lưu trữ không hợp lệ: {0:?}")]
    InvalidPath(String),
    #[error("{0} đã tồn tại")]
    AlreadyExists(String),
    #[error("{0} không tồn tại")]
    NotFound(String),
    #[error("{0} đã bị thay đổi bởi một lần ghi khác (ETag không khớp)")]
    Changed(String),
    #[error("SHA-256 của {path} không khớp: cần {expected}, nhận {actual}")]
    Sha256Mismatch {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("{0}")]
    Sas(String),
    #[error("lỗi đọc ghi {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: io::Error,
    },
    /// Lỗi do Blob Storage trả về (thông báo đã bỏ phần `sig=` của SAS).
    #[error("Blob Storage lỗi{} với {path}: {message}", status.map(|s| format!(" {s}")).unwrap_or_default())]
    Remote {
        status: Option<u16>,
        path: String,
        message: String,
    },
}

impl Error {
    /// Lỗi có thể hết khi thử lại (mạng, Blob quá tải, SAS chưa được làm mới).
    pub fn is_transient(&self) -> bool {
        match self {
            Error::Sas(_) => true,
            Error::Io { source, .. } => !matches!(
                source.kind(),
                io::ErrorKind::NotFound
                    | io::ErrorKind::PermissionDenied
                    | io::ErrorKind::InvalidInput
            ),
            Error::Remote { status, .. } => match status {
                None => true,
                Some(s) => *s == 408 || *s == 429 || *s >= 500,
            },
            _ => false,
        }
    }

    pub(crate) fn io(path: &str, source: io::Error) -> Self {
        Error::Io {
            path: path.to_owned(),
            source,
        }
    }
}

/// Thuộc tính của một tệp đã lưu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    pub len: u64,
    /// Dùng cho [`Store::put_replace`].
    pub etag: String,
    /// SHA-256 (hex) ghi kèm tệp. [`FsStore`] không lưu thuộc tính nên chỉ có trong kết quả ghi.
    pub sha256: Option<String>,
    /// `Cache-Control` của blob ([`FsStore`] bỏ qua).
    pub cache_control: Option<String>,
}

/// Tùy chọn khi ghi.
#[derive(Debug, Clone, Default)]
pub struct PutOptions {
    /// `Cache-Control` của blob, ví dụ [`CACHE_IMMUTABLE`].
    pub cache_control: Option<String>,
    /// SHA-256 (hex) mong đợi. Nội dung khác thì ghi thất bại và tệp không hiện ra.
    pub sha256: Option<String>,
}

/// Tệp có số phiên bản và target TUF: không bao giờ đổi nội dung.
pub const CACHE_IMMUTABLE: &str = "public, max-age=31536000, immutable";
/// `timestamp.json`: phải hỏi lại máy chủ mỗi lần.
pub const CACHE_NO_CACHE: &str = "no-cache";

/// Nội dung để ghi.
pub enum Source {
    Bytes(Bytes),
    File(PathBuf),
    Stream(ByteStream),
}

impl From<Vec<u8>> for Source {
    fn from(v: Vec<u8>) -> Self {
        Source::Bytes(Bytes::from(v))
    }
}

impl From<Bytes> for Source {
    fn from(b: Bytes) -> Self {
        Source::Bytes(b)
    }
}

impl From<&'static [u8]> for Source {
    fn from(b: &'static [u8]) -> Self {
        Source::Bytes(Bytes::from_static(b))
    }
}

impl Source {
    /// Đọc nội dung thành luồng.
    pub async fn into_stream(self) -> io::Result<ByteStream> {
        Ok(match self {
            Source::Bytes(b) => Box::pin(futures::stream::once(async move { Ok(b) })),
            Source::File(path) => {
                let file = tokio::fs::File::open(&path).await?;
                Box::pin(file_stream(file))
            }
            Source::Stream(s) => s,
        })
    }
}

/// Bỏ `n` byte đầu của luồng.
pub fn skip_bytes(stream: ByteStream, n: u64) -> ByteStream {
    if n == 0 {
        return stream;
    }
    Box::pin(
        stream
            .scan(n, |left, chunk| {
                let out = chunk.map(|mut bytes| {
                    let drop = usize::try_from(*left)
                        .unwrap_or(usize::MAX)
                        .min(bytes.len());
                    *left -= drop as u64;
                    bytes.split_off(drop)
                });
                futures::future::ready(Some(out))
            })
            .try_filter(|bytes| futures::future::ready(!bytes.is_empty())),
    )
}

/// Chỉ lấy `n` byte đầu của luồng.
pub fn take_bytes(stream: ByteStream, n: u64) -> ByteStream {
    Box::pin(
        stream
            .scan(n, |left, chunk| {
                if *left == 0 {
                    return futures::future::ready(None);
                }
                let out = chunk.map(|mut bytes| {
                    let keep = usize::try_from(*left)
                        .unwrap_or(usize::MAX)
                        .min(bytes.len());
                    *left -= keep as u64;
                    bytes.truncate(keep);
                    bytes
                });
                futures::future::ready(Some(out))
            })
            .try_filter(|bytes| futures::future::ready(!bytes.is_empty())),
    )
}

/// Đọc tệp thành luồng các khối 256 KB.
pub fn file_stream(file: tokio::fs::File) -> impl Stream<Item = io::Result<Bytes>> + Send {
    use tokio::io::AsyncReadExt;
    futures::stream::try_unfold(file, |mut file| async move {
        let mut buf = vec![0u8; 256 * 1024];
        let n = file.read(&mut buf).await?;
        if n == 0 {
            return Ok(None);
        }
        buf.truncate(n);
        Ok(Some((Bytes::from(buf), file)))
    })
}

#[async_trait]
pub trait Store: Send + Sync + fmt::Debug {
    /// Toàn bộ nội dung; `None` nếu không có.
    async fn get(&self, path: &str) -> Result<Option<Bytes>> {
        match self.get_stream(path).await? {
            None => Ok(None),
            Some(stream) => {
                let parts: Vec<Bytes> =
                    stream.try_collect().await.map_err(|e| Error::io(path, e))?;
                Ok(Some(Bytes::from(parts.concat())))
            }
        }
    }

    /// Nội dung dạng luồng; `None` nếu không có.
    async fn get_stream(&self, path: &str) -> Result<Option<ByteStream>>;

    /// Nội dung từ byte `offset` tới hết (để tải tiếp một lần tải bị ngắt); `offset` bằng 0 như
    /// [`Store::get_stream`]. Mặc định đọc từ đầu và bỏ `offset` byte; [`FsStore`] và
    /// `BlobStore` chỉ đọc phần cần.
    async fn get_stream_from(&self, path: &str, offset: u64) -> Result<Option<ByteStream>> {
        Ok(self
            .get_stream(path)
            .await?
            .map(|stream| skip_bytes(stream, offset)))
    }

    /// Thuộc tính; `None` nếu không có.
    async fn head(&self, path: &str) -> Result<Option<Meta>>;

    async fn exists(&self, path: &str) -> Result<bool> {
        Ok(self.head(path).await?.is_some())
    }

    /// Ghi tệp mới; [`Error::AlreadyExists`] nếu đường dẫn đã có. Tệp chỉ hiện ra khi đã ghi đủ.
    async fn put_new(&self, path: &str, source: Source, opts: &PutOptions) -> Result<Meta>;

    /// Ghi tệp, thay tệp đang có (nếu có) không điều kiện. Như [`Store::put_new`], tệp mới chỉ
    /// hiện ra khi đã ghi đủ và đúng SHA-256 mong đợi; ghi lỗi thì tệp cũ còn nguyên. Dùng cho tệp
    /// chưa phát hành được nộp lại (gói của phiên bản nháp), không dùng cho kho TUF.
    async fn put(&self, path: &str, source: Source, opts: &PutOptions) -> Result<Meta>;

    /// Thay tệp đang có ETag `etag`; [`Error::Changed`] nếu tệp đã đổi, [`Error::NotFound`] nếu
    /// không có.
    async fn put_replace(
        &self,
        path: &str,
        bytes: Bytes,
        etag: &str,
        opts: &PutOptions,
    ) -> Result<Meta>;

    /// Chép `src_path` của `src` thành tệp mới `dest` (như [`Store::put_new`]). Cùng loại lưu
    /// trữ thì chép trực tiếp (Copy Blob phía máy chủ), không đi qua máy này.
    async fn copy_from(
        &self,
        src: &dyn Store,
        src_path: &str,
        dest: &str,
        opts: &PutOptions,
    ) -> Result<Meta> {
        copy_streaming(self, src, src_path, dest, opts).await
    }

    /// Các đường dẫn bắt đầu bằng `prefix` (so theo chuỗi, như Blob), đã sắp xếp.
    async fn list(&self, prefix: &str) -> Result<Vec<String>>;

    /// Xóa; `false` nếu không có.
    async fn delete(&self, path: &str) -> Result<bool>;

    /// Mô tả cho nhật ký (không chứa SAS).
    fn describe(&self) -> String;

    fn as_any(&self) -> &dyn Any;
}

/// Chép bằng cách đọc luồng từ `src` rồi ghi vào `dest_store`.
pub async fn copy_streaming<S: Store + ?Sized>(
    dest_store: &S,
    src: &dyn Store,
    src_path: &str,
    dest: &str,
    opts: &PutOptions,
) -> Result<Meta> {
    let stream = src
        .get_stream(src_path)
        .await?
        .ok_or_else(|| Error::NotFound(format!("{}/{src_path}", src.describe())))?;
    dest_store.put_new(dest, Source::Stream(stream), opts).await
}

/// Kiểm đường dẫn: các phần ngăn bởi `/`, mỗi phần chỉ có chữ, số, `.`, `-`, `_`, không rỗng và
/// không bắt đầu bằng `.` (nên không có `..`, tệp ẩn hay đường dẫn tuyệt đối).
pub fn validate_path(path: &str) -> Result<()> {
    let ok = !path.is_empty()
        && path.len() <= 1024
        && path.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        });
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidPath(path.to_owned()))
    }
}

/// Kiểm tiền tố của [`Store::list`]: rỗng, hoặc một đường dẫn hợp lệ, có thể kết thúc bằng `/`.
pub fn validate_prefix(prefix: &str) -> Result<()> {
    if prefix.is_empty() {
        return Ok(());
    }
    validate_path(prefix.strip_suffix('/').unwrap_or(prefix))
        .map_err(|_| Error::InvalidPath(prefix.to_owned()))
}

/// SHA-256 (hex) của một đoạn byte.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Băm dần nội dung khi ghi.
#[derive(Default)]
pub(crate) struct Hasher {
    inner: Sha256,
    len: u64,
}

impl Hasher {
    pub(crate) fn update(&mut self, chunk: &[u8]) {
        self.inner.update(chunk);
        self.len += chunk.len() as u64;
    }

    /// (SHA-256 hex, độ dài); lỗi nếu khác `expected`.
    pub(crate) fn finish(self, path: &str, expected: Option<&str>) -> Result<(String, u64)> {
        let actual = hex::encode(self.inner.finalize());
        if let Some(expected) = expected {
            if !expected.eq_ignore_ascii_case(&actual) {
                return Err(Error::Sha256Mismatch {
                    path: path.to_owned(),
                    expected: expected.to_owned(),
                    actual,
                });
            }
        }
        Ok((actual, self.len))
    }
}

/// Bỏ phần chữ ký (`sig=...`) của SAS khỏi một chuỗi trước khi ghi nhật ký hay báo lỗi.
pub fn redact(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("sig=") {
        out.push_str(&rest[..i + 4]);
        out.push_str("***");
        let tail = &rest[i + 4..];
        let end = tail
            .find(|c: char| c == '&' || c == '"' || c == '\'' || c.is_whitespace())
            .unwrap_or(tail.len());
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// Một cách làm lỗi của [`FaultyStore`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Không làm lỗi.
    None,
    /// `n` lần ghi đầu thành công, mọi lần ghi sau lỗi (dừng giữa một chuỗi ghi).
    AfterWrites(u32),
    /// `n` lần ghi đầu lỗi, sau đó thành công (Blob tạm thời không trả lời).
    FirstWrites(u32),
}

/// Bọc một [`Store`] để làm lỗi khi ghi, cho test (design B9). Lỗi là lỗi tạm thời giống Blob
/// trả 503. Đọc không bao giờ lỗi.
#[derive(Debug)]
pub struct FaultyStore {
    inner: Arc<dyn Store>,
    fault: std::sync::Mutex<Fault>,
    writes: AtomicU32,
    failed: AtomicU32,
}

impl FaultyStore {
    pub fn new(inner: Arc<dyn Store>, fault: Fault) -> Self {
        Self {
            inner,
            fault: std::sync::Mutex::new(fault),
            writes: AtomicU32::new(0),
            failed: AtomicU32::new(0),
        }
    }

    /// Đổi cách làm lỗi và đếm lại từ đầu.
    pub fn set_fault(&self, fault: Fault) {
        *self.fault.lock().unwrap_or_else(|e| e.into_inner()) = fault;
        self.writes.store(0, Ordering::SeqCst);
    }

    /// Số lần ghi đã bị làm lỗi.
    pub fn failed_writes(&self) -> u32 {
        self.failed.load(Ordering::SeqCst)
    }

    pub fn inner(&self) -> &Arc<dyn Store> {
        &self.inner
    }

    fn check_write(&self, path: &str) -> Result<()> {
        let n = self.writes.fetch_add(1, Ordering::SeqCst);
        let fault = *self.fault.lock().unwrap_or_else(|e| e.into_inner());
        let fail = match fault {
            Fault::None => false,
            Fault::AfterWrites(ok) => n >= ok,
            Fault::FirstWrites(bad) => n < bad,
        };
        if fail {
            self.failed.fetch_add(1, Ordering::SeqCst);
            return Err(Error::Remote {
                status: Some(503),
                path: path.to_owned(),
                message: "lỗi giả (FaultyStore)".into(),
            });
        }
        Ok(())
    }
}

#[async_trait]
impl Store for FaultyStore {
    async fn get(&self, path: &str) -> Result<Option<Bytes>> {
        self.inner.get(path).await
    }

    async fn get_stream(&self, path: &str) -> Result<Option<ByteStream>> {
        self.inner.get_stream(path).await
    }

    async fn get_stream_from(&self, path: &str, offset: u64) -> Result<Option<ByteStream>> {
        self.inner.get_stream_from(path, offset).await
    }

    async fn head(&self, path: &str) -> Result<Option<Meta>> {
        self.inner.head(path).await
    }

    async fn put_new(&self, path: &str, source: Source, opts: &PutOptions) -> Result<Meta> {
        self.check_write(path)?;
        self.inner.put_new(path, source, opts).await
    }

    async fn put(&self, path: &str, source: Source, opts: &PutOptions) -> Result<Meta> {
        self.check_write(path)?;
        self.inner.put(path, source, opts).await
    }

    async fn put_replace(
        &self,
        path: &str,
        bytes: Bytes,
        etag: &str,
        opts: &PutOptions,
    ) -> Result<Meta> {
        self.check_write(path)?;
        self.inner.put_replace(path, bytes, etag, opts).await
    }

    async fn copy_from(
        &self,
        src: &dyn Store,
        src_path: &str,
        dest: &str,
        opts: &PutOptions,
    ) -> Result<Meta> {
        self.check_write(dest)?;
        self.inner.copy_from(src, src_path, dest, opts).await
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>> {
        self.inner.list(prefix).await
    }

    async fn delete(&self, path: &str) -> Result<bool> {
        self.check_write(path)?;
        self.inner.delete(path).await
    }

    fn describe(&self) -> String {
        format!("faulty({})", self.inner.describe())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Gom một luồng thành các khúc đúng `size` byte (khúc cuối có thể ngắn hơn).
#[cfg_attr(not(feature = "blob"), allow(dead_code))]
pub(crate) fn rechunk(stream: ByteStream, size: usize) -> ByteStream {
    let state = (stream, bytes::BytesMut::new(), false);
    Box::pin(futures::stream::try_unfold(
        state,
        move |(mut stream, mut buf, mut done)| async move {
            while !done && buf.len() < size {
                match stream.next().await {
                    Some(chunk) => buf.extend_from_slice(&chunk?),
                    None => done = true,
                }
            }
            if buf.is_empty() {
                return Ok(None);
            }
            let take = buf.len().min(size);
            let out = buf.split_to(take).freeze();
            Ok(Some((out, (stream, buf, done))))
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunks(parts: &[&'static [u8]]) -> ByteStream {
        let items: Vec<io::Result<Bytes>> =
            parts.iter().map(|p| Ok(Bytes::from_static(p))).collect();
        Box::pin(futures::stream::iter(items))
    }

    async fn collect(s: ByteStream) -> Vec<u8> {
        let parts: Vec<Bytes> = s.try_collect().await.unwrap();
        parts.concat()
    }

    #[tokio::test]
    async fn skip_and_take_cross_chunk_boundaries() {
        let parts: &[&'static [u8]] = &[b"abc", b"", b"defg", b"hi"];
        let all = b"abcdefghi";
        for n in 0..=all.len() + 2 {
            let start = n.min(all.len());
            assert_eq!(
                collect(skip_bytes(chunks(parts), n as u64)).await,
                &all[start..],
                "skip {n}"
            );
            assert_eq!(
                collect(take_bytes(chunks(parts), n as u64)).await,
                &all[..start],
                "take {n}"
            );
        }
        // Một khoảng giữa: bỏ 2, lấy 5.
        assert_eq!(
            collect(take_bytes(skip_bytes(chunks(parts), 2), 5)).await,
            b"cdefg"
        );
        // Lỗi của luồng vẫn được trả ra.
        let failing: ByteStream = Box::pin(futures::stream::iter(vec![
            Ok(Bytes::from_static(b"ab")),
            Err(io::Error::other("ngắt")),
        ]));
        let got: io::Result<Vec<Bytes>> = skip_bytes(failing, 1).try_collect().await;
        assert!(got.is_err());
    }

    #[test]
    fn paths() {
        for ok in [
            "timestamp.json",
            "metadata/1.root.json",
            "targets/ab12.app-1.0.0-windows-x64.zip",
            "app/1.0.0/windows-x64.zip",
        ] {
            validate_path(ok).unwrap();
        }
        for bad in [
            "", "/abs", "a//b", "a/", "../x", "a/../b", ".hidden", "a/.tmp", "a\\b", "a b", "a?b",
            "ä",
        ] {
            assert!(validate_path(bad).is_err(), "{bad:?}");
        }
        validate_prefix("").unwrap();
        validate_prefix("metadata/").unwrap();
        validate_prefix("metadata/1.").unwrap();
        assert!(validate_prefix("../").is_err());
        assert!(validate_path(&"a".repeat(1025)).is_err());
    }

    #[test]
    fn redacts_signature() {
        let s = "GET https://a.blob.core.windows.net/tuf/x?sv=2022&sig=abc%2Bdef&se=2026 failed";
        let r = redact(s);
        assert!(!r.contains("abc"), "{r}");
        assert!(r.contains("sig=***&se=2026"), "{r}");
        assert_eq!(redact("không có chữ ký"), "không có chữ ký");
        assert_eq!(redact("sig=x"), "sig=***");
    }

    #[tokio::test]
    async fn rechunk_splits_evenly() {
        let parts: Vec<io::Result<Bytes>> = vec![
            Ok(Bytes::from_static(b"abc")),
            Ok(Bytes::from_static(b"defgh")),
            Ok(Bytes::from_static(b"i")),
        ];
        let out: Vec<Bytes> = rechunk(Box::pin(futures::stream::iter(parts)), 4)
            .try_collect()
            .await
            .unwrap();
        assert_eq!(out, vec![&b"abcd"[..], &b"efgh"[..], &b"i"[..]]);
    }
}
