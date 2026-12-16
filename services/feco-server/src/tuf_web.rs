//! Bảng quản trị: hàng đợi ký kho phân phối (thay đổi blob-storage-for-distribution, design B3).
//! Chỉ vai trò Quản trị hệ thống xem và hủy yêu cầu đang chờ; mỗi lần hủy ghi nhật ký kiểm toán.

use std::sync::Arc;

use askama::Template;
use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};

use crate::{
    admin::{self, Role},
    connected::format_time,
    csrf,
    i18n::Lang,
    tuf_queue,
    views::Msg,
    wallet_web::{form, get, render},
    AppState,
};

pub struct JobRow {
    pub id: i64,
    pub kind: String,
    pub requested_by: String,
    pub status: String,
    pub status_label: String,
    pub attempts: i32,
    pub error: String,
    pub created: String,
    pub next: String,
    pub cancellable: bool,
}

#[derive(Template)]
#[template(path = "admin_tuf_jobs.html")]
struct TufJobsPage {
    i18n: Lang,
    messages: Vec<Msg>,
    csrf: String,
    me: String,
    roles: String,
    nav: Vec<admin::NavItem>,
    dev_no_passkey: bool,
    jobs: Vec<JobRow>,
}

async fn gate(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
) -> Result<admin::Admin, Box<Response>> {
    let a = admin::gate(
        state,
        lang,
        headers,
        "/admin/tuf-jobs",
        Some(Role::Sysadmin),
    )
    .await?;
    Ok(a)
}

async fn render_page(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    a: &admin::Admin,
    messages: Vec<Msg>,
    status: StatusCode,
) -> Response {
    let jobs = match tuf_queue::recent(state).await {
        Ok(jobs) => jobs,
        Err(e) => {
            tracing::error!(error = %e, "không đọc được hàng đợi ký");
            return (StatusCode::INTERNAL_SERVER_ERROR, lang.t("error.render")).into_response();
        }
    };
    let jobs = jobs
        .into_iter()
        .map(|j| JobRow {
            id: j.id,
            status_label: lang.t(&format!("tuf.status.{}", j.status)).to_owned(),
            cancellable: j.status == "queued",
            next: if j.status == "queued" {
                format_time(j.next_attempt_at)
            } else {
                j.finished_at.map(format_time).unwrap_or_default()
            },
            kind: j.kind,
            requested_by: j.requested_by,
            status: j.status,
            attempts: j.attempts,
            error: j.last_error.unwrap_or_default(),
            created: format_time(j.created_at),
        })
        .collect();
    let (token, set) = csrf::issue(headers, state.public_url.scheme() == "https");
    render(
        TufJobsPage {
            i18n: lang,
            messages,
            csrf: token,
            me: a.email.clone(),
            roles: a
                .roles
                .iter()
                .map(|r| r.label(lang))
                .collect::<Vec<_>>()
                .join(", "),
            nav: admin::nav(lang, a, "tuf-jobs"),
            dev_no_passkey: state.admin_passkey_optional,
            jobs,
        },
        lang,
        status,
        set,
    )
}

/// GET /admin/tuf-jobs: yêu cầu đang chờ và 20 yêu cầu gần nhất.
pub async fn page(State(state): State<Arc<AppState>>, lang: Lang, headers: HeaderMap) -> Response {
    let a = match gate(&state, lang, &headers).await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    render_page(&state, lang, &headers, &a, Vec::new(), StatusCode::OK).await
}

/// POST /admin/tuf-jobs/{id}/cancel: hủy một yêu cầu còn chờ.
pub async fn cancel(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<i64>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(get(&f, csrf::FIELD))) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let a = match gate(&state, lang, &headers).await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let (message, status) =
        match tuf_queue::cancel(&state, id, crate::audit::Actor::Admin(a.email.clone())).await {
            Ok(true) => (Msg::success(lang.t("tuf.cancelled")), StatusCode::OK),
            Ok(false) => (Msg::error(lang.t("tuf.not_queued")), StatusCode::CONFLICT),
            Err(e) => {
                tracing::error!(error = %e, job = id, "không hủy được yêu cầu ký");
                (
                    Msg::error(lang.t("error.render")),
                    StatusCode::INTERNAL_SERVER_ERROR,
                )
            }
        };
    render_page(&state, lang, &headers, &a, vec![message], status).await
}
