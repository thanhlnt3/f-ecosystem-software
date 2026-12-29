//! Trang đăng ký, đăng nhập, xác minh, khôi phục, cài đặt (spec account-identity).
//!
//! Mỗi trang là một luồng tự phục vụ của Kratos. veco-server dựng trang, nhận biểu
//! mẫu, rồi chuyển tiếp tới Kratos kèm cookie của trình duyệt. Những quy tắc riêng
//! của V-Eco được chèn ở giữa:
//! - đăng nhập sai: làm chậm dần, bắt buộc thử thách chống bot từ lần sai thứ 5
//!   trong 15 phút, và gửi email cảnh báo cho chủ tài khoản;
//! - đăng ký bằng email đã có tài khoản: hiện cùng thông báo như đăng ký mới, và gửi
//!   email báo cho chủ tài khoản, để không lộ việc email đã tồn tại;
//! - đăng nhập lại khi tài khoản đang chờ xóa: hủy yêu cầu xóa.

use std::{sync::Arc, time::Instant};

use askama::Template;
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::Value;

use crate::{
    account, alerts,
    audit::{self, Actor},
    challenge,
    i18n::{self, Lang},
    kratos::{ClientInfo, FlowKind, InitOptions, KratosResponse, Whoami},
    mailer::templates,
    roles::{PlatformRole, RoleChoice, RoleChoiceError},
    views::{flow_view, ids, FlowView, Msg},
    AppState,
};

#[derive(Debug, Deserialize, Default)]
pub struct FlowQuery {
    pub flow: Option<String>,
    pub return_to: Option<String>,
    pub aal: Option<String>,
    pub refresh: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct ErrorQuery {
    pub id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct HomeQuery {
    pub notice: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LangQuery {
    pub next: Option<String>,
}

pub struct ChallengeBox {
    pub field: &'static str,
    pub value: &'static str,
    pub label: &'static str,
    /// Site key Turnstile: có thì hiện widget thay cho ô đánh dấu.
    pub site_key: Option<String>,
    pub script: &'static str,
}

#[derive(Template)]
#[template(path = "flow.html")]
struct FlowPage {
    i18n: Lang,
    view: FlowView,
    challenge: Option<ChallengeBox>,
    links: Vec<(String, String)>,
}

#[derive(Template)]
#[template(path = "message.html")]
struct MessagePage {
    i18n: Lang,
    title: String,
    messages: Vec<Msg>,
    links: Vec<(String, String)>,
}

#[derive(Template)]
#[template(path = "home.html")]
struct HomePage {
    i18n: Lang,
    user: Option<crate::profile::Profile>,
    notices: Vec<Msg>,
    /// App nổi bật của Store và phần mềm sắp ra mắt: carousel chương 01 của trang chào (chỉ khi
    /// chưa đăng nhập).
    featured: Vec<crate::store_web::Card>,
    /// Công tắc cài đặt thông báo (chỉ trang tài khoản).
    notify_prefs: Vec<crate::notifications::PrefView>,
    csrf: String,
}

fn render(t: impl Template, lang: Lang) -> Response {
    match t.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "lỗi dựng trang");
            (StatusCode::INTERNAL_SERVER_ERROR, lang.t("error.render")).into_response()
        }
    }
}

fn cookie(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::COOKIE).and_then(|v| v.to_str().ok())
}

fn redirect(to: &str, set_cookies: &[HeaderValue]) -> Response {
    let mut res = StatusCode::SEE_OTHER.into_response();
    if let Ok(v) = HeaderValue::from_str(to) {
        res.headers_mut().insert(header::LOCATION, v);
    }
    for c in set_cookies {
        res.headers_mut().append(header::SET_COOKIE, c.clone());
    }
    res
}

fn with_cookies(mut res: Response, set_cookies: &[HeaderValue]) -> Response {
    for c in set_cookies {
        res.headers_mut().append(header::SET_COOKIE, c.clone());
    }
    res
}

fn links_for(lang: Lang, kind: FlowKind) -> Vec<(String, String)> {
    let l = |h: &str, k: &str| (h.to_owned(), lang.t(k).to_owned());
    match kind {
        // "Quên mật khẩu?" nằm cạnh ô mật khẩu (flow_body.html); bước hai (aal2) không cần.
        FlowKind::Login => vec![l("/registration", "link.no_account")],
        FlowKind::Registration => vec![l("/login", "link.have_account")],
        FlowKind::Recovery | FlowKind::Verification => vec![l("/login", "link.back_login")],
        FlowKind::Settings => vec![
            l("/", "link.back_home"),
            l("/sessions", "link.sessions"),
            l("/apps", "link.apps"),
            l("/account/export", "link.export"),
            l("/account/delete", "link.delete_account"),
        ],
    }
}

fn error_page(lang: Lang, text: &str) -> Response {
    render(
        MessagePage {
            i18n: lang,
            title: lang.t("error.title").into(),
            messages: vec![Msg::error(text)],
            links: vec![("/".into(), lang.t("link.back_home").into())],
        },
        lang,
    )
}

fn unavailable(lang: Lang, e: impl std::fmt::Display) -> Response {
    tracing::error!(error = %e, "không gọi được Kratos");
    let mut res = error_page(lang, lang.t("error.unavailable"));
    *res.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
    res
}

fn flow_page(
    state: &AppState,
    lang: Lang,
    kind: FlowKind,
    flow: &Value,
    challenge_required: bool,
) -> Response {
    flow_page_with(
        state,
        lang,
        kind,
        flow,
        challenge_required,
        &RoleChoice::default(),
        None,
    )
}

