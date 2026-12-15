//! Tạm ẩn V-Coin (thay đổi hide-fcoin): công tắc `FECO_FCOIN`, mặc định tắt.
//!
//! Template đánh dấu phần chỉ hiện khi bật bằng `<!--fcoin-->...<!--/fcoin-->` và phần chỉ hiện
//! khi ẩn bằng `<!--nofcoin-->...<!--/nofcoin-->`. [`gate`] chặn đường dẫn của V-Coin bằng 404
//! khi ẩn và lọc các phần đánh dấu trong trang HTML (design D2, D3).

use std::sync::Arc;

use axum::{
    body::{Body, Bytes},
    extract::{Request, State},
    http::{header, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

use crate::AppState;

const ON: (&[u8], &[u8]) = (b"<!--fcoin-->", b"<!--/fcoin-->");
const OFF: (&[u8], &[u8]) = (b"<!--nofcoin-->", b"<!--/nofcoin-->");

/// Đường dẫn chỉ dùng được khi V-Coin bật (design D3).
pub fn blocked(method: &Method, path: &str) -> bool {
    let segs: Vec<&str> = path.trim_end_matches('/').split('/').skip(1).collect();
    match segs.as_slice() {
        ["wallet", ..] => true,
        // Trang quản trị Ví V-Coin cũng ẩn (thay đổi hide-fcoin-admin): bật lại `FECO_FCOIN` để
        // xử lý lệnh rút, lệnh cấp V-Coin còn treo.
        ["admin", "wallet", ..] => true,
        // Giá app tính bằng ₫ (vnd-prices-and-device-licenses): đặt giá không còn là của V-Coin.
        ["store", _, "buy"] | ["projects", _, "fund"] => true,
        ["v1", "wallet", "purchases"] => method == Method::POST,
        _ => false,
    }
}

/// Bỏ các đoạn `open...close` (cả dấu) khỏi `html`, và chỉ bỏ dấu của các đoạn `keep`.
pub fn filter(html: &[u8], enabled: bool) -> Vec<u8> {
    let (drop, keep) = if enabled { (OFF, ON) } else { (ON, OFF) };
    let mut out = Vec::with_capacity(html.len());
    let mut rest = html;
    loop {
        let next_drop = find(rest, drop.0);
        let next_keep = [find(rest, keep.0), find(rest, keep.1)]
            .into_iter()
            .flatten()
            .min();
        match (next_drop, next_keep) {
            (Some(d), k) if k.is_none_or(|k| d < k) => {
                out.extend_from_slice(&rest[..d]);
                let after = &rest[d + drop.0.len()..];
                // Thiếu dấu đóng: bỏ tới hết trang còn hơn để lộ phần cần ẩn.
                rest = match find(after, drop.1) {
                    Some(e) => &after[e + drop.1.len()..],
                    None => &[],
                };
            }
            (_, Some(k)) => {
                out.extend_from_slice(&rest[..k]);
                let marker = if rest[k..].starts_with(keep.0) {
                    keep.0
                } else {
                    keep.1
                };
                rest = &rest[k + marker.len()..];
            }
            _ => {
                out.extend_from_slice(rest);
                return out;
            }
        }
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Middleware: 404 cho đường dẫn của V-Coin khi ẩn; lọc phần đánh dấu trong trang HTML.
pub async fn gate(State(state): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let enabled = state.fcoin_enabled;
    if !enabled && blocked(req.method(), req.uri().path()) {
        if req.uri().path().starts_with("/v1/") {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({
                    "error": "fcoin_hidden",
                    "message": "V-Coin is temporarily hidden on this server.",
                    "message_vi": "V-Coin đang tạm ẩn trên máy chủ này.",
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
            tracing::warn!(error = %e, "không đọc được trang để lọc phần V-Coin");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    if find(&bytes, b"fcoin-->").is_none() {
        return Response::from_parts(parts, Body::from(bytes));
    }
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(Bytes::from(filter(&bytes, enabled))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_fcoin_paths_only() {
        let get = Method::GET;
        let post = Method::POST;
        for p in [
            "/wallet",
            "/wallet/",
            "/wallet/topup",
            "/wallet/withdrawals/3/cancel",
            "/store/so-tay-pro/buy",
            "/projects/7/fund",
            "/admin/wallet",
            "/admin/wallet/rate",
            "/admin/wallet/withdrawals/3/approve",
            "/admin/wallet/grants/3/reject",
        ] {
            assert!(blocked(&post, p), "{p}");
        }
        assert!(blocked(&post, "/v1/wallet/purchases"));
        assert!(!blocked(&get, "/v1/wallet"));
        for p in [
            "/",
            "/store",
            "/store/so-tay-pro",
            "/projects/7",
            "/projects/7/accept",
            "/admin",
            "/admin/projects",
            "/admin/walletx",
            "/developer/apps/so-tay-pro",
            "/developer/apps/so-tay-pro/price",
            "/store/so-tay-pro/pay",
            "/walletx",
            "/payments/zalopay/callback",
        ] {
            assert!(!blocked(&post, p), "{p}");
        }
    }

    #[test]
    fn filters_marked_sections() {
        let html = "<a>A</a><!--fcoin--><a>Ví</a><!--/fcoin--><!--nofcoin--><i>Chưa mở bán</i><!--/nofcoin--><b>B</b>".as_bytes();
        assert_eq!(
            String::from_utf8(filter(html, false)).unwrap(),
            "<a>A</a><i>Chưa mở bán</i><b>B</b>"
        );
        assert_eq!(
            String::from_utf8(filter(html, true)).unwrap(),
            "<a>A</a><a>Ví</a><b>B</b>"
        );
    }

    #[test]
    fn unterminated_section_hides_the_rest() {
        let html = "<p>ok</p><!--fcoin--><a>Ví</a>".as_bytes();
        assert_eq!(String::from_utf8(filter(html, false)).unwrap(), "<p>ok</p>");
    }

    #[test]
    fn several_sections() {
        let html = b"1<!--fcoin-->x<!--/fcoin-->2<!--fcoin-->y<!--/fcoin-->3";
        assert_eq!(String::from_utf8(filter(html, false)).unwrap(), "123");
        assert_eq!(String::from_utf8(filter(html, true)).unwrap(), "1x2y3");
    }
}
