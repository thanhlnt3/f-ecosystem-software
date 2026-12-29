//! Trang web và API của cổng nhà phát triển (spec developer-portal).
//!
//! Web (phiên đăng nhập V-Eco): `/developer`, `/developer/apps/{id}` và các biểu mẫu của chúng.
//! API cho CLI `v-dev` (token nhà phát triển `Authorization: Bearer fdev_...`):
//! - `POST /v1/dev/apps/{app}/versions`: thân là `f-app.toml` → phiên bản nháp.
//! - `PUT /v1/dev/versions/{id}/packages/{platform}`: thân là gói zip, header `X-Feco-Sha256`.
//! - `PUT /v1/dev/versions/{id}/source`: thân là zip mã nguồn (tối đa 200 MB), header
//!   `X-Feco-Sha256` (thay đổi chat-and-source-scan).
//! - `POST /v1/dev/versions/{id}/submit`: gửi duyệt → trạng thái `pending_review`.
//!
//! API cho launcher và app: `GET /v1/catalog/{id}/update` (phát hành dần),
//! `POST /v1/apps/crashes` (app báo lỗi khi chạy, bằng access token của app).

use std::sync::Arc;

use askama::Template;
use axum::{
    body::{Body, Bytes},
    extract::{Multipart, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use futures_util::StreamExt;
use serde::Deserialize;
use sha2::Digest;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::{
    api::{api_error, bearer},
    connected::current_subject,
    csrf,
    developer::{self as dev, DevApp, DevError, DevResult, Membership, Problem, Role},
    i18n::Lang,
    views::Msg,
    AppState,
};

pub struct MemberView {
    pub email: String,
    pub role: String,
    pub active: bool,
}

pub struct InviteView {
    pub account: String,
    pub name: String,
    pub role: String,
}

#[derive(Template)]
#[template(path = "developer.html")]
struct HomePage {
    i18n: Lang,
    messages: Vec<Msg>,
    csrf: String,
    /// Bí mật chỉ hiện một lần (token CLI, client secret).
    secret: Option<String>,
    /// Chưa đủ điều kiện (email chưa xác minh hoặc chưa bật xác thực hai lớp).
    blocked: bool,
    /// Chưa có vai trò Lập trình viên (thay đổi platform-roles).
    needs_role: bool,
    platform_role: String,
    /// Yêu cầu quyền gần nhất: "pending", "rejected" hoặc rỗng.
    request_status: String,
    request_note: String,
    registered: bool,
    invitations: Vec<InviteView>,
    agreement_version: &'static str,
    agreement_current: bool,
    suspended: bool,
    name: String,
    organization: bool,
    role: String,
    can_manage: bool,
    can_edit: bool,
    domain: String,
    domain_verified: bool,
    txt_record: String,
    members: Vec<MemberView>,
    apps: Vec<DevApp>,
    /// Danh sách app kèm phiên bản mới nhất và nguồn (trang bắt đầu khi đã có app).
    app_rows: Vec<AppRow>,
    /// Hộp thoại "Nộp app" (thay đổi repo-linked-submission): mở được khi có quyền sửa và đã
    /// chấp nhận thỏa thuận hiện hành.
    can_submit: bool,
    submit: SubmitForm,
    platforms: &'static [&'static str],
}

/// Nền tảng có ô tệp trong hộp thoại "Nộp app" (mọi tổ hợp `os`-`arch` của manifest).
pub const SUBMIT_PLATFORMS: &[&str] = &[
    "windows-x64",
    "windows-arm64",
    "macos-x64",
    "macos-arm64",
    "linux-x64",
    "linux-arm64",
];

/// Giá trị đã nhập của hộp thoại "Nộp app", giữ lại khi báo lỗi (trừ token và tệp).
#[derive(Default)]
pub struct SubmitForm {
    /// Mở sẵn hộp thoại khi dựng trang (sau một lần nộp lỗi).
    pub open: bool,
    pub repo_url: String,
    pub branch: String,
    pub asset_pattern: String,
    pub name: String,
    pub description: String,
    /// Trường bị lỗi (`repo_link::field_of`), rỗng nếu lỗi chung.
    pub field: String,
    pub error: String,
}

impl SubmitForm {
    /// Lỗi của `field`, nếu có (để hiện cạnh trường).
    pub fn error_for(&self, field: &str) -> &str {
        if self.field == field {
            &self.error
        } else {
            ""
        }
    }

    /// Lỗi không gắn với ô nhập nào (manifest, lỗi hệ thống): hiện đầu hộp thoại.
    pub fn general_error(&self) -> &str {
        match self.field.as_str() {
            "" | "manifest" => &self.error,
            _ => "",
        }
    }
}

pub struct VersionView {
    pub id: String,
    pub version: String,
    pub status: String,
    pub platforms: String,
    pub missing: Vec<String>,
    pub draft: bool,
    pub note: String,
    pub appealable: bool,
    /// Đang chờ hàng đợi ký (thay đổi blob-storage-for-distribution, B3.1).
    pub releasing: bool,
    /// Đã duyệt, chờ quản trị V-Eco phát hành (thay đổi repo-linked-submission).
    pub awaiting_release: bool,
    /// Thời điểm phát hành (UTC), rỗng nếu chưa.
    pub released_at: String,
    /// Báo cáo quét mã nguồn (thay đổi chat-and-source-scan).
    pub source: Option<crate::source_scan::SourceView>,
}

#[derive(Template)]
#[template(path = "developer_app.html")]
struct AppPage {
    i18n: Lang,
    messages: Vec<Msg>,
    csrf: String,
    secret: Option<String>,
    app: DevApp,
    server_side: bool,
    redirects: String,
    versions: Vec<VersionView>,
    /// Có phiên bản đang chờ ký: trang tự tải lại mỗi 5 giây.
    releasing: bool,
    can_edit: bool,
    can_release: bool,
    can_delete: bool,
    installs: i64,
    active_7d: i64,
    active_30d: i64,
    crashes_30d: i64,
    rating: String,
    distribution: Vec<(String, i64)>,
    /// Giá trên Store (V-Coin), nhà phát triển đặt (thay đổi fcoin-wallet-and-marketplace).
    price_coin: i64,
    /// Liên kết repo (thay đổi repo-linked-submission), không có token hay khóa webhook.
    repo: Option<crate::repo_link::LinkView>,
}

fn html(
    t: impl Template,
    lang: Lang,
    status: StatusCode,
    set_cookie: Option<HeaderValue>,
) -> Response {
    let mut res = match t.render() {
        Ok(h) => (status, Html(h)).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "lỗi dựng trang");
            (StatusCode::INTERNAL_SERVER_ERROR, lang.t("error.render")).into_response()
        }
    };
    if let Some(c) = set_cookie {
        res.headers_mut().append(header::SET_COOKIE, c);
    }
    res
}

fn see_other(to: &str) -> Response {
    let mut res = StatusCode::SEE_OTHER.into_response();
    if let Ok(v) = HeaderValue::from_str(to) {
        res.headers_mut().insert(header::LOCATION, v);
    }
    res
}

fn text(lang: Lang, p: &Problem) -> String {
    match lang {
        Lang::Vi => p.vi.clone(),
        Lang::En | Lang::Ja | Lang::Fr => p.en.clone(),
    }
}

