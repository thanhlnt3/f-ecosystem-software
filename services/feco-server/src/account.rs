//! Trang tài khoản do chính veco-server xử lý (spec account-identity):
//! - "Phiên đăng nhập": danh sách thiết bị, đăng xuất từng thiết bị hoặc mọi thiết bị khác;
//! - "Xóa tài khoản": chờ 30 ngày, đăng nhập lại để hủy, chặn khi còn đơn hàng.

use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use askama::Template;
use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
};
use serde_json::{json, Value};

use crate::{
    csrf,
    i18n::Lang,
    kratos::{FlowKind, InitOptions, KratosClient, KratosError, Whoami},
    views::Msg,
    AppState,
};

/// Thời gian chờ trước khi xóa hẳn tài khoản.
pub const DELETION_GRACE: Duration = Duration::from_secs(30 * 24 * 3600);
/// Phiên phải được xác thực trong khoảng này mới được xóa tài khoản (khớp
/// `privileged_session_max_age` trong cấu hình Kratos).
pub const PRIVILEGED_MAX_AGE: Duration = Duration::from_secs(15 * 60);
const META_KEY: &str = "deletion_requested_at";

pub struct DeviceRow {
    pub id: String,
    pub current: bool,
    pub device: String,
    pub ip: String,
    pub location: String,
    pub signed_in_at: String,
}

#[derive(Template)]
#[template(path = "sessions.html")]
struct SessionsPage {
    i18n: Lang,
    rows: Vec<DeviceRow>,
    messages: Vec<Msg>,
    csrf: String,
}

#[derive(Template)]
#[template(path = "delete.html")]
struct DeletePage {
    i18n: Lang,
    messages: Vec<Msg>,
    csrf: String,
}

#[derive(Template)]
#[template(path = "message.html")]
struct MessagePage {
    i18n: Lang,
    title: String,
    messages: Vec<Msg>,
    links: Vec<(String, String)>,
}

fn html(t: impl Template, lang: Lang) -> Response {
    match t.render() {
        Ok(h) => Html(h).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "lỗi dựng trang");
            (StatusCode::INTERNAL_SERVER_ERROR, lang.t("error.render")).into_response()
        }
    }
}

fn cookie(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::COOKIE).and_then(|v| v.to_str().ok())
}

fn see_other(to: &str) -> Response {
    let mut res = StatusCode::SEE_OTHER.into_response();
    if let Ok(v) = HeaderValue::from_str(to) {
        res.headers_mut().insert(header::LOCATION, v);
    }
    res
}

fn with_cookie(mut res: Response, c: Option<HeaderValue>) -> Response {
    if let Some(c) = c {
        res.headers_mut().append(header::SET_COOKIE, c);
    }
    res
}

fn unavailable(lang: Lang, e: KratosError) -> Response {
    tracing::error!(error = %e, "không gọi được Kratos");
    let mut res = html(
        MessagePage {
            i18n: lang,
            title: lang.t("error.title").into(),
            messages: vec![Msg::error(lang.t("error.unavailable"))],
            links: vec![("/".into(), lang.t("link.back_home").into())],
        },
        lang,
    );
    *res.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
    res
}

/// Phiên hiện tại, hoặc phản hồi chuyển hướng (đăng nhập / bước hai) nếu chưa có.
async fn require_session(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    return_path: &str,
) -> Result<Value, Box<Response>> {
    match state.kratos.whoami(cookie(headers)).await {
        Ok(Whoami::Session(s)) => Ok(s),
        Ok(Whoami::NeedsSecondFactor(to)) => Err(Box::new(see_other(&to))),
        Ok(Whoami::Anonymous) => Err(Box::new(see_other(
            state
                .kratos
                .browser_init_url(
                    FlowKind::Login,
                    &InitOptions {
                        return_to: Some(format!(
                            "{}{}",
                            state.public_url,
                            return_path.trim_start_matches('/')
                        )),
                        ..Default::default()
                    },
                )
                .as_str(),
        ))),
        Err(e) => Err(Box::new(unavailable(lang, e))),
    }
}

