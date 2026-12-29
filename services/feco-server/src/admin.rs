//! Bảng quản trị (spec admin-console, nhóm task 14): `/admin`.
//!
//! - Năm vai trò: Người duyệt app, Hỗ trợ, Quản lý dự án, Tài chính, Quản trị hệ thống. Mỗi vai trò
//!   chỉ thấy và gọi được phần của mình: chức năng khác bị ẩn và lời gọi trực tiếp trả 403.
//! - Vào bảng quản trị cần phiên đã xác thực bằng passkey hoặc khóa bảo mật phần cứng (WebAuthn);
//!   riêng dev có thể bỏ bằng `FECO_ADMIN_PASSKEY_OPTIONAL=true` (mọi trang hiện cảnh báo).
//! - Trang chủ là dashboard: thẻ số liệu theo vai trò con và biểu đồ doanh thu (thay đổi
//!   web-ui-and-japanese).
//! - Mọi thao tác ghi nhật ký kiểm toán; xem hồ sơ người dùng phải nhập lý do.
//! - Không có chức năng đăng nhập thay người dùng hay xem dữ liệu trong app con.

use std::{collections::HashMap, sync::Arc};

use askama::Template;
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{json, Value};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::{
    audit::{self, Actor},
    csrf,
    i18n::Lang,
    kratos::{FlowKind, InitOptions, Whoami},
    listing::{self, Item, ListQuery, Toolbar},
    orders::{self, OrderError, Status},
    payments::{self, Requester},
    review,
    views::Msg,
    AppState,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Reviewer,
    Support,
    ProjectManager,
    Finance,
    Sysadmin,
    /// Duyệt đề xuất tích hợp app (thay đổi integration-proposals).
    IntegrationReviewer,
}