/// Thông báo và mã HTTP cho một lỗi; lỗi hệ thống được ghi nhật ký và thay bằng thông báo chung.
pub(crate) fn explain(lang: Lang, e: DevError) -> (StatusCode, Msg) {
    match e {
        DevError::Problem(p) => (p.status, Msg::error(text(lang, &p))),
        other => {
            tracing::error!(error = %other, "lỗi ở cổng nhà phát triển");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Msg::error(lang.t("error.unavailable")),
            )
        }
    }
}

fn role_label(lang: Lang, role: Role) -> String {
    match lang {
        Lang::Vi => role.label_vi().to_owned(),
        Lang::En | Lang::Ja | Lang::Fr => match role {
            Role::Owner => "Owner",
            Role::Admin => "Admin",
            Role::Developer => "Developer",
            Role::Viewer => "Viewer",
        }
        .to_owned(),
    }
}

/// Một dòng trong danh sách app của cổng nhà phát triển.
struct AppRow {
    app_id: String,
    name: String,
    /// Chữ cái đầu của tên, cho ô biểu tượng.
    initial: String,
    /// Phiên bản mới nhất; rỗng khi chưa có phiên bản.
    version: String,
    status: String,
    /// Lớp màu của nhãn trạng thái: `ok`, `warn`, `info`, `error` hoặc rỗng.
    tone: &'static str,
    /// "GitHub", "GitLab"… khi liên kết repo; rỗng khi tải lên tay.
    repo: String,
}

async fn app_rows(state: &AppState, lang: Lang, apps: &[DevApp]) -> DevResult<Vec<AppRow>> {
    let ids: Vec<&str> = apps.iter().map(|a| a.app_id.as_str()).collect();
    let latest: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT DISTINCT ON (app_id) app_id, version, status FROM app_versions
         WHERE app_id = ANY($1) ORDER BY app_id, created_at DESC",
    )
    .bind(&ids)
    .fetch_all(&state.db)
    .await?;
    let repos: Vec<(String, String)> =
        sqlx::query_as("SELECT app_id, provider FROM repo_links WHERE app_id = ANY($1)")
            .bind(&ids)
            .fetch_all(&state.db)
            .await?;
    Ok(apps
        .iter()
        .map(|a| {
            let (version, status) = latest
                .iter()
                .find(|l| l.0 == a.app_id)
                .map(|l| (l.1.clone(), l.2.as_str()))
                .unwrap_or_default();
            AppRow {
                app_id: a.app_id.clone(),
                name: a.name.clone(),
                initial: a
                    .name
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().collect())
                    .unwrap_or_default(),
                status: if version.is_empty() {
                    lang.t("dev.no_version_badge").to_owned()
                } else {
                    status_label(lang, status)
                },
                tone: match status {
                    "released" => "ok",
                    "approved" => "info",
                    "pending_review" => "warn",
                    "rejected" => "error",
                    _ => "",
                },
                version,
                repo: repos
                    .iter()
                    .find(|r| r.0 == a.app_id)
                    .and_then(|r| crate::repo_link::Provider::parse(&r.1))
                    .map(|p| p.label().to_owned())
                    .unwrap_or_default(),
            }
        })
        .collect())
}

fn status_label(lang: Lang, status: &str) -> String {
    lang.t(&format!("dev.status.{status}")).to_owned()
}

fn ok_message(lang: Lang, key: Option<&str>) -> Vec<Msg> {
    const KEYS: [&str; 15] = [
        "repo",
        "source",
        "price",
        "role_requested",
        "appealed",
        "registered",
        "agreement",
        "verified",
        "invited",
        "joined",
        "redirects",
        "manifest",
        "package",
        "submitted",
        "released",
    ];
    key.filter(|k| KEYS.contains(k))
        .map(|k| vec![Msg::success(lang.t(&format!("dev.ok.{k}")))])
        .unwrap_or_default()
}

#[derive(Debug, Default, Deserialize)]
pub struct OkQuery {
    pub ok: Option<String>,
}

async fn render_home(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    subject: Uuid,
    messages: Vec<Msg>,
    secret: Option<String>,
    status: StatusCode,
) -> Response {
    render_home_with(
        state,
        lang,
        headers,
        subject,
        messages,
        secret,
        status,
        SubmitForm::default(),
    )
    .await
}

#[allow(clippy::too_many_arguments)] // render_home kèm trạng thái hộp thoại "Nộp app"
async fn render_home_with(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    subject: Uuid,
    messages: Vec<Msg>,
    secret: Option<String>,
    status: StatusCode,
    submit: SubmitForm,
) -> Response {
    let result: DevResult<HomePage> = async {
        let identity = state
            .kratos
            .get_identity(&subject.to_string())
            .await
            .map_err(|e| DevError::Upstream(e.to_string()))?
            .unwrap_or_default();
        let membership = dev::membership(&state.db, subject).await?;
        let mut messages = messages;
        let mut page = HomePage {
            i18n: lang,
            messages: Vec::new(),
            csrf: String::new(),
            secret,
            blocked: false,
            needs_role: false,
            platform_role: String::new(),
            request_status: String::new(),
            request_note: String::new(),
            registered: membership.is_some(),
            invitations: Vec::new(),
            agreement_version: dev::AGREEMENT_VERSION,
            agreement_current: false,
            suspended: false,
            name: String::new(),
            organization: false,
            role: String::new(),
            can_manage: false,
            can_edit: false,
            domain: String::new(),
            domain_verified: false,
            txt_record: String::new(),
            members: Vec::new(),
            apps: Vec::new(),
            app_rows: Vec::new(),
            can_submit: false,
            submit,
            platforms: SUBMIT_PLATFORMS,
        };
        let role = crate::roles::role_of(&state.db, subject).await?;
        page.platform_role = role.label(lang).to_owned();
        if !role.can_develop() {
            // Scenario "Người dùng mở Cổng nhà phát triển": trang yêu cầu quyền, không có biểu mẫu
            // đăng ký hay thao tác trên tài khoản nhà phát triển.
            page.needs_role = true;
            if let Some(r) = crate::roles::latest_request(&state.db, subject).await? {
                if r.status != "approved" {
                    page.request_status = r.status;
                    page.request_note = r.decision_note.unwrap_or_default();
                }
            }
            page.messages = messages;
            return Ok(page);
        }
        match membership {
            None => match dev::identity_requirements(&identity) {
                Ok(email) => {
                    page.invitations = dev::invitations(&state.db, &email)
                        .await?
                        .into_iter()
                        .map(|(id, name, role)| InviteView {
                            account: id.to_string(),
                            name,
                            role: role_label(lang, role),
                        })
                        .collect();
                }
                Err(DevError::Problem(p)) => {
                    page.blocked = true;
                    messages.push(Msg::error(text(lang, &p)));
                }
                Err(e) => return Err(e),
            },
            Some(m) => {
                page.agreement_current = m.account.agreement_current();
                page.suspended = m.account.suspended;
                page.name = m.account.display_name.clone();
                page.organization = m.account.kind == "organization";
                page.role = role_label(lang, m.role);
                page.can_manage = m.role.can_release();
                page.can_edit = m.role.can_edit();
                page.can_submit = page.can_edit && page.agreement_current && !page.suspended;
                page.domain = m.account.domain.clone().unwrap_or_default();
                page.domain_verified = m.account.domain_verified;
                page.txt_record = m.account.txt_record();
                page.members = dev::members(&state.db, m.account.id)
                    .await?
                    .into_iter()
                    .map(|x| MemberView {
                        email: x.email,
                        role: role_label(lang, x.role),
                        active: x.active,
                    })
                    .collect();
                page.apps = dev::apps(&state.db, m.account.id).await?;
                page.app_rows = app_rows(state, lang, &page.apps).await?;
            }
        }
        page.messages = messages;
        Ok(page)
    }
    .await;
    match result {
        Ok(mut page) => {
            let (token, set) = csrf::issue(headers, state.public_url.scheme() == "https");
            page.csrf = token;
            html(page, lang, status, set)
        }
        Err(e) => {
            let (status, msg) = explain(lang, e);
            (status, msg.text).into_response()
        }
    }
}