/// Trang của một luồng; trang đăng ký có thêm ô vai trò với lựa chọn `role` và lỗi `role_error`
/// (thay đổi role-at-registration).
fn flow_page_with(
    state: &AppState,
    lang: Lang,
    kind: FlowKind,
    flow: &Value,
    challenge_required: bool,
    role: &RoleChoice,
    role_error: Option<RoleChoiceError>,
) -> Response {
    let challenge = challenge_required.then(|| ChallengeBox {
        field: challenge::FIELD,
        value: state.challenge.test_value(),
        label: state.challenge.label(lang),
        site_key: state.challenge.site_key().map(str::to_owned),
        script: challenge::TURNSTILE_SCRIPT,
    });
    let mut view = flow_view(lang, kind, flow);
    if kind == FlowKind::Registration {
        crate::views::add_role_fields(lang, &mut view, role, role_error);
    }
    render(
        FlowPage {
            i18n: lang,
            view,
            challenge,
            links: links_for(lang, kind),
        },
        lang,
    )
}

/// Ghi lại giá trị người dùng đã nhập vào các ô của luồng (trừ mật khẩu), để hiện lại trang khi
/// V-Eco từ chối biểu mẫu trước khi gửi tới Kratos.
fn keep_values(flow: &mut Value, form: &[(String, String)]) {
    let Some(nodes) = flow["ui"]["nodes"].as_array_mut() else {
        return;
    };
    for node in nodes {
        let name = node["attributes"]["name"].as_str().unwrap_or_default();
        if matches!(name, "" | "password" | "csrf_token" | "method") {
            continue;
        }
        if let Some((_, v)) = form.iter().find(|(k, _)| k == name) {
            node["attributes"]["value"] = Value::String(v.clone());
        }
    }
}

/// Thông báo sau khi gửi biểu mẫu đăng ký. Giống hệt nhau cho email mới và email đã có
/// tài khoản (spec account-identity, "Email đã được dùng").
///
/// `pending_role`: vai trò người dùng chọn cần quản trị viên duyệt. Dòng này hiện cả khi email đã
/// có tài khoản (không tạo yêu cầu), để trang không cho biết email nào đã đăng ký.
fn registration_sent_page(lang: Lang, email: &str, pending_role: Option<PlatformRole>) -> Response {
    let mut messages = vec![Msg::info(lang.t("reg.sent.body").replace("{email}", email))];
    if let Some(role) = pending_role {
        messages.push(Msg::info(
            lang.t("reg.role_pending")
                .replace("{role}", role.label(lang)),
        ));
    }
    render(
        MessagePage {
            i18n: lang,
            title: lang.t("reg.sent.title").into(),
            messages,
            links: vec![("/login".into(), lang.t("home.login").into())],
        },
        lang,
    )
}

fn init_options(q: &FlowQuery) -> InitOptions {
    InitOptions {
        return_to: q.return_to.clone(),
        aal: q.aal.clone().filter(|a| a == "aal2"),
        refresh: q.refresh.unwrap_or(false),
    }
}

/// GET trang của một luồng. Chưa có luồng thì để Kratos tạo luồng mới.
pub async fn show_flow(
    kind: FlowKind,
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(q): Query<FlowQuery>,
    headers: HeaderMap,
) -> Response {
    let Some(id) = q.flow.clone() else {
        return redirect(
            state
                .kratos
                .browser_init_url(kind, &init_options(&q))
                .as_str(),
            &[],
        );
    };
    match state.kratos.get_flow(kind, &id, cookie(&headers)).await {
        Err(e) => unavailable(lang, e),
        Ok(r) if r.status == StatusCode::OK => {
            let challenge = kind == FlowKind::Login
                && login_identifier_from_flow(&r.body).is_some_and(|id| {
                    state
                        .throttle
                        .status(&id, Instant::now())
                        .challenge_required
                });
            flow_page(&state, lang, kind, &r.body, challenge)
        }
        // Luồng hết hạn, không tồn tại, hoặc thiếu cookie CSRF: bắt đầu luồng mới.
        Ok(r) if matches!(r.status.as_u16(), 403 | 404 | 410) => redirect(
            state
                .kratos
                .browser_init_url(kind, &InitOptions::default())
                .as_str(),
            &[],
        ),
        Ok(r) => {
            tracing::warn!(status = %r.status, kind = kind.path(), "Kratos trả mã không mong đợi khi lấy luồng");
            error_page(lang, lang.t("error.form"))
        }
    }
}

