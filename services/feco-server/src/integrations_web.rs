//! Trang web của đề xuất tích hợp (thay đổi integration-proposals): Developer Portal
//! (`/developer/integrations`) và bảng quản trị (`/admin/integrations`).

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use askama::Template;
use axum::{
    body::Bytes,
    extract::{Multipart, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use uuid::Uuid;

use crate::{
    admin::{self, Role},
    connected::format_time,
    csrf,
    dev_web::{explain, member, Incoming},
    developer::{DevError, DevResult, Membership, Problem},
    i18n::Lang,
    integrations::{self as int, Approval, Draft, Level, Proposal, Source},
    listing::{self, Item, ListQuery, Toolbar},
    views::Msg,
    wallet_web::{form, get, render, see_other},
    AppState,
};

// ---------- Nhãn ----------

pub fn status_key(s: &str) -> &'static str {
    match s {
        "submitted" => "int.st.submitted",
        "in_review" => "int.st.in_review",
        "changes_requested" => "int.st.changes_requested",
        "approved" => "int.st.approved",
        "rejected" => "int.st.rejected",
        _ => "int.st.withdrawn",
    }
}

pub fn scan_key(s: &str) -> &'static str {
    match s {
        "pending" => "int.scan.pending",
        "running" => "int.scan.running",
        "scanned" => "int.scan.scanned",
        _ => "int.scan.failed",
    }
}

pub fn level_key(l: Level) -> &'static str {
    match l {
        Level::Ok => "int.level.ok",
        Level::Review => "int.level.review",
        Level::Block => "int.level.block",
    }
}

pub fn check_key(code: &str) -> &'static str {
    match code {
        "secrets" => "int.check.secrets",
        "vulnerabilities" => "int.check.vulnerabilities",
        "suspicious" => "int.check.suspicious",
        "license" => "int.check.license",
        "app_id" => "int.check.app_id",
        _ => "int.check.name",
    }
}

pub fn manual_key(code: &str) -> &'static str {
    match code {
        "content" => "int.manual.content",
        "matches" => "int.manual.matches",
        "privacy" => "int.manual.privacy",
        _ => "int.manual.branding",
    }
}

pub fn event_key(action: &str) -> &'static str {
    match action {
        "submitted" => "int.ev.submitted",
        "resubmitted" => "int.ev.resubmitted",
        "withdrawn" => "int.ev.withdrawn",
        "scanned" => "int.ev.scanned",
        "scan_failed" => "int.ev.scan_failed",
        "rescan" => "int.ev.rescan",
        "note" => "int.ev.note",
        "changes_requested" => "int.ev.changes_requested",
        "rejected" => "int.ev.rejected",
        _ => "int.ev.approved",
    }
}

fn ok_key(k: &str) -> Option<&'static str> {
    Some(match k {
        "submitted" => "int.ok.submitted",
        "resubmitted" => "int.ok.resubmitted",
        "withdrawn" => "int.ok.withdrawn",
        "approved" => "int.ok.approved",
        "saved" => "admin.saved",
        _ => return None,
    })
}

fn ok_messages(lang: Lang, q: &HashMap<String, String>) -> Vec<Msg> {
    q.get("ok")
        .and_then(|k| ok_key(k))
        .map(|k| vec![Msg::success(lang.t(k))])
        .unwrap_or_default()
}

// ---------- Dữ liệu hiển thị ----------

pub struct Row {
    pub id: String,
    pub name: String,
    pub app_id: String,
    pub account: String,
    pub status: String,
    pub status_label: &'static str,
    pub scan_label: &'static str,
    pub created: String,
}

fn row(p: &Proposal) -> Row {
    Row {
        id: p.id.to_string(),
        name: p.name.clone(),
        app_id: p.app_id.clone(),
        account: p.account_name.clone(),
        status: p.status.clone(),
        status_label: status_key(&p.status),
        scan_label: scan_key(&p.scan_status),
        created: format_time(p.created_at),
    }
}