#[allow(clippy::too_many_arguments)] // cùng dạng với render_home, thêm tài khoản và mã app
async fn render_app(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    m: &Membership,
    app_id: &str,
    messages: Vec<Msg>,
    secret: Option<String>,
    status: StatusCode,
) -> Response {
    let result: DevResult<AppPage> = async {
        let app = dev::app(&state.db, m, app_id).await?;
        let redirects = dev::redirect_uris(state, &app).await?.join("\n");
        let metrics = dev::metrics(&state.db, app_id).await?;
        let mut versions: Vec<VersionView> = dev::versions(&state.db, app_id)
            .await?
            .into_iter()
            .map(|v| VersionView {
                id: v.id.to_string(),
                draft: v.status == "draft",
                status: match (v.status.as_str(), v.review_stage.as_deref()) {
                    ("pending_review", Some("manual")) => format!(
                        "{} ({})",
                        lang.t("dev.status.manual_review"),
                        v.manual_reason.clone().unwrap_or_default()
                    ),
                    ("pending_review", Some("checks")) => lang.t("dev.status.checks").to_owned(),
                    ("releasing", _) if v.release_retrying => format!(
                        "{} ({})",
                        lang.t("dev.status.releasing"),
                        lang.t("dev.status.retrying")
                    ),
                    _ => status_label(lang, &v.status),
                },
                releasing: v.status == "releasing",
                awaiting_release: v.status == "approved",
                released_at: v
                    .released_at
                    .and_then(|t| {
                        t.format(time::macros::format_description!(
                            "[year]-[month]-[day] [hour]:[minute] UTC"
                        ))
                        .ok()
                    })
                    .unwrap_or_default(),
                appealable: v.appealable,
                missing: v
                    .platforms
                    .iter()
                    .filter(|p| !v.uploaded.contains(p))
                    .cloned()
                    .collect(),
                platforms: v.platforms.join(", "),
                version: v.version,
                // Lỗi phát hành (yêu cầu ký bị hủy hay không hợp lệ) hiện trước ghi chú kiểm duyệt.
                note: match (v.status.as_str(), v.release_error) {
                    ("approved", Some(e)) => format!("{}: {e}", lang.t("dev.release_failed")),
                    _ => v.review_note.unwrap_or_default(),
                },
                source: None,
            })
            .collect();
        for v in &mut versions {
            if let Ok(id) = v.id.parse() {
                v.source = crate::source_scan::view(&state.db, lang, id).await?;
            }
        }
        Ok(AppPage {
            i18n: lang,
            messages,
            csrf: String::new(),
            secret,
            server_side: app.kind == "server",
            app,
            redirects,
            releasing: versions.iter().any(|v| v.releasing),
            versions,
            can_edit: m.role.can_edit(),
            can_release: m.role.can_release(),
            can_delete: m.role.can_delete(),
            installs: metrics.installs,
            active_7d: metrics.active_7d,
            active_30d: metrics.active_30d,
            crashes_30d: metrics.crashes_30d,
            rating: match metrics.rating_avg {
                Some(avg) => format!("★ {avg:.1} ({})", metrics.rating_count),
                None => "—".into(),
            },
            distribution: metrics.versions,
            price_coin: sqlx::query_scalar(
                "SELECT price_vnd FROM developer_apps WHERE app_id = $1",
            )
            .bind(app_id)
            .fetch_optional(&state.db)
            .await?
            .unwrap_or(0),
            repo: crate::repo_link::view(state, app_id).await?,
        })
    }
    .await;
    match result {
        Ok(mut page) => {
            let (token, set) = csrf::issue(headers, state.public_url.scheme() == "https");
            page.csrf = token;
            html(page, lang, status, set)
        }
        Err(e) => {
            let (status, msg) = explain(lang, e);
            (status, msg.text).into_response()
        }
    }
}

/// GET /developer
pub async fn home(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(q): Query<OkQuery>,
    headers: HeaderMap,
) -> Response {
    let subject = match current_subject(&state, lang, &headers, "/developer").await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let messages = ok_message(lang, q.ok.as_deref());
    render_home(
        &state,
        lang,
        &headers,
        subject,
        messages,
        None,
        StatusCode::OK,
    )
    .await
}

#[derive(Template)]
#[template(path = "developer_docs.html")]
struct DocsPage {
    i18n: Lang,
    server: String,
    hydra: String,
    /// Dòng Azure DevOps trong bảng token và webhook (thay đổi disable-azure-devops-repos).
    azure_devops: bool,
    /// (mã, HTTP, cách xử lý).
    errors: Vec<(&'static str, u16, &'static str)>,
}

/// GET /developer/docs (công khai)
pub async fn docs(State(state): State<Arc<AppState>>, lang: Lang) -> Response {
    html(
        DocsPage {
            i18n: lang,
            server: state.public_url.to_string(),
            hydra: state.hydra_public.to_string(),
            azure_devops: state.repo.azure_devops,
            errors: crate::errors::CODES
                .iter()
                .map(|(code, status, vi, en)| {
                    (*code, *status, if lang == Lang::Vi { *vi } else { *en })
                })
                .collect(),
        },
        lang,
        StatusCode::OK,
        None,
    )
}

pub struct ClauseView {
    pub number: &'static str,
    pub title: &'static str,
    pub rule: &'static str,
}

#[derive(Template)]
#[template(path = "policy.html")]
struct PolicyPage {
    i18n: Lang,
    clauses: Vec<ClauseView>,
}

/// GET /policy/content (công khai): chính sách nội dung (spec app-review).
pub async fn content_policy(lang: Lang) -> Response {
    let clauses = crate::review::CLAUSES
        .iter()
        .filter(|c| c.code != "technical")
        .map(|c| match lang {
            Lang::Vi => ClauseView {
                number: c.number,
                title: c.title_vi,
                rule: c.rule_vi,
            },
            Lang::En | Lang::Ja | Lang::Fr => ClauseView {
                number: c.number,
                title: c.title_en,
                rule: c.rule_en,
            },
        })
        .collect();
    html(
        PolicyPage {
            i18n: lang,
            clauses,
        },
        lang,
        StatusCode::OK,
        None,
    )
}

/// GET /developer/apps/{id}
pub async fn app_page(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<String>,
    Query(q): Query<OkQuery>,
    headers: HeaderMap,
) -> Response {
    let back = format!("/developer/apps/{id}");
    let (_, m) = match member(&state, lang, &headers, &back).await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let messages = ok_message(lang, q.ok.as_deref());
    render_app(
        &state,
        lang,
        &headers,
        &m,
        &id,
        messages,
        None,
        StatusCode::OK,
    )
    .await
}

