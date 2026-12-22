//! [`FsStore`]: một thư mục cục bộ (máy dev, test, và máy chủ khi `FECO_STORAGE=fs`).

use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use bytes::Bytes;
use futures::StreamExt;
use tokio::io::AsyncWriteExt;

use crate::{
    copy_streaming, file_stream, validate_path, validate_prefix, ByteStream, Error, Hasher, Meta,
    PutOptions, Result, Source, Store,
};

/// Tệp nhỏ hơn mức này có ETag là SHA-256 của nội dung; tệp lớn hơn dùng độ dài và thời điểm
/// sửa (chỉ `timestamp.json`, vài KB, được thay bằng [`Store::put_replace`]).
const HASHED_ETAG_MAX: u64 = 1024 * 1024;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Thư mục cục bộ. Ghi qua tệp tạm (ẩn, cùng thư mục) rồi đổi tên, nên tệp chỉ hiện ra khi đã ghi
/// đủ. Không lưu `Cache-Control` hay metadata.
#[derive(Debug, Clone)]
pub struct FsStore {
    root: PathBuf,
}

impl FsStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Đường dẫn trên đĩa của `path` (đã kiểm).
    pub fn file_path(&self, path: &str) -> Result<PathBuf> {
        validate_path(path)?;
        let mut out = self.root.clone();
        out.extend(path.split('/'));
        Ok(out)
    }

    async fn temp_for(&self, path: &str, file: &Path) -> Result<PathBuf> {
        let dir = file.parent().unwrap_or(&self.root);
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(|e| Error::io(path, e))?;
        let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        Ok(dir.join(format!(".tmp-{}-{n}", std::process::id())))
    }

    /// Ghi `source` vào tệp tạm, trả (tệp tạm, SHA-256, độ dài). Lỗi thì xóa tệp tạm.
    async fn write_temp(
        &self,
        path: &str,
        file: &Path,
        source: Source,
        opts: &PutOptions,
    ) -> Result<(PathBuf, String, u64)> {
        let temp = self.temp_for(path, file).await?;
        let result = async {
            let mut stream = source.into_stream().await.map_err(|e| Error::io(path, e))?;
            let mut out = tokio::fs::File::create(&temp)
                .await
                .map_err(|e| Error::io(path, e))?;
            let mut hasher = Hasher::default();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|e| Error::io(path, e))?;
                hasher.update(&chunk);
                out.write_all(&chunk)
                    .await
                    .map_err(|e| Error::io(path, e))?;
            }
            out.sync_all().await.map_err(|e| Error::io(path, e))?;
            hasher.finish(path, opts.sha256.as_deref())
        }
        .await;
        match result {
            Ok((sha, len)) => Ok((temp, sha, len)),
            Err(e) => {
                let _ = tokio::fs::remove_file(&temp).await;
                Err(e)
            }
        }
    }

    async fn meta_of(&self, path: &str, file: &Path) -> Result<Option<Meta>> {
        let md = match tokio::fs::metadata(file).await {
            Ok(md) if md.is_file() => md,
            Ok(_) => return Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::io(path, e)),
        };
        let etag = if md.len() <= HASHED_ETAG_MAX {
            match tokio::fs::read(file).await {
                Ok(bytes) => format!("h-{}", crate::sha256_hex(&bytes)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(Error::io(path, e)),
            }
        } else {
            let modified = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or_default();
            format!("m-{}-{modified}", md.len())
        };
        Ok(Some(Meta {
            len: md.len(),
            etag,
            sha256: None,
            cache_control: None,
        }))
    }

    /// Đặt `temp` thành `file` chỉ khi `file` chưa có: liên kết cứng thất bại nếu tệp đích đã
    /// có, nên không ghi đè kể cả khi hai bên cùng ghi.
    async fn publish_new(&self, path: &str, temp: &Path, file: &Path) -> Result<()> {
        let linked = tokio::fs::hard_link(temp, file).await;
        let _ = tokio::fs::remove_file(temp).await;
        match linked {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                Err(Error::AlreadyExists(path.to_owned()))
            }
            Err(e) => Err(Error::io(path, e)),
        }
    }
}

#[async_trait]
impl Store for FsStore {
    async fn get(&self, path: &str) -> Result<Option<Bytes>> {
        let file = self.file_path(path)?;
        match tokio::fs::read(&file).await {
            Ok(bytes) => Ok(Some(Bytes::from(bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) if file.is_dir() => Ok(None),
            Err(e) => Err(Error::io(path, e)),
        }
    }

    async fn get_stream(&self, path: &str) -> Result<Option<ByteStream>> {
        let file = self.file_path(path)?;
        match tokio::fs::File::open(&file).await {
            Ok(f) if !file.is_dir() => Ok(Some(Box::pin(file_stream(f)))),
            Ok(_) => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::io(path, e)),
        }
    }

    async fn get_stream_from(&self, path: &str, offset: u64) -> Result<Option<ByteStream>> {
        use tokio::io::AsyncSeekExt;
        let file = self.file_path(path)?;
        match tokio::fs::File::open(&file).await {
            Ok(mut f) if !file.is_dir() => {
                f.seek(std::io::SeekFrom::Start(offset))
                    .await
                    .map_err(|e| Error::io(path, e))?;
                Ok(Some(Box::pin(file_stream(f))))
            }
            Ok(_) => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::io(path, e)),
        }
    }

