//! `GET`/`HEAD /tuf/*`: kho TUF cho VietLauncher, đọc từ `Store` của máy chủ (thay đổi
//! blob-storage-for-distribution, design B4).
//!
//! Chỉ phục vụ `/tuf/metadata/<tên>` và `/tuf/targets/<tên>` với tên hợp lệ như
//! [`feco_tuf::repo::validate_target_name`]; đường dẫn khác trả 404, không liệt kê thư mục. Nội
//! dung target được truyền luồng (không giữ cả gói trong bộ nhớ, không ghi ra đĩa). Lỗi `Store`
//! trả 503 và chỉ ghi nhật ký (thông báo của `feco-storage` không chứa SAS). Không cần đăng nhập;
//! route không có giới hạn thời gian nhưng vẫn qua giới hạn tần suất theo IP của
//! [`crate::security::layer`].

use std::sync::Arc;

use axum::{
    body::Body,
    extract::{Path, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
};
use feco_storage::{Meta, Store, CACHE_IMMUTABLE, CACHE_NO_CACHE};
use futures_util::TryStreamExt;

use crate::AppState;

/// Đường dẫn trong kho (`metadata/<tên>` hay `targets/<tên>`), hoặc `None` nếu không phục vụ.
fn repo_path(path: &str) -> Option<String> {
    let (dir, name) = path.split_once('/')?;
    if !matches!(dir, "metadata" | "targets") {
        return None;
    }
    feco_tuf::repo::validate_target_name(name).ok()?;
    Some(format!("{dir}/{name}"))
}

/// `Cache-Control` khi `Store` không lưu (thư mục trên đĩa): tệp có số phiên bản và target không
/// bao giờ đổi; `timestamp.json` (và tệp không số) phải hỏi lại.
fn default_cache_control(path: &str) -> &'static str {
    let versioned = path.starts_with("targets/")
        || path
            .strip_prefix("metadata/")
            .and_then(|n| n.split_once('.'))
            .is_some_and(|(v, _)| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()));
    if versioned {
        CACHE_IMMUTABLE
    } else {
        CACHE_NO_CACHE
    }
}

/// Tên gốc của một target (`targets/{sha256}.{tên}` → `{tên}`) để trình duyệt lưu tệp; `None` với
/// metadata hay đường dẫn không có tiền tố SHA-256.
fn download_name(path: &str) -> Option<&str> {
    let (hash, name) = path.strip_prefix("targets/")?.split_once('.')?;
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) && !name.is_empty())
        .then_some(name)
}

fn quoted_etag(etag: &str) -> String {
    if etag.starts_with('"') || etag.starts_with("W/\"") {
        etag.to_owned()
    } else {
        format!("\"{etag}\"")
    }
}

/// `If-None-Match` khớp ETag hiện tại (so yếu, như RFC 9110).
fn not_modified(headers: &HeaderMap, etag: &str) -> bool {
    let bare = |t: &str| t.trim().trim_start_matches("W/").to_owned();
    let current = bare(etag);
    headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|t| t.trim() == "*" || bare(t) == current)
}

fn unavailable(path: &str, store: &dyn Store, e: &feco_storage::Error) -> Response {
    tracing::error!(path, store = %store.describe(), error = %e, "không đọc được kho phân phối");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        [(header::RETRY_AFTER, "30")],
        "Kho phân phối tạm thời không đọc được. / Distribution repository temporarily unavailable.",
    )
        .into_response()
}

fn headers_for(path: &str, meta: &Meta, len: u64) -> Vec<(header::HeaderName, HeaderValue)> {
    let mut h = vec![(header::CONTENT_LENGTH, HeaderValue::from(len))];
    let content_type = if path.ends_with(".json") {
        "application/json"
    } else {
        "application/octet-stream"
    };
    h.push((header::CONTENT_TYPE, HeaderValue::from_static(content_type)));
    if let Some(name) = download_name(path) {
        // Trình duyệt lưu tệp bằng tên target, không kèm mã băm của đường dẫn. Tên đã qua
        // `validate_target_name` (chỉ chữ, số, `.`, `-`, `_`) nên đặt thẳng trong ngoặc kép.
        if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
            h.push((header::CONTENT_DISPOSITION, v));
        }
    }
    if let Ok(v) = HeaderValue::from_str(&quoted_etag(&meta.etag)) {
        h.push((header::ETAG, v));
    }
    let cache = meta
        .cache_control
        .as_deref()
        .unwrap_or_else(|| default_cache_control(path));
    if let Ok(v) = HeaderValue::from_str(cache) {
        h.push((header::CACHE_CONTROL, v));
    }
    h
}