/// Mô tả ngắn gọn thiết bị từ User-Agent (trình duyệt và hệ điều hành).
pub fn describe_user_agent(ua: &str) -> String {
    let browser = [
        ("Edg/", "Edge"),
        ("OPR/", "Opera"),
        ("Firefox/", "Firefox"),
        ("Chrome/", "Chrome"),
        ("Safari/", "Safari"),
        ("VietLauncher", "VietLauncher"),
    ]
    .iter()
    .find(|(k, _)| ua.contains(k))
    .map(|(_, v)| *v);
    let os = [
        ("Windows", "Windows"),
        ("Android", "Android"),
        ("iPhone", "iOS"),
        ("iPad", "iPadOS"),
        ("Mac OS X", "macOS"),
        ("Linux", "Linux"),
    ]
    .iter()
    .find(|(k, _)| ua.contains(k))
    .map(|(_, v)| *v);
    match (browser, os) {
        (Some(b), Some(o)) => format!("{b} · {o}"),
        (Some(b), None) => b.to_owned(),
        (None, Some(o)) => o.to_owned(),
        (None, None) if !ua.is_empty() => ua.chars().take(60).collect(),
        (None, None) => String::new(),
    }
}

fn device_row(lang: Lang, s: &Value, current: bool) -> DeviceRow {
    let unknown = lang.t("sessions.unknown").to_owned();
    let device = s["devices"].as_array().and_then(|d| d.last());
    let field = |k: &str| {
        device
            .and_then(|d| d[k].as_str())
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    DeviceRow {
        id: s["id"].as_str().unwrap_or_default().to_owned(),
        current,
        device: field("user_agent")
            .map(|ua| describe_user_agent(&ua))
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| unknown.clone()),
        // Bỏ số cổng của địa chỉ IP (Kratos ghi dạng ip:port).
        ip: field("ip_address")
            .map(|ip| match ip.rsplit_once(':') {
                Some((host, port))
                    if port.chars().all(|c| c.is_ascii_digit()) && !host.ends_with(':') =>
                {
                    host.trim_matches(['[', ']']).to_owned()
                }
                _ => ip,
            })
            .unwrap_or_else(|| unknown.clone()),
        location: field("location").unwrap_or_else(|| unknown.clone()),
        signed_in_at: s["authenticated_at"]
            .as_str()
            .map(|t| t.chars().take(19).collect::<String>().replace('T', " ") + " UTC")
            .unwrap_or(unknown),
    }
}

async fn sessions_page(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    messages: Vec<Msg>,
) -> Response {
    let current = match require_session(state, lang, headers, "/sessions").await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let others = match state.kratos.other_sessions(cookie(headers)).await {
        Ok(o) => o,
        Err(e) => return unavailable(lang, e),
    };
    let current_id = current["id"].as_str().unwrap_or_default();
    let mut rows = vec![device_row(lang, &current, true)];
    rows.extend(
        others
            .iter()
            .filter(|s| s["id"].as_str() != Some(current_id))
            .map(|s| device_row(lang, s, false)),
    );
    let (token, set) = csrf::issue(headers, state.public_url.scheme() == "https");
    with_cookie(
        html(
            SessionsPage {
                i18n: lang,
                rows,
                messages,
                csrf: token,
            },
            lang,
        ),
        set,
    )
}

/// GET /sessions
pub async fn sessions(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
) -> Response {
    sessions_page(&state, lang, &headers, vec![]).await
}

fn form_field(body: &Bytes, name: &str) -> Option<String> {
    form_urlencoded::parse(body)
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.into_owned())
}

/// POST /sessions/{id}/revoke — đăng xuất một thiết bị khác.
pub async fn revoke(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<String>,
    client: crate::kratos::ClientInfo,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !csrf::verify(&headers, form_field(&body, csrf::FIELD).as_deref()) {
        return sessions_page(
            &state,
            lang,
            &headers,
            vec![Msg::error(lang.t("error.csrf"))],
        )
        .await;
    }
    let actor = current_actor(&state, &headers).await;
    match state.kratos.revoke_session(cookie(&headers), &id).await {
        Ok(true) => {
            audit_revoke(&state, actor, "session.revoked", &id, &client).await;
            sessions_page(
                &state,
                lang,
                &headers,
                vec![Msg::success(lang.t("sessions.revoked"))],
            )
            .await
        }
        Ok(false) => {
            sessions_page(
                &state,
                lang,
                &headers,
                vec![Msg::error(lang.t("error.submit"))],
            )
            .await
        }
        Err(e) => unavailable(lang, e),
    }
}