pub struct CheckRow {
    pub label: &'static str,
    pub level: &'static str,
    pub level_label: &'static str,
    pub text: String,
}

pub struct FindingRow {
    pub severity: &'static str,
    pub rule: String,
    pub place: String,
    pub message: String,
    pub excerpt: String,
}

pub struct HighRow {
    /// Tên trường biểu mẫu: `ack:<luật>:<tệp>:<dòng>`.
    pub field: String,
    pub rule: String,
    pub place: String,
    pub message: String,
    pub reason: String,
}

pub struct EventRow {
    pub at: String,
    pub actor: String,
    pub label: &'static str,
    pub note: String,
    pub internal: bool,
}

pub struct ManualRow {
    pub code: &'static str,
    pub label: &'static str,
}

/// Trang chi tiết dùng chung cho người đề xuất và người duyệt.
pub struct Detail {
    pub id: String,
    pub name: String,
    pub app_id: String,
    pub summary: String,
    pub description: String,
    pub website: String,
    pub license: String,
    pub server_side: bool,
    pub redirects: String,
    pub origin: String,
    pub repository: String,
    pub commit: String,
    pub source: String,
    pub status: String,
    pub status_label: &'static str,
    pub scan_status: String,
    pub scan_label: &'static str,
    pub scan_error: String,
    pub account: String,
    pub submitter: String,
    pub created: String,
    pub scanned: String,
    pub checks: Vec<CheckRow>,
    pub has_block: bool,
    pub findings: Vec<FindingRow>,
    pub highs: Vec<HighRow>,
    pub counts: String,
    pub files_scanned: u64,
    pub osv: String,
    pub dependencies: usize,
    pub licenses: String,
    pub has_report: bool,
    pub events: Vec<EventRow>,
    pub decision_note: String,
    pub created_app_id: String,
    pub can_resubmit: bool,
    pub is_open: bool,
    pub manual: Vec<ManualRow>,
}