impl Role {
    pub const ALL: [Role; 6] = [
        Role::Reviewer,
        Role::Support,
        Role::ProjectManager,
        Role::Finance,
        Role::Sysadmin,
        Role::IntegrationReviewer,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Reviewer => "reviewer",
            Role::Support => "support",
            Role::ProjectManager => "project_manager",
            Role::Finance => "finance",
            Role::Sysadmin => "sysadmin",
            Role::IntegrationReviewer => "integration_reviewer",
        }
    }

    pub fn parse(s: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.as_str() == s)
    }

    pub fn label(self, lang: Lang) -> &'static str {
        lang.t(match self {
            Role::Reviewer => "admin.role.reviewer",
            Role::Support => "admin.role.support",
            Role::ProjectManager => "admin.role.project_manager",
            Role::Finance => "admin.role.finance",
            Role::Sysadmin => "admin.role.sysadmin",
            Role::IntegrationReviewer => "admin.role.integration_reviewer",
        })
    }

    /// Mục của bảng quản trị dành cho vai trò.
    fn section(self) -> (&'static str, &'static str) {
        match self {
            Role::Reviewer => ("/admin/reviews", "admin.nav.reviews"),
            Role::Support => ("/admin/users", "admin.nav.users"),
            Role::ProjectManager => ("/admin/orders", "admin.nav.orders"),
            Role::Finance => ("/admin/refunds", "admin.nav.refunds"),
            Role::Sysadmin => ("/admin/members", "admin.nav.members"),
            Role::IntegrationReviewer => ("/admin/integrations", "admin.nav.integrations"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Admin {
    pub subject: Uuid,
    pub email: String,
    pub roles: Vec<Role>,
    /// V-Coin đang bật (`FECO_FCOIN`); khi ẩn, bảng quản trị không có mục Ví V-Coin
    /// (thay đổi hide-fcoin-admin).
    pub fcoin: bool,
}

impl Admin {
    pub fn has(&self, r: Role) -> bool {
        self.roles.contains(&r)
    }

    fn actor(&self) -> Actor {
        Actor::Admin(self.email.clone())
    }
}

/// Phương thức xác thực trong phiên được coi là passkey hoặc khóa bảo mật phần cứng.
pub fn has_security_key(session: &Value) -> bool {
    session["authentication_methods"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|m| matches!(m["method"].as_str(), Some("webauthn" | "passkey")))
}

pub async fn admin_roles(
    state: &AppState,
    subject: Uuid,
) -> sqlx::Result<Option<(String, Vec<Role>)>> {
    let row: Option<(String, Vec<String>)> =
        sqlx::query_as("SELECT email, roles FROM admin_members WHERE subject = $1")
            .bind(subject)
            .fetch_optional(&state.db)
            .await?;
    Ok(row.map(|(e, r)| (e, r.iter().filter_map(|x| Role::parse(x)).collect())))
}

fn page_status(lang: Lang, status: StatusCode, key: &str) -> Response {
    (status, Html(format!("<!doctype html><meta charset=\"utf-8\"><title>V-Eco</title><p>{}</p><p><a href=\"/\">V-Eco</a></p>", lang.t(key)))).into_response()
}

fn see_other(to: &str) -> Response {
    let mut res = StatusCode::SEE_OTHER.into_response();
    if let Ok(v) = HeaderValue::from_str(to) {
        res.headers_mut().insert(header::LOCATION, v);
    }
    res
}

/// Cổng vào bảng quản trị: đăng nhập, là thành viên quản trị, phiên có passkey hoặc khóa bảo mật,
/// và (nếu có) đúng vai trò. Sai vai trò trả 403.
pub async fn gate(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    path: &str,
    need: Option<Role>,
) -> Result<Admin, Box<Response>> {
    let (admin, key) = member(state, lang, headers, path).await?;
    if !key {
        return Err(Box::new(page_status(
            lang,
            StatusCode::FORBIDDEN,
            "admin.need_security_key",
        )));
    }
    if let Some(r) = need {
        require_role(state, lang, &admin, path, r).await?;
    }
    Ok(admin)
}

/// Thành viên quản trị của phiên, và phiên có đủ mạnh cho việc quản trị không (passkey, khóa bảo mật,
/// hoặc dev đã bỏ yêu cầu đó). Nơi gọi MUST kiểm giá trị thứ hai trước khi cho xem hay làm gì.
pub(crate) async fn member(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    path: &str,
) -> Result<(Admin, bool), Box<Response>> {
    let cookie = headers.get(header::COOKIE).and_then(|v| v.to_str().ok());
    let session = match state.kratos.whoami(cookie).await {
        Ok(Whoami::Session(s)) => s,
        Ok(Whoami::NeedsSecondFactor(to)) => return Err(Box::new(see_other(&to))),
        Ok(Whoami::Anonymous) => {
            let url = state.kratos.browser_init_url(
                FlowKind::Login,
                &InitOptions {
                    return_to: Some(format!(
                        "{}{}",
                        state.public_url,
                        path.trim_start_matches('/')
                    )),
                    ..Default::default()
                },
            );
            return Err(Box::new(see_other(url.as_str())));
        }
        Err(e) => {
            tracing::error!(error = %e, "không hỏi được phiên Kratos");
            return Err(Box::new(page_status(
                lang,
                StatusCode::SERVICE_UNAVAILABLE,
                "error.unavailable",
            )));
        }
    };
    let subject: Uuid = session["identity"]["id"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| Box::new(page_status(lang, StatusCode::FORBIDDEN, "admin.forbidden")))?;
    let (email, roles) = match admin_roles(state, subject).await {
        Ok(Some(x)) => x,
        Ok(None) => {
            return Err(Box::new(page_status(
                lang,
                StatusCode::FORBIDDEN,
                "admin.forbidden",
            )))
        }
        Err(e) => {
            tracing::error!(error = %e, "không đọc được vai trò quản trị");
            return Err(Box::new(page_status(
                lang,
                StatusCode::SERVICE_UNAVAILABLE,
                "error.unavailable",
            )));
        }
    };
    let admin = Admin {
        subject,
        email,
        roles,
        fcoin: state.fcoin_enabled,
    };
    let key = has_security_key(&session) || state.admin_passkey_optional;
    Ok((admin, key))
}

/// Sai vai trò: ghi nhật ký kiểm toán và trả 403.
pub(crate) async fn require_role(
    state: &AppState,
    lang: Lang,
    admin: &Admin,
    path: &str,
    need: Role,
) -> Result<(), Box<Response>> {
    if admin.has(need) {
        return Ok(());
    }
    audit::record(
        &state.db,
        admin.actor(),
        "admin.forbidden",
        Some(path),
        None,
        json!({"needed": need.as_str()}),
    )
    .await;
    Err(Box::new(page_status(
        lang,
        StatusCode::FORBIDDEN,
        "admin.role_forbidden",
    )))
}

fn form(body: &Bytes) -> Vec<(String, String)> {
    form_urlencoded::parse(body).into_owned().collect()
}

fn field<'a>(f: &'a [(String, String)], k: &str) -> &'a str {
    f.iter()
        .find(|(n, _)| n == k)
        .map(|(_, v)| v.as_str())
        .unwrap_or_default()
}

fn explain(lang: Lang, e: OrderError) -> Msg {
    match e {
        OrderError::Problem { vi, en, .. } => Msg::error(if lang == Lang::Vi { vi } else { en }),
        OrderError::Db(e) => {
            tracing::error!(error = %e, "lỗi cơ sở dữ liệu ở bảng quản trị");
            Msg::error(lang.t("error.unavailable"))
        }
    }
}

fn when(t: OffsetDateTime) -> String {
    t.format(&time::macros::format_description!(
        "[day]/[month]/[year] [hour]:[minute]"
    ))
    .unwrap_or_default()
}

/// Email che bớt: `an***@example.com`.
pub fn mask_email(email: &str) -> String {
    match email.split_once('@') {
        Some((local, domain)) => {
            let keep: String = local.chars().take(2).collect();
            format!("{keep}***@{domain}")
        }
        None => "***".into(),
    }
}

// ---------- Trang ----------

pub struct NavItem {
    pub href: &'static str,
    pub label: &'static str,
    pub current: bool,
}

pub struct ReviewView {
    pub version_id: String,
    pub app: String,
    /// Tên hiển thị của app (cổng nhà phát triển); rỗng thì dùng mã app.
    pub name: String,
    /// Tên tài khoản nhà phát triển (người gửi, thay đổi admin-list-tools).
    pub developer: String,
    pub version: String,
    pub waited: String,
    pub reason: String,
    /// Nguồn của phiên bản: repo, nhánh, release, commit.
    pub prov: Provenance,
    /// Kết quả kiểm tra từng gói.
    pub packages: Vec<PackageRow>,
    /// Kết quả kiểm tra dạng khác (dữ liệu cũ), mỗi dòng một mục.
    pub checks: Vec<String>,
    pub diff: Vec<String>,
    /// Báo cáo quét mã nguồn (thay đổi chat-and-source-scan).
    pub source: Option<crate::source_scan::SourceView>,
}

/// Một phiên bản đã duyệt, chờ người duyệt phát hành (thay đổi repo-linked-submission, spec
/// admin-console "Phát hành phiên bản").
pub struct ReadyView {
    pub version_id: String,
    pub app: String,
    pub name: String,
    pub version: String,
    pub developer: String,
    /// Nguồn của phiên bản: repo, nhánh, release, commit.
    pub prov: Provenance,
    pub waited: String,
    /// Tóm tắt kiểm tra tự động.
    pub checks: String,
    /// Kết quả kiểm tra từng gói.
    pub packages: Vec<PackageRow>,
    /// Báo cáo quét mã nguồn (nếu có).
    pub report: Option<crate::source_scan::SourceView>,
    /// Đang ký vào kho phân phối (đã bấm Phát hành).
    pub releasing: bool,
}

/// Nguồn của một phiên bản trong hàng duyệt: nộp tay, repo công khai hay repo liên kết.
#[derive(Default)]
pub struct Provenance {
    /// "Nộp tay", "Repo GitHub công khai", "Repo liên kết (GitLab)".
    pub kind: String,
    /// URL repo (https), rỗng khi nộp tay.
    pub repository: String,
    /// Nhánh mà liên kết repo theo dõi.
    pub branch: String,
    /// Tag release, ví dụ `v1.3.0`.
    pub release: String,
    /// Commit rút gọn 7 ký tự.
    pub commit: String,
    /// Commit đầy đủ, cho thuộc tính `title`.
    pub commit_full: String,
    /// Trang commit trên nhà cung cấp; rỗng khi không dựng được.
    pub commit_url: String,
}

/// Một gói trong kết quả kiểm tra tự động.
pub struct PackageRow {
    pub platform: String,
    pub files: u64,
    /// `ok`, `warn` hoặc `error` (lớp CSS của nhãn).
    pub tone: &'static str,
    pub status: String,
    /// Mã độc, lỗi gói, engine không chạy được.
    pub notes: Vec<String>,
}

type ProvenanceRow = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Nguồn của phiên bản `version_id`: `source_submissions` (repo, commit), `origin_ref` (tag
/// release) và liên kết repo của app (nhà cung cấp, nhánh).
async fn provenance(state: &AppState, lang: Lang, version_id: Uuid) -> sqlx::Result<Provenance> {
    let row: Option<ProvenanceRow> = sqlx::query_as(
        "SELECT v.origin_ref, s.origin, s.repository, s.commit, r.provider, r.branch
         FROM app_versions v
         LEFT JOIN source_submissions s ON s.version_id = v.id
         LEFT JOIN repo_links r ON r.app_id = v.app_id
         WHERE v.id = $1",
    )
    .bind(version_id)
    .fetch_optional(&state.db)
    .await?;
    let Some((tag, origin, repository, commit, provider, branch)) = row else {
        return Ok(Provenance::default());
    };
    Ok(build_provenance(
        lang,
        tag.as_deref(),
        origin.as_deref(),
        repository.as_deref(),
        commit.as_deref(),
        provider.as_deref(),
        branch.as_deref(),
    ))
}

fn build_provenance(
    lang: Lang,
    tag: Option<&str>,
    origin: Option<&str>,
    repository: Option<&str>,
    commit: Option<&str>,
    provider: Option<&str>,
    branch: Option<&str>,
) -> Provenance {
    let provider_name = |p: &str| match p {
        "github" => "GitHub",
        "gitlab" => "GitLab",
        "azure" => "Azure DevOps",
        _ => "",
    };
    let (kind, provider) = match origin {
        Some("repo_link") => {
            let p = provider.unwrap_or_default();
            (
                format!("{} ({})", lang.t("admin.src.repo_link"), provider_name(p)),
                p,
            )
        }
        Some("git") => (lang.t("admin.src.git").to_owned(), "github"),
        _ => (lang.t("admin.ready.manual_upload").to_owned(), ""),
    };
    // Chỉ dựng liên kết tới repo https; mọi thứ khác hiện dạng chữ.
    let repository = repository
        .filter(|r| r.starts_with("https://"))
        .map(|r| r.trim_end_matches('/').to_owned())
        .unwrap_or_default();
    let commit_full = commit
        .filter(|c| c.len() >= 7 && c.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or_default()
        .to_owned();
    let commit_url = if repository.is_empty() || commit_full.is_empty() {
        String::new()
    } else if provider == "gitlab" {
        format!("{repository}/-/commit/{commit_full}")
    } else {
        format!("{repository}/commit/{commit_full}")
    };
    Provenance {
        kind,
        repository,
        branch: if origin == Some("repo_link") {
            branch.unwrap_or_default().to_owned()
        } else {
            String::new()
        },
        release: tag
            .filter(|t| *t != "upload")
            .unwrap_or_default()
            .to_owned(),
        commit: commit_full.get(..7).unwrap_or_default().to_owned(),
        commit_url,
        commit_full,
    }
}

/// `checks.packages` (danh sách `scan::Report`) thành các dòng bảng.
fn package_rows(lang: Lang, checks: &Value) -> Vec<PackageRow> {
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect()
    };
    checks["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let mut notes = Vec::new();
            let malware = p["malware"].as_array().filter(|m| m.len() == 3);
            if let Some(m) = malware {
                let s = |i: usize| m[i].as_str().unwrap_or_default();
                notes.push(format!(
                    "{}: {} ({}) · {}",
                    lang.t("admin.pkg.malware"),
                    s(1),
                    s(0),
                    s(2)
                ));
            }
            let problems = strings(&p["problems"]);
            let engine_errors = strings(&p["engine_errors"]);
            notes.extend(problems.iter().cloned());
            notes.extend(
                engine_errors
                    .iter()
                    .map(|e| format!("{}: {e}", lang.t("admin.pkg.engine_error"))),
            );
            let (tone, status) = if malware.is_some() || !problems.is_empty() {
                ("error", lang.t("admin.pkg.failed"))
            } else if !engine_errors.is_empty() {
                ("warn", lang.t("admin.pkg.incomplete"))
            } else {
                ("ok", lang.t("admin.pkg.clean"))
            };
            PackageRow {
                platform: p["platform"].as_str().unwrap_or_default().to_owned(),
                files: p["files"].as_u64().unwrap_or(0),
                tone,
                status: status.to_owned(),
                notes,
            }
        })
        .collect()
}

/// Trang app trong bảng quản trị: các phiên bản và việc quay lại phiên bản trước (thay đổi
/// repo-linked-submission, spec admin-console "Quay lại phiên bản trước").
pub struct AdminAppView {
    pub app_id: String,
    pub name: String,
    /// Bản hiện hành (lớn nhất đang phát hành).
    pub current: String,
    /// Bản quay về được, mới trước: (phiên bản, nền tảng).
    pub older: Vec<(String, String)>,
    /// Mọi phiên bản: (phiên bản, nhãn trạng thái, mã trạng thái).
    pub versions: Vec<(String, String, String)>,
    /// Hộp xác nhận đang mở.
    pub confirm: Option<RollbackConfirm>,
    /// Liên kết repo của app (nếu có), cho nút "Kiểm tra repo ngay".
    pub repo: Option<crate::repo_link::LinkView>,
}

pub struct RollbackConfirm {
    pub target: String,
    pub reason: String,
    pub withdrawn: Vec<String>,
    pub missing: Vec<String>,
}

/// Một cảnh báo kiểm duyệt trên trang Hàng chờ duyệt (thay đổi dependency-rescan, design R4).
pub struct AlertRow {
    pub kind: String,
    pub kind_label: String,
    pub message: String,
    pub app: String,
    pub version: String,
    pub at: String,
    /// Dòng chi tiết (ví dụ các lỗ hổng mới).
    pub lines: Vec<String>,
}

pub struct OrderRow {
    pub id: String,
    pub code: String,
    pub title: String,
    pub status: String,
    pub due: String,
    pub warning: bool,
    /// Email khách hàng (người gửi), mã trạng thái và lúc tạo: cho bộ lọc (admin-list-tools).
    pub customer: String,
    pub status_code: String,
    pub created: OffsetDateTime,
}

pub struct MilestoneRow {
    pub position: i32,
    pub title: String,
    pub amount: String,
    pub status: String,
    pub due: String,
}

pub struct ThreadRow {
    pub author: String,
    pub body: String,
    pub at: String,
}

pub struct OrderDetail {
    pub id: String,
    pub code: String,
    pub title: String,
    pub status: String,
    pub description: String,
    pub milestones: Vec<MilestoneRow>,
    pub thread: Vec<ThreadRow>,
    pub can_quote: bool,
    pub disputed: bool,
    pub quote_example: String,
}

pub struct RefundRow {
    pub id: String,
    /// Người tạo lệnh và lúc tạo (admin-list-tools).
    pub by: String,
    pub created: String,
    pub transaction: String,
    pub amount: String,
    pub status: String,
    pub reason: String,
    pub approvals: String,
    pub needed: usize,
    /// Lệnh đang xử lý: chỉ còn đối chiếu với cổng (fcoin-payments-hardening).
    pub processing: bool,
    /// Ghi chú của lần gửi, ví dụ "chưa rõ kết quả: …".
    pub failure: String,
}

/// Giao dịch thành công: id, mã đơn, cổng, số tiền, đã hoàn.
type TxQueryRow = (Uuid, String, String, i64, i64);

pub struct TxRow {
    pub id: String,
    pub order: String,
    pub provider: String,
    pub amount: String,
    pub refunded: String,
}

pub struct UserRow {
    pub id: String,
    pub email: String,
}

pub struct UserProfile {
    pub id: String,
    pub email: String,
    pub verified: bool,
    pub created: String,
    pub sessions: usize,
    pub orders: Vec<String>,
    pub reason: String,
}

pub struct MemberRow {
    pub subject: String,
    pub email: String,
    /// Vai trò nền tảng (Lập trình viên, Quản trị viên).
    pub platform: String,
    /// Mã vai trò nền tảng, để nút "Sửa" điền sẵn biểu mẫu đổi vai trò.
    pub platform_code: &'static str,
    /// Vai trò con của quản trị viên (nhãn).
    pub roles: Vec<&'static str>,
    /// Mã vai trò con, cách nhau bằng dấu cách (cho nút "Sửa").
    pub role_codes: String,
}

/// Yêu cầu quyền Lập trình viên đang chờ (trang Phân quyền).
pub struct RoleRequestRow {
    pub id: String,
    pub email: String,
    pub note: String,
    pub created: String,
    /// Vai trò xin (tên hiển thị) và thông tin tổ chức nếu có.
    pub role: &'static str,
    pub organization: String,
    /// Nguồn: "Chọn khi đăng ký" hoặc "Trang Vai trò" (thay đổi role-at-registration).
    pub source: &'static str,
    pub from_registration: bool,
    /// "Email đã xác minh", "Email chưa xác minh", hoặc rỗng khi Kratos không trả lời.
    pub email_status: String,
    pub email_verified: bool,
}

pub struct RoleOption {
    pub code: &'static str,
    pub label: &'static str,
}

/// Thẻ số liệu trên dashboard (spec admin-console, "Dashboard quản trị").
pub struct Kpi {
    pub id: &'static str,
    pub label: &'static str,
    pub value: String,
    pub note: String,
    pub href: &'static str,
    /// Cần chú ý (số > 0 ở hàng chờ).
    pub attention: bool,
}

/// Một cột của biểu đồ doanh thu theo ngày.
pub struct Bar {
    pub day: String,
    pub amount: String,
    /// Chiều cao so với ngày cao nhất, phần trăm.
    pub pct: u32,
}

/// Số liệu doanh thu cho dashboard: (ngày giờ VN, số tiền) của giao dịch thành công.
fn revenue_bars(rows: &[(time::Date, i64)], today: time::Date, days: i64) -> Vec<Bar> {
    let per_day: Vec<(time::Date, i64)> = (0..days)
        .rev()
        .map(|i| {
            let d = today - Duration::days(i);
            let amount = rows
                .iter()
                .filter(|(day, _)| *day == d)
                .map(|(_, a)| *a)
                .sum::<i64>();
            (d, amount)
        })
        .collect();
    let max = per_day.iter().map(|(_, a)| *a).max().unwrap_or(0).max(1);
    per_day
        .into_iter()
        .map(|(d, amount)| Bar {
            day: format!("{:02}/{:02}", d.day(), u8::from(d.month())),
            amount: orders::vnd(amount),
            pct: u32::try_from(amount * 100 / max).unwrap_or(0),
        })
        .collect()
}

/// Số người dùng được đếm lại tối đa mỗi 10 phút (QUESTIONS 80): mở dashboard không gọi Kratos
/// liệt kê toàn bộ danh tính mỗi lần.
pub const USER_COUNT_TTL: std::time::Duration = std::time::Duration::from_secs(600);

/// Số danh tính trong Kratos, lấy từ bộ nhớ đệm nếu còn mới.
pub async fn user_count(state: &AppState) -> Result<usize, crate::kratos::KratosError> {
    if let Some((at, n)) = *state.user_count.lock().expect("khóa") {
        if at.elapsed() < USER_COUNT_TTL {
            return Ok(n);
        }
    }
    let n = state.kratos.list_identities().await?.len();
    *state.user_count.lock().expect("khóa") = Some((std::time::Instant::now(), n));
    Ok(n)
}

/// Múi giờ hiển thị của dashboard (Việt Nam, UTC+7).
const VN: time::UtcOffset = time::macros::offset!(+7);

async fn dashboard(state: &AppState, lang: Lang, admin: &Admin, page: &mut AdminPage) {
    let db = &state.db;
    let count = |r: sqlx::Result<i64>| match r {
        Ok(n) => n.to_string(),
        Err(e) => {
            tracing::error!(error = %e, "không đọc được số liệu dashboard");
            "—".into()
        }
    };
    let mut kpis: Vec<Kpi> = Vec::new();
    if admin.has(Role::Sysadmin) {
        let n: sqlx::Result<i64> =
            sqlx::query_scalar("SELECT count(*) FROM role_requests WHERE status = 'pending'")
                .fetch_one(db)
                .await;
        let attention = matches!(n, Ok(x) if x > 0);
        kpis.push(Kpi {
            id: "kpi-role-requests",
            label: lang.t("admin.dash.role_requests"),
            value: count(n),
            note: String::new(),
            href: "/admin/members",
            attention,
        });
    }
    if admin.has(Role::Sysadmin) || admin.has(Role::Support) {
        let users = match user_count(state).await {
            Ok(n) => n.to_string(),
            Err(e) => {
                tracing::warn!(error = %e, "không đếm được người dùng");
                "—".into()
            }
        };
        let devs = count(
            sqlx::query_scalar("SELECT count(*) FROM role_grants WHERE role = 'developer'")
                .fetch_one(db)
                .await,
        );
        let admins = count(
            sqlx::query_scalar("SELECT count(*) FROM admin_members")
                .fetch_one(db)
                .await,
        );
        kpis.push(Kpi {
            id: "kpi-users",
            label: lang.t("admin.dash.users"),
            value: users,
            note: lang
                .t("admin.dash.users_note")
                .replace("{developers}", &devs)
                .replace("{admins}", &admins),
            href: if admin.has(Role::Support) {
                "/admin/users"
            } else {
                "/admin/members"
            },
            attention: false,
        });
    }
    if admin.has(Role::Reviewer) {
        let n = review::manual_queue(db).await.map(|q| q.len() as i64);
        let attention = matches!(n, Ok(x) if x > 0);
        kpis.push(Kpi {
            id: "kpi-reviews",
            label: lang.t("admin.dash.reviews"),
            value: count(n),
            note: String::new(),
            href: "/admin/reviews",
            attention,
        });
    }
    if admin.has(Role::ProjectManager) {
        match order_rows(state, lang, OffsetDateTime::now_utc()).await {
            Ok(rows) => {
                let due = rows.iter().filter(|r| r.warning).count();
                kpis.push(Kpi {
                    id: "kpi-orders-due",
                    label: lang.t("admin.dash.orders_due"),
                    value: due.to_string(),
                    note: lang
                        .t("admin.dash.orders_note")
                        .replace("{open}", &rows.len().to_string()),
                    href: "/admin/orders",
                    attention: due > 0,
                });
            }
            Err(e) => tracing::error!(error = %e, "không đọc được đơn cho dashboard"),
        }
    }
    if admin.has(Role::Finance) {
        let n: sqlx::Result<i64> =
            sqlx::query_scalar("SELECT count(*) FROM refunds WHERE status = 'pending_approval'")
                .fetch_one(db)
                .await;
        let attention = matches!(n, Ok(x) if x > 0);
        kpis.push(Kpi {
            id: "kpi-refunds",
            label: lang.t("admin.dash.refunds"),
            value: count(n),
            note: String::new(),
            href: "/admin/refunds",
            attention,
        });
        let since = OffsetDateTime::now_utc() - Duration::days(30);
        let rev: sqlx::Result<(i64, i64)> = sqlx::query_as(
            "SELECT coalesce(sum(amount_vnd), 0)::bigint, count(*) FROM payment_transactions
             WHERE status = 'succeeded' AND settled_at >= $1",
        )
        .bind(since)
        .fetch_one(db)
        .await;
        let (value, note) = match rev {
            Ok((sum, n)) => (
                orders::vnd(sum),
                lang.t("admin.dash.revenue_note")
                    .replace("{count}", &n.to_string()),
            ),
            Err(e) => {
                tracing::error!(error = %e, "không đọc được doanh thu");
                ("—".into(), String::new())
            }
        };
        kpis.push(Kpi {
            id: "kpi-revenue",
            label: lang.t("admin.dash.revenue"),
            value,
            note,
            href: "/admin/refunds",
            attention: false,
        });
        let today = OffsetDateTime::now_utc().to_offset(VN).date();
        let days: sqlx::Result<Vec<(time::Date, i64)>> = sqlx::query_as(
            "SELECT (settled_at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date AS d, sum(amount_vnd)::bigint
             FROM payment_transactions WHERE status = 'succeeded' AND settled_at >= $1 GROUP BY d",
        )
        .bind(OffsetDateTime::now_utc() - Duration::days(15))
        .fetch_all(db)
        .await;
        match days {
            Ok(rows) => {
                page.chart_total = orders::vnd(rows.iter().map(|(_, a)| a).sum());
                page.chart_empty = rows.iter().all(|(_, a)| *a <= 0);
                page.chart = revenue_bars(&rows, today, 14);
                page.show_chart = true;
            }
            Err(e) => tracing::error!(error = %e, "không đọc được biểu đồ doanh thu"),
        }
    }
    page.kpis = kpis;
}

#[derive(Template)]
#[template(path = "admin.html")]
struct AdminPage {
    i18n: Lang,
    messages: Vec<Msg>,
    csrf: String,
    me: String,
    roles: String,
    nav: Vec<NavItem>,
    section: &'static str,
    reviews: Vec<ReviewView>,
    clauses: Vec<(String, String)>,
    orders: Vec<OrderRow>,
    order: Option<OrderDetail>,
    refunds: Vec<RefundRow>,
    transactions: Vec<TxRow>,
    query: String,
    users: Vec<UserRow>,
    profile: Option<UserProfile>,
    members: Vec<MemberRow>,
    role_options: Vec<RoleOption>,
    /// Vai trò nền tảng để chọn trên trang Phân quyền.
    platform_options: Vec<RoleOption>,
    role_requests: Vec<RoleRequestRow>,
    kpis: Vec<Kpi>,
    chart: Vec<Bar>,
    chart_total: String,
    show_chart: bool,
    /// Không có doanh thu trong 14 ngày: hiện thông báo thay cho các cột phẳng.
    chart_empty: bool,
    /// Dev bỏ passkey: mọi trang quản trị hiện cảnh báo.
    dev_no_passkey: bool,
    /// Thanh lọc, sắp xếp, tìm kiếm của danh sách đang mở (admin-list-tools).
    toolbar: Toolbar,
    /// Cảnh báo kiểm duyệt 30 ngày gần nhất (trang Hàng chờ duyệt).
    alerts: Vec<AlertRow>,
    /// Hàng "Chờ phát hành" (thay đổi repo-linked-submission).
    ready: Vec<ReadyView>,
    /// Trang app (quay lại phiên bản trước).
    app: Option<AdminAppView>,
}

/// Mục điều hướng của bảng quản trị theo vai trò con. Ví V-Coin cho Tài chính và Quản trị hệ
/// thống, Dự án cho Quản lý dự án (thay đổi fcoin-wallet-and-marketplace); Ví V-Coin chỉ có khi
/// `fcoin` bật (thay đổi hide-fcoin-admin).
/// Các mục quản trị mà một tập vai trò được vào: (khóa, đường dẫn, khóa nhãn). Nguồn chung cho
/// thanh điều hướng và `GET /v1/account/role` (thay đổi admin-list-tools, design L4).
pub fn sections(roles: &[Role], fcoin: bool) -> Vec<(&'static str, &'static str, &'static str)> {
    let has = |r: Role| roles.contains(&r);
    let mut out: Vec<(&'static str, &'static str, &'static str)> = Role::ALL
        .into_iter()
        .filter(|r| has(*r))
        .map(|r| {
            let (href, label) = r.section();
            (href.trim_start_matches("/admin/"), href, label)
        })
        .collect();
    if fcoin && (has(Role::Finance) || has(Role::Sysadmin)) {
        out.push(("wallet", "/admin/wallet", "admin.nav.wallet"));
    }
    if has(Role::ProjectManager) {
        out.push(("projects", "/admin/projects", "admin.nav.projects"));
    }
    // AI tự host cho app con (spec local-ai).
    if has(Role::Sysadmin) {
        out.push(("ai", "/admin/ai", "admin.nav.ai"));
    }
    // Hàng đợi ký kho phân phối (thay đổi blob-storage-for-distribution, design B3).
    if has(Role::Sysadmin) {
        out.push(("tuf-jobs", "/admin/tuf-jobs", "admin.nav.tuf_jobs"));
    }
    // Báo cáo hội thoại chat (thay đổi chat-and-source-scan).
    if has(Role::Support) {
        out.push((
            "chat-reports",
            "/admin/chat-reports",
            "admin.nav.chat_reports",
        ));
    }
    out
}

pub fn nav(lang: Lang, admin: &Admin, section: &str) -> Vec<NavItem> {
    sections(&admin.roles, admin.fcoin)
        .into_iter()
        .map(|(key, href, label)| NavItem {
            href,
            label: lang.t(label),
            current: key == section,
        })
        .collect()
}

impl AdminPage {
    fn new(lang: Lang, admin: &Admin, section: &'static str) -> Self {
        let nav = nav(lang, admin, section);
        AdminPage {
            i18n: lang,
            messages: Vec::new(),
            csrf: String::new(),
            me: admin.email.clone(),
            roles: admin
                .roles
                .iter()
                .map(|r| r.label(lang))
                .collect::<Vec<_>>()
                .join(", "),
            nav,
            section,
            reviews: Vec::new(),
            clauses: Vec::new(),
            orders: Vec::new(),
            order: None,
            refunds: Vec::new(),
            transactions: Vec::new(),
            query: String::new(),
            users: Vec::new(),
            profile: None,
            members: Vec::new(),
            role_options: Role::ALL
                .into_iter()
                .map(|r| RoleOption {
                    code: r.as_str(),
                    label: r.label(lang),
                })
                .collect(),
            platform_options: crate::roles::PlatformRole::ALL
                .into_iter()
                .map(|r| RoleOption {
                    code: r.as_str(),
                    label: r.label(lang),
                })
                .collect(),
            role_requests: Vec::new(),
            kpis: Vec::new(),
            chart: Vec::new(),
            chart_total: String::new(),
            show_chart: false,
            chart_empty: true,
            dev_no_passkey: false,
            toolbar: Default::default(),
            alerts: Vec::new(),
            ready: Vec::new(),
            app: None,
        }
    }
}

fn render(
    state: &AppState,
    headers: &HeaderMap,
    mut page: AdminPage,
    status: StatusCode,
) -> Response {
    let (token, set) = csrf::issue(headers, state.public_url.scheme() == "https");
    page.csrf = token;
    page.dev_no_passkey = state.admin_passkey_optional;
    let lang = page.i18n;
    let mut res = match page.render() {
        Ok(h) => (status, Html(h)).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "lỗi dựng trang quản trị");
            (StatusCode::INTERNAL_SERVER_ERROR, lang.t("error.render")).into_response()
        }
    };
    if let Some(c) = set {
        res.headers_mut().append(header::SET_COOKIE, c);
    }
    res
}