    async fn head(&self, path: &str) -> Result<Option<Meta>> {
        let file = self.file_path(path)?;
        self.meta_of(path, &file).await
    }

    async fn put_new(&self, path: &str, source: Source, opts: &PutOptions) -> Result<Meta> {
        let file = self.file_path(path)?;
        if tokio::fs::try_exists(&file).await.unwrap_or(false) {
            return Err(Error::AlreadyExists(path.to_owned()));
        }
        let (temp, sha, _) = self.write_temp(path, &file, source, opts).await?;
        self.publish_new(path, &temp, &file).await?;
        let mut meta = self
            .meta_of(path, &file)
            .await?
            .ok_or_else(|| Error::NotFound(path.to_owned()))?;
        meta.sha256 = Some(sha);
        Ok(meta)
    }

    async fn put(&self, path: &str, source: Source, opts: &PutOptions) -> Result<Meta> {
        let file = self.file_path(path)?;
        let (temp, sha, _) = self.write_temp(path, &file, source, opts).await?;
        if let Err(e) = tokio::fs::rename(&temp, &file).await {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(Error::io(path, e));
        }
        let mut meta = self
            .meta_of(path, &file)
            .await?
            .ok_or_else(|| Error::NotFound(path.to_owned()))?;
        meta.sha256 = Some(sha);
        Ok(meta)
    }

    async fn put_replace(
        &self,
        path: &str,
        bytes: Bytes,
        etag: &str,
        opts: &PutOptions,
    ) -> Result<Meta> {
        let file = self.file_path(path)?;
        let current = self
            .meta_of(path, &file)
            .await?
            .ok_or_else(|| Error::NotFound(path.to_owned()))?;
        if current.etag != etag {
            return Err(Error::Changed(path.to_owned()));
        }
        let (temp, sha, _) = self
            .write_temp(path, &file, Source::Bytes(bytes), opts)
            .await?;
        if let Err(e) = tokio::fs::rename(&temp, &file).await {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(Error::io(path, e));
        }
        let mut meta = self
            .meta_of(path, &file)
            .await?
            .ok_or_else(|| Error::NotFound(path.to_owned()))?;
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
        // Cùng là thư mục: đọc tệp nguồn thẳng từ đĩa (vẫn băm để kiểm SHA-256).
        if let Some(fs) = src.as_any().downcast_ref::<FsStore>() {
            let from = fs.file_path(src_path)?;
            if !tokio::fs::try_exists(&from).await.unwrap_or(false) {
                return Err(Error::NotFound(format!("{}/{src_path}", fs.describe())));
            }
            return self.put_new(dest, Source::File(from), opts).await;
        }
        copy_streaming(self, src, src_path, dest, opts).await
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>> {
        validate_prefix(prefix)?;
        let mut out = Vec::new();
        let mut dirs = vec![(self.root.clone(), String::new())];
        while let Some((dir, rel)) = dirs.pop() {
            let mut entries = match tokio::fs::read_dir(&dir).await {
                Ok(e) => e,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(Error::io(prefix, e)),
            };
            while let Some(entry) = entries
                .next_entry()
                .await
                .map_err(|e| Error::io(prefix, e))?
            {
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                let path = if rel.is_empty() {
                    name.clone()
                } else {
                    format!("{rel}/{name}")
                };
                // Tệp tạm, tệp khóa và mọi tên không hợp lệ không phải là tệp của kho.
                if validate_path(&path).is_err() {
                    continue;
                }
                let kind = entry.file_type().await.map_err(|e| Error::io(&path, e))?;
                if kind.is_dir() {
                    // Chỉ đi vào thư mục có thể chứa tệp khớp tiền tố.
                    let dir_prefix = format!("{path}/");
                    if dir_prefix.starts_with(prefix) || prefix.starts_with(&dir_prefix) {
                        dirs.push((entry.path(), path));
                    }
                } else if kind.is_file() && path.starts_with(prefix) {
                    out.push(path);
                }
            }
        }
        out.sort();
        Ok(out)
    }

    async fn delete(&self, path: &str) -> Result<bool> {
        let file = self.file_path(path)?;
        match tokio::fs::remove_file(&file).await {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(Error::io(path, e)),
        }
    }

    fn describe(&self) -> String {
        self.root.display().to_string()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
