//! Giấy phép cài theo máy (thay đổi vnd-prices-and-device-licenses, design D4, D5).
//!
//! VietLauncher xin giấy phép trước khi tải gói. Giấy phép gắn người dùng, app và mã máy (băm
//! SHA-256 của mã máy do hệ điều hành cấp, 32 ký tự hex), được ký Ed25519 bằng khóa dẫn xuất từ
//! `FECO_DATA_KEY`. Máy chủ chỉ cấp mã khởi chạy cho app desktop trong danh mục khi máy gửi yêu
//! cầu có giấy phép còn hiệu lực.

use std::sync::Arc;

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use base64::Engine;
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde::Deserialize;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    api::api_error,
    audit::{self, Actor},
    AppState,
};

const KEY_LABEL: &str = "feco-install-license-v1";
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// Mã máy hợp lệ: 32 ký tự hex thường.
pub fn valid_device(d: &str) -> bool {
    d.len() == 32
        && d.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn keypair(state: &AppState) -> Ed25519KeyPair {
    let seed = state.data_key.derive(KEY_LABEL);
    Ed25519KeyPair::from_seed_unchecked(&seed).expect("hạt giống Ed25519 32 byte")
}

/// Khóa công khai (base64url) để VietLauncher kiểm tra chữ ký.
pub fn public_key(state: &AppState) -> String {
    B64.encode(keypair(state).public_key().as_ref())
}

/// Giấy phép đã ký: `payload` là JSON (base64url), `signature` là chữ ký Ed25519 trên bản
/// giải mã của `payload`.
pub fn sign(
    state: &AppState,
    subject: Uuid,
    app: &str,
    device: &str,
    at: OffsetDateTime,
) -> (String, String) {
    let payload = json!({
        "v": 1,
        "sub": subject.to_string(),
        "app": app,
        "device": device,
        "issued_at": at.unix_timestamp(),
    })
    .to_string();
    let sig = keypair(state).sign(payload.as_bytes());
    (B64.encode(payload.as_bytes()), B64.encode(sig.as_ref()))
}

/// Kiểm tra chữ ký (dùng trong test và để đối chiếu với VietLauncher).
pub fn verify(public_key: &str, payload: &str, signature: &str) -> Option<serde_json::Value> {
    let key = B64.decode(public_key).ok()?;
    let body = B64.decode(payload).ok()?;
    let sig = B64.decode(signature).ok()?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(&body, &sig)
        .ok()?;
    serde_json::from_slice(&body).ok()
}

#[derive(Debug, Deserialize)]
pub struct IssueRequest {
    pub app_id: String,
    pub device: String,
    #[serde(default)]
    pub device_name: String,
}

fn unavailable(e: impl std::fmt::Display) -> Response {
    tracing::error!(error = %e, "không đọc được giấy phép cài");
    api_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "unavailable",
        "The service is temporarily unavailable.",
        "Dịch vụ đang tạm gián đoạn.",
    )
}

fn bad_device() -> Response {
    api_error(
        StatusCode::BAD_REQUEST,
        "invalid_request",
        "device must be 32 lowercase hex characters.",
        "device phải là 32 ký tự hex thường.",
    )
}