/// GET /admin
pub async fn home(State(state): State<Arc<AppState>>, lang: Lang, headers: HeaderMap) -> Response {
    let admin = match gate(&state, lang, &headers, "/admin", None).await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let mut page = AdminPage::new(lang, &admin, "home");
    dashboard(&state, lang, &admin, &mut page).await;
    render(&state, &headers, page, StatusCode::OK)
}

// ---------- Hàng chờ duyệt app ----------

/// Khác biệt scope và quyền so với phiên bản trước (spec "Xem khác biệt quyền").
pub fn manifest_diff(
    lang: Lang,
    prev: Option<&feco_manifest::Manifest>,
    cur: &feco_manifest::Manifest,
) -> Vec<String> {
    let vi = lang == Lang::Vi;
    let purpose = |d: &feco_manifest::ScopeDecl| {
        if vi {
            d.purpose.clone()
        } else {
            d.purpose_en.clone().unwrap_or_else(|| d.purpose.clone())
        }
    };
    let mut out = Vec::new();
    let Some(prev) = prev else {
        out.push(lang.t("admin.diff.first").to_owned());
        for d in &cur.scopes {
            out.push(format!(
                "{} {} ({} {})",
                lang.t("admin.diff.scope"),
                d.scope.as_str(),
                lang.t("admin.diff.purpose"),
                purpose(d)
            ));
        }
        return out;
    };
    for d in &cur.scopes {
        match prev.scopes.iter().find(|p| p.scope == d.scope) {
            None => out.push(format!(
                "{} {} ({} {})",
                lang.t("admin.diff.add_scope"),
                d.scope.as_str(),
                lang.t("admin.diff.purpose"),
                purpose(d)
            )),
            Some(p) if p.purpose != d.purpose => out.push(format!(
                "{} {}: {} → {}",
                lang.t("admin.diff.purpose_changed"),
                d.scope.as_str(),
                p.purpose,
                d.purpose
            )),
            _ => {}
        }
    }
    for p in &prev.scopes {
        if !cur.scopes.iter().any(|d| d.scope == p.scope) {
            out.push(format!(
                "{} {}",
                lang.t("admin.diff.remove_scope"),
                p.scope.as_str()
            ));
        }
    }
    let (a, b) = (&prev.permissions, &cur.permissions);
    for (name, before, after) in [
        ("network", a.network, b.network),
        ("camera", a.camera, b.camera),
        ("microphone", a.microphone, b.microphone),
    ] {
        if after && !before {
            out.push(format!("{} {name}", lang.t("admin.diff.add_permission")));
        }
        if before && !after {
            out.push(format!("{} {name}", lang.t("admin.diff.remove_permission")));
        }
    }
    for f in &b.user_folders {
        if !a.user_folders.contains(f) {
            out.push(format!("{} {f}", lang.t("admin.diff.add_folder")));
        }
    }
    if out.is_empty() {
        out.push(lang.t("admin.diff.none").to_owned());
    }
    out
}