/// Người đang đăng nhập và tài khoản nhà phát triển của họ; chưa đăng ký thì về `/developer`.
pub(crate) async fn member(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    back: &str,
) -> Result<(Uuid, Membership), Box<Response>> {
    let subject = current_subject(state, lang, headers, back).await?;
    match crate::roles::role_of(&state.db, subject).await {
        Ok(r) if r.can_develop() => {}
        Ok(_) => return Err(Box::new(see_other("/developer"))),
        Err(e) => return Err(Box::new(explain(lang, e.into()).1.text.into_response())),
    }
    match dev::membership(&state.db, subject).await {
        Ok(Some(m)) => Ok((subject, m)),
        Ok(None) => Err(Box::new(see_other("/developer"))),
        Err(e) => Err(Box::new(explain(lang, e).1.text.into_response())),
    }
}

/// Kết quả của một thao tác trên tài khoản.
enum Done {
    /// Khóa thông báo thành công (`dev.ok.<khóa>`).
    Notice(&'static str),
    /// Bí mật chỉ hiện một lần.
    Secret(String),
    /// App vừa tạo, kèm client secret nếu là app có máy chủ riêng.
    App(String, Option<String>),
}

struct Form(Vec<(String, String)>);

impl Form {
    fn parse(body: &Bytes) -> Self {
        Form(form_urlencoded::parse(body).into_owned().collect())
    }

    fn get(&self, k: &str) -> &str {
        self.0
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
            .unwrap_or_default()
    }

