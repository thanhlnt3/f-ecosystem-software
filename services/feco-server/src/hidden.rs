//! Tạm ẩn Local AI và app trong danh sách ẩn (thay đổi hide-local-ai-and-binhai): công tắc
//! `FECO_LOCAL_AI` (mặc định tắt) và `FECO_HIDDEN_APPS` (mặc định `binhai-office,mentor`; Mentor từ thay đổi hide-mentor).
//!
//! [`gate`] trả 404 cho trang và API chi tiết của app bị ẩn, cho `/account/ai` khi Local AI ẩn, và
//! bỏ phần `<!--localai-->...<!--/localai-->` khỏi trang HTML khi Local AI ẩn (design H2). Danh
//! sách app do từng handler lọc bằng [`crate::AppState::app_hidden`].

use std::sync::Arc;

use axum::{
    body::{Body, Bytes},
    extract::{Request, State},
    http::{header, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

use crate::AppState;

/// Gói của Local AI: runtime và các mô hình thêm (thay đổi local-ai-model-choice).
pub const LOCAL_AI_APPS: &[&str] = &["veco-local-ai", "veco-local-ai-*"];

const MARK: (&[u8], &[u8]) = (b"<!--localai-->", b"<!--/localai-->");

/// Mã app `app` khớp mẫu `pattern` (`*` ở cuối là tiền tố).
pub fn matches(pattern: &str, app: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => app.starts_with(prefix),
        None => app == pattern,
    }
}

/// Mã app của đường dẫn trang hoặc API chi tiết trong Cửa hàng, nếu có.
fn app_of(path: &str) -> Option<&str> {
    let segs: Vec<&str> = path.trim_end_matches('/').split('/').skip(1).collect();
    match segs.as_slice() {
        ["store", id, ..] | ["v1", "catalog", id, ..] => Some(id),
        _ => None,
    }
}

/// Mã của `/v1/catalog/...` không phải app (`installs`, `private`...).
const CATALOG_ROUTES: &[&str] = &["installs", "private"];

/// Đường dẫn bị chặn khi ẩn (design H2).
pub fn blocked(state: &AppState, path: &str) -> bool {
    if !state.local_ai_enabled && path.trim_end_matches('/') == "/account/ai" {
        return true;
    }
    match app_of(path) {
        Some(id) if !CATALOG_ROUTES.contains(&id) => state.app_hidden(id),
        _ => false,
    }
}

/// Bỏ các đoạn `<!--localai-->...<!--/localai-->` (cả dấu) khi ẩn; khi hiện chỉ bỏ dấu.
pub fn filter(html: &[u8], shown: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = find(rest, MARK.0) {
        out.extend_from_slice(&rest[..start]);
        let after = &rest[start + MARK.0.len()..];
        match find(after, MARK.1) {
            Some(end) => {
                if shown {
                    out.extend_from_slice(&after[..end]);
                }
                rest = &after[end + MARK.1.len()..];
            }
            // Thiếu dấu đóng: bỏ tới hết trang còn hơn để lộ phần cần ẩn.
            None if !shown => return out,
            None => rest = after,
        }
    }
    out.extend_from_slice(rest);
    out
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Middleware: 404 cho app bị ẩn và `/account/ai` khi Local AI ẩn; lọc phần Local AI trong HTML.
pub async fn gate(State(state): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if blocked(&state, path) {
        if path.starts_with("/v1/") {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({
                    "error": "app_hidden",
                    "message": "This app is temporarily hidden on this server.",
                    "message_vi": "App này đang tạm ẩn trên máy chủ này.",
                    "request_id": uuid::Uuid::new_v4().to_string(),
                })),
            )
                .into_response();
        }
        return StatusCode::NOT_FOUND.into_response();
    }
    let res = next.run(req).await;
    let is_html = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    if !is_html {
        return res;
    }
    let (mut parts, body) = res.into_parts();
    let bytes = match axum::body::to_bytes(body, 16 * 1024 * 1024).await {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!(error = %e, "không đọc được trang để lọc phần Local AI");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    if find(&bytes, MARK.0).is_none() {
        return Response::from_parts(parts, Body::from(bytes));
    }
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(
        parts,
        Body::from(Bytes::from(filter(&bytes, state.local_ai_enabled))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_exact_ids_and_prefixes() {
        assert!(matches("binhai-office", "binhai-office"));
        assert!(!matches("binhai-office", "binhai-office-2"));
        assert!(matches("veco-local-ai-*", "veco-local-ai-qwen3.5-4b"));
        assert!(!matches("veco-local-ai-*", "veco-local-ai"));
        assert!(matches("veco-local-ai", "veco-local-ai"));
    }

    #[test]
    fn app_paths_are_found() {
        assert_eq!(app_of("/store/binhai-office"), Some("binhai-office"));
        assert_eq!(
            app_of("/store/binhai-office/icon.png"),
            Some("binhai-office")
        );
        assert_eq!(
            app_of("/v1/catalog/veco-local-ai/update"),
            Some("veco-local-ai")
        );
        assert_eq!(app_of("/store"), None);
        assert_eq!(app_of("/v1/catalog"), None);
        assert_eq!(app_of("/library"), None);
    }

    #[test]
    fn local_ai_parts_are_dropped_only_when_hidden() {
        let html = b"<a>x</a><!--localai--><li>AI</li><!--/localai--><b>y</b>";
        assert_eq!(filter(html, false), b"<a>x</a><b>y</b>".to_vec());
        assert_eq!(filter(html, true), b"<a>x</a><li>AI</li><b>y</b>".to_vec());
        // Thiếu dấu đóng khi ẩn: bỏ tới hết trang.
        assert_eq!(filter(b"a<!--localai-->b", false), b"a".to_vec());
        assert_eq!(filter(b"no marks", false), b"no marks".to_vec());
    }
}