/// POST /sessions/revoke-others — đăng xuất mọi thiết bị khác.
pub async fn revoke_others(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    client: crate::kratos::ClientInfo,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !csrf::verify(&headers, form_field(&body, csrf::FIELD).as_deref()) {
        return sessions_page(
            &state,
            lang,
            &headers,
            vec![Msg::error(lang.t("error.csrf"))],
        )
        .await;
    }
    let actor = current_actor(&state, &headers).await;
    match state.kratos.revoke_other_sessions(cookie(&headers)).await {
        Ok(true) => {
            audit_revoke(&state, actor, "session.revoked_others", "all", &client).await;
            sessions_page(
                &state,
                lang,
                &headers,
                vec![Msg::success(lang.t("sessions.revoked_others"))],
            )
            .await
        }
        Ok(false) => {
            sessions_page(
                &state,
                lang,
                &headers,
                vec![Msg::error(lang.t("error.submit"))],
            )
            .await
        }
        Err(e) => unavailable(lang, e),
    }
}

async fn current_actor(state: &AppState, headers: &HeaderMap) -> Option<uuid::Uuid> {
    match state.kratos.whoami(cookie(headers)).await {
        Ok(Whoami::Session(s)) => s["identity"]["id"].as_str().and_then(|v| v.parse().ok()),
        _ => None,
    }
}

async fn audit_revoke(
    state: &AppState,
    actor: Option<uuid::Uuid>,
    action: &str,
    target: &str,
    client: &crate::kratos::ClientInfo,
) {
    let ip = client.ip.clone();
    let actor = actor
        .map(crate::audit::Actor::User)
        .unwrap_or(crate::audit::Actor::Anonymous);
    crate::audit::record(
        &state.db,
        actor,
        action,
        Some(target),
        ip.as_deref(),
        json!({}),
    )
    .await;
}

/// Thời điểm RFC 3339 của Kratos (`authenticated_at`, metadata), ví dụ `2026-11-09T08:00:00.517Z`.
pub fn parse_rfc3339(s: &str) -> Option<SystemTime> {
    time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
        .ok()
        .map(SystemTime::from)
}

/// RFC 3339 theo UTC, làm tròn xuống giây: `2026-11-09T08:00:00Z`.
pub fn format_rfc3339_seconds(t: SystemTime) -> String {
    let utc = time::OffsetDateTime::from(t);
    utc.replace_nanosecond(0)
        .unwrap_or(utc)
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

/// Phiên được xác thực đủ gần để làm thao tác nhạy cảm.
pub fn is_privileged(session: &Value, now: SystemTime) -> bool {
    session["authenticated_at"]
        .as_str()
        .and_then(parse_rfc3339)
        .and_then(|at| now.duration_since(at).ok())
        .is_some_and(|age| age <= PRIVILEGED_MAX_AGE)
}

/// Trạng thái cuối của đơn xây app (migration 0008).
const ORDER_FINAL: &[&str] = &["completed", "cancelled"];
/// Trạng thái cuối của dự án phần mềm (migration 0015).
const PROJECT_FINAL: &[&str] = &["completed", "resolved", "cancelled", "refunded"];
/// Lệnh rút V-Coin còn đang xử lý (migration 0015).
const WITHDRAWAL_OPEN: &[&str] = &["pending", "approved", "processing"];

/// Người dùng còn việc dở dang không, nếu có thì chưa được xóa tài khoản: đơn xây app chưa
/// xong, dự án (khách hoặc người nhận việc) chưa xong hoặc còn ký quỹ, ví còn V-Coin, lệnh rút
/// đang xử lý. Lỗi CSDL coi như còn (không xóa nhầm).
async fn has_open_orders(state: &AppState, identity_id: &str) -> bool {
    let Ok(subject) = identity_id.parse::<uuid::Uuid>() else {
        return true;
    };
    let open: Result<bool, sqlx::Error> = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM orders WHERE customer = $1 AND status <> ALL($2))
             OR EXISTS (SELECT 1 FROM projects WHERE (customer = $1 OR provider = $1)
                        AND (escrow_coin > 0 OR status <> ALL($3)))
             OR EXISTS (SELECT 1 FROM wallet_accounts WHERE kind = 'user' AND subject = $1
                        AND balance > 0)
             OR EXISTS (SELECT 1 FROM wallet_withdrawals WHERE subject = $1
                        AND status = ANY($4))",
    )
    .bind(subject)
    .bind(ORDER_FINAL)
    .bind(PROJECT_FINAL)
    .bind(WITHDRAWAL_OPEN)
    .fetch_one(&state.db)
    .await;
    open.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "không kiểm được việc dở dang trước khi xóa tài khoản");
        true
    })
}