    fn csrf_ok(&self, headers: &HeaderMap) -> bool {
        csrf::verify(headers, Some(self.get(csrf::FIELD)))
    }
}

fn csrf_failed(lang: Lang) -> Response {
    (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response()
}

/// POST /developer/register
pub async fn register(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let form = Form::parse(&body);
    if !form.csrf_ok(&headers) {
        return csrf_failed(lang);
    }
    let subject = match current_subject(&state, lang, &headers, "/developer").await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    match crate::roles::role_of(&state.db, subject).await {
        Ok(r) if r.can_develop() => {}
        _ => return see_other("/developer"),
    }
    let result: DevResult<()> = async {
        let identity = state
            .kratos
            .get_identity(&subject.to_string())
            .await
            .map_err(|e| DevError::Upstream(e.to_string()))?
            .unwrap_or_default();
        let email = dev::identity_requirements(&identity)?;
        dev::register(
            &state.db,
            subject,
            &email,
            &dev::Registration {
                organization: form.get("kind") == "organization",
                display_name: form.get("display_name").to_owned(),
                legal_name: form.get("legal_name").to_owned(),
                business_id: form.get("business_id").to_owned(),
                domain: form.get("domain").to_owned(),
                accept_agreement: form.get("accept_agreement") == "on",
            },
        )
        .await?;
        Ok(())
    }
    .await;
    match result {
        Ok(()) => see_other("/developer?ok=registered"),
        Err(e) => {
            let (status, msg) = explain(lang, e);
            render_home(&state, lang, &headers, subject, vec![msg], None, status).await
        }
    }
}

/// POST /developer/{action}: các thao tác trên tài khoản.
pub async fn account_action(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(action): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let form = Form::parse(&body);
    if !form.csrf_ok(&headers) {
        return csrf_failed(lang);
    }
    let subject = match current_subject(&state, lang, &headers, "/developer").await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    // Vai trò nền tảng phải được phép phát triển, kể cả khi nhận lời mời.
    match crate::roles::role_of(&state.db, subject).await {
        Ok(r) if r.can_develop() => {}
        Ok(_) => return see_other("/developer"),
        Err(e) => return explain(lang, e.into()).1.text.into_response(),
    }
    // Chấp nhận lời mời là thao tác duy nhất của người chưa có tài khoản nhà phát triển.
    if action == "join" {
        let result: DevResult<()> = async {
            let identity = state
                .kratos
                .get_identity(&subject.to_string())
                .await
                .map_err(|e| DevError::Upstream(e.to_string()))?
                .unwrap_or_default();
            let email = dev::identity_requirements(&identity)?;
            let account = form.get("account").parse::<Uuid>().unwrap_or_default();
            dev::accept_invitation(&state.db, account, subject, &email).await
        }
        .await;
        return match result {
            Ok(()) => see_other("/developer?ok=joined"),
            Err(e) => {
                let (status, msg) = explain(lang, e);
                render_home(&state, lang, &headers, subject, vec![msg], None, status).await
            }
        };
    }
    let m = match dev::membership(&state.db, subject).await {
        Ok(Some(m)) => m,
        Ok(None) => return see_other("/developer"),
        Err(e) => return explain(lang, e).1.text.into_response(),
    };
    let result: DevResult<Done> = async {
        Ok(match action.as_str() {
            "agreement" => {
                if form.get("accept_agreement") != "on" {
                    return Err(DevError::Problem(Problem {
                        status: StatusCode::BAD_REQUEST,
                        code: "invalid_request",
                        vi: "Hãy tích chọn để chấp nhận thỏa thuận.".into(),
                        en: "Tick the box to accept the agreement.".into(),
                    }));
                }
                dev::accept_agreement(&state.db, &m).await?;
                Done::Notice("agreement")
            }
            "domain" => {
                if dev::verify_domain(&state, &m).await? {
                    Done::Notice("verified")
                } else {
                    return Err(DevError::Problem(Problem {
                        status: StatusCode::CONFLICT,
                        code: "txt_not_found",
                        vi: format!("Chưa thấy bản ghi TXT \"{}\" ở tên miền. DNS có thể cần vài phút để cập nhật.", m.account.txt_record()),
                        en: format!("The TXT record \"{}\" was not found on the domain. DNS can take a few minutes to update.", m.account.txt_record()),
                    }));
                }
            }
            "members" => {
                let role = Role::parse(form.get("role")).unwrap_or(Role::Viewer);
                dev::invite(&state.db, &m, form.get("email"), role).await?;
                let (subject_line, body) = (
                    "Lời mời vào nhóm nhà phát triển V-Eco / V-Eco developer team invitation",
                    format!(
                        "{name} mời bạn tham gia nhóm nhà phát triển trên V-Eco với vai trò {role}.\nMở {url}developer để chấp nhận.\n\n\
                         {name} invited you to their V-Eco developer team as {role_en}.\nOpen {url}developer to accept.\n",
                        name = m.account.display_name,
                        role = role.label_vi(),
                        role_en = role.label_en(),
                        url = state.public_url
                    ),
                );
                if let Err(e) = state.mailer.send(form.get("email").trim(), subject_line, &body).await {
                    tracing::warn!(error = %e, "không gửi được email mời");
                }
                Done::Notice("invited")
            }
            "tokens" => Done::Secret(dev::create_token(&state.db, &m, form.get("name")).await?),
            "apps" => {
                // App desktop không nhập địa chỉ chuyển hướng: dùng loopback mặc định như app tạo
                // từ repo (developer-portal-start); app máy chủ vẫn phải nhập.
                let server = form.get("kind") == "server";
                let redirects = match form.get("redirects") {
                    r if r.trim().is_empty() && !server => crate::repo_link::DEFAULT_REDIRECT,
                    r => r,
                };
                let created = dev::create_app(
                    &state,
                    &m,
                    form.get("app_id"),
                    form.get("name"),
                    server,
                    redirects,
                )
                .await?;
                Done::App(created.app.app_id, created.client_secret)
            }
            _ => {
                return Err(DevError::Problem(Problem {
                    status: StatusCode::NOT_FOUND,
                    code: "not_found",
                    vi: "Không tìm thấy.".into(),
                    en: "Not found.".into(),
                }))
            }
        })
    }
    .await;
    match result {
        Ok(Done::Notice(key)) => see_other(&format!("/developer?ok={key}")),
        Ok(Done::Secret(secret)) => {
            let msg = vec![Msg::success(lang.t("dev.token_created"))];
            render_home(
                &state,
                lang,
                &headers,
                subject,
                msg,
                Some(secret),
                StatusCode::OK,
            )
            .await
        }
        Ok(Done::App(id, None)) => see_other(&format!("/developer/apps/{id}")),
        Ok(Done::App(id, Some(secret))) => {
            let msg = vec![Msg::success(lang.t("dev.secret_created"))];
            render_app(
                &state,
                lang,
                &headers,
                &m,
                &id,
                msg,
                Some(secret),
                StatusCode::OK,
            )
            .await
        }
        Err(e) => {
            let (status, msg) = explain(lang, e);
            render_home(&state, lang, &headers, subject, vec![msg], None, status).await
        }
    }
}

/// POST /developer/apps/{id}/{action}
pub async fn app_action(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path((id, action)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let form = Form::parse(&body);
    if !form.csrf_ok(&headers) {
        return csrf_failed(lang);
    }
    let back = format!("/developer/apps/{id}");
    let (_, m) = match member(&state, lang, &headers, &back).await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let result: DevResult<Result<&'static str, String>> = async {
        let app = dev::app(&state.db, &m, &id).await?;
        Ok(match action.as_str() {
            "redirects" => {
                dev::set_redirects(&state, &m, &app, form.get("redirects")).await?;
                Ok("redirects")
            }
            "secret" => Err(dev::rotate_secret(&state, &m, &app).await?),
            "webhook" => Err(dev::register_webhook(&state, &m, &app, form.get("url")).await?),
            "manifest" => {
                dev::save_manifest(&state.db, &m, &app, form.get("manifest")).await?;
                Ok("manifest")
            }
            "delete" => {
                dev::delete_app(&state, &m, &app).await?;
                Ok("deleted")
            }
            a if a.starts_with("repo-") => {
                let secret = crate::repo_link::manage(
                    &state,
                    &m,
                    &app,
                    &a["repo-".len()..],
                    form.get("branch"),
                    form.get("asset_pattern"),
                    form.get("token"),
                )
                .await?;
                match secret {
                    Some(s) => Err(s),
                    None => Ok("repo"),
                }
            }
            "price" => {
                if !m.role.can_edit() {
                    return Err(DevError::Problem(Problem {
                        status: StatusCode::FORBIDDEN,
                        code: "forbidden",
                        vi: "Vai trò của bạn không sửa được app.".into(),
                        en: "Your role can't edit apps.".into(),
                    }));
                }
                let price = form.get("price").trim().parse::<i64>().unwrap_or(-1);
                crate::wallet::set_app_price(&state, &app.app_id, m.subject, price)
                    .await
                    .map_err(|e| match e {
                        crate::orders::OrderError::Problem {
                            status,
                            code,
                            vi,
                            en,
                        } => DevError::Problem(Problem {
                            status,
                            code,
                            vi,
                            en,
                        }),
                        crate::orders::OrderError::Db(e) => DevError::from(e),
                    })?;
                Ok("price")
            }
            _ => {
                return Err(DevError::Problem(Problem {
                    status: StatusCode::NOT_FOUND,
                    code: "not_found",
                    vi: "Không tìm thấy.".into(),
                    en: "Not found.".into(),
                }))
            }
        })
    }
    .await;
    match result {
        Ok(Ok("deleted")) => see_other("/developer"),
        Ok(Ok(key)) => see_other(&format!("{back}?ok={key}")),
        Ok(Err(secret)) => {
            let msg = vec![Msg::success(lang.t("dev.secret_created"))];
            render_app(
                &state,
                lang,
                &headers,
                &m,
                &id,
                msg,
                Some(secret),
                StatusCode::OK,
            )
            .await
        }
        Err(e) => {
            let (status, msg) = explain(lang, e);
            render_app(&state, lang, &headers, &m, &id, vec![msg], None, status).await
        }
    }
}

/// POST /developer/versions/{id}/{action}: gửi duyệt, phát hành, dừng phát hành.
pub async fn version_action(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path((id, action)): Path<(Uuid, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let form = Form::parse(&body);
    if !form.csrf_ok(&headers) {
        return csrf_failed(lang);
    }
    let (_, m) = match member(&state, lang, &headers, "/developer").await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let app_id = match dev::version(&state.db, &m, id).await {
        Ok((info, _)) => info.app_id,
        Err(e) => {
            let (status, msg) = explain(lang, e);
            return (status, msg.text).into_response();
        }
    };
    let result: DevResult<&'static str> = async {
        Ok(match action.as_str() {
            "submit" => {
                dev::submit(&state.db, &m, id).await?;
                "submitted"
            }
            // Phát hành và tạm dừng do quản trị nền tảng làm (thay đổi repo-linked-submission).
            "release" | "pause" => return Err(dev::release_by_admin()),
            "appeal" => {
                crate::review::appeal(&state.db, &m, id, form.get("message")).await?;
                "appealed"
            }
            "source-git" => {
                crate::source_scan::set_git(
                    &state.db,
                    &m,
                    id,
                    form.get("repository"),
                    form.get("commit"),
                )
                .await?;
                "source"
            }
            _ => {
                return Err(DevError::Problem(Problem {
                    status: StatusCode::NOT_FOUND,
                    code: "not_found",
                    vi: "Không tìm thấy.".into(),
                    en: "Not found.".into(),
                }))
            }
        })
    }
    .await;
    match result {
        Ok(key) => see_other(&format!("/developer/apps/{app_id}?ok={key}")),
        Err(e) => {
            let (status, msg) = explain(lang, e);
            render_app(&state, lang, &headers, &m, &app_id, vec![msg], None, status).await
        }
    }
}

/// Ghi gói đang tải lên vào file tạm, vừa ghi vừa tính SHA-256 và chặn ở 2 GB.
/// Tệp tạm bị xóa khi bỏ giá trị (lỗi, yêu cầu bị hủy); `file` đứng trước để được đóng trước.
pub(crate) struct Incoming {
    file: tokio::fs::File,
    path: crate::storage::TempFile,
    hasher: sha2::Sha256,
    size: u64,
    /// Mã nguồn (giới hạn 200 MB) thay vì gói (2 GB).
    source: bool,
}

impl Incoming {
    /// File tạm cho mã nguồn: chặn ở 200 MB.
    pub(crate) async fn create_source(state: &AppState) -> DevResult<Self> {
        let mut incoming = Self::create(state).await?;
        incoming.source = true;
        Ok(incoming)
    }

    async fn create(state: &AppState) -> DevResult<Self> {
        let dir = crate::storage::temp_dir(state);
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| DevError::Upstream(e.to_string()))?;
        let path = crate::storage::TempFile::new(dir.join(format!("{}.zip", Uuid::new_v4())));
        let file = tokio::fs::File::create(path.path())
            .await
            .map_err(|e| DevError::Upstream(e.to_string()))?;
        Ok(Self {
            file,
            path,
            hasher: sha2::Sha256::new(),
            size: 0,
            source: false,
        })
    }

    pub(crate) async fn push(&mut self, chunk: &[u8]) -> DevResult<()> {
        self.size += chunk.len() as u64;
        if self.source && self.size > crate::source_scan::MAX_SOURCE_BYTES {
            return Err(DevError::Problem(Problem {
                status: StatusCode::PAYLOAD_TOO_LARGE,
                code: "source_too_large",
                vi: "Mã nguồn vượt quá 200 MB.".into(),
                en: "The source code is larger than 200 MB.".into(),
            }));
        }
        if self.size > dev::MAX_PACKAGE_BYTES {
            return Err(DevError::Problem(Problem {
                status: StatusCode::PAYLOAD_TOO_LARGE,
                code: "package_too_large",
                vi: "Gói vượt quá 2 GB.".into(),
                en: "The package is larger than 2 GB.".into(),
            }));
        }
        self.hasher.update(chunk);
        self.file
            .write_all(chunk)
            .await
            .map_err(|e| DevError::Upstream(e.to_string()))
    }

    pub(crate) async fn finish(mut self) -> DevResult<(crate::storage::TempFile, String, u64)> {
        self.file
            .flush()
            .await
            .map_err(|e| DevError::Upstream(e.to_string()))?;
        let sha = self
            .hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Ok((self.path, sha, self.size))
    }
}

/// POST /developer/versions/{id}/packages (multipart: feco_csrf, platform, file)
pub async fn upload_package(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let (_, m) = match member(&state, lang, &headers, "/developer").await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let app_id = match dev::version(&state.db, &m, id).await {
        Ok((info, _)) => info.app_id,
        Err(e) => {
            let (status, msg) = explain(lang, e);
            return (status, msg.text).into_response();
        }
    };
    let result: DevResult<()> = async {
        let bad = |e: axum::extract::multipart::MultipartError| DevError::Upstream(e.to_string());
        let (mut csrf_ok, mut platform, mut stored) = (false, String::new(), None);
        while let Some(mut field) = multipart.next_field().await.map_err(bad)? {
            match field.name().unwrap_or_default() {
                csrf::FIELD => {
                    csrf_ok = csrf::verify(&headers, Some(&field.text().await.map_err(bad)?))
                }
                "platform" => platform = field.text().await.map_err(bad)?,
                "file" => {
                    // Biểu mẫu đặt token CSRF trước file: chưa hợp lệ thì không nhận dữ liệu.
                    if !csrf_ok {
                        break;
                    }
                    let mut incoming = Incoming::create(&state).await?;
                    while let Some(chunk) = field.chunk().await.map_err(bad)? {
                        incoming.push(&chunk).await?;
                    }
                    stored = Some(incoming.finish().await?);
                }
                _ => {}
            }
        }
        let Some((path, sha, size)) = stored else {
            return Err(DevError::Problem(Problem {
                status: StatusCode::FORBIDDEN,
                code: "csrf",
                vi: lang.t("error.csrf").into(),
                en: lang.t("error.csrf").into(),
            }));
        };
        let result = dev::store_package(
            &state,
            &m,
            id,
            &platform,
            dev::Upload {
                path: &path,
                declared_sha256: None,
                sha256: &sha,
                size,
            },
        )
        .await;
        result
    }
    .await;
    match result {
        Ok(()) => see_other(&format!("/developer/apps/{app_id}?ok=package")),
        Err(e) => {
            let (status, msg) = explain(lang, e);
            render_app(&state, lang, &headers, &m, &app_id, vec![msg], None, status).await
        }
    }
}

/// Đọc một trường chữ của biểu mẫu nhiều phần, tối đa `max` byte (route không giới hạn thân
/// yêu cầu vì có gói tới 2 GB).
pub(crate) async fn small_text(
    field: &mut axum::extract::multipart::Field<'_>,
    max: usize,
) -> DevResult<String> {
    let bad = |e: axum::extract::multipart::MultipartError| DevError::Upstream(e.to_string());
    let mut buf = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(bad)? {
        if buf.len() + chunk.len() > max {
            return Err(DevError::Problem(Problem {
                status: StatusCode::PAYLOAD_TOO_LARGE,
                code: "invalid_request",
                vi: "Trường nhập quá dài.".into(),
                en: "A field is too long.".into(),
            }));
        }
        buf.extend_from_slice(&chunk);
    }
    String::from_utf8(buf).map_err(|_| {
        DevError::Problem(Problem {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_request",
            vi: "Dữ liệu không phải UTF-8.".into(),
            en: "The data is not UTF-8.".into(),
        })
    })
}

/// POST /developer/submit-app (multipart: feco_csrf, repo_url, token, branch, asset_pattern,
/// name, description, rồi `package_<nền tảng>` cho mỗi nền tảng): hộp thoại "Nộp app" (thay đổi
/// repo-linked-submission). Lỗi thì dựng lại `/developer` với hộp thoại mở, giữ giá trị đã nhập
/// (trừ token và tệp) và báo lỗi cạnh trường sai.
pub async fn submit_app(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let (subject, m) = match member(&state, lang, &headers, "/developer").await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let mut form = SubmitForm {
        open: true,
        ..SubmitForm::default()
    };
    let mut token = String::new();
    let mut files: Vec<(String, crate::storage::TempFile, String, u64)> = Vec::new();
    let read: DevResult<bool> = async {
        let bad = |e: axum::extract::multipart::MultipartError| DevError::Upstream(e.to_string());
        let mut csrf_ok = false;
        while let Some(mut field) = multipart.next_field().await.map_err(bad)? {
            let name = field.name().unwrap_or_default().to_owned();
            let slot = match name.as_str() {
                csrf::FIELD => {
                    csrf_ok = csrf::verify(&headers, Some(&small_text(&mut field, 256).await?));
                    continue;
                }
                "repo_url" => &mut form.repo_url,
                "token" => &mut token,
                "branch" => &mut form.branch,
                "asset_pattern" => &mut form.asset_pattern,
                "name" => &mut form.name,
                "description" => &mut form.description,
                _ => {
                    let Some(platform) = name.strip_prefix("package_") else {
                        continue;
                    };
                    // Biểu mẫu đặt token CSRF trước tệp: chưa hợp lệ thì không nhận dữ liệu.
                    if !csrf_ok {
                        return Ok(false);
                    }
                    if !SUBMIT_PLATFORMS.contains(&platform) {
                        continue;
                    }
                    let mut incoming = Incoming::create(&state).await?;
                    while let Some(chunk) = field.chunk().await.map_err(bad)? {
                        incoming.push(&chunk).await?;
                    }
                    let (path, sha, size) = incoming.finish().await?;
                    // Ô tệp để trống vẫn được gửi (tệp rỗng, không tên).
                    if size > 0 {
                        files.push((platform.to_owned(), path, sha, size));
                    }
                    continue;
                }
            };
            *slot = small_text(&mut field, 16 * 1024).await?;
        }
        Ok(csrf_ok)
    }
    .await;
    let result = match read {
        Ok(false) => return csrf_failed(lang),
        Ok(true) => {
            let input = crate::repo_link::NewApp {
                repo_url: form.repo_url.clone(),
                token: std::mem::take(&mut token),
                branch: form.branch.clone(),
                asset_pattern: form.asset_pattern.clone(),
                name: form.name.clone(),
                description: form.description.clone(),
                packages: files
                    .iter()
                    .map(|(platform, path, sha, size)| crate::repo_link::NewPackage {
                        platform: platform.clone(),
                        path,
                        sha256: sha.clone(),
                        size: *size,
                    })
                    .collect(),
            };
            crate::repo_link::submit_new(&state, &m, input).await
        }
        Err(e) => Err(e),
    };
    match result {
        Ok(s) => {
            let messages = vec![
                Msg::success(lang.t("dev.ok.submitted_app")),
                Msg::info(format!("{} {}", lang.t("dev.webhook_url"), s.webhook_url)),
                Msg::info(lang.t("dev.webhook_secret_once")),
            ];
            render_app(
                &state,
                lang,
                &headers,
                &m,
                &s.app_id,
                messages,
                Some(s.webhook_secret),
                StatusCode::OK,
            )
            .await
        }
        Err(e) => {
            let (status, msg) = match e {
                DevError::Problem(p) => {
                    form.field = crate::repo_link::field_of(p.code).to_owned();
                    (p.status, text(lang, &p))
                }
                other => {
                    let (status, msg) = explain(lang, other);
                    (status, msg.text)
                }
            };
            form.error = msg;
            render_home_with(
                &state,
                lang,
                &headers,
                subject,
                Vec::new(),
                None,
                status,
                form,
            )
            .await
        }
    }
}

/// POST /developer/versions/{id}/source (multipart: feco_csrf, file): tải `source.zip`.
pub async fn upload_source(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let (_, m) = match member(&state, lang, &headers, "/developer").await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let app_id = match dev::version(&state.db, &m, id).await {
        Ok((info, _)) => info.app_id,
        Err(e) => {
            let (status, msg) = explain(lang, e);
            return (status, msg.text).into_response();
        }
    };
    let result: DevResult<()> = async {
        let bad = |e: axum::extract::multipart::MultipartError| DevError::Upstream(e.to_string());
        let (mut csrf_ok, mut stored) = (false, None);
        while let Some(mut field) = multipart.next_field().await.map_err(bad)? {
            match field.name().unwrap_or_default() {
                csrf::FIELD => {
                    csrf_ok = csrf::verify(&headers, Some(&field.text().await.map_err(bad)?))
                }
                "file" => {
                    // Biểu mẫu đặt token CSRF trước file: chưa hợp lệ thì không nhận dữ liệu.
                    if !csrf_ok {
                        break;
                    }
                    let mut incoming = Incoming::create_source(&state).await?;
                    while let Some(chunk) = field.chunk().await.map_err(bad)? {
                        incoming.push(&chunk).await?;
                    }
                    stored = Some(incoming.finish().await?);
                }
                _ => {}
            }
        }
        let Some((path, sha, size)) = stored else {
            return Err(DevError::Problem(Problem {
                status: StatusCode::FORBIDDEN,
                code: "csrf",
                vi: lang.t("error.csrf").into(),
                en: lang.t("error.csrf").into(),
            }));
        };
        let result = crate::source_scan::store_upload(
            &state,
            &m,
            id,
            dev::Upload {
                path: &path,
                declared_sha256: None,
                sha256: &sha,
                size,
            },
        )
        .await;
        result
    }
    .await;
    match result {
        Ok(()) => see_other(&format!("/developer/apps/{app_id}?ok=source")),
        Err(e) => {
            let (status, msg) = explain(lang, e);
            render_app(&state, lang, &headers, &m, &app_id, vec![msg], None, status).await
        }
    }
}

// ---------- API cho CLI v-dev ----------

fn api_problem(e: DevError) -> Response {
    match e {
        DevError::Problem(p) => api_error(p.status, p.code, &p.en, &p.vi),
        other => {
            tracing::error!(error = %other, "lỗi ở API nhà phát triển");
            api_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "temporarily_unavailable",
                "The service is temporarily unavailable.",
                "Dịch vụ đang tạm gián đoạn.",
            )
        }
    }
}