fn login_identifier_from_flow(flow: &Value) -> Option<String> {
    flow["ui"]["nodes"]
        .as_array()?
        .iter()
        .find(|n| n["attributes"]["name"] == "identifier")
        .and_then(|n| n["attributes"]["value"].as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn field<'a>(form: &'a [(String, String)], name: &str) -> Option<&'a str> {
    form.iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// POST biểu mẫu của một luồng.
pub async fn submit_flow(
    kind: FlowKind,
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(q): Query<FlowQuery>,
    client: ClientInfo,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(id) = q.flow else {
        return redirect(&format!("/{}", kind.path()), &[]);
    };
    let mut form: Vec<(String, String)> = form_urlencoded::parse(&body).into_owned().collect();
    let challenge_answer = field(&form, challenge::FIELD).map(str::to_owned);
    // Vai trò chọn khi đăng ký (role-at-registration).
    let role_choice = (kind == FlowKind::Registration).then(|| RoleChoice::from_form(&form));
    // Trường của V-Eco không được chuyển tới Kratos.
    form.retain(|(k, _)| !k.starts_with("feco_"));
    let cookie = cookie(&headers);

    // --- Đăng ký: lựa chọn vai trò sai thì không tạo tài khoản, hiện lại trang với lỗi.
    if let Some(choice) = &role_choice {
        if let Err(role_error) = choice.validate() {
            return match state.kratos.get_flow(kind, &id, cookie).await {
                Ok(r) if r.status == StatusCode::OK => {
                    let mut flow = r.body;
                    keep_values(&mut flow, &form);
                    flow_page_with(&state, lang, kind, &flow, false, choice, Some(role_error))
                }
                Ok(_) => redirect(
                    state
                        .kratos
                        .browser_init_url(kind, &InitOptions::default())
                        .as_str(),
                    &[],
                ),
                Err(e) => unavailable(lang, e),
            };
        }
    }

    // --- Đăng nhập bằng mật khẩu: làm chậm và thử thách chống bot trước khi chuyển tới Kratos.
    let identifier = (kind == FlowKind::Login)
        .then(|| field(&form, "identifier").map(str::to_owned))
        .flatten();
    if let Some(ident) = &identifier {
        let status = state.throttle.status(ident, Instant::now());
        if status.challenge_required
            && !state
                .challenge
                .verify(challenge_answer.as_deref(), client.ip.as_deref())
                .await
        {
            return match state.kratos.get_flow(kind, &id, cookie).await {
                Ok(r) if r.status == StatusCode::OK => {
                    let mut flow = r.body;
                    if let Some(msgs) = flow["ui"]["messages"].as_array_mut() {
                        msgs.push(serde_json::json!({
                            "id": 0, "type": "error", "text": lang.t("challenge.needed")
                        }));
                    }
                    flow_page(&state, lang, kind, &flow, true)
                }
                Ok(_) => redirect(
                    state
                        .kratos
                        .browser_init_url(kind, &InitOptions::default())
                        .as_str(),
                    &[],
                ),
                Err(e) => unavailable(lang, e),
            };
        }
        if !status.delay.is_zero() {
            tokio::time::sleep(status.delay).await;
        }
    }

    let r = match state.kratos.submit(kind, &id, cookie, &form, &client).await {
        Ok(r) => r,
        Err(e) => return unavailable(lang, e),
    };
    let req = SubmitContext {
        kind,
        form: &form,
        identifier: identifier.as_deref(),
        client: &client,
        cookie,
        role: role_choice.as_ref(),
    };
    handle_submit_response(&state, lang, &req, r).await
}

/// Địa chỉ Kratos muốn đưa trình duyệt tới sau khi đăng nhập (`return_to`), nếu nó
/// nằm trong chính veco-server.
fn post_login_target(state: &AppState, body: &Value) -> Option<String> {
    body["continue_with"]
        .as_array()?
        .iter()
        .find(|c| c["action"] == "redirect_browser_to")
        .and_then(|c| c["redirect_browser_to"].as_str())
        .filter(|to| to.starts_with(state.public_url.as_str()))
        .map(str::to_owned)
}

/// Yêu cầu đã gửi tới Kratos, dùng khi xử lý phản hồi.
struct SubmitContext<'a> {
    kind: FlowKind,
    form: &'a [(String, String)],
    identifier: Option<&'a str>,
    client: &'a ClientInfo,
    cookie: Option<&'a str>,
    /// Vai trò chọn trên trang đăng ký.
    role: Option<&'a RoleChoice>,
}

