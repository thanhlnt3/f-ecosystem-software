//! [`StoreTransport`]: `tough` đọc kho qua một [`Store`] (thư mục hay Blob) thay vì đường dẫn tệp
//! hay HTTP (thay đổi blob-storage-for-distribution, design B2).

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use async_trait::async_trait;
use bytes::Bytes;
use feco_storage::{ByteStream, Store};
use futures::{Stream, TryStreamExt};
use tough::{Transport, TransportError, TransportErrorKind, TransportStream};
use url::Url;

/// Scheme của URL mà [`StoreTransport`] nhận: `feco-store:///metadata/…`, `feco-store:///targets/…`.
pub const STORE_SCHEME: &str = "feco-store";

/// URL gốc của một thư mục trong kho (`metadata` hay `targets`), có `/` ở cuối.
pub fn store_url(dir: &str) -> Url {
    Url::parse(&format!("{STORE_SCHEME}:///{dir}/")).expect("URL của kho luôn hợp lệ")
}

/// Trả nội dung từ một [`Store`] cho các URL [`STORE_SCHEME`]. Tệp không có thành
/// [`TransportErrorKind::FileNotFound`], để `tough` dừng chuỗi `N.root.json` đúng như với thư mục.
#[derive(Clone, Debug)]
pub struct StoreTransport {
    store: Arc<dyn Store>,
    max_root: Option<u64>,
}

impl StoreTransport {
    pub fn new(store: Arc<dyn Store>) -> Self {
        Self {
            store,
            max_root: None,
        }
    }

    /// Coi như kho chưa có `N.root.json` với `N > max_root`: đọc kho như trước một lần xoay khóa
    /// đã tải root mới lên nhưng chưa xong.
    pub fn up_to_root(mut self, max_root: u64) -> Self {
        self.max_root = Some(max_root);
        self
    }

    fn hidden(&self, path: &str) -> bool {
        let Some(max) = self.max_root else {
            return false;
        };
        path.strip_prefix("metadata/")
            .and_then(|n| n.strip_suffix(".root.json"))
            .and_then(|n| n.parse::<u64>().ok())
            .is_some_and(|v| v > max)
    }
}

#[async_trait]
impl Transport for StoreTransport {
    async fn fetch(&self, url: Url) -> Result<TransportStream, TransportError> {
        if url.scheme() != STORE_SCHEME {
            return Err(TransportError::new(
                TransportErrorKind::UnsupportedUrlScheme,
                url,
            ));
        }
        let path = url.path().trim_start_matches('/');
        if self.hidden(path) {
            return Err(TransportError::new(TransportErrorKind::FileNotFound, url));
        }
        match self.store.get_stream(path).await {
            Ok(Some(stream)) => {
                let url = url.to_string();
                Ok(Box::pin(SyncStream(Mutex::new(stream)).map_err(move |e| {
                    TransportError::new_with_cause(TransportErrorKind::Other, &url, e)
                })))
            }
            Ok(None) => Err(TransportError::new(TransportErrorKind::FileNotFound, url)),
            Err(e) => Err(TransportError::new_with_cause(
                TransportErrorKind::Other,
                url,
                e,
            )),
        }
    }
}

/// `tough` cần luồng `Sync`; luồng của `Store` chỉ `Send`. Luồng chỉ được đọc qua `&mut`, nên
/// `Mutex` không bao giờ phải chờ.
struct SyncStream(Mutex<ByteStream>);

impl Stream for SyncStream {
    type Item = io::Result<Bytes>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let inner = self
            .get_mut()
            .0
            .get_mut()
            .unwrap_or_else(|e| e.into_inner());
        inner.as_mut().poll_next(cx)
    }
}