async fn token_member(state: &AppState, headers: &HeaderMap) -> Result<Membership, Box<Response>> {
    let invalid = || {
        Box::new(api_error(
            StatusCode::UNAUTHORIZED,
            "invalid_token",
            "The developer token is missing or revoked.",
            "Token nhà phát triển bị thiếu hoặc đã bị thu hồi.",
        ))
    };
    let token = bearer(headers).ok_or_else(invalid)?;
    let m = match dev::token_membership(&state.db, token).await {
        Ok(Some(m)) => m,
        Ok(None) => return Err(invalid()),
        Err(e) => return Err(Box::new(api_problem(e))),
    };
    // Scenario "Thu hồi quyền khi đang có token": kiểm vai trò ở mỗi lần gọi.
    match crate::roles::role_of(&state.db, m.subject).await {
        Ok(r) if r.can_develop() => Ok(m),
        Ok(_) => Err(Box::new(api_error(
            StatusCode::FORBIDDEN,
            "developer_role_required",
            "This account no longer has the Developer role.",
            "Tài khoản này không còn vai trò Lập trình viên.",
        ))),
        Err(e) => Err(Box::new(api_problem(e.into()))),
    }
}

/// POST /developer/role-request (note): gửi yêu cầu quyền Lập trình viên (scenario "Gửi và được
/// duyệt", "Gửi trùng").
pub async fn request_role(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let form = Form::parse(&body);
    if !form.csrf_ok(&headers) {
        return csrf_failed(lang);
    }
    let subject = match current_subject(&state, lang, &headers, "/developer").await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let email = match state.kratos.get_identity(&subject.to_string()).await {
        Ok(Some(i)) => i["traits"]["email"].as_str().unwrap_or_default().to_owned(),
        _ => String::new(),
    };
    match crate::roles::request_developer(&state, subject, &email, form.get("note")).await {
        Ok(_) => see_other("/developer?ok=role_requested"),
        Err(e) => {
            let status = if matches!(e, crate::roles::RoleError::Db(_)) {
                StatusCode::INTERNAL_SERVER_ERROR
            } else {
                StatusCode::CONFLICT
            };
            render_home(
                &state,
                lang,
                &headers,
                subject,
                vec![Msg::error(lang.t(e.key()))],
                None,
                status,
            )
            .await
        }
    }
}