async fn handle_submit_response(
    state: &Arc<AppState>,
    lang: Lang,
    req: &SubmitContext<'_>,
    r: KratosResponse,
) -> Response {
    let SubmitContext {
        kind,
        form,
        identifier,
        client,
        cookie,
        role,
    } = *req;
    let no_role = RoleChoice::default();
    let role = role.unwrap_or(&no_role);
    let pending_role = role.needs_approval();
    let msg_ids = r.message_ids();
    match (r.status.as_u16(), kind) {
        (200, FlowKind::Login) => {
            if let Some(ident) = identifier {
                state.throttle.reset(ident);
            }
            let mut target = post_login_target(state, &r.body).unwrap_or_else(|| "/".into());
            let session = r.body["session"].clone();
            let subject = session["identity"]["id"]
                .as_str()
                .and_then(|s| s.parse::<uuid::Uuid>().ok());
            if let Some(subject) = subject {
                audit::record(
                    &state.db,
                    Actor::User(subject),
                    "auth.login",
                    Some(&subject.to_string()),
                    client.ip.as_deref(),
                    serde_json::json!({
                        "aal": session["authenticator_assurance_level"],
                        "methods": session["authentication_methods"].as_array().map(|m| m.iter().map(|x| x["method"].clone()).collect::<Vec<_>>()),
                    }),
                )
                .await;
            }
            // Spec platform-security: báo khi đăng nhập từ thiết bị hoặc quốc gia mới.
            let st = state.clone();
            let s2 = session.clone();
            tokio::spawn(async move {
                if let Err(e) = alerts::on_login(&st, &s2).await {
                    tracing::error!(error = %e, "không kiểm tra được thiết bị đăng nhập");
                }
            });
            // Spec: đăng nhập lại trong 30 ngày chờ thì hủy yêu cầu xóa tài khoản.
            if let Some(id) = r.body["session"]["identity"]["id"].as_str() {
                match account::cancel_deletion_if_pending(&state.kratos, id).await {
                    Ok(true) => {
                        target = "/account?notice=deletion_cancelled".into();
                        if let Some(subject) = subject {
                            audit::record(
                                &state.db,
                                Actor::User(subject),
                                "account.deletion_cancelled",
                                Some(id),
                                client.ip.as_deref(),
                                serde_json::json!({}),
                            )
                            .await;
                        }
                    }
                    Ok(false) => {}
                    Err(e) => {
                        tracing::error!(error = %e, "không kiểm tra được yêu cầu xóa tài khoản")
                    }
                }
            }
            redirect(&target, &r.set_cookies)
        }
        (200, FlowKind::Registration) => {
            let email = field(form, "traits.email").unwrap_or_default();
            // Vai trò khác Người dùng phổ thông: yêu cầu chờ quản trị viên duyệt.
            let subject = r.body["identity"]["id"]
                .as_str()
                .and_then(|s| s.parse::<uuid::Uuid>().ok());
            if let (Some(wanted), Some(subject)) = (pending_role, subject) {
                if let Err(e) = crate::roles::request_role(
                    state,
                    subject,
                    email,
                    wanted,
                    crate::roles::REGISTRATION_NOTE,
                    role.organization().as_ref(),
                )
                .await
                {
                    tracing::error!(error = %e, "không tạo được yêu cầu vai trò lúc đăng ký");
                }
            }
            with_cookies(
                registration_sent_page(lang, email, pending_role),
                &r.set_cookies,
            )
        }
        (200, FlowKind::Settings) => {
            // Spec platform-security, "Nhật ký kiểm toán": đổi thông tin bảo mật.
            if let Ok(Whoami::Session(s)) = state.kratos.whoami(cookie).await {
                if let Some(subject) = s["identity"]["id"].as_str().and_then(|v| v.parse().ok()) {
                    let method = field(form, "method").unwrap_or_default();
                    let action = if method == "profile" {
                        "account.profile_changed"
                    } else {
                        "account.security_changed"
                    };
                    audit::record(
                        &state.db,
                        Actor::User(subject),
                        action,
                        s["identity"]["id"].as_str(),
                        client.ip.as_deref(),
                        serde_json::json!({"method": method}),
                    )
                    .await;
                }
            }
            with_cookies(flow_page(state, lang, kind, &r.body, false), &r.set_cookies)
        }
        (200, _) => with_cookies(flow_page(state, lang, kind, &r.body, false), &r.set_cookies),
        (400, FlowKind::Registration) if msg_ids.contains(&ids::DUPLICATE_IDENTIFIER) => {
            let email = field(form, "traits.email").unwrap_or_default().to_owned();
            notify_registration_attempt(state, email.clone());
            with_cookies(
                registration_sent_page(lang, &email, pending_role),
                &r.set_cookies,
            )
        }
        (400, FlowKind::Login) => {
            let mut challenge = false;
            if let (Some(ident), true) = (identifier, msg_ids.contains(&ids::CREDENTIALS_INVALID)) {
                audit::record(
                    &state.db,
                    Actor::Anonymous,
                    "auth.login_failed",
                    None,
                    client.ip.as_deref(),
                    serde_json::json!({"identifier_hash": audit::hash_identifier(ident)}),
                )
                .await;
                let n = state.throttle.record_failure(ident, Instant::now());
                challenge = n >= state.throttle.policy().challenge_after;
                if state.throttle.crossed_threshold(n) {
                    notify_failed_logins(state, ident.to_owned());
                }
            }
            with_cookies(
                flow_page(state, lang, kind, &r.body, challenge),
                &r.set_cookies,
            )
        }
        (400, _) => with_cookies(
            flow_page_with(state, lang, kind, &r.body, false, role, None),
            &r.set_cookies,
        ),
        (410, _) => redirect(
            state
                .kratos
                .browser_init_url(kind, &InitOptions::default())
                .as_str(),
            &r.set_cookies,
        ),
        (status, _) if follow_kratos_redirect(status, &r.body).is_some() => redirect(
            follow_kratos_redirect(status, &r.body).unwrap_or_default(),
            &r.set_cookies,
        ),
        (422, _) => error_page(lang, lang.t("error.submit")),
        (status, _) => {
            tracing::warn!(status, kind = kind.path(), body = %r.body, "Kratos trả mã không mong đợi");
            with_cookies(error_page(lang, lang.t("error.submit")), &r.set_cookies)
        }
    }
}

/// Địa chỉ Kratos yêu cầu trình duyệt đi tiếp thay vì trả kết quả: 422
/// (`browser_location_change_required`) và 403 `session_refresh_required`, khi phiên đăng nhập cũ
/// hơn `privileged_session_max_age` mà người dùng đổi cài đặt bảo mật (bật xác thực hai lớp, đổi
/// mật khẩu): Kratos gửi tới bước nhập lại mật khẩu rồi quay về cài đặt. Trước đây 403 hiện "Không
/// hoàn tất được yêu cầu" và không có cách đi tiếp. Mã khác, hoặc 403 không kèm địa chỉ (ví dụ lỗi
/// CSRF), không có địa chỉ để đi.
fn follow_kratos_redirect(status: u16, body: &Value) -> Option<&str> {
    if matches!(status, 403 | 422) {
        body["redirect_browser_to"].as_str()
    } else {
        None
    }
}