type ReadyRow = (
    Uuid,
    String,
    String,
    String,
    String,
    Option<Value>,
    Option<OffsetDateTime>,
    String,
);

/// Hàng "Chờ phát hành": phiên bản đã duyệt (hoặc đang ký) chưa phát hành, chờ lâu nhất trước.
async fn ready_queue(
    state: &AppState,
    lang: Lang,
    now: OffsetDateTime,
) -> sqlx::Result<Vec<ReadyView>> {
    let rows: Vec<ReadyRow> = sqlx::query_as(
        "SELECT v.id, v.app_id, da.name, v.version, a.display_name, v.checks, v.reviewed_at, v.status
         FROM app_versions v
         JOIN developer_apps da ON da.app_id = v.app_id AND da.deleted_at IS NULL
         JOIN developer_accounts a ON a.id = da.account_id
         WHERE v.status IN ('approved', 'releasing')
         ORDER BY v.reviewed_at NULLS FIRST, v.created_at",
    )
    .fetch_all(&state.db)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, app, name, version, developer, checks, reviewed, status) in rows {
        let report = crate::source_scan::view(&state.db, lang, id).await?;
        let prov = provenance(state, lang, id).await?;
        out.push({
            let checks = checks.unwrap_or(Value::Null);
            let packages = checks["packages"].as_array().map_or(0, Vec::len);
            let source_check = if report.is_some() {
                ""
            } else {
                lang.t("admin.ready.no_source")
            };
            let waited = reviewed.map(|r| now - r).unwrap_or_default();
            ReadyView {
                version_id: id.to_string(),
                app,
                name,
                version,
                developer,
                prov,
                packages: package_rows(lang, &checks),
                waited: format!(
                    "{}h{:02}",
                    waited.whole_hours(),
                    waited.whole_minutes() % 60
                ),
                checks: if source_check.is_empty() {
                    format!("{packages} {}", lang.t("admin.ready.packages"))
                } else {
                    format!(
                        "{packages} {} · {source_check}",
                        lang.t("admin.ready.packages")
                    )
                },
                report,
                releasing: status == "releasing",
            }
        });
    }
    Ok(out)
}

async fn review_queue(
    state: &AppState,
    lang: Lang,
    now: OffsetDateTime,
    query: &ListQuery,
) -> sqlx::Result<(Vec<ReviewView>, usize)> {
    let queue = review::manual_queue(&state.db).await?;
    let total = queue.len();
    // Người gửi: tên tài khoản nhà phát triển của app.
    let apps: Vec<String> = queue.iter().map(|q| q.app_id.clone()).collect();
    let owners: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT da.app_id, a.display_name, da.name FROM developer_apps da
         JOIN developer_accounts a ON a.id = da.account_id WHERE da.app_id = ANY($1)",
    )
    .bind(&apps)
    .fetch_all(&state.db)
    .await?;
    let developers: HashMap<&str, (&str, &str)> = owners
        .iter()
        .map(|(app, dev, name)| (app.as_str(), (dev.as_str(), name.as_str())))
        .collect();
    let developer = |app: &str| {
        developers
            .get(app)
            .map(|d| d.0.to_owned())
            .unwrap_or_default()
    };
    let app_name = |app: &str| {
        developers
            .get(app)
            .map(|d| d.1.to_owned())
            .unwrap_or_default()
    };
    let queue = listing::apply(queue, query, &[], |q| Item {
        at: q.submitted_at,
        sender: developer(&q.app_id),
        text: format!("{} {} {}", q.app_id, q.version, q.reason),
        status: "queue".into(),
    });
    let mut out = Vec::new();
    for q in queue {
        let row: Option<(Value, Option<Value>, OffsetDateTime)> =
            sqlx::query_as("SELECT manifest, checks, created_at FROM app_versions WHERE id = $1")
                .bind(q.version_id)
                .fetch_optional(&state.db)
                .await?;
        let Some((manifest, checks, created)) = row else {
            continue;
        };
        let prev: Option<Value> = sqlx::query_scalar(
            "SELECT manifest FROM app_versions WHERE app_id = $1 AND created_at < $2
               AND status IN ('approved', 'released', 'paused', 'revoked') ORDER BY created_at DESC LIMIT 1",
        )
        .bind(&q.app_id)
        .bind(created)
        .fetch_optional(&state.db)
        .await?;
        let cur: Option<feco_manifest::Manifest> = serde_json::from_value(manifest).ok();
        let prev: Option<feco_manifest::Manifest> =
            prev.and_then(|p| serde_json::from_value(p).ok());
        let diff = cur
            .as_ref()
            .map(|c| manifest_diff(lang, prev.as_ref(), c))
            .unwrap_or_default();
        let packages = checks
            .as_ref()
            .map(|c| package_rows(lang, c))
            .unwrap_or_default();
        let checks = match checks {
            // `{"packages": [...], "source": {...}}`: gói ở bảng `packages`, mã nguồn ở bảng riêng.
            Some(Value::Object(m)) if m.contains_key("packages") => Vec::new(),
            Some(Value::Object(m)) => m
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{k}: {}",
                        v.as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| v.to_string())
                    )
                })
                .collect(),
            Some(Value::Array(a)) => a
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                })
                .collect(),
            _ => Vec::new(),
        };
        let waited = q.submitted_at.map(|s| now - s).unwrap_or_default();
        out.push(ReviewView {
            version_id: q.version_id.to_string(),
            developer: developer(&q.app_id),
            name: app_name(&q.app_id),
            prov: provenance(state, lang, q.version_id).await?,
            packages,
            app: q.app_id,
            version: q.version,
            waited: format!(
                "{}h{:02}",
                waited.whole_hours(),
                waited.whole_minutes() % 60
            ),
            reason: q.reason,
            checks,
            diff,
            source: crate::source_scan::view(&state.db, lang, q.version_id).await?,
        });
    }
    Ok((out, total))
}

async fn render_reviews(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    admin: &Admin,
    messages: Vec<Msg>,
    status: StatusCode,
) -> Response {
    render_reviews_q(
        state,
        lang,
        headers,
        admin,
        messages,
        status,
        &ListQuery::default(),
    )
    .await
}

async fn render_reviews_q(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    admin: &Admin,
    messages: Vec<Msg>,
    status: StatusCode,
    query: &ListQuery,
) -> Response {
    let mut page = AdminPage::new(lang, admin, "reviews");
    page.messages = messages;
    // Cảnh báo kiểm duyệt 30 ngày gần nhất, cùng thanh lọc với hàng chờ (dependency-rescan R4).
    let alerts = review::recent_alerts(&state.db, 30)
        .await
        .unwrap_or_default();
    let alert_total = alerts.len();
    let alerts = listing::apply(alerts, query, &[], |a| Item {
        at: Some(a.created_at),
        sender: a.details["app"].as_str().unwrap_or_default().to_owned(),
        text: format!(
            "{} {} {}",
            a.message,
            a.details["version"].as_str().unwrap_or_default(),
            a.details["findings"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        ),
        status: a.kind.clone(),
    });
    page.alerts = alerts
        .into_iter()
        .map(|a| AlertRow {
            kind_label: match a.kind.as_str() {
                "new_vulnerability" => lang.t("alert.new_vulnerability").to_owned(),
                "late_detection" => lang.t("alert.late_detection").to_owned(),
                "ready_to_release" => lang.t("alert.ready_to_release").to_owned(),
                "manual_review" => lang.t("alert.manual_review").to_owned(),
                "rollback" => lang.t("alert.rollback").to_owned(),
                crate::storage::SAS_ALERT => lang.t("alert.blob_sas_expiring").to_owned(),
                "role_request" => lang.t("alert.role_request").to_owned(),
                other => other.to_owned(),
            },
            message: a.message,
            app: a.details["app"].as_str().unwrap_or_default().to_owned(),
            version: a.details["version"].as_str().unwrap_or_default().to_owned(),
            at: when(a.created_at),
            lines: a.details["findings"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f.as_str().map(str::to_owned))
                .collect(),
            kind: a.kind,
        })
        .collect();
    match ready_queue(state, lang, OffsetDateTime::now_utc()).await {
        Ok(r) => page.ready = r,
        Err(e) => {
            tracing::error!(error = %e, "không đọc được hàng chờ phát hành");
            page.messages.push(Msg::error(lang.t("error.unavailable")));
        }
    }
    match review_queue(state, lang, OffsetDateTime::now_utc(), query).await {
        Ok((r, total)) => {
            page.toolbar = Toolbar::new(
                lang,
                "/admin/reviews",
                query,
                lang.t("list.ph.reviews"),
                lang.t("list.status.all"),
                &[
                    ("queue", lang.t("admin.nav.reviews").to_owned()),
                    (
                        "new_vulnerability",
                        lang.t("alert.new_vulnerability").to_owned(),
                    ),
                    ("late_detection", lang.t("alert.late_detection").to_owned()),
                ],
                r.len() + page.alerts.len(),
                total + alert_total,
            );
            page.reviews = r
        }
        Err(e) => {
            tracing::error!(error = %e, "không đọc được hàng chờ duyệt");
            page.messages.push(Msg::error(lang.t("error.unavailable")));
        }
    }
    page.clauses = review::CLAUSES
        .iter()
        .map(|c| {
            (
                c.code.to_owned(),
                if lang == Lang::Vi {
                    c.title_vi
                } else {
                    c.title_en
                }
                .to_owned(),
            )
        })
        .collect();
    render(state, headers, page, status)
}

/// GET /admin/reviews (Người duyệt app); lọc, sắp xếp, tìm kiếm theo `listing`.
pub async fn reviews(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let admin = match gate(
        &state,
        lang,
        &headers,
        "/admin/reviews",
        Some(Role::Reviewer),
    )
    .await
    {
        Ok(a) => a,
        Err(r) => return *r,
    };
    render_reviews_q(
        &state,
        lang,
        &headers,
        &admin,
        Vec::new(),
        StatusCode::OK,
        &ListQuery::parse(&params),
    )
    .await
}

/// Dựng trang app quản trị; `confirm` là (đích, lý do) khi hộp xác nhận quay lại đang mở.
#[allow(clippy::too_many_arguments)]
async fn render_app(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    admin: &Admin,
    app_id: &str,
    confirm: Option<(String, String)>,
    messages: Vec<Msg>,
    status: StatusCode,
) -> Response {
    let mut page = AdminPage::new(lang, admin, "reviews");
    page.section = "app";
    page.messages = messages;
    let loaded = async {
        let name: Option<String> = sqlx::query_scalar(
            "SELECT name FROM developer_apps WHERE app_id = $1 AND deleted_at IS NULL",
        )
        .bind(app_id)
        .fetch_optional(&state.db)
        .await?;
        let Some(name) = name else {
            return Ok::<_, sqlx::Error>(None);
        };
        let choices = crate::review::rollback_choices(&state.db, app_id).await?;
        let mut versions: Vec<(String, String)> =
            sqlx::query_as("SELECT version, status FROM app_versions WHERE app_id = $1")
                .bind(app_id)
                .fetch_all(&state.db)
                .await?;
        versions.sort_by(|a, b| {
            let v = |s: &str| semver::Version::parse(s).ok();
            v(&b.0).cmp(&v(&a.0))
        });
        let repo = crate::repo_link::view(state, app_id).await?;
        Ok(Some((name, choices, versions, repo)))
    }
    .await;
    let (name, choices, versions, repo) = match loaded {
        Ok(Some(x)) => x,
        Ok(None) => return page_status(lang, StatusCode::NOT_FOUND, "error.not_found"),
        Err(e) => {
            tracing::error!(error = %e, "không đọc được app");
            return page_status(lang, StatusCode::SERVICE_UNAVAILABLE, "error.unavailable");
        }
    };
    let confirm = confirm.map(|(target, reason)| RollbackConfirm {
        withdrawn: choices.withdrawn_by(&target),
        missing: choices.missing_platforms(&target),
        target,
        reason,
    });
    page.app = Some(AdminAppView {
        app_id: app_id.to_owned(),
        name,
        current: choices
            .current
            .as_ref()
            .map(|c| c.version.clone())
            .unwrap_or_default(),
        older: choices
            .older
            .iter()
            .map(|v| (v.version.clone(), v.platforms.join(", ")))
            .collect(),
        versions: versions
            .into_iter()
            .map(|(v, s)| (v, lang.t(&format!("dev.status.{s}")).to_owned(), s))
            .collect(),
        confirm,
        repo,
    });
    render(state, headers, page, status)
}

/// GET /admin/apps/{app}: trang app cho người duyệt (thay đổi repo-linked-submission).
pub async fn app_page(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(app_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let path = format!("/admin/apps/{app_id}");
    let admin = match gate(&state, lang, &headers, &path, Some(Role::Reviewer)).await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    render_app(
        &state,
        lang,
        &headers,
        &admin,
        &app_id,
        None,
        Vec::new(),
        StatusCode::OK,
    )
    .await
}

/// POST /admin/apps/{app}/repo-check: hỏi repo của app ngay, không đợi lượt 15 phút (chỉ quản
/// trị V-Eco, không phải nhà phát triển; QUESTIONS.md 211).
pub async fn app_repo_check(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(app_id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(field(&f, csrf::FIELD))) {
        return page_status(lang, StatusCode::FORBIDDEN, "error.csrf");
    }
    let path = format!("/admin/apps/{app_id}");
    let admin = match gate(&state, lang, &headers, &path, Some(Role::Reviewer)).await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let (status, msg) = match crate::repo_link::check_by_admin(&state, &app_id).await {
        Ok(checked) => {
            audit::record(
                &state.db,
                admin.actor(),
                "repo.check",
                Some(&app_id),
                None,
                json!({ "ran": checked }),
            )
            .await;
            let key = if checked {
                "admin.repo.checked"
            } else {
                "admin.repo.busy"
            };
            (StatusCode::OK, Msg::success(lang.t(key)))
        }
        Err(crate::developer::DevError::Problem(p)) => (
            p.status,
            Msg::error(if lang == Lang::Vi { p.vi } else { p.en }),
        ),
        Err(e) => {
            tracing::error!(error = %e, "kiểm tra repo thất bại");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Msg::error(lang.t("error.unavailable")),
            )
        }
    };
    render_app(
        &state,
        lang,
        &headers,
        &admin,
        &app_id,
        None,
        vec![msg],
        status,
    )
    .await
}

/// POST /admin/apps/{app}/rollback: `target` là phiên bản hoặc `previous` (bản trước), `reason`
/// bắt buộc. Không có `confirm=1` thì mở hộp xác nhận (các bản sẽ bị rút, nền tảng đích không có
/// gói); có thì quay lại (spec admin-console "Quay lại phiên bản trước").
pub async fn app_rollback(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(app_id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(field(&f, csrf::FIELD))) {
        return page_status(lang, StatusCode::FORBIDDEN, "error.csrf");
    }
    let path = format!("/admin/apps/{app_id}");
    let admin = match gate(&state, lang, &headers, &path, Some(Role::Reviewer)).await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let reason = field(&f, "reason").trim().to_owned();
    let mut target = field(&f, "target").trim().to_owned();
    if target == "previous" {
        match crate::review::rollback_choices(&state.db, &app_id).await {
            Ok(c) => {
                target = c
                    .older
                    .first()
                    .map(|v| v.version.clone())
                    .unwrap_or_default()
            }
            Err(e) => {
                tracing::error!(error = %e, "không đọc được phiên bản của app");
                return page_status(lang, StatusCode::SERVICE_UNAVAILABLE, "error.unavailable");
            }
        }
    }
    let error = |status: StatusCode, text: String| (status, vec![Msg::error(text)]);
    if reason.is_empty() {
        let (status, msgs) = error(
            StatusCode::UNPROCESSABLE_ENTITY,
            lang.t("admin.rollback.reason_required").to_owned(),
        );
        return render_app(&state, lang, &headers, &admin, &app_id, None, msgs, status).await;
    }
    if field(&f, "confirm") != "1" {
        let choices = crate::review::rollback_choices(&state.db, &app_id).await;
        if !choices.is_ok_and(|c| c.older.iter().any(|v| v.version == target)) {
            let (status, msgs) = error(
                StatusCode::UNPROCESSABLE_ENTITY,
                lang.t("admin.rollback.no_target").to_owned(),
            );
            return render_app(&state, lang, &headers, &admin, &app_id, None, msgs, status).await;
        }
        return render_app(
            &state,
            lang,
            &headers,
            &admin,
            &app_id,
            Some((target, reason)),
            Vec::new(),
            StatusCode::OK,
        )
        .await;
    }
    let (status, msgs) =
        match crate::review::rollback(&state, &app_id, &target, &admin.email, &reason).await {
            Ok(withdrawn) => (
                StatusCode::OK,
                vec![Msg::success(format!(
                    "{} {target}. {}: {}",
                    lang.t("admin.rollback.done"),
                    lang.t("admin.rollback.withdrawn"),
                    withdrawn.join(", ")
                ))],
            ),
            Err(crate::developer::DevError::Problem(p)) => {
                error(p.status, if lang == Lang::Vi { p.vi } else { p.en })
            }
            Err(e) => {
                tracing::error!(error = %e, "quay lại phiên bản thất bại");
                error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    lang.t("error.unavailable").to_owned(),
                )
            }
        };
    render_app(&state, lang, &headers, &admin, &app_id, None, msgs, status).await
}