async fn detail(state: &AppState, lang: Lang, p: &Proposal, reviewer: bool) -> Detail {
    let report = p.report();
    let checks: Vec<CheckRow> = p
        .checks()
        .iter()
        .map(|c| CheckRow {
            label: check_key(&c.code),
            level: c.level.as_str(),
            level_label: level_key(c.level),
            text: c.text(lang).to_owned(),
        })
        .collect();
    let place = |path: &str, line: u32| {
        if line > 0 {
            format!("{path}:{line}")
        } else {
            path.to_owned()
        }
    };
    let findings = report
        .as_ref()
        .map(|r| {
            r.findings
                .iter()
                .map(|f| FindingRow {
                    severity: f.severity.as_str(),
                    rule: f.rule.clone(),
                    place: place(&f.path, f.line),
                    message: f.message.clone(),
                    excerpt: f.excerpt.clone().unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    let acked: BTreeMap<String, String> =
        serde_json::from_value(p.acknowledged.clone()).unwrap_or_default();
    let highs = p
        .high_findings()
        .iter()
        .map(|f| {
            let key = int::finding_key(f);
            HighRow {
                field: format!("ack:{key}"),
                rule: f.rule.clone(),
                place: place(&f.path, f.line),
                message: f.message.clone(),
                reason: acked.get(&key).cloned().unwrap_or_default(),
            }
        })
        .collect();
    let events = int::events(&state.db, p.id, reviewer)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|e| EventRow {
            at: format_time(e.created_at),
            // Người đề xuất không thấy email của người duyệt.
            actor: if e.actor == "system" {
                lang.t("int.actor.system").to_owned()
            } else if reviewer
                || matches!(e.action.as_str(), "submitted" | "resubmitted" | "withdrawn")
            {
                e.actor
            } else {
                lang.t("int.actor.veco").to_owned()
            },
            label: event_key(&e.action),
            note: e.note.unwrap_or_default(),
            internal: e.internal,
        })
        .collect();
    Detail {
        id: p.id.to_string(),
        name: p.name.clone(),
        app_id: p.app_id.clone(),
        summary: p.summary.clone(),
        description: p.description.clone(),
        website: p.website.clone().unwrap_or_default(),
        license: p.license.clone(),
        server_side: p.server_side,
        redirects: p.redirect_uris.join("\n"),
        origin: p.origin.clone(),
        repository: p.repository.clone().unwrap_or_default(),
        commit: p.commit.clone().unwrap_or_default(),
        source: p.source_label(),
        status: p.status.clone(),
        status_label: status_key(&p.status),
        scan_status: p.scan_status.clone(),
        scan_label: scan_key(&p.scan_status),
        scan_error: p.scan_error(lang).unwrap_or_default(),
        account: p.account_name.clone(),
        submitter: p.submitter_email.clone(),
        created: format_time(p.created_at),
        scanned: p.scanned_at.map(format_time).unwrap_or_default(),
        has_block: p.checks().iter().any(|c| c.level == Level::Block),
        checks,
        findings,
        highs,
        counts: report
            .as_ref()
            .map(|r| {
                r.counts()
                    .iter()
                    .map(|(k, v)| format!("{k} {v}"))
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .unwrap_or_default(),
        files_scanned: report.as_ref().map(|r| r.files_scanned).unwrap_or_default(),
        osv: report
            .as_ref()
            .map(|r| r.osv.as_str().to_owned())
            .unwrap_or_default(),
        dependencies: report
            .as_ref()
            .map(|r| r.dependencies.len())
            .unwrap_or_default(),
        licenses: report
            .as_ref()
            .map(|r| {
                r.licenses
                    .iter()
                    .map(|l| format!("{} ({})", l.spdx, l.path))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default(),
        has_report: report.is_some(),
        events,
        decision_note: p.decision_note.clone().unwrap_or_default(),
        created_app_id: p.created_app_id.clone().unwrap_or_default(),
        can_resubmit: p.can_resubmit(),
        is_open: p.is_open(),
        manual: int::MANUAL_CHECKS
            .iter()
            .map(|c| ManualRow {
                code: c,
                label: manual_key(c),
            })
            .collect(),
    }
}

fn problem_text(lang: Lang, e: DevError) -> (StatusCode, Msg) {
    explain(lang, e)
}

fn csrf_problem(lang: Lang) -> DevError {
    DevError::Problem(Problem {
        status: StatusCode::FORBIDDEN,
        code: "csrf",
        vi: lang.t("error.csrf").into(),
        en: lang.t("error.csrf").into(),
    })
}

// ---------- Developer Portal ----------

#[derive(Template)]
#[template(path = "developer_integrations.html")]
struct DevListPage {
    i18n: Lang,
    messages: Vec<Msg>,
    csrf: String,
    rows: Vec<Row>,
    can_edit: bool,
    /// Giá trị biểu mẫu đã nhập (giữ lại khi có lỗi).
    draft: FormValues,
    allow_keep: bool,
}

#[derive(Template)]
#[template(path = "developer_integration.html")]
struct DevDetailPage {
    i18n: Lang,
    messages: Vec<Msg>,
    csrf: String,
    d: Detail,
    can_edit: bool,
    /// Biểu mẫu gửi lại, điền sẵn thông tin hiện tại.
    draft: FormValues,
    allow_keep: bool,
}

/// Giá trị biểu mẫu đề xuất.
#[derive(Default)]
pub struct FormValues {
    pub app_id: String,
    pub name: String,
    pub summary: String,
    pub description: String,
    pub website: String,
    pub license: String,
    pub server_side: bool,
    pub redirects: String,
    pub source_kind: String,
    pub repository: String,
    pub commit: String,
}

impl FormValues {
    fn from_map(f: &BTreeMap<String, String>) -> Self {
        let g = |k: &str| f.get(k).cloned().unwrap_or_default();
        FormValues {
            app_id: g("app_id"),
            name: g("name"),
            summary: g("summary"),
            description: g("description"),
            website: g("website"),
            license: g("license"),
            server_side: g("kind") == "server",
            redirects: g("redirects"),
            source_kind: g("source_kind"),
            repository: g("repository"),
            commit: g("commit"),
        }
    }

    fn from_proposal(p: &Proposal) -> Self {
        FormValues {
            app_id: p.app_id.clone(),
            name: p.name.clone(),
            summary: p.summary.clone(),
            description: p.description.clone(),
            website: p.website.clone().unwrap_or_default(),
            license: p.license.clone(),
            server_side: p.server_side,
            redirects: p.redirect_uris.join("\n"),
            source_kind: "keep".into(),
            repository: p.repository.clone().unwrap_or_default(),
            commit: p.commit.clone().unwrap_or_default(),
        }
    }

    fn draft(&self) -> Draft {
        Draft {
            app_id: self.app_id.clone(),
            name: self.name.clone(),
            summary: self.summary.clone(),
            description: self.description.clone(),
            website: self.website.clone(),
            license: self.license.clone(),
            server_side: self.server_side,
            redirects: self.redirects.clone(),
        }
    }
}

/// Đọc biểu mẫu multipart (token CSRF phải đứng trước tệp): các trường chữ và tệp zip nếu có.
async fn read_multipart(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    multipart: &mut Multipart,
) -> DevResult<(
    BTreeMap<String, String>,
    Option<(std::path::PathBuf, String, u64)>,
)> {
    let bad = |e: axum::extract::multipart::MultipartError| DevError::Upstream(e.to_string());
    let (mut csrf_ok, mut fields, mut stored) = (false, BTreeMap::new(), None);
    while let Some(mut field) = multipart.next_field().await.map_err(bad)? {
        let name = field.name().unwrap_or_default().to_owned();
        if name == csrf::FIELD {
            csrf_ok = csrf::verify(headers, Some(&field.text().await.map_err(bad)?));
        } else if name == "file" {
            if !csrf_ok {
                break;
            }
            if field.file_name().is_none_or(str::is_empty) {
                continue;
            }
            let mut incoming = Incoming::create_source(state).await?;
            while let Some(chunk) = field.chunk().await.map_err(bad)? {
                if let Err(e) = incoming.push(&chunk).await {
                    let _ = tokio::fs::remove_file(&incoming.path).await;
                    return Err(e);
                }
            }
            let (path, sha, size) = incoming.finish().await?;
            if size == 0 {
                let _ = tokio::fs::remove_file(&path).await;
            } else {
                stored = Some((path, sha, size));
            }
        } else {
            fields.insert(name, field.text().await.map_err(bad)?);
        }
    }
    if !csrf_ok {
        if let Some((path, _, _)) = &stored {
            let _ = tokio::fs::remove_file(path).await;
        }
        return Err(csrf_problem(lang));
    }
    Ok((fields, stored))
}

fn source_of(
    v: &FormValues,
    file: Option<(std::path::PathBuf, String, u64)>,
    allow_keep: bool,
) -> DevResult<Source> {
    let drop_file = |f: &Option<(std::path::PathBuf, String, u64)>| {
        if let Some((p, _, _)) = f {
            let _ = std::fs::remove_file(p);
        }
    };
    match v.source_kind.as_str() {
        "git" => {
            drop_file(&file);
            Ok(Source::Git {
                repository: v.repository.clone(),
                commit: v.commit.clone(),
            })
        }
        "zip" => match file {
            Some((path, sha256, size)) => Ok(Source::Upload { path, sha256, size }),
            None => Err(crate::developer::invalid(
                "Hãy chọn tệp zip mã nguồn.",
                "Choose a source zip file.",
            )),
        },
        "keep" if allow_keep => {
            drop_file(&file);
            Ok(Source::Keep)
        }
        _ => {
            drop_file(&file);
            Err(crate::developer::invalid(
                "Hãy chọn nguồn mã: repo hoặc tệp zip.",
                "Choose a source: a repository or a zip file.",
            ))
        }
    }
}

async fn render_dev_list(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    m: &Membership,
    messages: Vec<Msg>,
    draft: FormValues,
    status: StatusCode,
) -> Response {
    let rows = match int::list_for_account(&state.db, m.account.id).await {
        Ok(r) => r.iter().map(row).collect(),
        Err(e) => return problem_text(lang, e.into()).1.text.into_response(),
    };
    let (token, set) = csrf::issue(headers, state.public_url.scheme() == "https");
    render(
        DevListPage {
            i18n: lang,
            messages,
            csrf: token,
            rows,
            can_edit: m.role.can_edit() && m.account.agreement_current() && !m.account.suspended,
            draft: FormValues {
                source_kind: if draft.source_kind.is_empty() {
                    "git".into()
                } else {
                    draft.source_kind
                },
                ..draft
            },
            allow_keep: false,
        },
        lang,
        status,
        set,
    )
}

async fn render_dev_detail(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    m: &Membership,
    id: Uuid,
    messages: Vec<Msg>,
    status: StatusCode,
) -> Response {
    let p = match int::get_for_account(&state.db, m.account.id, id).await {
        Ok(Some(p)) => p,
        Ok(None) => return (StatusCode::NOT_FOUND, lang.t("error.not_found")).into_response(),
        Err(e) => return problem_text(lang, e.into()).1.text.into_response(),
    };
    let d = detail(state, lang, &p, false).await;
    let draft = FormValues::from_proposal(&p);
    let (token, set) = csrf::issue(headers, state.public_url.scheme() == "https");
    render(
        DevDetailPage {
            i18n: lang,
            messages,
            csrf: token,
            d,
            can_edit: m.role.can_edit(),
            draft,
            allow_keep: true,
        },
        lang,
        status,
        set,
    )
}

/// GET /developer/integrations
pub async fn dev_list(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let (_, m) = match member(&state, lang, &headers, "/developer/integrations").await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    render_dev_list(
        &state,
        lang,
        &headers,
        &m,
        ok_messages(lang, &q),
        FormValues::default(),
        StatusCode::OK,
    )
    .await
}

/// POST /developer/integrations (multipart: feco_csrf, các trường, source_kind, repository,
/// commit, file).
pub async fn dev_submit(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let (_, m) = match member(&state, lang, &headers, "/developer/integrations").await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let mut values = FormValues::default();
    let result: DevResult<Uuid> = async {
        let (fields, file) = read_multipart(&state, lang, &headers, &mut multipart).await?;
        values = FormValues::from_map(&fields);
        let source = source_of(&values, file, false)?;
        int::submit(&state, &m, &values.draft(), source).await
    }
    .await;
    match result {
        Ok(id) => see_other(&format!("/developer/integrations/{id}?ok=submitted")),
        Err(e) => {
            let (status, msg) = problem_text(lang, e);
            render_dev_list(&state, lang, &headers, &m, vec![msg], values, status).await
        }
    }
}

/// GET /developer/integrations/{id}
pub async fn dev_detail(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<Uuid>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let (_, m) = match member(&state, lang, &headers, "/developer/integrations").await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    render_dev_detail(
        &state,
        lang,
        &headers,
        &m,
        id,
        ok_messages(lang, &q),
        StatusCode::OK,
    )
    .await
}

/// POST /developer/integrations/{id}/resubmit (multipart, như khi gửi; `source_kind=keep` giữ
/// nguồn cũ).
pub async fn dev_resubmit(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let (_, m) = match member(&state, lang, &headers, "/developer/integrations").await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let result: DevResult<()> = async {
        let (fields, file) = read_multipart(&state, lang, &headers, &mut multipart).await?;
        let values = FormValues::from_map(&fields);
        let source = source_of(&values, file, true)?;
        int::resubmit(&state, &m, id, &values.draft(), source).await
    }
    .await;
    match result {
        Ok(()) => see_other(&format!("/developer/integrations/{id}?ok=resubmitted")),
        Err(e) => {
            let (status, msg) = problem_text(lang, e);
            render_dev_detail(&state, lang, &headers, &m, id, vec![msg], status).await
        }
    }
}

/// POST /developer/integrations/{id}/withdraw
pub async fn dev_withdraw(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (_, m) = match member(&state, lang, &headers, "/developer/integrations").await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let f = form(&body);
    let result = if !csrf::verify(&headers, Some(get(&f, csrf::FIELD))) {
        Err(csrf_problem(lang))
    } else {
        int::withdraw(&state, &m, id).await
    };
    match result {
        Ok(()) => see_other(&format!("/developer/integrations/{id}?ok=withdrawn")),
        Err(e) => {
            let (status, msg) = problem_text(lang, e);
            render_dev_detail(&state, lang, &headers, &m, id, vec![msg], status).await
        }
    }
}

// ---------- Bảng quản trị ----------

#[derive(Template)]
#[template(path = "admin_integrations.html")]
struct AdminPage {
    i18n: Lang,
    messages: Vec<Msg>,
    csrf: String,
    me: String,
    roles: String,
    nav: Vec<admin::NavItem>,
    dev_no_passkey: bool,
    rows: Vec<Row>,
    toolbar: Toolbar,
    detail: Option<Detail>,
    /// Người duyệt là thành viên của tài khoản đề xuất: chỉ xem.
    conflict: bool,
}

async fn gate(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    path: &str,
) -> Result<admin::Admin, Box<Response>> {
    admin::gate(state, lang, headers, path, Some(Role::IntegrationReviewer)).await
}

#[allow(clippy::too_many_arguments)]
async fn render_admin(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    a: &admin::Admin,
    id: Option<Uuid>,
    messages: Vec<Msg>,
    status: StatusCode,
    query: &ListQuery,
) -> Response {
    let all = int::list_all(&state.db).await.unwrap_or_default();
    let total = all.len();
    let filtered = listing::apply(all, query, &["approved", "rejected", "withdrawn"], |p| {
        Item {
            at: Some(p.created_at),
            sender: p.account_name.clone(),
            text: format!("{} {} {}", p.name, p.app_id, p.submitter_email),
            status: p.status.clone(),
        }
    });
    let statuses: Vec<(&str, String)> = [
        "submitted",
        "in_review",
        "changes_requested",
        "approved",
        "rejected",
        "withdrawn",
    ]
    .into_iter()
    .map(|s| (s, lang.t(status_key(s)).to_owned()))
    .collect();
    let toolbar = Toolbar::new(
        lang,
        "/admin/integrations",
        query,
        lang.t("int.ph"),
        lang.t("list.status.all"),
        &statuses,
        filtered.len(),
        total,
    );
    let rows = filtered.iter().map(row).collect();
    let (detail, conflict) = match id {
        Some(id) => match int::get(&state.db, id).await {
            Ok(Some(p)) => {
                let conflict = int::is_member(&state.db, a.subject, p.account_id)
                    .await
                    .unwrap_or(true);
                (Some(detail(state, lang, &p, true).await), conflict)
            }
            _ => return (StatusCode::NOT_FOUND, lang.t("error.not_found")).into_response(),
        },
        None => (None, false),
    };
    let (token, set) = csrf::issue(headers, state.public_url.scheme() == "https");
    render(
        AdminPage {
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
            nav: admin::nav(lang, a, "integrations"),
            dev_no_passkey: state.admin_passkey_optional,
            rows,
            toolbar,
            detail,
            conflict,
        },
        lang,
        status,
        set,
    )
}

/// GET /admin/integrations
pub async fn admin_list(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let a = match gate(&state, lang, &headers, "/admin/integrations").await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    render_admin(
        &state,
        lang,
        &headers,
        &a,
        None,
        Vec::new(),
        StatusCode::OK,
        &ListQuery::parse(&params),
    )
    .await
}

/// GET /admin/integrations/{id}
pub async fn admin_detail(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<Uuid>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let a = match gate(&state, lang, &headers, "/admin/integrations").await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    render_admin(
        &state,
        lang,
        &headers,
        &a,
        Some(id),
        ok_messages(lang, &params),
        StatusCode::OK,
        &ListQuery::default(),
    )
    .await
}

/// POST /admin/integrations/{id}/{action}: `rescan`, `note` (note), `request_changes` (note),
/// `reject` (note), `approve` (manual_<mục>=on, ack:<khóa>=lý do, note).
pub async fn admin_action(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path((id, action)): Path<(Uuid, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let a = match gate(&state, lang, &headers, "/admin/integrations").await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let f = form(&body);
    let result: DevResult<&'static str> = if !csrf::verify(&headers, Some(get(&f, csrf::FIELD))) {
        Err(csrf_problem(lang))
    } else {
        let note = get(&f, "note");
        match action.as_str() {
            "rescan" => int::rescan(&state, &a, id).await.map(|_| "saved"),
            "note" => int::add_note(&state, &a, id, note).await.map(|_| "saved"),
            "request_changes" => int::request_changes(&state, &a, id, note)
                .await
                .map(|_| "saved"),
            "reject" => int::reject(&state, &a, id, note).await.map(|_| "saved"),
            "approve" => {
                let approval = Approval {
                    manual: int::MANUAL_CHECKS
                        .iter()
                        .filter(|c| get(&f, &format!("manual_{c}")) == "on")
                        .map(|c| (*c).to_owned())
                        .collect(),
                    acks: f
                        .iter()
                        .filter_map(|(k, v)| {
                            k.strip_prefix("ack:")
                                .map(|key| (key.to_owned(), v.clone()))
                        })
                        .collect(),
                    note: note.to_owned(),
                };
                int::approve(&state, &a, id, &approval)
                    .await
                    .map(|_| "approved")
            }
            _ => return (StatusCode::NOT_FOUND, lang.t("error.not_found")).into_response(),
        }
    };
    match result {
        Ok(ok) => see_other(&format!("/admin/integrations/{id}?ok={ok}")),
        Err(e) => {
            let (status, msg) = problem_text(lang, e);
            render_admin(
                &state,
                lang,
                &headers,
                &a,
                Some(id),
                vec![msg],
                status,
                &ListQuery::default(),
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mọi nhãn tạo theo trạng thái đều có bản dịch (khóa động, test regex không bắt được).
    #[test]
    fn labels_are_translated() {
        let mut keys: Vec<&str> = Vec::new();
        for s in [
            "submitted",
            "in_review",
            "changes_requested",
            "approved",
            "rejected",
            "withdrawn",
        ] {
            keys.push(status_key(s));
        }
        for s in ["pending", "running", "scanned", "failed"] {
            keys.push(scan_key(s));
        }
        for l in [Level::Ok, Level::Review, Level::Block] {
            keys.push(level_key(l));
        }
        for c in [
            "secrets",
            "vulnerabilities",
            "suspicious",
            "license",
            "app_id",
            "name",
        ] {
            keys.push(check_key(c));
        }
        for c in int::MANUAL_CHECKS {
            keys.push(manual_key(c));
        }
        for a in [
            "submitted",
            "resubmitted",
            "withdrawn",
            "scanned",
            "scan_failed",
            "rescan",
            "note",
            "changes_requested",
            "rejected",
            "approved",
        ] {
            keys.push(event_key(a));
        }
        for k in ["submitted", "resubmitted", "withdrawn", "approved", "saved"] {
            keys.push(ok_key(k).unwrap());
        }
        let mut seen = std::collections::BTreeSet::new();
        for k in keys {
            for lang in [Lang::Vi, Lang::En, Lang::Fr, Lang::Ja] {
                assert!(!lang.t(k).is_empty(), "{k} ({lang:?})");
            }
            seen.insert(k);
        }
        // Mỗi giá trị có nhãn riêng (không rơi vào nhánh mặc định).
        assert_eq!(seen.len(), 6 + 4 + 3 + 6 + 4 + 10 + 5);
    }
}
