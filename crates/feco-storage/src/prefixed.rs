//! [`PrefixedStore`]: một thư mục con của một [`Store`] khác, dùng như một `Store` riêng.

use std::any::Any;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;

use crate::{
    validate_path, validate_prefix, ByteStream, Error, Meta, PutOptions, Result, Source, Store,
};

/// Mọi đường dẫn `p` thành `<prefix>/p` trong store bên trong. Test dùng để mỗi kho TUF có một
/// vùng riêng trong cùng một container Azurite.
#[derive(Debug, Clone)]
pub struct PrefixedStore {
    inner: Arc<dyn Store>,
    prefix: String,
}

impl PrefixedStore {
    /// `prefix` là một đường dẫn hợp lệ, không có `/` ở cuối, ví dụ `run-1/repo`.
    pub fn new(inner: Arc<dyn Store>, prefix: impl Into<String>) -> Result<Self> {
        let prefix = prefix.into();
        validate_path(&prefix)?;
        Ok(Self { inner, prefix })
    }

    pub fn inner(&self) -> &Arc<dyn Store> {
        &self.inner
    }

    fn full(&self, path: &str) -> Result<String> {
        validate_path(path)?;
        Ok(format!("{}/{path}", self.prefix))
    }

    /// Bỏ tiền tố khỏi đường dẫn trong lỗi, để lỗi nói đúng đường dẫn người gọi đã dùng.
    fn local_err(&self, e: Error) -> Error {
        let strip = |p: String| {
            p.strip_prefix(&format!("{}/", self.prefix))
                .map(str::to_owned)
                .unwrap_or(p)
        };
        match e {
            Error::AlreadyExists(p) => Error::AlreadyExists(strip(p)),
            Error::NotFound(p) => Error::NotFound(strip(p)),
            Error::Changed(p) => Error::Changed(strip(p)),
            other => other,
        }
    }
}

#[async_trait]
impl Store for PrefixedStore {
    async fn get(&self, path: &str) -> Result<Option<Bytes>> {
        self.inner.get(&self.full(path)?).await
    }

    async fn get_stream(&self, path: &str) -> Result<Option<ByteStream>> {
        self.inner.get_stream(&self.full(path)?).await
    }

    async fn get_stream_from(&self, path: &str, offset: u64) -> Result<Option<ByteStream>> {
        self.inner.get_stream_from(&self.full(path)?, offset).await
    }

    async fn head(&self, path: &str) -> Result<Option<Meta>> {
        self.inner.head(&self.full(path)?).await
    }

    async fn put_new(&self, path: &str, source: Source, opts: &PutOptions) -> Result<Meta> {
        let full = self.full(path)?;
        self.inner
            .put_new(&full, source, opts)
            .await
            .map_err(|e| self.local_err(e))
    }

    async fn put(&self, path: &str, source: Source, opts: &PutOptions) -> Result<Meta> {
        let full = self.full(path)?;
        self.inner
            .put(&full, source, opts)
            .await
            .map_err(|e| self.local_err(e))
    }

    async fn put_replace(
        &self,
        path: &str,
        bytes: Bytes,
        etag: &str,
        opts: &PutOptions,
    ) -> Result<Meta> {
        let full = self.full(path)?;
        self.inner
            .put_replace(&full, bytes, etag, opts)
            .await
            .map_err(|e| self.local_err(e))
    }

    async fn copy_from(
        &self,
        src: &dyn Store,
        src_path: &str,
        dest: &str,
        opts: &PutOptions,
    ) -> Result<Meta> {
        let dest = self.full(dest)?;
        // Nguồn cũng là một vùng con: chép trong store bên trong để giữ cách chép trực tiếp.
        let result = match src.as_any().downcast_ref::<PrefixedStore>() {
            Some(p) => {
                let src_path = p.full(src_path)?;
                self.inner
                    .copy_from(p.inner.as_ref(), &src_path, &dest, opts)
                    .await
            }
            None => self.inner.copy_from(src, src_path, &dest, opts).await,
        };
        result.map_err(|e| self.local_err(e))
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>> {
        validate_prefix(prefix)?;
        let own = format!("{}/", self.prefix);
        Ok(self
            .inner
            .list(&format!("{own}{prefix}"))
            .await?
            .into_iter()
            .filter_map(|p| p.strip_prefix(&own).map(str::to_owned))
            .collect())
    }

    async fn delete(&self, path: &str) -> Result<bool> {
        self.inner.delete(&self.full(path)?).await
    }

    fn describe(&self) -> String {
        format!("{}/{}", self.inner.describe(), self.prefix)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