fn with_headers(
    status: StatusCode,
    headers: Vec<(header::HeaderName, HeaderValue)>,
    body: Body,
) -> Response {
    let mut res = Response::new(body);
    *res.status_mut() = status;
    for (k, v) in headers {
        res.headers_mut().insert(k, v);
    }
    res
}

pub async fn serve(
    State(state): State<Arc<AppState>>,
    Path(path): Path<String>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    let (Some(path), Some(store)) = (repo_path(&path), crate::storage::tuf_store(&state)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let meta = match store.head(&path).await {
        Ok(Some(meta)) => meta,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => return unavailable(&path, store.as_ref(), &e),
    };
    if not_modified(&headers, &quoted_etag(&meta.etag)) {
        let mut h = headers_for(&path, &meta, 0);
        h.retain(|(k, _)| *k == header::ETAG || *k == header::CACHE_CONTROL);
        return with_headers(StatusCode::NOT_MODIFIED, h, Body::empty());
    }
    if method == Method::HEAD {
        return with_headers(
            StatusCode::OK,
            headers_for(&path, &meta, meta.len),
            Body::empty(),
        );
    }
    if path.starts_with("metadata/") {
        // Metadata nhỏ: đọc trọn để độ dài khớp nội dung kể cả khi `timestamp.json` vừa được ký
        // lại giữa `head` và lúc đọc.
        return match store.get(&path).await {
            Ok(Some(bytes)) => with_headers(
                StatusCode::OK,
                headers_for(&path, &meta, bytes.len() as u64),
                Body::from(bytes),
            ),
            Ok(None) => StatusCode::NOT_FOUND.into_response(),
            Err(e) => unavailable(&path, store.as_ref(), &e),
        };
    }
    // Target không bao giờ đổi nội dung: truyền luồng với độ dài từ `head`.
    match store.get_stream(&path).await {
        Ok(Some(stream)) => {
            let log_path = path.clone();
            let stream = stream.inspect_err(move |e| {
                tracing::error!(path = %log_path, error = %e, "ngắt khi truyền target");
            });
            with_headers(
                StatusCode::OK,
                headers_for(&path, &meta, meta.len),
                Body::from_stream(stream),
            )
        }
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => unavailable(&path, store.as_ref(), &e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_repo_files_are_served() {
        assert_eq!(
            repo_path("metadata/timestamp.json").as_deref(),
            Some("metadata/timestamp.json")
        );
        assert!(repo_path("targets/ab12.f-builder-1.0.0-windows-x64.zip").is_some());
        for bad in [
            "",
            "metadata",
            "metadata/",
            "metadata/../keys/root.pk8",
            "metadata/a/b.json",
            "metadata/.feco-tuf.lock",
            ".feco-tuf.lock",
            "keys/root.pk8",
            "targets/a%2Fb",
        ] {
            assert_eq!(repo_path(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn targets_download_under_their_own_name() {
        let sha = "4943b3d4d13e1a172ed3d52d87fc673a98def49691d879ff3bcf072805c065a6";
        assert_eq!(
            download_name(&format!(
                "targets/{sha}.VietLauncher-1.26.0-windows-x64.zip"
            )),
            Some("VietLauncher-1.26.0-windows-x64.zip")
        );
        for none in [
            "metadata/timestamp.json".to_owned(),
            "metadata/3.targets.json".to_owned(),
            "targets/abc.zip".to_owned(),
            format!("targets/{sha}."),
            format!("targets/{}.x.zip", &sha[1..]),
        ] {
            assert_eq!(download_name(&none), None, "{none}");
        }
    }

    #[test]
    fn cache_control_by_name() {
        assert_eq!(
            default_cache_control("metadata/timestamp.json"),
            CACHE_NO_CACHE
        );
        assert_eq!(default_cache_control("metadata/root.json"), CACHE_NO_CACHE);
        assert_eq!(
            default_cache_control("metadata/12.snapshot.json"),
            CACHE_IMMUTABLE
        );
        assert_eq!(default_cache_control("targets/ab.x.zip"), CACHE_IMMUTABLE);
    }

    #[test]
    fn if_none_match() {
        let mut h = HeaderMap::new();
        assert!(!not_modified(&h, "\"abc\""));
        h.insert(
            header::IF_NONE_MATCH,
            HeaderValue::from_static("\"x\", W/\"abc\""),
        );
        assert!(not_modified(&h, "\"abc\""));
        assert!(!not_modified(&h, "\"abd\""));
        assert_eq!(quoted_etag("0x8D1"), "\"0x8D1\"");
    }
}