/// POST /v1/licenses (chỉ token của VietLauncher): cấp giấy phép cài app cho máy này.
pub async fn api_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<IssueRequest>,
) -> Response {
    let subject = match crate::launch::launcher_subject(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    if !valid_device(&req.device) {
        return bad_device();
    }
    let row: Result<Option<(i64, i64, Option<Uuid>)>, _> = sqlx::query_as(
        "SELECT price_vnd, price_coin, owner_subject FROM catalog_apps
         WHERE id = $1 AND status = 'listed' AND (private_to IS NULL OR private_to = $2)",
    )
    .bind(&req.app_id)
    .bind(subject)
    .fetch_optional(&state.db)
    .await;
    let (price_vnd, price_coin, owner) = match row {
        Ok(Some(r)) => r,
        Ok(None) => {
            return api_error(
                StatusCode::NOT_FOUND,
                "not_found",
                "No app with this id is listed.",
                "Không có app này trong danh mục.",
            )
        }
        Err(e) => return unavailable(e),
    };
    if (price_vnd > 0 || price_coin > 0) && owner != Some(subject) {
        match crate::apps_buy::owns(&state, subject, &req.app_id).await {
            Ok(true) => {}
            Ok(false) => {
                return api_error(
                    StatusCode::PAYMENT_REQUIRED,
                    "purchase_required",
                    "Buy this app in V-Store before installing it.",
                    "Hãy mua app này trong V-Store trước khi cài.",
                )
            }
            Err(e) => return unavailable(e),
        }
    }
    let name: String = req.device_name.trim().chars().take(100).collect();
    let now = OffsetDateTime::now_utc();
    let res = sqlx::query(
        "INSERT INTO install_licenses (id, subject, app_id, device, device_name, issued_at, last_seen)
         VALUES ($1, $2, $3, $4, $5, $6, $6)
         ON CONFLICT (subject, app_id, device) DO UPDATE SET
             device_name = CASE WHEN EXCLUDED.device_name = '' THEN install_licenses.device_name ELSE EXCLUDED.device_name END,
             issued_at = $6, last_seen = $6, revoked_at = NULL",
    )
    .bind(Uuid::new_v4())
    .bind(subject)
    .bind(&req.app_id)
    .bind(&req.device)
    .bind(&name)
    .bind(now)
    .execute(&state.db)
    .await;
    if let Err(e) = res {
        return unavailable(e);
    }
    audit::record(
        &state.db,
        Actor::User(subject),
        "license.issue",
        Some(&req.app_id),
        None,
        json!({"device": req.device}),
    )
    .await;
    let (license, signature) = sign(&state, subject, &req.app_id, &req.device, now);
    (
        StatusCode::CREATED,
        Json(json!({
            "license": license,
            "signature": signature,
            "key": public_key(&state),
        })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub device: String,
}

/// GET /v1/licenses?device= (chỉ token của VietLauncher): các app có giấy phép còn hiệu lực của
/// máy này. VietLauncher dùng để biết máy đã bị gỡ trên web.
pub async fn api_list(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ListQuery>,
) -> Response {
    let subject = match crate::launch::launcher_subject(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    if !valid_device(&q.device) {
        return bad_device();
    }
    let apps: Result<Vec<String>, _> = sqlx::query_scalar(
        "SELECT app_id FROM install_licenses WHERE subject = $1 AND device = $2 AND revoked_at IS NULL ORDER BY app_id",
    )
    .bind(subject)
    .bind(&q.device)
    .fetch_all(&state.db)
    .await;
    match apps {
        Ok(apps) => Json(json!({"apps": apps, "key": public_key(&state)})).into_response(),
        Err(e) => unavailable(e),
    }
}

/// GET /v1/licenses/key: khóa công khai kiểm tra giấy phép.
pub async fn api_key(State(state): State<Arc<AppState>>) -> Response {
    Json(json!({"alg": "Ed25519", "key": public_key(&state)})).into_response()
}

/// Mã khởi chạy cho app `client_id` có cần giấy phép không, và máy `device` có giấy phép còn
/// hiệu lực không. App web và app không có trong danh mục không cần giấy phép.
pub async fn may_launch(
    db: &crate::store::Db,
    subject: Uuid,
    client_id: &str,
    device: Option<&str>,
) -> sqlx::Result<bool> {
    let app: Option<String> = sqlx::query_scalar(
        "SELECT id FROM catalog_apps WHERE client_id = $1 AND web_url IS NULL AND status = 'listed' LIMIT 1",
    )
    .bind(client_id)
    .fetch_optional(db)
    .await?;
    let Some(app) = app else {
        return Ok(true);
    };
    let Some(device) = device.filter(|d| valid_device(d)) else {
        return Ok(false);
    };
    let found = sqlx::query(
        "UPDATE install_licenses SET last_seen = now()
         WHERE subject = $1 AND app_id = $2 AND device = $3 AND revoked_at IS NULL",
    )
    .bind(subject)
    .bind(&app)
    .bind(device)
    .execute(db)
    .await?
    .rows_affected();
    Ok(found > 0)
}

/// Một máy đã cài app của người dùng (trang Ứng dụng của tôi).
#[derive(Debug, Clone)]
pub struct Device {
    pub device: String,
    pub name: String,
    pub apps: i64,
    pub last_seen: OffsetDateTime,
}

pub async fn devices(db: &crate::store::Db, subject: Uuid) -> sqlx::Result<Vec<Device>> {
    let rows: Vec<(String, String, i64, OffsetDateTime)> = sqlx::query_as(
        "SELECT device, max(device_name), count(*), max(last_seen) FROM install_licenses
         WHERE subject = $1 AND revoked_at IS NULL GROUP BY device ORDER BY max(last_seen) DESC",
    )
    .bind(subject)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(device, name, apps, last_seen)| Device {
            device,
            name,
            apps,
            last_seen,
        })
        .collect())
}

/// Gỡ một máy: mọi giấy phép của người dùng trên máy đó hết hiệu lực. Trả số giấy phép đã gỡ.
pub async fn revoke_device(state: &AppState, subject: Uuid, device: &str) -> sqlx::Result<u64> {
    let n = sqlx::query(
        "UPDATE install_licenses SET revoked_at = now() WHERE subject = $1 AND device = $2 AND revoked_at IS NULL",
    )
    .bind(subject)
    .bind(device)
    .execute(&state.db)
    .await?
    .rows_affected();
    audit::record(
        &state.db,
        Actor::User(subject),
        "license.revoke_device",
        Some(device),
        None,
        json!({"licenses": n}),
    )
    .await;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_format() {
        assert!(valid_device("0123456789abcdef0123456789abcdef"));
        assert!(!valid_device("0123456789ABCDEF0123456789ABCDEF"));
        assert!(!valid_device("0123"));
        assert!(!valid_device("../../0123456789abcdef0123456789"));
    }

    #[test]
    fn signature_round_trip_and_tamper() {
        let key = crate::crypto::DataKey::from_bytes(&[7u8; 32]).unwrap();
        let seed = key.derive(KEY_LABEL);
        let kp = Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
        let public = B64.encode(kp.public_key().as_ref());
        let body =
            br#"{"app":"vietpdf","device":"0123456789abcdef0123456789abcdef","sub":"x","v":1}"#;
        let payload = B64.encode(body);
        let sig = B64.encode(kp.sign(body).as_ref());
        let v = verify(&public, &payload, &sig).unwrap();
        assert_eq!(v["app"], "vietpdf");
        let forged = B64.encode(
            br#"{"app":"vietpdf","device":"ffffffffffffffffffffffffffffffff","sub":"x","v":1}"#,
        );
        assert!(verify(&public, &forged, &sig).is_none());
        // Cùng khóa dữ liệu thì cùng khóa ký; khác khóa dữ liệu thì khác.
        let again = crate::crypto::DataKey::from_bytes(&[7u8; 32]).unwrap();
        assert_eq!(again.derive(KEY_LABEL), seed);
        let other = crate::crypto::DataKey::from_bytes(&[8u8; 32]).unwrap();
        assert_ne!(other.derive(KEY_LABEL), seed);
    }
}