/// Gửi email cảnh báo cho chủ tài khoản khi chạm ngưỡng đăng nhập sai. Chạy nền để
/// thời gian phản hồi không cho biết tài khoản có tồn tại hay không.
fn notify_failed_logins(state: &Arc<AppState>, identifier: String) {
    let state = state.clone();
    tokio::spawn(async move {
        match state.kratos.identity_exists(&identifier).await {
            Ok(true) => {
                let (subject, body) = templates::failed_logins(state.public_url.as_str());
                if let Err(e) = state.mailer.send(&identifier, &subject, &body).await {
                    tracing::error!(error = %e, "không gửi được email cảnh báo đăng nhập sai");
                }
            }
            Ok(false) => {}
            Err(e) => tracing::error!(error = %e, "không kiểm tra được tài khoản"),
        }
    });
}

fn notify_registration_attempt(state: &Arc<AppState>, email: String) {
    let state = state.clone();
    tokio::spawn(async move {
        let (subject, body) = templates::registration_attempt(state.public_url.as_str());
        if let Err(e) = state.mailer.send(&email, &subject, &body).await {
            tracing::error!(error = %e, "không gửi được email báo đăng ký trùng");
        }
    });
}

/// Trang chủ: cho biết đã đăng nhập chưa và email đã xác minh chưa.
/// GET /: trang chủ (landing) cho mọi người, kể cả đã đăng nhập. Hồ sơ ở `/account`.
pub async fn home(State(state): State<Arc<AppState>>, lang: Lang) -> Response {
    render(
        HomePage {
            i18n: lang,
            user: None,
            notices: Vec::new(),
            featured: crate::store_web::featured(&state, lang).await,
            notify_prefs: Vec::new(),
            csrf: String::new(),
        },
        lang,
    )
}