/// POST /admin/reviews/{version}/{approve|reject|release}: quyết định kèm lý do theo điều khoản;
/// `release` phát hành phiên bản đã duyệt tới mọi người dùng (thay đổi repo-linked-submission).
pub async fn review_action(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path((version, action)): Path<(Uuid, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(field(&f, csrf::FIELD))) {
        return page_status(lang, StatusCode::FORBIDDEN, "error.csrf");
    }
    let admin = match gate(
        &state,
        lang,
        &headers,
        "/admin/reviews",
        Some(Role::Reviewer),
    )
    .await
    {
        Ok(a) => a,
        Err(r) => return *r,
    };
    if action == "release" {
        let result = crate::developer::release(&state, version, &admin.email).await;
        let (status, msg) = match result {
            Ok(()) => {
                let target: Option<(String, String)> =
                    sqlx::query_as("SELECT app_id, version FROM app_versions WHERE id = $1")
                        .bind(version)
                        .fetch_optional(&state.db)
                        .await
                        .ok()
                        .flatten();
                let (app, number) = target.unwrap_or_default();
                audit::record(
                    &state.db,
                    admin.actor(),
                    "release",
                    Some(&app),
                    None,
                    json!({"version": number, "version_id": version, "channel": "stable", "percent": 100}),
                )
                .await;
                (StatusCode::OK, Msg::success(lang.t("admin.ready.released")))
            }
            Err(crate::developer::DevError::Problem(p)) => (
                p.status,
                Msg::error(if lang == Lang::Vi { p.vi } else { p.en }),
            ),
            Err(e) => {
                tracing::error!(error = %e, "phát hành thất bại");
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    Msg::error(lang.t("error.unavailable")),
                )
            }
        };
        return render_reviews(&state, lang, &headers, &admin, vec![msg], status).await;
    }
    let note = field(&f, "note").trim();
    if note.is_empty() {
        return render_reviews(
            &state,
            lang,
            &headers,
            &admin,
            vec![Msg::error(lang.t("admin.need_reason"))],
            StatusCode::BAD_REQUEST,
        )
        .await;
    }
    let result = match action.as_str() {
        "approve" => review::approve(&state, version, &admin.email, note).await,
        "reject" => review::reject(&state, version, &admin.email, field(&f, "clause"), note).await,
        _ => return page_status(lang, StatusCode::NOT_FOUND, "admin.not_found"),
    };
    match result {
        Ok(()) => {
            audit::record(
                &state.db,
                admin.actor(),
                &format!("admin.review_{action}"),
                Some(&version.to_string()),
                None,
                json!({"clause": field(&f, "clause"), "note": note}),
            )
            .await;
            render_reviews(
                &state,
                lang,
                &headers,
                &admin,
                vec![Msg::success(lang.t("admin.saved"))],
                StatusCode::OK,
            )
            .await
        }
        Err(e) => {
            tracing::warn!(error = %e, "quyết định duyệt thất bại");
            render_reviews(
                &state,
                lang,
                &headers,
                &admin,
                vec![Msg::error(e.to_string())],
                StatusCode::BAD_REQUEST,
            )
            .await
        }
    }
}

// ---------- Quản lý đơn xây app ----------

/// Đơn còn dưới 2 ngày tới hạn mốc mà chưa bàn giao được cảnh báo và đứng đầu danh sách.
pub const DUE_WARNING_DAYS: i64 = 2;

/// Trạng thái đơn bị ẩn khi chưa lọc trạng thái (danh sách "Đang mở").
pub const ORDER_CLOSED: [&str; 2] = ["completed", "cancelled"];

/// Đơn đang mở (chưa xong, chưa hủy), đơn sắp tới hạn trước.
pub async fn order_rows(
    state: &AppState,
    lang: Lang,
    now: OffsetDateTime,
) -> sqlx::Result<Vec<OrderRow>> {
    Ok(order_rows_all(state, lang, now)
        .await?
        .into_iter()
        .filter(|o| !ORDER_CLOSED.contains(&o.status_code.as_str()))
        .collect())
}

/// Mọi đơn trừ đơn nháp (500 đơn mới nhất), đơn sắp tới hạn trước (thay đổi admin-list-tools).
pub async fn order_rows_all(
    state: &AppState,
    lang: Lang,
    now: OffsetDateTime,
) -> sqlx::Result<Vec<OrderRow>> {
    let vi = lang == Lang::Vi;
    type Row = (
        Uuid,
        String,
        String,
        String,
        Option<OffsetDateTime>,
        String,
        OffsetDateTime,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT o.id, o.code, o.title, o.status,
                (SELECT min(m.due_at) FROM order_milestones m JOIN order_quotes q ON q.id = m.quote_id
                  WHERE m.order_id = o.id AND q.status = 'accepted' AND m.status IN ('pending', 'awaiting_payment', 'in_progress')),
                o.customer_email, o.created_at
         FROM orders o WHERE o.status <> 'draft' ORDER BY o.created_at DESC LIMIT 500",
    )
    .fetch_all(&state.db)
    .await?;
    let mut out: Vec<(bool, Option<OffsetDateTime>, OrderRow)> = rows
        .into_iter()
        .map(|(id, code, title, status, due, customer, created)| {
            let open = !ORDER_CLOSED.contains(&status.as_str());
            let due = due.filter(|_| open);
            let warning = due.is_some_and(|d| d - now < Duration::days(DUE_WARNING_DAYS));
            (
                warning,
                due,
                OrderRow {
                    id: id.to_string(),
                    code,
                    title,
                    status: Status::parse(&status)
                        .map(|s| s.label(vi).to_owned())
                        .unwrap_or_else(|| status.clone()),
                    due: due.map(orders::date).unwrap_or_default(),
                    warning,
                    customer,
                    status_code: status,
                    created,
                },
            )
        })
        .collect();
    // Cảnh báo trước (hạn gần nhất trước), rồi các đơn khác.
    out.sort_by(|a, b| {
        b.0.cmp(&a.0).then_with(|| {
            if a.0 {
                a.1.cmp(&b.1)
            } else {
                std::cmp::Ordering::Equal
            }
        })
    });
    Ok(out.into_iter().map(|x| x.2).collect())
}