async fn require_privileged(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
) -> Result<Value, Box<Response>> {
    let session = require_session(state, lang, headers, "/account/delete").await?;
    if is_privileged(&session, SystemTime::now()) {
        return Ok(session);
    }
    // Phiên đã lâu: bắt đăng nhập lại rồi quay về trang này.
    Err(Box::new(see_other(
        state
            .kratos
            .browser_init_url(
                FlowKind::Login,
                &InitOptions {
                    return_to: Some(format!("{}account/delete", state.public_url)),
                    refresh: true,
                    ..Default::default()
                },
            )
            .as_str(),
    )))
}

/// GET /account/delete
pub async fn delete_form(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
) -> Response {
    if let Err(r) = require_privileged(&state, lang, &headers).await {
        return *r;
    }
    let (token, set) = csrf::issue(&headers, state.public_url.scheme() == "https");
    with_cookie(
        html(
            DeletePage {
                i18n: lang,
                messages: vec![],
                csrf: token,
            },
            lang,
        ),
        set,
    )
}

/// POST /account/delete
pub async fn delete_submit(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let session = match require_privileged(&state, lang, &headers).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let (token, _) = csrf::issue(&headers, false);
    let page = |msg: Msg| {
        html(
            DeletePage {
                i18n: lang,
                messages: vec![msg],
                csrf: token.clone(),
            },
            lang,
        )
    };
    if !csrf::verify(&headers, form_field(&body, csrf::FIELD).as_deref()) {
        return page(Msg::error(lang.t("error.csrf")));
    }
    if form_field(&body, "confirm").as_deref() != Some("yes") {
        return page(Msg::error(lang.t("delete.need_confirm")));
    }
    let id = session["identity"]["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    if has_open_orders(&state, &id).await {
        return page(Msg::error(lang.t("delete.blocked_orders")));
    }
    // Tài khoản quản trị viên mặc định không xóa được (production-readiness).
    if let Ok(subject) = id.parse::<uuid::Uuid>() {
        if crate::bootstrap::is_system_admin(&state.db, subject)
            .await
            .unwrap_or(true)
        {
            return page(Msg::error(lang.t("delete.blocked_system_admin")));
        }
    }
    if let Err(e) = request_deletion(&state.kratos, &id, SystemTime::now()).await {
        return unavailable(lang, e);
    }
    if let Ok(subject) = id.parse::<uuid::Uuid>() {
        crate::audit::record(
            &state.db,
            crate::audit::Actor::User(subject),
            "account.deletion_requested",
            Some(&id),
            None,
            json!({}),
        )
        .await;
    }
    html(
        MessagePage {
            i18n: lang,
            title: lang.t("delete.title").into(),
            messages: vec![Msg::info(lang.t("delete.requested"))],
            links: vec![("/login".into(), lang.t("home.login").into())],
        },
        lang,
    )
}

/// Đánh dấu chờ xóa và đăng xuất mọi thiết bị.
pub async fn request_deletion(
    kratos: &KratosClient,
    id: &str,
    now: SystemTime,
) -> Result<(), KratosError> {
    let identity = kratos
        .get_identity(id)
        .await?
        .ok_or_else(|| KratosError::Body("không tìm thấy danh tính".into()))?;
    let mut meta = match &identity["metadata_admin"] {
        Value::Object(m) => Value::Object(m.clone()),
        _ => json!({}),
    };
    meta[META_KEY] = json!(format_rfc3339_seconds(now));
    kratos.set_metadata_admin(id, &meta).await?;
    kratos.revoke_identity_sessions(id).await
}

/// Nếu tài khoản đang chờ xóa thì hủy yêu cầu. Trả về `true` khi đã hủy.
pub async fn cancel_deletion_if_pending(
    kratos: &KratosClient,
    id: &str,
) -> Result<bool, KratosError> {
    let Some(identity) = kratos.get_identity(id).await? else {
        return Ok(false);
    };
    let mut meta = identity["metadata_admin"].clone();
    let pending = meta.get(META_KEY).is_some();
    if pending {
        if let Some(m) = meta.as_object_mut() {
            m.remove(META_KEY);
        }
        kratos.set_metadata_admin(id, &meta).await?;
    }
    Ok(pending)
}