/// GET /account: trang hồ sơ của người đã đăng nhập; chưa đăng nhập thì sang trang đăng nhập.
pub async fn account(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(q): Query<HomeQuery>,
    headers: HeaderMap,
) -> Response {
    let notices = match q.notice.as_deref() {
        Some("deletion_cancelled") => vec![Msg::success(lang.t("home.deletion_cancelled"))],
        Some("notify_saved") => vec![Msg::success(lang.t("notify.saved"))],
        _ => vec![],
    };
    match state.kratos.whoami(cookie(&headers)).await {
        Err(e) => unavailable(lang, e),
        Ok(Whoami::NeedsSecondFactor(to)) => redirect(&to, &[]),
        Ok(Whoami::Anonymous) => redirect("/login", &[]),
        Ok(Whoami::Session(session)) => {
            let notify_prefs = match session["identity"]["id"]
                .as_str()
                .and_then(|s| s.parse().ok())
            {
                Some(subject) => crate::notifications::prefs(&state, lang, subject).await,
                None => Vec::new(),
            };
            let (csrf, set) = crate::csrf::issue(&headers, state.public_url.scheme() == "https");
            let res = render(
                HomePage {
                    i18n: lang,
                    user: Some(crate::profile::load(&state, lang, &session).await),
                    notices,
                    featured: Vec::new(),
                    notify_prefs,
                    csrf,
                },
                lang,
            );
            with_cookies(res, &set.into_iter().collect::<Vec<_>>())
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct AfterLoginQuery {
    pub next: Option<String>,
}

/// Đích sau đăng nhập: chỉ nhận đường dẫn trong V-Eco, còn lại về trang chủ.
pub(crate) fn safe_next(public_url: &url::Url, next: Option<&str>) -> String {
    let Some(next) = next.filter(|n| !n.is_empty()) else {
        return "/".into();
    };
    if let Some(rest) = next.strip_prefix(public_url.as_str()) {
        return format!("/{rest}");
    }
    let local = next.starts_with('/') && !next.starts_with("//") && !next.contains('\\');
    if local {
        next.to_owned()
    } else {
        "/".into()
    }
}

/// Phiên vừa xác thực (trong 5 phút) bằng Google/GitHub: trả phương thức `oidc` của phiên.
fn fresh_oidc_method(session: &Value, now: std::time::SystemTime) -> Option<&Value> {
    let at = session["authenticated_at"]
        .as_str()
        .and_then(account::parse_rfc3339)?;
    let age = now.duration_since(at).unwrap_or_default();
    if age > std::time::Duration::from_secs(300) {
        return None;
    }
    session["authentication_methods"]
        .as_array()?
        .iter()
        .find(|m| m["method"] == "oidc")
}

/// Tài khoản vừa được tạo (trong 10 phút), ví dụ ngay lần đầu đăng ký bằng Google.
fn new_identity(session: &Value, now: std::time::SystemTime) -> bool {
    session["identity"]["created_at"]
        .as_str()
        .and_then(account::parse_rfc3339)
        .is_some_and(|at| {
            now.duration_since(at).unwrap_or_default() <= std::time::Duration::from_secs(600)
        })
}

/// GET /auth/after-login?next=: đích của mọi luồng đăng nhập và đăng ký (thay đổi
/// oidc-login-and-token-reuse, design O3). Đăng nhập bằng Google/GitHub đi thẳng qua
/// Kratos, nên nhật ký kiểm toán, báo thiết bị mới và hủy yêu cầu xóa tài khoản làm ở đây,
/// mỗi phiên một lần. Đăng nhập bằng mật khẩu đã làm các việc này lúc gửi biểu mẫu.
pub async fn after_login(
    State(state): State<Arc<AppState>>,
    Query(q): Query<AfterLoginQuery>,
    client: ClientInfo,
    headers: HeaderMap,
) -> Response {
    let mut next = safe_next(&state.public_url, q.next.as_deref());
    let session = match state.kratos.whoami(cookie(&headers)).await {
        Ok(Whoami::Session(s)) => s,
        Ok(Whoami::NeedsSecondFactor(to)) => return redirect(&to, &[]),
        _ => return redirect(&next, &[]),
    };
    let Some(method) = fresh_oidc_method(&session, std::time::SystemTime::now()) else {
        return redirect(&next, &[]);
    };
    let (Some(session_id), Some(subject)) = (
        session["id"].as_str(),
        session["identity"]["id"]
            .as_str()
            .and_then(|s| s.parse::<uuid::Uuid>().ok()),
    ) else {
        return redirect(&next, &[]);
    };
    let done: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM audit_log WHERE action = 'auth.login' AND details->>'session' = $1)",
    )
    .bind(session_id)
    .fetch_one(&state.db)
    .await
    .unwrap_or(true);
    if done {
        return redirect(&next, &[]);
    }
    audit::record(
        &state.db,
        Actor::User(subject),
        "auth.login",
        Some(&subject.to_string()),
        client.ip.as_deref(),
        serde_json::json!({
            "aal": session["authenticator_assurance_level"],
            "methods": ["oidc"],
            "provider": method["provider"],
            "session": session_id,
        }),
    )
    .await;
    let st = state.clone();
    let s2 = session.clone();
    tokio::spawn(async move {
        if let Err(e) = alerts::on_login(&st, &s2).await {
            tracing::error!(error = %e, "không kiểm tra được thiết bị đăng nhập");
        }
    });
    match account::cancel_deletion_if_pending(&state.kratos, &subject.to_string()).await {
        Ok(true) => {
            audit::record(
                &state.db,
                Actor::User(subject),
                "account.deletion_cancelled",
                Some(&subject.to_string()),
                client.ip.as_deref(),
                serde_json::json!({}),
            )
            .await;
            next = "/account?notice=deletion_cancelled".into();
        }
        Ok(false) => {}
        Err(e) => tracing::error!(error = %e, "không kiểm tra được yêu cầu xóa tài khoản"),
    }
    // Đăng ký bằng Google/GitHub không hỏi vai trò: lần đầu (tài khoản mới, vai trò mặc định,
    // chưa từng xin vai trò) mời chọn vai trò, có nút bỏ qua (QUESTIONS 226).
    if new_identity(&session, std::time::SystemTime::now())
        && crate::roles::role_of(&state.db, subject).await.ok()
            == Some(crate::roles::PlatformRole::User)
        && matches!(
            crate::roles::latest_request(&state.db, subject).await,
            Ok(None)
        )
    {
        let to: String = url::form_urlencoded::byte_serialize(next.as_bytes()).collect();
        next = format!("/account/role?welcome=1&next={to}");
    }
    redirect(&next, &[])
}

pub async fn logout(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
) -> Response {
    match state.kratos.logout_url(cookie(&headers)).await {
        Ok(Some(url)) => redirect(&url, &[]),
        Ok(None) => redirect("/", &[]),
        Err(e) => unavailable(lang, e),
    }
}

pub async fn error(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(q): Query<ErrorQuery>,
) -> Response {
    let Some(id) = q.id else {
        return error_page(lang, lang.t("error.generic"));
    };
    match state.kratos.error(&id).await {
        Ok(e) => {
            tracing::warn!(error = %e, "lỗi tự phục vụ của Kratos");
            let reason = e["error"]["reason"]
                .as_str()
                .or_else(|| e["error"]["message"].as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| lang.t("error.generic").to_owned());
            error_page(lang, &reason)
        }
        Err(err) => unavailable(lang, err),
    }
}

/// GET /lang/{vi|en|ja}?next=/đường-dẫn — đổi ngôn ngữ giao diện (lưu cookie 1 năm). Không có
/// `next` thì quay lại trang trước (Referer cùng nguồn).
pub async fn set_lang(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(code): Path<String>,
    Query(q): Query<LangQuery>,
) -> Response {
    lang_redirect(
        &code,
        q.next
            .or_else(|| crate::ui_prefs::referer_path(&state, &headers)),
    )
}

fn lang_redirect(code: &str, next: Option<String>) -> Response {
    let lang = Lang::parse(code).unwrap_or_default();
    // Chỉ quay về đường dẫn nội bộ, tránh chuyển hướng mở.
    let next = next
        .filter(|n| crate::ui_prefs::safe_local_path(n).is_some())
        .unwrap_or_else(|| "/".into());
    let cookie = format!(
        "{}={}; Path=/; Max-Age=31536000; SameSite=Lax",
        i18n::COOKIE,
        lang.code()
    );
    redirect(
        &next,
        &[HeaderValue::from_str(&cookie).expect("cookie hợp lệ")],
    )
}

#[cfg(test)]
mod tests {

    /// Bước chọn vai trò chỉ mời tài khoản vừa tạo trong 10 phút.
    #[test]
    fn new_identity_only_within_ten_minutes() {
        let now = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000);
        let at = |secs_ago: u64| {
            let t = time::OffsetDateTime::from(now - std::time::Duration::from_secs(secs_ago));
            serde_json::json!({"identity": {"created_at": t.format(&time::format_description::well_known::Rfc3339).unwrap()}})
        };
        assert!(new_identity(&at(30), now));
        assert!(!new_identity(&at(3600), now));
        assert!(!new_identity(&serde_json::json!({"identity": {}}), now));
    }

    use super::*;
    use serde_json::json;

    /// Trang hồ sơ (/account) dùng chung khung khu tài khoản với các trang cài đặt.
    #[test]
    fn profile_page_uses_account_shell() {
        use crate::profile::{Profile, Stat};
        let stat = |id, label, value: &str, href| Stat {
            id,
            label,
            value: value.into(),
            href,
        };
        let page = HomePage {
            i18n: Lang::Vi,
            user: Some(Profile {
                name: "Quản trị viên V-Eco".into(),
                email: "admin@example.test".into(),
                verified: true,
                initials: "QV".into(),
                avatar: "#C7520B".into(),
                role: "Quản trị",
                role_code: "admin",
                member_since: "12/2026".into(),
                two_factor: Some(false),
                stats: vec![
                    stat("stat-apps", "Ứng dụng", "3", "/library"),
                    stat("stat-sessions", "Thiết bị đang đăng nhập", "1", "/sessions"),
                ],
                developer: true,
                admin: true,
            }),
            notices: Vec::new(),
            featured: Vec::new(),
            notify_prefs: Vec::new(),
            csrf: String::new(),
        }
        .render()
        .unwrap();
        if let Ok(dir) = std::env::var("FECO_PREVIEW_DIR") {
            std::fs::write(format!("{dir}/account.html"), &page).unwrap();
        }
        assert!(page.contains(r#"href="/account" aria-current="page""#));
        assert!(page.contains(r#"class="acct-nav""#));
        assert!(page.contains(r#"id="profile-stats""#));
    }

    /// Trang cài đặt tài khoản: khung khu tài khoản, hồ sơ đứng trước mật khẩu,
    /// mỗi nhóm một thẻ có mô tả, vẫn giữ `form[data-group]` và id ô.
    #[test]
    fn settings_page_uses_account_shell() {
        let flow = json!({"id": "s1", "ui": {"nodes": [
            {"type": "input", "group": "default", "attributes": {"name": "csrf_token", "type": "hidden", "value": "tok"}},
            {"type": "input", "group": "profile", "attributes": {"name": "traits.email", "type": "email", "value": "a@b.c"}, "meta": {"label": {"id": 1070002, "text": "Email"}}},
            {"type": "input", "group": "profile", "attributes": {"name": "traits.name", "type": "text", "value": "Lan"}, "meta": {"label": {"text": "Tên hiển thị"}}},
            {"type": "input", "group": "profile", "attributes": {"name": "method", "type": "submit", "value": "profile"}, "meta": {"label": {"id": 1070003, "text": "Save"}}},
            {"type": "input", "group": "password", "attributes": {"name": "password", "type": "password"}, "meta": {"label": {"id": 1070001, "text": "Password"}}},
            {"type": "input", "group": "password", "attributes": {"name": "method", "type": "submit", "value": "password"}, "meta": {"label": {"id": 1070003, "text": "Save"}}},
            {"type": "img", "group": "totp", "attributes": {"id": "totp_qr", "src": "data:image/png;base64,AAAA"}},
            {"type": "text", "group": "totp", "attributes": {"id": "totp_secret_key", "text": {"id": 1050006, "text": "JBSWY3DPEHPK3PXP", "context": {"secret": "JBSWY3DPEHPK3PXP"}}}, "meta": {"label": {"id": 1050017, "text": "secret"}}},
            {"type": "input", "group": "totp", "attributes": {"name": "totp_code", "type": "text"}, "meta": {"label": {"id": 1070006, "text": "Verify code"}}},
            {"type": "input", "group": "totp", "attributes": {"name": "method", "type": "submit", "value": "totp"}, "meta": {"label": {"id": 1070003, "text": "Save"}}}
        ]}});
        let page = FlowPage {
            i18n: Lang::Vi,
            view: flow_view(Lang::Vi, FlowKind::Settings, &flow),
            challenge: None,
            links: links_for(Lang::Vi, FlowKind::Settings),
        }
        .render()
        .unwrap();
        if let Ok(dir) = std::env::var("FECO_PREVIEW_DIR") {
            std::fs::write(format!("{dir}/settings.html"), &page).unwrap();
        }
        assert!(page.contains(r#"href="/settings" aria-current="page""#));
        let profile = page.find(r#"data-group="profile""#).unwrap();
        let password = page.find(r#"data-group="password""#).unwrap();
        assert!(profile < password, "hồ sơ phải đứng trước mật khẩu");
        assert!(page.contains(r#"id="f-password-password""#));
        assert!(page.contains(r#"id="totp_secret_key""#));
        assert!(page.contains(Lang::Vi.t("settings.desc.password")));
    }

    fn product(
        slug: &str,
        name: &str,
        shots: Vec<crate::upcoming::Shot>,
    ) -> crate::upcoming::Product {
        crate::upcoming::Product {
            slug: slug.into(),
            name: name.into(),
            developer: "VietSoft".into(),
            tint: "#7C3AED".into(),
            icon: None,
            tagline: "Lịch và lịch hẹn".into(),
            intro: Vec::new(),
            groups: Vec::new(),
            shots,
        }
    }

    /// Spec platform-support "Trang chào theo bố cục chương", scenario "Ảnh sản phẩm làm nền slide":
    /// app có ảnh vị trí 0 thì slide dùng ảnh đó làm nền, app không có ảnh dùng nền đồng.
    #[test]
    fn landing_slides_use_the_first_screenshot_as_background() {
        let shot = crate::upcoming::Shot {
            position: 0,
            src: crate::upcoming::shot_url("vietcalendar", 0, None),
            width: 1600,
            height: 1000,
            alt: String::new(),
        };
        let page = HomePage {
            i18n: Lang::Vi,
            user: None,
            notices: Vec::new(),
            featured: vec![
                crate::store_web::upcoming_card(
                    Lang::Vi,
                    &product("vietcalendar", "VietCalendar", vec![shot]),
                ),
                crate::store_web::upcoming_card(
                    Lang::Vi,
                    &product("vietmail", "VietMail", Vec::new()),
                ),
            ],
            notify_prefs: Vec::new(),
            csrf: String::new(),
        };
        let html = page.render().unwrap();
        // 2 app; slide "App của bạn ở đây" tạm ẩn (thay đổi hide-developer-nav); bộ đếm "01 / 02".
        assert_eq!(
            html.matches(r#"<div class="lp-slide""#).count(),
            2,
            "{html}"
        );
        assert!(html.contains("<b>01</b> / 02"));
        assert!(!html.contains("/developer"), "{html}");
        let cal = &html[html.find(r#"data-app="vietcalendar""#).unwrap()
            ..html.find(r#"data-app="vietmail""#).unwrap()];
        assert!(
            cal.contains(r#"class="lp-show__bg" src="/upcoming/vietcalendar/shots/0""#),
            "{cal}"
        );
        let mail = &html[html.find(r#"data-app="vietmail""#).unwrap()..];
        let mail = &mail[..mail.find("</a></div>").unwrap()];
        assert!(
            !mail.contains("lp-show__bg") && mail.contains(r#"<span class="lp-drum""#),
            "{mail}"
        );
        // Carousel và hiệu ứng cuộn chạy bằng /landing.js; không có JS thì các slide vẫn là liên kết thường.
        assert!(html.contains(r#"<script src="/landing.js" defer>"#));
        assert!(html.contains(r#"href="/upcoming/vietcalendar""#));
        // Nút tạm dừng có nhãn cho cả hai trạng thái.
        assert!(html.contains(r#"data-label-play="Tiếp tục tự chuyển""#));
    }

    /// Spec platform-support "Màu nhấn cam của web", scenario "Nút chính màu cam".
    #[test]
    fn web_accent_is_orange() {
        let css = include_str!("../templates/base.html");
        assert!(css.contains("--vs-cta:#C7520B;"));
        assert!(css.contains("--vs-btn:#C7520B;"));
        assert!(css.contains("--vs-primary-strong:#B44A08;"));
        assert!(css.contains("--vs-primary-strong:#FF9A57;"));
        assert!(
            !css.contains("--vs-cta:#4338CA;"),
            "không còn màu chàm cho nút"
        );
    }

    /// Carousel: 2 giây mỗi slide, dừng khi rê chuột vào dải slide (không phải cả carousel), tắt khi
    /// giảm chuyển động (scenario "Carousel tự chuyển và chạy vòng", "Rê chuột vào sản phẩm thì dừng",
    /// "Giảm chuyển động"). Hành vi chạy thật được kiểm bằng trình duyệt, xem tasks.md.
    #[test]
    fn landing_script_settings() {
        let js = include_str!("landing.js");
        assert!(js.contains("INTERVAL = 2000"));
        assert!(js.contains("track.addEventListener('mouseenter'"));
        assert!(!js.contains("root.addEventListener('mouseenter'"));
        assert!(js.contains("prefers-reduced-motion: reduce"));
    }

    #[test]
    fn identifier_is_read_from_login_flow() {
        let flow = json!({"ui": {"nodes": [
            {"attributes": {"name": "identifier", "value": "lan@example.com"}},
            {"attributes": {"name": "password"}}
        ]}});
        assert_eq!(
            login_identifier_from_flow(&flow).as_deref(),
            Some("lan@example.com")
        );
        assert_eq!(login_identifier_from_flow(&json!({})), None);
    }

    /// Đổi cài đặt bảo mật khi phiên đã cũ: theo địa chỉ nhập lại mật khẩu của Kratos (403
    /// `session_refresh_required`), như 422. 403 không kèm địa chỉ và mã khác thì không.
    #[test]
    fn kratos_redirects_are_followed_for_refresh_and_location_change() {
        let to = "https://id.example/.ory/kratos/self-service/login/browser?refresh=true";
        let refresh =
            json!({"error": {"id": "session_refresh_required"}, "redirect_browser_to": to});
        assert_eq!(follow_kratos_redirect(403, &refresh), Some(to));
        assert_eq!(
            follow_kratos_redirect(422, &json!({"redirect_browser_to": to})),
            Some(to)
        );
        assert_eq!(
            follow_kratos_redirect(403, &json!({"error": {"id": "security_csrf_violation"}})),
            None
        );
        assert_eq!(
            follow_kratos_redirect(500, &json!({"redirect_browser_to": to})),
            None
        );
        assert_eq!(
            follow_kratos_redirect(400, &json!({"redirect_browser_to": to})),
            None
        );
    }

    #[test]
    fn only_aal2_is_passed_through() {
        let q = FlowQuery {
            aal: Some("aal3".into()),
            ..Default::default()
        };
        assert_eq!(init_options(&q).aal, None);
        let q = FlowQuery {
            aal: Some("aal2".into()),
            ..Default::default()
        };
        assert_eq!(init_options(&q).aal.as_deref(), Some("aal2"));
    }

    #[test]
    fn set_lang_rejects_open_redirects() {
        let res = lang_redirect("en", Some("//evil.example".into()));
        assert_eq!(res.headers()["location"], "/");
        assert!(res.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .starts_with("feco_lang=en"));
        let res = lang_redirect("vi", Some("/settings".into()));
        assert_eq!(res.headers()["location"], "/settings");
        // `?next=/%09/evil.example`: trình duyệt bỏ tab thành `//evil.example`.
        let res = lang_redirect("vi", Some("/\t/evil.example".into()));
        assert_eq!(res.headers()["location"], "/");
    }
}