/// GET /admin/orders (Quản lý dự án); lọc, sắp xếp, tìm kiếm theo `listing`.
pub async fn orders_list(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let admin = match gate(
        &state,
        lang,
        &headers,
        "/admin/orders",
        Some(Role::ProjectManager),
    )
    .await
    {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let mut page = AdminPage::new(lang, &admin, "orders");
    let query = ListQuery::parse(&params);
    match order_rows_all(&state, lang, OffsetDateTime::now_utc()).await {
        Ok(o) => {
            let total = o.len();
            let mut statuses: Vec<(&str, String)> = Vec::new();
            for code in [
                "submitted",
                "quoted",
                "in_progress",
                "awaiting_payment",
                "delivered",
                "disputed",
                "completed",
                "cancelled",
            ] {
                if let Some(st) = Status::parse(code) {
                    statuses.push((code, st.label(lang == Lang::Vi).to_owned()));
                }
            }
            page.orders = listing::apply(o, &query, &ORDER_CLOSED, |o| Item {
                at: Some(o.created),
                sender: o.customer.clone(),
                text: format!("{} {} {}", o.code, o.title, o.status),
                status: o.status_code.clone(),
            });
            page.toolbar = Toolbar::new(
                lang,
                "/admin/orders",
                &query,
                lang.t("list.ph.orders"),
                lang.t("list.status.open"),
                &statuses,
                page.orders.len(),
                total,
            );
        }
        Err(e) => {
            tracing::error!(error = %e, "không đọc được danh sách đơn");
            page.messages.push(Msg::error(lang.t("error.unavailable")));
        }
    }
    render(&state, &headers, page, StatusCode::OK)
}

async fn render_order(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    admin: &Admin,
    id: Uuid,
    messages: Vec<Msg>,
    status: StatusCode,
) -> Response {
    let vi = lang == Lang::Vi;
    let mut page = AdminPage::new(lang, admin, "orders");
    page.messages = messages;
    let detail: Result<OrderDetail, OrderError> = async {
        let o = orders::get(&state.db, id).await?;
        let quote = orders::current_quote(&state.db, id).await?;
        let milestones = quote
            .map(|q| {
                q.milestones
                    .iter()
                    .map(|m| MilestoneRow {
                        position: m.position,
                        title: m.title.clone(),
                        amount: orders::vnd(m.amount_vnd),
                        status: m.status.clone(),
                        due: m.due_at.map(orders::date).unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let thread = orders::messages(&state.db, id)
            .await?
            .into_iter()
            .map(|m| ThreadRow {
                author: if m.author_name.is_empty() {
                    m.author
                } else {
                    format!("{} ({})", m.author, m.author_name)
                },
                body: m.body,
                at: when(m.at),
            })
            .collect();
        Ok(OrderDetail {
            id: o.id.to_string(),
            code: o.code.clone(),
            title: o.title.clone(),
            status: o.status.label(vi).to_owned(),
            description: o.description.clone(),
            milestones,
            thread,
            can_quote: matches!(o.status, Status::Submitted | Status::Quoted),
            disputed: o.status == Status::Disputed,
            quote_example: include_str!("../../../docs/order-quote.example.json").to_owned(),
        })
    }
    .await;
    match detail {
        Ok(d) => page.order = Some(d),
        Err(e) => page.messages.push(explain(lang, e)),
    }
    render(state, headers, page, status)
}

/// GET /admin/orders/{id}
pub async fn order_detail(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Response {
    let admin = match gate(
        &state,
        lang,
        &headers,
        "/admin/orders",
        Some(Role::ProjectManager),
    )
    .await
    {
        Ok(a) => a,
        Err(r) => return *r,
    };
    render_order(
        &state,
        lang,
        &headers,
        &admin,
        id,
        Vec::new(),
        StatusCode::OK,
    )
    .await
}

/// POST /admin/orders/{id}/{quote|deliver|message|resolve}
pub async fn order_action(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path((id, action)): Path<(Uuid, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(field(&f, csrf::FIELD))) {
        return page_status(lang, StatusCode::FORBIDDEN, "error.csrf");
    }
    let admin = match gate(
        &state,
        lang,
        &headers,
        "/admin/orders",
        Some(Role::ProjectManager),
    )
    .await
    {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let now = OffsetDateTime::now_utc();
    let result: Result<(), OrderError> = match action.as_str() {
        "quote" => match serde_json::from_str::<orders::QuoteInput>(field(&f, "quote")) {
            Ok(q) => orders::create_quote(&state, id, &admin.email, &q, now)
                .await
                .map(|_| ()),
            Err(e) => Err(orders::problem(
                StatusCode::BAD_REQUEST,
                "invalid_quote",
                format!("Báo giá không hợp lệ: {e}"),
                format!("Invalid quote: {e}"),
            )),
        },
        "deliver" => {
            let d = orders::Delivery {
                app_id: field(&f, "app").to_owned(),
                app_version: field(&f, "version").to_owned(),
                notes: field(&f, "notes").to_owned(),
                check_report: field(&f, "checks").to_owned(),
            };
            orders::deliver(
                &state,
                id,
                field(&f, "milestone").parse().unwrap_or(0),
                &admin.email,
                &d,
                now,
            )
            .await
        }
        "message" => orders::post_message(&state, id, Some(&admin.email), field(&f, "body"))
            .await
            .map(|_| ()),
        "resolve" => {
            let r = match field(&f, "resolution") {
                "continue" => orders::Resolution::Continue,
                "full" => orders::Resolution::FullRefund,
                _ => orders::Resolution::PartialRefund(
                    field(&f, "amount")
                        .replace(['.', ','], "")
                        .parse()
                        .unwrap_or(0),
                ),
            };
            orders::resolve_dispute(&state, id, &admin.email, r)
                .await
                .map(|_| ())
        }
        _ => return page_status(lang, StatusCode::NOT_FOUND, "admin.not_found"),
    };
    match result {
        Ok(()) => {
            audit::record(
                &state.db,
                admin.actor(),
                &format!("admin.order_{action}"),
                Some(&id.to_string()),
                None,
                json!({}),
            )
            .await;
            render_order(
                &state,
                lang,
                &headers,
                &admin,
                id,
                vec![Msg::success(lang.t("admin.saved"))],
                StatusCode::OK,
            )
            .await
        }
        Err(e) => {
            render_order(
                &state,
                lang,
                &headers,
                &admin,
                id,
                vec![explain(lang, e)],
                StatusCode::BAD_REQUEST,
            )
            .await
        }
    }
}

// ---------- Hoàn tiền (Tài chính) ----------

async fn render_refunds(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    admin: &Admin,
    messages: Vec<Msg>,
    status: StatusCode,
) -> Response {
    render_refunds_q(
        state,
        lang,
        headers,
        admin,
        messages,
        status,
        &ListQuery::default(),
    )
    .await
}

async fn render_refunds_q(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    admin: &Admin,
    messages: Vec<Msg>,
    status: StatusCode,
    query: &ListQuery,
) -> Response {
    let vi = lang == Lang::Vi;
    let mut page = AdminPage::new(lang, admin, "refunds");
    page.messages = messages;
    match payments::open_refunds(state).await {
        Ok(r) => {
            let total = r.len();
            let statuses: Vec<(&str, String)> = r
                .iter()
                .map(|x| (x.status.clone(), x.label(vi).to_owned()))
                .collect::<std::collections::BTreeMap<_, _>>()
                .into_iter()
                .map(|(code, label)| {
                    (
                        if code == "pending_approval" {
                            "pending_approval"
                        } else {
                            "processing"
                        },
                        label,
                    )
                })
                .collect();
            let r = listing::apply(r, query, &[], |r| Item {
                at: Some(r.created_at),
                sender: r.requested_by.clone(),
                text: format!("{} {} {}", r.reason, orders::vnd(r.amount_vnd), r.label(vi)),
                status: r.status.clone(),
            });
            page.toolbar = Toolbar::new(
                lang,
                "/admin/refunds",
                query,
                lang.t("list.ph.refunds"),
                lang.t("list.status.all"),
                &statuses,
                r.len(),
                total,
            );
            page.refunds = r
                .into_iter()
                .map(|r| RefundRow {
                    id: r.id.to_string(),
                    by: r.requested_by.clone(),
                    created: when(r.created_at),
                    transaction: r.transaction_id.to_string(),
                    amount: orders::vnd(r.amount_vnd),
                    status: r.label(vi).to_owned(),
                    needed: r.approvals_needed(),
                    approvals: r.approvals.join(", "),
                    processing: r.status == "processing",
                    failure: r.failure.clone().unwrap_or_default(),
                    reason: r.reason,
                })
                .collect()
        }
        Err(e) => page.messages.push(explain(lang, e)),
    }
    let txs: Result<Vec<TxQueryRow>, sqlx::Error> = sqlx::query_as(
        "SELECT t.id, coalesce(o.code, a.code), t.provider, t.amount_vnd, t.refunded_vnd FROM payment_transactions t
         JOIN payment_requests r ON r.id = t.request_id LEFT JOIN orders o ON o.id = r.order_id
         LEFT JOIN app_orders a ON a.id = r.app_order_id
         WHERE t.status = 'succeeded' AND (o.id IS NOT NULL OR a.id IS NOT NULL)
         ORDER BY t.settled_at DESC NULLS LAST LIMIT 50",
    )
    .fetch_all(&state.db)
    .await;
    if let Ok(txs) = txs {
        page.transactions = txs
            .into_iter()
            .map(|(id, order, provider, amount, refunded)| TxRow {
                id: id.to_string(),
                order,
                provider,
                amount: orders::vnd(amount),
                refunded: orders::vnd(refunded),
            })
            .collect();
    }
    render(state, headers, page, status)
}

/// GET /admin/refunds (Tài chính); lọc, sắp xếp, tìm kiếm theo `listing`.
pub async fn refunds(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let admin = match gate(
        &state,
        lang,
        &headers,
        "/admin/refunds",
        Some(Role::Finance),
    )
    .await
    {
        Ok(a) => a,
        Err(r) => return *r,
    };
    render_refunds_q(
        &state,
        lang,
        &headers,
        &admin,
        Vec::new(),
        StatusCode::OK,
        &ListQuery::parse(&params),
    )
    .await
}

/// POST /admin/refunds: tạo lệnh hoàn (transaction, amount, reason). Chỉ vai trò Tài chính.
pub async fn create_refund(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(field(&f, csrf::FIELD))) {
        return page_status(lang, StatusCode::FORBIDDEN, "error.csrf");
    }
    let admin = match gate(
        &state,
        lang,
        &headers,
        "/admin/refunds",
        Some(Role::Finance),
    )
    .await
    {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let tx: Option<Uuid> = field(&f, "transaction").trim().parse().ok();
    let amount: i64 = field(&f, "amount")
        .replace(['.', ',', ' '], "")
        .parse()
        .unwrap_or(0);
    let result = match tx {
        Some(tx) => {
            payments::request_refund(
                &state,
                tx,
                amount,
                field(&f, "reason"),
                Requester::Admin(admin.email.clone()),
                None,
            )
            .await
        }
        None => Err(orders::problem(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "Thiếu mã giao dịch.",
            "Missing transaction id.",
        )),
    };
    match result {
        Ok(id) => {
            audit::record(
                &state.db,
                admin.actor(),
                "admin.refund_create",
                Some(&id.to_string()),
                None,
                json!({"amount": amount}),
            )
            .await;
            render_refunds(
                &state,
                lang,
                &headers,
                &admin,
                vec![Msg::success(lang.t("admin.saved"))],
                StatusCode::OK,
            )
            .await
        }
        Err(e) => {
            let msg = explain(lang, e);
            render_refunds(
                &state,
                lang,
                &headers,
                &admin,
                vec![msg],
                StatusCode::BAD_REQUEST,
            )
            .await
        }
    }
}

/// POST /admin/refunds/{id}/approve (Tài chính; người thứ hai với lệnh từ 10.000.000 ₫).
pub async fn approve_refund(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(field(&f, csrf::FIELD))) {
        return page_status(lang, StatusCode::FORBIDDEN, "error.csrf");
    }
    let admin = match gate(
        &state,
        lang,
        &headers,
        "/admin/refunds",
        Some(Role::Finance),
    )
    .await
    {
        Ok(a) => a,
        Err(r) => return *r,
    };
    match payments::approve_refund(&state, id, &admin.email).await {
        Ok(_) => {
            render_refunds(
                &state,
                lang,
                &headers,
                &admin,
                vec![Msg::success(lang.t("admin.saved"))],
                StatusCode::OK,
            )
            .await
        }
        Err(e) => {
            let msg = explain(lang, e);
            render_refunds(
                &state,
                lang,
                &headers,
                &admin,
                vec![msg],
                StatusCode::BAD_REQUEST,
            )
            .await
        }
    }
}

/// POST /admin/refunds/{id}/resolve (Tài chính): kết thúc lệnh hoàn đang xử lý sau khi đối chiếu
/// với cổng (`outcome` = `refunded` kèm mã hoàn của cổng, hoặc `not_refunded` kèm lý do).
pub async fn resolve_refund(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(field(&f, csrf::FIELD))) {
        return page_status(lang, StatusCode::FORBIDDEN, "error.csrf");
    }
    let admin = match gate(
        &state,
        lang,
        &headers,
        "/admin/refunds",
        Some(Role::Finance),
    )
    .await
    {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let result = match payments::Resolution::parse(field(&f, "outcome")) {
        Some(outcome) => {
            payments::resolve_refund(&state, id, &admin.email, outcome, field(&f, "note")).await
        }
        None => Err(orders::problem(
            StatusCode::BAD_REQUEST,
            "invalid_form",
            "Biểu mẫu không hợp lệ, hãy tải lại trang.",
            "Invalid form; reload the page.",
        )),
    };
    match result {
        Ok(_) => {
            render_refunds(
                &state,
                lang,
                &headers,
                &admin,
                vec![Msg::success(lang.t("admin.saved"))],
                StatusCode::OK,
            )
            .await
        }
        Err(e) => {
            let status = match &e {
                OrderError::Problem { status, .. } if status.is_client_error() => *status,
                _ => StatusCode::BAD_REQUEST,
            };
            let msg = explain(lang, e);
            render_refunds(&state, lang, &headers, &admin, vec![msg], status).await
        }
    }
}

// ---------- Hỗ trợ người dùng ----------

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
}

/// GET /admin/users?q= (Hỗ trợ): tìm theo email hoặc mã đơn; chỉ hiện email đã che.
pub async fn users(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(q): Query<SearchQuery>,
    headers: HeaderMap,
) -> Response {
    let admin = match gate(&state, lang, &headers, "/admin/users", Some(Role::Support)).await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let mut page = AdminPage::new(lang, &admin, "users");
    let query = q.q.unwrap_or_default().trim().to_owned();
    if !query.is_empty() {
        let mut found: Vec<(String, String)> = Vec::new();
        if query.contains('@') {
            if let Ok(all) = state.kratos.list_identities().await {
                found.extend(
                    all.into_iter()
                        .filter(|i| {
                            i["traits"]["email"]
                                .as_str()
                                .is_some_and(|e| e.eq_ignore_ascii_case(&query))
                        })
                        .filter_map(|i| {
                            Some((
                                i["id"].as_str()?.to_owned(),
                                i["traits"]["email"].as_str()?.to_owned(),
                            ))
                        }),
                );
            }
        } else if let Ok(o) = orders::by_code(&state.db, &query).await {
            found.push((o.customer.to_string(), o.customer_email));
        }
        page.users = found
            .into_iter()
            .map(|(id, email)| UserRow {
                id,
                email: mask_email(&email),
            })
            .collect();
        audit::record(
            &state.db,
            admin.actor(),
            "admin.user_search",
            None,
            None,
            json!({"by": if query.contains('@') { "email" } else { "order" }}),
        )
        .await;
        if page.users.is_empty() {
            page.messages.push(Msg::info(lang.t("admin.no_user")));
        }
    }
    page.query = query;
    render(&state, &headers, page, StatusCode::OK)
}

async fn render_profile(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    admin: &Admin,
    id: Uuid,
    reason: &str,
    messages: Vec<Msg>,
) -> Response {
    let mut page = AdminPage::new(lang, admin, "users");
    page.messages = messages;
    let identity = state
        .kratos
        .get_identity(&id.to_string())
        .await
        .ok()
        .flatten();
    let Some(identity) = identity else {
        return page_status(lang, StatusCode::NOT_FOUND, "admin.no_user");
    };
    let email = identity["traits"]["email"].as_str().unwrap_or_default();
    let sessions = state
        .kratos
        .active_identity_sessions(&id.to_string())
        .await
        .map(|s| s.len())
        .unwrap_or(0);
    let orders: Vec<String> =
        sqlx::query_scalar("SELECT code FROM orders WHERE customer = $1 ORDER BY created_at DESC")
            .bind(id)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();
    page.profile = Some(UserProfile {
        id: id.to_string(),
        email: mask_email(email),
        verified: identity["verifiable_addresses"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|a| a["verified"] == true),
        created: identity["created_at"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(10)
            .collect(),
        sessions,
        orders,
        reason: reason.to_owned(),
    });
    render(state, headers, page, StatusCode::OK)
}

/// POST /admin/users/{id}/{view|resend|logout}: luôn kèm lý do (ví dụ mã phiếu hỗ trợ), ghi
/// nhật ký kiểm toán.
pub async fn user_action(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path((id, action)): Path<(Uuid, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(field(&f, csrf::FIELD))) {
        return page_status(lang, StatusCode::FORBIDDEN, "error.csrf");
    }
    let admin = match gate(&state, lang, &headers, "/admin/users", Some(Role::Support)).await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let reason = field(&f, "reason").trim();
    if reason.is_empty() {
        let mut page = AdminPage::new(lang, &admin, "users");
        page.messages.push(Msg::error(lang.t("admin.need_reason")));
        return render(&state, &headers, page, StatusCode::BAD_REQUEST);
    }
    let target = id.to_string();
    let message = match action.as_str() {
        "view" => None,
        "resend" => {
            let email = state
                .kratos
                .get_identity(&target)
                .await
                .ok()
                .flatten()
                .and_then(|i| i["traits"]["email"].as_str().map(str::to_owned));
            let sent = match email {
                Some(e) => state.kratos.send_verification(&e).await.unwrap_or(false),
                None => false,
            };
            Some(if sent {
                Msg::success(lang.t("admin.verification_sent"))
            } else {
                Msg::error(lang.t("error.unavailable"))
            })
        }
        "logout" => Some(match state.kratos.revoke_identity_sessions(&target).await {
            Ok(()) => Msg::success(lang.t("admin.sessions_revoked")),
            Err(_) => Msg::error(lang.t("error.unavailable")),
        }),
        _ => return page_status(lang, StatusCode::NOT_FOUND, "admin.not_found"),
    };
    audit::record(
        &state.db,
        admin.actor(),
        &format!("admin.user_{action}"),
        Some(&target),
        None,
        json!({"reason": reason}),
    )
    .await;
    render_profile(
        &state,
        lang,
        &headers,
        &admin,
        id,
        reason,
        message.into_iter().collect(),
    )
    .await
}

// ---------- Thành viên quản trị (Quản trị hệ thống) ----------

async fn render_members(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    admin: &Admin,
    messages: Vec<Msg>,
    status: StatusCode,
) -> Response {
    render_members_q(
        state,
        lang,
        headers,
        admin,
        messages,
        status,
        &ListQuery::default(),
    )
    .await
}

async fn render_members_q(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    admin: &Admin,
    messages: Vec<Msg>,
    status: StatusCode,
    query: &ListQuery,
) -> Response {
    let mut page = AdminPage::new(lang, admin, "members");
    page.messages = messages;
    // Lọc chung cho yêu cầu vai trò và người có quyền: trạng thái là vai trò nền tảng.
    let holders = crate::roles::holders(&state.db).await.unwrap_or_default();
    let pending = crate::roles::pending_requests(&state.db)
        .await
        .unwrap_or_default();
    let total = holders.len() + pending.len();
    let holders = listing::apply(holders, query, &[], |h| Item {
        at: None,
        sender: h.email.clone(),
        text: format!("{} {}", h.role.label(lang), h.admin_roles.join(" ")),
        status: h.role.as_str().to_owned(),
    });
    let pending = listing::apply(pending, query, &[], |r| Item {
        at: Some(r.created_at),
        sender: r.email.clone(),
        text: format!(
            "{} {} {} {}",
            r.platform_role().label(lang),
            r.legal_name.as_deref().unwrap_or_default(),
            r.tax_code.as_deref().unwrap_or_default(),
            r.note
        ),
        status: r.platform_role().as_str().to_owned(),
    });
    let roles: Vec<(&str, String)> = crate::roles::PlatformRole::ALL
        .into_iter()
        .map(|r| (r.as_str(), r.label(lang).to_owned()))
        .collect();
    page.toolbar = Toolbar::new(
        lang,
        "/admin/members",
        query,
        lang.t("list.ph.members"),
        lang.t("list.status.all"),
        &roles,
        holders.len() + pending.len(),
        total,
    );
    page.members = holders
        .into_iter()
        .map(|h| MemberRow {
            subject: h.subject.to_string(),
            email: h.email,
            platform: h.role.label(lang).to_owned(),
            platform_code: h.role.as_str(),
            roles: h
                .admin_roles
                .iter()
                .filter_map(|x| Role::parse(x))
                .map(|x| x.label(lang))
                .collect(),
            role_codes: h
                .admin_roles
                .iter()
                .filter_map(|x| Role::parse(x))
                .map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        })
        .collect();
    let mut rows = Vec::with_capacity(pending.len());
    for r in pending {
        // Trạng thái xác minh email của người xin (Kratos không trả lời thì bỏ trống).
        let verified = match state.kratos.get_identity(&r.subject.to_string()).await {
            Ok(Some(identity)) => Some(
                identity["verifiable_addresses"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|a| a["verified"].as_bool() == Some(true)),
            ),
            _ => None,
        };
        let from_registration = r.note == crate::roles::REGISTRATION_NOTE;
        rows.push(RoleRequestRow {
            role: r.platform_role().label(lang),
            organization: match (&r.legal_name, &r.tax_code) {
                (Some(n), Some(t)) => format!("{n} · MST {t}"),
                _ => String::new(),
            },
            source: lang.t(if from_registration {
                "role.source_registration"
            } else {
                "role.source_page"
            }),
            from_registration,
            email_status: match verified {
                Some(true) => lang.t("role.email_verified").into(),
                Some(false) => lang.t("role.email_unverified").into(),
                None => String::new(),
            },
            email_verified: verified == Some(true),
            id: r.id.to_string(),
            email: r.email,
            // Ghi chú tự động của V-Eco đã hiện thành nhãn nguồn.
            note: if from_registration {
                String::new()
            } else {
                r.note
            },
            created: r
                .created_at
                .format(time::macros::format_description!(
                    "[day]/[month]/[year] [hour]:[minute]"
                ))
                .unwrap_or_default(),
        });
    }
    page.role_requests = rows;
    render(state, headers, page, status)
}

/// Kết quả tìm tài khoản theo email để cấp quyền.
#[derive(Debug, PartialEq, Eq)]
pub enum EmailLookup {
    /// Có tài khoản, email đã xác minh.
    Verified(Uuid),
    /// Có tài khoản nhưng email chưa xác minh: không được cấp quyền.
    Unverified,
    NotFound,
}

/// Danh tính Kratos có email (đã xác minh) này chưa.
fn email_verified(identity: &Value, email: &str) -> bool {
    identity["verifiable_addresses"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|a| {
            a["verified"].as_bool() == Some(true)
                && a["value"]
                    .as_str()
                    .is_some_and(|v| v.eq_ignore_ascii_case(email))
        })
}

/// Tìm trong danh sách danh tính người có email này; chỉ nhận khi email đã xác minh.
fn match_email(identities: &[Value], email: &str) -> EmailLookup {
    let email = email.trim();
    let Some(i) = identities.iter().find(|i| {
        i["traits"]["email"]
            .as_str()
            .is_some_and(|e| e.eq_ignore_ascii_case(email))
    }) else {
        return EmailLookup::NotFound;
    };
    match i["id"].as_str().and_then(|s| s.parse().ok()) {
        Some(id) if email_verified(i, email) => EmailLookup::Verified(id),
        Some(_) => EmailLookup::Unverified,
        None => EmailLookup::NotFound,
    }
}

/// Tài khoản Kratos có email này, kèm trạng thái xác minh (cấp quyền theo email).
pub async fn lookup_email(state: &AppState, email: &str) -> Result<EmailLookup, String> {
    let all = state
        .kratos
        .list_identities()
        .await
        .map_err(|e| e.to_string())?;
    Ok(match_email(&all, email))
}

/// Tài khoản Kratos có email này; email phải đã xác minh (không cấp quyền cho tài khoản mạo
/// danh email chưa xác minh).
pub async fn subject_by_email(state: &AppState, email: &str) -> Result<Uuid, String> {
    match lookup_email(state, email).await? {
        EmailLookup::Verified(id) => Ok(id),
        EmailLookup::Unverified => Err("email của người dùng này chưa được xác minh".to_owned()),
        EmailLookup::NotFound => Err("không có người dùng với email này".to_owned()),
    }
}

/// GET /admin/members; lọc, sắp xếp, tìm kiếm theo `listing`.
pub async fn members(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let admin = match gate(
        &state,
        lang,
        &headers,
        "/admin/members",
        Some(Role::Sysadmin),
    )
    .await
    {
        Ok(a) => a,
        Err(r) => return *r,
    };
    render_members_q(
        &state,
        lang,
        &headers,
        &admin,
        Vec::new(),
        StatusCode::OK,
        &ListQuery::parse(&params),
    )
    .await
}

/// Thêm hoặc đổi vai trò của một thành viên quản trị (dùng chung cho web và `veco-catalog`).
pub async fn set_member(
    state: &AppState,
    by: &str,
    email: &str,
    roles: &[Role],
) -> Result<Uuid, String> {
    let subject = subject_by_email(state, email).await?;
    if roles.is_empty() {
        sqlx::query("DELETE FROM admin_members WHERE subject = $1")
            .bind(subject)
            .execute(&state.db)
            .await
            .map_err(|e| e.to_string())?;
    } else {
        let roles: Vec<&str> = roles.iter().map(|r| r.as_str()).collect();
        sqlx::query(
            "INSERT INTO admin_members (subject, email, roles, added_by) VALUES ($1, $2, $3, $4)
             ON CONFLICT (subject) DO UPDATE SET roles = $3, email = $2",
        )
        .bind(subject)
        .bind(email)
        .bind(&roles)
        .bind(by)
        .execute(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    }
    audit::record(
        &state.db,
        Actor::Admin(by.to_owned()),
        "admin.member_set",
        Some(&subject.to_string()),
        None,
        json!({"roles": roles.iter().map(|r| r.as_str()).collect::<Vec<_>>()}),
    )
    .await;
    Ok(subject)
}

/// POST /admin/members (email, platform_role, role[], reason): đổi vai trò nền tảng của một người
/// dùng (thay đổi platform-roles, scenario "Cấp quyền Lập trình viên", "Thiếu lý do",
/// "Tự hạ quyền").
pub async fn save_member(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(field(&f, csrf::FIELD))) {
        return page_status(lang, StatusCode::FORBIDDEN, "error.csrf");
    }
    let admin = match gate(
        &state,
        lang,
        &headers,
        "/admin/members",
        Some(Role::Sysadmin),
    )
    .await
    {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let subroles: Vec<Role> = f
        .iter()
        .filter(|(k, _)| k == "role")
        .filter_map(|(_, v)| Role::parse(v))
        .collect();
    let platform = crate::roles::PlatformRole::parse(field(&f, "platform_role")).unwrap_or(
        if subroles.is_empty() {
            crate::roles::PlatformRole::User
        } else {
            crate::roles::PlatformRole::Admin
        },
    );
    let email = field(&f, "email").trim().to_owned();
    let fail = |msg: String| async {
        render_members(
            &state,
            lang,
            &headers,
            &admin,
            vec![Msg::error(msg)],
            StatusCode::BAD_REQUEST,
        )
        .await
    };
    let target = match lookup_email(&state, &email).await {
        Ok(EmailLookup::Verified(t)) => t,
        Ok(EmailLookup::Unverified) => return fail(lang.t("role.err.unverified").to_owned()).await,
        _ => return fail(lang.t("role.err.no_user").to_owned()).await,
    };
    let by = crate::roles::ChangedBy {
        subject: Some(admin.subject),
        name: admin.email.clone(),
    };
    match crate::roles::set_role(
        &state.db,
        target,
        &email,
        platform,
        &subroles,
        &by,
        field(&f, "reason"),
    )
    .await
    {
        Ok(_) => {
            render_members(
                &state,
                lang,
                &headers,
                &admin,
                vec![Msg::success(lang.t("role.saved"))],
                StatusCode::OK,
            )
            .await
        }
        Err(e) => fail(lang.t(e.key()).to_owned()).await,
    }
}

/// Người gửi yêu cầu quyền đã xác minh email đăng ký chưa. Yêu cầu không còn thì trả `true`
/// để `roles::decide` báo lỗi riêng.
pub async fn requester_email_verified(state: &AppState, request: Uuid) -> Result<bool, String> {
    let row: Option<(Uuid, String)> =
        sqlx::query_as("SELECT subject, email FROM role_requests WHERE id = $1")
            .bind(request)
            .fetch_optional(&state.db)
            .await
            .map_err(|e| e.to_string())?;
    let Some((subject, email)) = row else {
        return Ok(true);
    };
    let identity = state
        .kratos
        .get_identity(&subject.to_string())
        .await
        .map_err(|e| e.to_string())?;
    Ok(identity.is_some_and(|i| {
        let current = i["traits"]["email"].as_str().unwrap_or(&email).to_owned();
        email_verified(&i, &current)
    }))
}

/// POST /admin/members/requests/{id}/{approve|reject} (note): duyệt hoặc từ chối yêu cầu quyền
/// Lập trình viên (scenario "Gửi và được duyệt").
pub async fn decide_role_request(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    Path((id, action)): Path<(Uuid, String)>,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(field(&f, csrf::FIELD))) {
        return page_status(lang, StatusCode::FORBIDDEN, "error.csrf");
    }
    let admin = match gate(
        &state,
        lang,
        &headers,
        "/admin/members",
        Some(Role::Sysadmin),
    )
    .await
    {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let approve = match action.as_str() {
        "approve" => true,
        "reject" => false,
        _ => return page_status(lang, StatusCode::NOT_FOUND, "error.generic"),
    };
    // Chỉ duyệt khi người xin đã xác minh email; từ chối thì luôn được.
    if approve {
        match requester_email_verified(&state, id).await {
            Ok(true) => {}
            Ok(false) => {
                return render_members(
                    &state,
                    lang,
                    &headers,
                    &admin,
                    vec![Msg::error(lang.t("role.err.unverified"))],
                    StatusCode::CONFLICT,
                )
                .await
            }
            Err(e) => {
                tracing::error!(error = %e, "không kiểm được email của người xin quyền");
                return render_members(
                    &state,
                    lang,
                    &headers,
                    &admin,
                    vec![Msg::error(lang.t("error.unavailable"))],
                    StatusCode::SERVICE_UNAVAILABLE,
                )
                .await;
            }
        }
    }
    let by = crate::roles::ChangedBy {
        subject: Some(admin.subject),
        name: admin.email.clone(),
    };
    let (message, status) =
        match crate::roles::decide(&state, id, approve, &by, field(&f, "note")).await {
            Ok(()) => (Msg::success(lang.t("role.decided")), StatusCode::OK),
            Err(e) => (Msg::error(lang.t(e.key())), StatusCode::BAD_REQUEST),
        };
    render_members(&state, lang, &headers, &admin, vec![message], status).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hàng duyệt: nguồn của phiên bản thành các ô riêng (repo, nhánh, release, commit).
    #[test]
    fn provenance_of_a_version() {
        let c = "0f79df2a1b2c3d4e5f60718293a4b5c6d7e8f901";
        let p = build_provenance(
            Lang::En,
            Some("v1.2.0"),
            Some("repo_link"),
            Some("https://gitlab.example/acme/app/"),
            Some(c),
            Some("gitlab"),
            Some("releases"),
        );
        assert_eq!(p.kind, "Linked repository (GitLab)");
        assert_eq!(p.repository, "https://gitlab.example/acme/app");
        assert_eq!(
            (p.branch.as_str(), p.release.as_str(), p.commit.as_str()),
            ("releases", "v1.2.0", "0f79df2")
        );
        assert_eq!(
            p.commit_url,
            format!("https://gitlab.example/acme/app/-/commit/{c}")
        );

        let p = build_provenance(
            Lang::En,
            Some("upload"),
            Some("upload"),
            None,
            None,
            Some("github"),
            Some("main"),
        );
        assert_eq!(p.kind, "Manual upload");
        assert!(
            p.release.is_empty()
                && p.branch.is_empty()
                && p.commit.is_empty()
                && p.commit_url.is_empty()
        );

        // Repo không phải https hay commit lạ: không dựng liên kết.
        let p = build_provenance(
            Lang::En,
            None,
            Some("git"),
            Some("javascript:alert(1)"),
            Some("zz<script>"),
            None,
            None,
        );
        assert_eq!(p.kind, "Public GitHub repository");
        assert!(p.repository.is_empty() && p.commit.is_empty() && p.commit_url.is_empty());
    }

    #[test]
    fn package_checks_as_rows() {
        let checks = json!({ "packages": [
            { "platform": "windows-x64", "files": 12, "malware": null, "problems": [], "engine_errors": [] },
            { "platform": "linux-x64", "files": 3, "malware": ["clamav", "Eicar-Test", "bin/app"], "problems": [], "engine_errors": [] },
            { "platform": "macos-arm64", "files": 5, "malware": null, "problems": [], "engine_errors": ["yara: timeout"] }
        ]});
        let rows = package_rows(Lang::En, &checks);
        let tones: Vec<_> = rows
            .iter()
            .map(|r| (r.platform.as_str(), r.files, r.tone))
            .collect();
        assert_eq!(
            tones,
            [
                ("windows-x64", 12, "ok"),
                ("linux-x64", 3, "error"),
                ("macos-arm64", 5, "warn")
            ]
        );
        assert_eq!(rows[0].status, "Clean");
        assert_eq!(rows[1].notes, ["Malware: Eicar-Test (clamav) · bin/app"]);
        assert_eq!(rows[2].notes, ["Engine error: yara: timeout"]);
        assert!(package_rows(Lang::En, &json!({})).is_empty());
    }

    #[test]
    fn wallet_section_only_while_fcoin_shown() {
        let keys = |roles: &[Role], fcoin| -> Vec<&str> {
            sections(roles, fcoin).into_iter().map(|s| s.0).collect()
        };
        for roles in [&[Role::Finance][..], &[Role::Sysadmin][..]] {
            assert!(keys(roles, true).contains(&"wallet"), "{roles:?}");
            assert!(!keys(roles, false).contains(&"wallet"), "{roles:?}");
        }
        // Các mục khác không đổi khi ẩn V-Coin.
        let all = [Role::Finance, Role::ProjectManager, Role::Support];
        let mut shown = keys(&all, true);
        shown.retain(|k| *k != "wallet");
        assert_eq!(keys(&all, false), shown);
        assert!(shown.contains(&"projects") && shown.contains(&"chat-reports"));
    }

    #[test]
    fn role_grant_by_email_requires_verified_address() {
        let id = "8c9f7a3e-0000-4000-8000-000000000001";
        let identity = |verified: bool| {
            json!({
                "id": id,
                "traits": {"email": "Lan@Example.com"},
                "verifiable_addresses": [{"value": "lan@example.com", "verified": verified}],
            })
        };
        assert_eq!(
            match_email(&[identity(true)], " lan@example.com "),
            EmailLookup::Verified(id.parse().unwrap())
        );
        assert_eq!(
            match_email(&[identity(false)], "lan@example.com"),
            EmailLookup::Unverified
        );
        assert_eq!(
            match_email(&[identity(true)], "khac@example.com"),
            EmailLookup::NotFound
        );
        // Địa chỉ đã xác minh phải đúng là email đang tìm.
        let other = json!({
            "id": id,
            "traits": {"email": "lan@example.com"},
            "verifiable_addresses": [{"value": "cu@example.com", "verified": true}],
        });
        assert_eq!(
            match_email(&[other], "lan@example.com"),
            EmailLookup::Unverified
        );
        assert!(!email_verified(&json!({}), "lan@example.com"));
    }

    #[test]
    fn revenue_chart_has_one_bar_per_day() {
        let today = time::macros::date!(2026 - 11 - 14);
        let rows = vec![
            (time::macros::date!(2026 - 11 - 14), 200_000),
            (time::macros::date!(2026 - 11 - 10), 100_000),
            (time::macros::date!(2026 - 10 - 01), 999_999_999),
        ];
        let bars = revenue_bars(&rows, today, 14);
        assert_eq!(bars.len(), 14);
        assert_eq!(bars[13].day, "14/11");
        assert_eq!(bars[13].pct, 100);
        assert_eq!(bars[9].pct, 50);
        assert_eq!(bars[0].day, "01/11");
        assert_eq!(bars[0].pct, 0);
        assert!(revenue_bars(&[], today, 14).iter().all(|b| b.pct == 0));
    }

    #[test]
    fn emails_are_masked() {
        assert_eq!(mask_email("nguyenvana@example.com"), "ng***@example.com");
        assert_eq!(mask_email("a@b.vn"), "a***@b.vn");
    }

    #[test]
    fn security_key_methods() {
        let s = json!({"authentication_methods": [{"method": "password"}, {"method": "totp"}]});
        assert!(!has_security_key(&s), "TOTP không phải khóa bảo mật");
        let s = json!({"authentication_methods": [{"method": "password"}, {"method": "webauthn"}]});
        assert!(has_security_key(&s));
    }

    /// Spec "Không giả danh người dùng": không API nào của bảng quản trị cấp token, mã khởi chạy
    /// hay phiên đứng tên người dùng.
    #[test]
    fn no_impersonation_api() {
        let src = include_str!("admin.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        for forbidden in [
            ["launch", "::issue"].concat(),
            ["hydra", "."].concat(),
            ["accept_", "login"].concat(),
            ["create_", "session"].concat(),
            ["access_", "token"].concat(),
        ] {
            assert!(
                !code.contains(&forbidden),
                "bảng quản trị không được dùng {forbidden}"
            );
        }
    }

    #[test]
    fn diff_shows_new_scope_with_purpose() {
        let m = |extra: &str| {
            feco_manifest::parse(&format!(
                r#"id = "soundlab"
name = "SoundLab"
version = "1.3.0"
license = "MIT"
privacy_policy = "https://soundlab.example/privacy"
summary = "Thu âm"
category = "Âm nhạc"

[[platforms]]
os = "windows"
arch = "x64"
entry = "SoundLab.exe"

[scopes.profile]
purpose = "Hiển thị trên bản nhạc bạn chia sẻ"
{extra}"#
            ))
            .unwrap()
        };
        let prev = m("");
        let cur = m(
            "\n[scopes.phone]\npurpose = \"gửi mã xác nhận\"\n\n[permissions]\nmicrophone = true\n",
        );
        let diff = manifest_diff(Lang::Vi, Some(&prev), &cur);
        assert!(
            diff.contains(&"Thêm scope: phone (mục đích: gửi mã xác nhận)".to_owned()),
            "{diff:?}"
        );
        assert!(
            diff.contains(&"Thêm quyền: microphone".to_owned()),
            "{diff:?}"
        );
    }
}