fn deletion_due(identity: &Value, now: SystemTime) -> bool {
    identity["metadata_admin"][META_KEY]
        .as_str()
        .and_then(parse_rfc3339)
        .and_then(|at| now.duration_since(at).ok())
        .is_some_and(|age| age >= DELETION_GRACE)
}

/// Xóa hẳn các tài khoản đã chờ đủ 30 ngày. Trả về số tài khoản đã xóa.
///
/// Phần dữ liệu ngoài Kratos (đồng ý cho app con, dự án VietBuilder, đơn hàng; hóa đơn
/// được giữ) sẽ được xóa ở đây khi các nhóm task tương ứng có dữ liệu.
pub async fn purge_due(state: &AppState, now: SystemTime) -> Result<usize, String> {
    let kratos = &state.kratos;
    let mut deleted = 0;
    for identity in kratos.list_identities().await.map_err(|e| e.to_string())? {
        if !deletion_due(&identity, now) {
            continue;
        }
        let Some(id) = identity["id"].as_str() else {
            continue;
        };
        let subject: uuid::Uuid = id.parse().map_err(|e| format!("{e}"))?;
        // Báo cho mọi app từng được cấp dữ liệu (spec user-data-consent, "Trách nhiệm
        // của app con với dữ liệu"), trước khi xóa dấu vết đồng ý.
        let clients = crate::store::granted_clients(&state.db, subject)
            .await
            .map_err(|e| e.to_string())?;
        for client in &clients {
            let payload = crate::connected::event_payload(state, "user.deleted", client, subject);
            crate::store::enqueue_event(&state.db, client, "user.deleted", &payload)
                .await
                .map_err(|e| e.to_string())?;
        }
        state
            .hydra
            .revoke_consent(id, None)
            .await
            .map_err(|e| e.to_string())?;
        crate::store::delete_subject_data(&state.db, subject)
            .await
            .map_err(|e| e.to_string())?;
        if kratos
            .delete_identity(id)
            .await
            .map_err(|e| e.to_string())?
        {
            tracing::info!(identity = id, "đã xóa tài khoản sau 30 ngày chờ");
            crate::audit::record(
                &state.db,
                crate::audit::Actor::System,
                "account.deleted",
                Some(id),
                None,
                json!({"apps_notified": clients.len()}),
            )
            .await;
            deleted += 1;
        }
    }
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, current: bool, device: &str) -> DeviceRow {
        DeviceRow {
            id: id.into(),
            current,
            device: device.into(),
            ip: "203.0.113.7".into(),
            location: "Hà Nội".into(),
            signed_in_at: "2026-12-16 09:26:08 UTC".into(),
        }
    }

    /// Trang thiết bị dựng trong khung khu tài khoản: menu bên đánh dấu mục hiện tại,
    /// mỗi thiết bị khác có nút đăng xuất, nút "đăng xuất mọi thiết bị khác" ở đầu trang.
    #[test]
    fn sessions_page_uses_account_shell() {
        let page = SessionsPage {
            i18n: Lang::Vi,
            rows: vec![
                row("cur", true, "Chrome · Windows"),
                row("phone", false, "Safari · iOS"),
            ],
            messages: vec![Msg::success(Lang::Vi.t("sessions.revoked"))],
            csrf: "tok".into(),
        }
        .render()
        .unwrap();
        if let Ok(dir) = std::env::var("FECO_PREVIEW_DIR") {
            std::fs::write(format!("{dir}/sessions.html"), &page).unwrap();
        }
        assert!(page.contains(r#"href="/sessions" aria-current="page""#));
        assert!(page.contains(r#"data-session="phone""#));
        assert!(page.contains(r#"action="/sessions/phone/revoke""#));
        assert!(!page.contains(r#"action="/sessions/cur/revoke""#));
        assert!(page.contains(r#"action="/sessions/revoke-others""#));
        assert!(!page.contains(Lang::Vi.t("sessions.none")));

        let alone = SessionsPage {
            i18n: Lang::Vi,
            rows: vec![row("cur", true, "Chrome · Windows")],
            messages: vec![],
            csrf: "tok".into(),
        }
        .render()
        .unwrap();
        if let Ok(dir) = std::env::var("FECO_PREVIEW_DIR") {
            std::fs::write(format!("{dir}/sessions_alone.html"), &alone).unwrap();
        }
        assert!(alone.contains(Lang::Vi.t("sessions.none")));
        assert!(!alone.contains("/sessions/revoke-others"));
    }

    #[test]
    fn describes_common_user_agents() {
        let chrome_win = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
        assert_eq!(describe_user_agent(chrome_win), "Chrome · Windows");
        let safari_mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_5) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15";
        assert_eq!(describe_user_agent(safari_mac), "Safari · macOS");
        let edge =
            "Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 Chrome/131.0 Safari/537.36 Edg/131.0";
        assert_eq!(describe_user_agent(edge), "Edge · Windows");
        assert_eq!(describe_user_agent(""), "");
    }

    #[test]
    fn device_row_strips_port_and_marks_current() {
        let s = json!({"id": "s1", "authenticated_at": "2026-11-09T08:30:00.123Z",
            "devices": [{"ip_address": "203.0.113.5:53200", "user_agent": "Mozilla/5.0 (Windows NT 10.0) Chrome/1", "location": "Hà Nội, VN"}]});
        let r = device_row(Lang::Vi, &s, true);
        assert_eq!(r.ip, "203.0.113.5");
        assert_eq!(r.location, "Hà Nội, VN");
        assert_eq!(r.signed_in_at, "2026-11-09 08:30:00 UTC");
        assert!(r.current);
        let unknown = device_row(Lang::En, &json!({"id": "s2"}), false);
        assert_eq!(unknown.ip, "Unknown");
    }

    #[test]
    fn rfc3339_round_trip() {
        let at = parse_rfc3339("2026-11-09T08:00:00.517Z").unwrap();
        assert_eq!(format_rfc3339_seconds(at), "2026-11-09T08:00:00Z");
        assert_eq!(
            parse_rfc3339("2026-11-09T15:00:00+07:00"),
            parse_rfc3339("2026-11-09T08:00:00Z")
        );
        assert!(parse_rfc3339("hôm qua").is_none());
    }

    #[test]
    fn privileged_only_within_fifteen_minutes() {
        let at = parse_rfc3339("2026-11-09T08:00:00Z").unwrap();
        let s = json!({"authenticated_at": "2026-11-09T08:00:00.517Z"});
        assert!(is_privileged(&s, at + Duration::from_secs(14 * 60)));
        assert!(!is_privileged(&s, at + Duration::from_secs(16 * 60)));
        assert!(!is_privileged(&json!({}), at));
    }

    #[test]
    fn deletion_is_due_only_after_thirty_days() {
        let at = parse_rfc3339("2026-11-09T08:00:00Z").unwrap();
        let identity = json!({"metadata_admin": {"deletion_requested_at": "2026-11-09T08:00:00Z"}});
        assert!(!deletion_due(
            &identity,
            at + Duration::from_secs(29 * 24 * 3600)
        ));
        assert!(deletion_due(&identity, at + DELETION_GRACE));
        assert!(!deletion_due(
            &json!({"metadata_admin": null}),
            at + DELETION_GRACE * 2
        ));
    }

    /// Danh sách trạng thái dùng khi chặn xóa tài khoản phải khớp ràng buộc CHECK trong migration.
    #[test]
    fn open_work_statuses_match_migrations() {
        let orders = include_str!("../migrations/0008_custom_orders.sql");
        let fcoin = include_str!("../migrations/0015_fcoin.sql");
        let check = |sql: &str, table: &str, statuses: &[&str]| {
            let start = sql.find(&format!("CREATE TABLE {table} (")).unwrap();
            let body = &sql[start..start + sql[start..].find(");").unwrap()];
            let line = body
                .find("status ")
                .map(|i| &body[i..i + body[i..].find("),").unwrap_or(body.len() - i)])
                .unwrap();
            for s in statuses {
                assert!(line.contains(&format!("'{s}'")), "{table}: thiếu {s}");
            }
        };
        check(orders, "orders", ORDER_FINAL);
        check(fcoin, "projects", PROJECT_FINAL);
        check(fcoin, "wallet_withdrawals", WITHDRAWAL_OPEN);
        // Trạng thái chưa xong không được nằm trong danh sách trạng thái cuối.
        assert!(!ORDER_FINAL.contains(&"disputed") && !ORDER_FINAL.contains(&"draft"));
        assert!(!PROJECT_FINAL.contains(&"disputed") && !PROJECT_FINAL.contains(&"delivered"));
    }
}