/// POST /v1/dev/apps/{app}/versions
pub async fn api_manifest(
    State(state): State<Arc<AppState>>,
    Path(app_id): Path<String>,
    headers: HeaderMap,
    body: String,
) -> Response {
    let m = match token_member(&state, &headers).await {
        Ok(m) => m,
        Err(r) => return *r,
    };
    let result = async {
        let app = dev::app(&state.db, &m, &app_id).await?;
        dev::save_manifest(&state.db, &m, &app, &body).await
    }
    .await;
    match result {
        Ok(v) => (StatusCode::CREATED, Json(v)).into_response(),
        Err(e) => api_problem(e),
    }
}

/// PUT /v1/dev/versions/{id}/packages/{platform}
pub async fn api_package(
    State(state): State<Arc<AppState>>,
    Path((id, platform)): Path<(Uuid, String)>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let m = match token_member(&state, &headers).await {
        Ok(m) => m,
        Err(r) => return *r,
    };
    let declared = headers
        .get("x-feco-sha256")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let result: DevResult<()> = async {
        // Kiểm quyền trước khi nhận dữ liệu.
        dev::version(&state.db, &m, id).await?;
        let mut incoming = Incoming::create(&state).await?;
        let mut stream = body.into_data_stream();
        while let Some(chunk) = stream.next().await {
            let pushed = match chunk {
                Ok(c) => incoming.push(&c).await,
                Err(e) => Err(DevError::Upstream(e.to_string())),
            };
            pushed?;
        }
        let (path, sha, size) = incoming.finish().await?;
        let result = dev::store_package(
            &state,
            &m,
            id,
            &platform,
            dev::Upload {
                path: &path,
                declared_sha256: declared.as_deref(),
                sha256: &sha,
                size,
            },
        )
        .await;
        result
    }
    .await;
    match result {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => api_problem(e),
    }
}

/// PUT /v1/dev/versions/{id}/source: thân là zip mã nguồn, header `X-Feco-Sha256`.
pub async fn api_source(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let m = match token_member(&state, &headers).await {
        Ok(m) => m,
        Err(r) => return *r,
    };
    let declared = headers
        .get("x-feco-sha256")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let result: DevResult<()> = async {
        // Kiểm quyền trước khi nhận dữ liệu.
        dev::version(&state.db, &m, id).await?;
        let mut incoming = Incoming::create_source(&state).await?;
        let mut stream = body.into_data_stream();
        while let Some(chunk) = stream.next().await {
            let pushed = match chunk {
                Ok(c) => incoming.push(&c).await,
                Err(e) => Err(DevError::Upstream(e.to_string())),
            };
            pushed?;
        }
        let (path, sha, size) = incoming.finish().await?;
        let result = crate::source_scan::store_upload(
            &state,
            &m,
            id,
            dev::Upload {
                path: &path,
                declared_sha256: declared.as_deref(),
                sha256: &sha,
                size,
            },
        )
        .await;
        result
    }
    .await;
    match result {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => api_problem(e),
    }
}

/// POST /v1/dev/versions/{id}/submit
pub async fn api_submit(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Response {
    let m = match token_member(&state, &headers).await {
        Ok(m) => m,
        Err(r) => return *r,
    };
    match dev::submit(&state.db, &m, id).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_problem(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateQuery {
    pub platform: String,
    pub device: String,
    #[serde(default)]
    pub channel: Option<String>,
    /// Phiên bản đang cài trên máy (thay đổi repo-linked-submission): là bản đã rút thì phản hồi
    /// có `rollback: true`.
    #[serde(default)]
    pub installed: Option<String>,
}

/// GET /v1/catalog/{id}/update?platform=&device=&channel=&installed=
///
/// Phiên bản launcher này nên dùng; `rollback: true` khi bản đang cài đã bị quản trị rút.
pub async fn api_update(
    State(state): State<Arc<AppState>>,
    Path(app_id): Path<String>,
    Query(q): Query<UpdateQuery>,
) -> Response {
    let channel = q.channel.as_deref().unwrap_or("stable");
    if q.device.len() < 8 || q.device.len() > 100 {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "The device identifier is not valid.",
            "Mã thiết bị không hợp lệ.",
        );
    }
    match dev::update_for_installed(
        &state.db,
        &app_id,
        &q.platform,
        channel,
        &q.device,
        q.installed.as_deref(),
    )
    .await
    {
        Ok(Some(u)) => Json(u).into_response(),
        Ok(None) => api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            "No released version for this app and platform.",
            "Không có phiên bản nào đang phát hành cho app và nền tảng này.",
        ),
        Err(e) => api_problem(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct CrashReport {
    pub version: String,
}

/// POST /v1/apps/crashes (access token của app)
pub async fn api_crash(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(report): Json<CrashReport>,
) -> Response {
    let invalid = || {
        api_error(
            StatusCode::UNAUTHORIZED,
            "invalid_token",
            "The access token is missing, expired or revoked.",
            "Access token bị thiếu, đã hết hạn hoặc đã bị thu hồi.",
        )
    };
    let Some(token) = bearer(&headers) else {
        return invalid();
    };
    let client_id = match state.hydra.introspect(token).await {
        Ok(Some(info)) => info["client_id"].as_str().map(str::to_owned),
        Ok(None) => None,
        Err(e) => return api_problem(DevError::Upstream(e.to_string())),
    };
    let Some(client_id) = client_id else {
        return invalid();
    };
    if report.version.len() > 64 {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "The version is not valid.",
            "Phiên bản không hợp lệ.",
        );
    }
    match dev::record_crash(&state.db, &client_id, &report.version).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => api_problem(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(blocked: bool, registered: bool) -> HomePage {
        HomePage {
            i18n: Lang::Vi,
            messages: vec![Msg::error(
                "Bạn cần bật xác thực hai lớp (ứng dụng xác thực TOTP) trong Cài đặt tài khoản trước khi đăng ký nhà phát triển.",
            )],
            csrf: "tok".into(),
            secret: None,
            blocked,
            needs_role: false,
            platform_role: String::new(),
            request_status: String::new(),
            request_note: String::new(),
            registered,
            invitations: Vec::new(),
            agreement_version: dev::AGREEMENT_VERSION,
            agreement_current: true,
            suspended: false,
            name: "Acme".into(),
            organization: true,
            role: "Chủ sở hữu".into(),
            can_manage: true,
            can_edit: true,
            domain: "acme.vn".into(),
            domain_verified: false,
            txt_record: "v-eco-verify=abc".into(),
            members: Vec::new(),
            apps: Vec::new(),
            app_rows: Vec::new(),
            can_submit: true,
            submit: SubmitForm::default(),
            platforms: SUBMIT_PLATFORMS,
        }
    }

    /// Cổng nhà phát triển khi chưa đủ điều kiện: thẻ chặn có thông báo và nút sang Cài đặt;
    /// khi đã đăng ký: mỗi mục là một thẻ, vẫn giữ các id mà test e2e dùng.
    #[test]
    fn developer_page_layout() {
        let blocked = page(true, false).render().unwrap();
        if let Ok(dir) = std::env::var("FECO_PREVIEW_DIR") {
            std::fs::write(format!("{dir}/developer_blocked.html"), &blocked).unwrap();
        }
        assert!(blocked.contains(r#"id="dev-blocked""#));
        assert!(blocked.contains("Bạn cần bật xác thực hai lớp"));
        assert_eq!(blocked.matches("Bạn cần bật xác thực hai lớp").count(), 1);

        let register = page(false, false).render().unwrap();
        if let Ok(dir) = std::env::var("FECO_PREVIEW_DIR") {
            std::fs::write(format!("{dir}/developer_register.html"), &register).unwrap();
        }
        assert!(register.contains(r#"id="register-form""#));

        let home = page(false, true).render().unwrap();
        if let Ok(dir) = std::env::var("FECO_PREVIEW_DIR") {
            std::fs::write(format!("{dir}/developer.html"), &home).unwrap();
        }
        for id in [
            "txt-record",
            "members",
            "invite-form",
            "apps-title",
            "start",
            "submit-app",
        ] {
            assert!(home.contains(&format!(r#"id="{id}""#)), "thiếu #{id}");
        }
    }
}
