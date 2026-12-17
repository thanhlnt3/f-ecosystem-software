//! Đề xuất tích hợp app (thay đổi integration-proposals).
//!
//! Lập trình viên hoặc công ty gửi đề xuất kèm nguồn mã (repo GitHub hoặc GitLab tại một commit,
//! hoặc tệp zip). Worker nền ([`process_due`]) tải và quét mã nguồn bằng `feco-codescan`, rồi chạy
//! kiểm tra vi phạm ([`checks`]). Người duyệt tích hợp (`integration_reviewer`) yêu cầu sửa, từ
//! chối hoặc duyệt; duyệt tạo app và OAuth client trong Developer Portal cho tài khoản người đề
//! xuất ([`approve`]).

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use axum::http::StatusCode;
use feco_codescan::{
    Category as Kind, FetchError, Finding, OsvClient, OsvStatus, Report, ScanOptions, Severity,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    admin::Admin,
    audit::{self, Actor},
    developer::{self as dev, invalid, problem, DevError, DevResult, Membership},
    i18n::Lang,
    listing::fold,
    notifications::{self, Category, Note},
    source_scan::MAX_SOURCE_BYTES,
    storage::{self, LocalCopy, Stored, TempFile},
    store::Db,
    AppState,
};

/// Số đề xuất đang mở tối đa của một tài khoản.
pub const MAX_OPEN: i64 = 5;
/// Mục kiểm tra tay người duyệt phải đánh dấu trước khi duyệt (design I4).
pub const MANUAL_CHECKS: [&str; 4] = ["content", "matches", "privacy", "branding"];
/// Trạng thái đề xuất còn mở.
pub const OPEN: [&str; 3] = ["submitted", "in_review", "changes_requested"];
const RETRY_MINUTES: i32 = 10;
const MAX_ATTEMPTS: i32 = 5;

/// Giấy phép cho phép (mã đã chuẩn hóa bằng `feco_codescan::license::ids`), giống danh sách của
/// dự án; `LLVM-EXCEPTION` là phần `WITH` của `Apache-2.0 WITH LLVM-exception`.
const ALLOWED_LICENSES: [&str; 15] = [
    "MIT",
    "BSD-2-CLAUSE",
    "BSD-3-CLAUSE",
    "APACHE-2.0",
    "LLVM-EXCEPTION",
    "ISC",
    "0BSD",
    "ZLIB",
    "BSL-1.0",
    "UNICODE-3.0",
    "OFL-1.1",
    "CC0-1.0",
    "POSTGRESQL",
    "MPL-2.0",
    "UNLICENSE",
];
const PROPRIETARY: [&str; 2] = ["PROPRIETARY", "LICENSEREF-PROPRIETARY"];

fn copyleft(id: &str) -> bool {
    ["GPL-", "LGPL-", "AGPL-", "SSPL"]
        .iter()
        .any(|p| id.starts_with(p))
}

// ---------- Kiểm tra vi phạm (design I3) ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Review,
    Block,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Ok => "ok",
            Level::Review => "review",
            Level::Block => "block",
        }
    }
}

/// Kết quả một mục kiểm tra vi phạm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    /// `secrets`, `vulnerabilities`, `suspicious`, `license`, `app_id`, `name`.
    pub code: String,
    pub level: Level,
    pub vi: String,
    pub en: String,
}

impl Check {
    fn new(code: &str, level: Level, vi: impl Into<String>, en: impl Into<String>) -> Check {
        Check {
            code: code.to_owned(),
            level,
            vi: vi.into(),
            en: en.into(),
        }
    }

    pub fn text(&self, lang: Lang) -> &str {
        if lang == Lang::Vi {
            &self.vi
        } else {
            &self.en
        }
    }
}

/// Dữ liệu ngoài báo cáo quét mà kiểm tra cần (đọc từ cơ sở dữ liệu bằng [`context`]).
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// Lý do mã app không dùng được (vi, en).
    pub app_id_problem: Option<(String, String)>,
    /// Tên app trong kho trùng tên đề xuất.
    pub same_names: Vec<String>,
}

/// Khóa của một phát hiện để người duyệt xác nhận: `luật:tệp:dòng`.
pub fn finding_key(f: &Finding) -> String {
    format!("{}:{}:{}", f.rule, f.path, f.line)
}

fn describe(findings: &[&Finding]) -> String {
    let mut list: Vec<String> = findings
        .iter()
        .take(5)
        .map(|f| {
            if f.line > 0 {
                format!("{} ({}:{})", f.rule, f.path, f.line)
            } else {
                format!("{} ({})", f.rule, f.path)
            }
        })
        .collect();
    if findings.len() > 5 {
        list.push(format!("+{}", findings.len() - 5));
    }
    list.join(", ")
}

fn findings_check(code: &str, kind: Kind, report: &Report) -> Check {
    let of = |s: Severity| -> Vec<&Finding> {
        report
            .findings
            .iter()
            .filter(|f| f.category == kind && f.severity == s)
            .collect()
    };
    let (critical, high) = (of(Severity::Critical), of(Severity::High));
    if !critical.is_empty() {
        let d = describe(&critical);
        return Check::new(
            code,
            Level::Block,
            format!("{} phát hiện mức critical: {d}", critical.len()),
            format!("{} critical finding(s): {d}", critical.len()),
        );
    }
    if !high.is_empty() {
        let d = describe(&high);
        return Check::new(
            code,
            Level::Review,
            format!("{} phát hiện mức high cần xác nhận: {d}", high.len()),
            format!("{} high finding(s) to acknowledge: {d}", high.len()),
        );
    }
    if kind == Kind::Vulnerability && report.osv != OsvStatus::Checked {
        let why = match &report.osv {
            OsvStatus::Failed(r) => r.clone(),
            _ => "OSV.dev tắt".to_owned(),
        };
        return Check::new(
            code,
            Level::Review,
            format!("Không tra được lỗ hổng thư viện qua OSV.dev ({why}); hãy xem danh sách thư viện."),
            format!("Library vulnerabilities could not be checked with OSV.dev ({why}); review the library list."),
        );
    }
    Check::new(
        code,
        Level::Ok,
        "Không có phát hiện mức high trở lên.",
        "No findings at high or above.",
    )
}

fn license_check(report: &Report, declared: &str) -> Check {
    use feco_codescan::license::ids;
    let allowed = |id: &str| ALLOWED_LICENSES.contains(&id);
    let want = ids(declared);
    let proprietary = want.iter().any(|w| PROPRIETARY.contains(&w.as_str()));
    // Một biểu thức chỉ bị chặn khi có giấy phép copyleft mà không có lựa chọn nào được phép
    // (`MIT OR GPL-3.0` vẫn dùng được theo MIT).
    let mut blocked: Vec<String> = Vec::new();
    if !proprietary && want.iter().any(|w| copyleft(w)) && !want.iter().any(|w| allowed(w)) {
        blocked.push(format!("{declared} (khai báo / declared)"));
    }
    for d in &report.licenses {
        let set = ids(&d.spdx);
        if set.iter().any(|w| copyleft(w)) && !set.iter().any(|w| allowed(w)) {
            blocked.push(format!("{} ({})", d.spdx, d.path));
        }
    }
    if !blocked.is_empty() {
        let list = blocked.join(", ");
        return Check::new(
            "license",
            Level::Block,
            format!("Giấy phép copyleft không phân phối được qua V-Eco: {list}"),
            format!("Copyleft licence that V-Eco cannot distribute: {list}"),
        );
    }
    let found: BTreeSet<String> = report.licenses.iter().flat_map(|d| ids(&d.spdx)).collect();
    let listed = report
        .licenses
        .iter()
        .map(|d| format!("{} ({})", d.spdx, d.path))
        .collect::<Vec<_>>()
        .join(", ");
    if !proprietary && !want.iter().any(|w| allowed(w)) {
        return Check::new(
            "license",
            Level::Review,
            format!("Giấy phép khai {declared} không nằm trong danh sách cho phép."),
            format!("The declared licence {declared} is not on the allowed list."),
        );
    }
    if let Some(odd) = found.iter().find(|f| !allowed(f) && !copyleft(f)) {
        return Check::new(
            "license",
            Level::Review,
            format!("Mã nguồn có giấy phép {odd} không nằm trong danh sách cho phép: {listed}"),
            format!("The source has licence {odd}, which is not on the allowed list: {listed}"),
        );
    }
    if proprietary {
        if found.is_empty() {
            return Check::new(
                "license",
                Level::Ok,
                "App thương mại không mở mã (Proprietary).",
                "Commercial closed-source app (Proprietary).",
            );
        }
        return Check::new(
            "license",
            Level::Review,
            format!("Khai Proprietary nhưng mã nguồn có giấy phép mở: {listed}"),
            format!("Declared Proprietary but the source has an open licence: {listed}"),
        );
    }
    if found.is_empty() {
        return Check::new(
            "license",
            Level::Review,
            format!("Khai {declared} nhưng không tìm thấy tệp giấy phép ở thư mục gốc."),
            format!("Declared {declared} but no licence file was found at the root."),
        );
    }
    if want.intersection(&found).next().is_none() {
        return Check::new(
            "license",
            Level::Review,
            format!("Khai {declared}, mã nguồn khai {listed}."),
            format!("Declared {declared}, the source says {listed}."),
        );
    }
    Check::new(
        "license",
        Level::Ok,
        format!("Giấy phép {declared} khớp mã nguồn và nằm trong danh sách cho phép."),
        format!("Licence {declared} matches the source and is on the allowed list."),
    )
}

/// Các từ (đã bỏ dấu, viết thường) của tên.
fn words(name: &str) -> Vec<String> {
    fold(name)
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Tên dùng thương hiệu V-Eco: một từ, hoặc hai ba từ liền nhau ghép lại, là tên thương hiệu
/// ("V-Store Pro", "V Eco Notes"); hoặc một từ bắt đầu bằng tên thương hiệu dài ("VLauncherX").
pub fn uses_brand(name: &str) -> bool {
    const BRANDS: [&str; 6] = [
        "veco",
        "vecosystem",
        "vstore",
        "vlauncher",
        "vbuilder",
        "vcoin",
    ];
    const PREFIXES: [&str; 4] = ["vecosystem", "vstore", "vlauncher", "vbuilder"];
    let w = words(name);
    let joined = |n: usize| -> Vec<String> { w.windows(n).map(|x| x.concat()).collect() };
    w.iter()
        .chain(joined(2).iter())
        .chain(joined(3).iter())
        .any(|x| BRANDS.contains(&x.as_str()))
        || w.iter().any(|x| PREFIXES.iter().any(|p| x.starts_with(p)))
}

/// So sánh tên bỏ dấu, bỏ ký tự không phải chữ số.
pub fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (words(a).concat(), words(b).concat());
    !a.is_empty() && a == b
}

fn name_check(name: &str, ctx: &Context) -> Check {
    if uses_brand(name) {
        return Check::new(
            "name",
            Level::Block,
            format!("Tên \"{name}\" dùng thương hiệu V-Eco."),
            format!("The name \"{name}\" uses the V-Eco brand."),
        );
    }
    if !ctx.same_names.is_empty() {
        let list = ctx.same_names.join(", ");
        return Check::new(
            "name",
            Level::Review,
            format!("Trùng tên app đã có: {list}"),
            format!("Same name as an existing app: {list}"),
        );
    }
    Check::new(
        "name",
        Level::Ok,
        "Tên không trùng, không dùng thương hiệu V-Eco.",
        "The name is unique and does not use the V-Eco brand.",
    )
}

/// Kiểm tra vi phạm (hàm thuần trên báo cáo quét và dữ liệu đề xuất).
pub fn checks(report: &Report, license: &str, name: &str, ctx: &Context) -> Vec<Check> {
    vec![
        findings_check("secrets", Kind::Secret, report),
        findings_check("vulnerabilities", Kind::Vulnerability, report),
        findings_check("suspicious", Kind::Suspicious, report),
        license_check(report, license),
        match &ctx.app_id_problem {
            Some((vi, en)) => Check::new("app_id", Level::Block, vi, en),
            None => Check::new(
                "app_id",
                Level::Ok,
                "Mã app hợp lệ và còn trống.",
                "The app ID is valid and free.",
            ),
        },
        name_check(name, ctx),
    ]
}

/// Đọc dữ liệu cho [`checks`]: mã app đã có người dùng, tên trùng app trong kho.
pub async fn context(
    db: &Db,
    proposal: Option<Uuid>,
    account: Uuid,
    app_id: &str,
    name: &str,
) -> sqlx::Result<Context> {
    let app_id_problem = if !feco_manifest::valid_app_id(app_id) {
        Some((
            "Mã app chỉ dùng chữ thường, số, '.', '-', '_' (tối đa 63 ký tự).".to_owned(),
            "The app ID may only use lowercase letters, digits, '.', '-', '_' (63 characters at most).".to_owned(),
        ))
    } else if app_taken(db, app_id).await? {
        Some((
            format!("Mã app {app_id} đã có app dùng."),
            format!("The app ID {app_id} is already used by an app."),
        ))
    } else {
        let other: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM integration_proposals WHERE app_id = $1 AND account_id <> $2
                 AND id IS DISTINCT FROM $3 AND status IN ('submitted', 'in_review', 'changes_requested'))",
        )
        .bind(app_id)
        .bind(account)
        .bind(proposal)
        .fetch_one(db)
        .await?;
        other.then(|| {
            (
                format!("Mã app {app_id} đang nằm trong đề xuất của tài khoản khác."),
                format!("The app ID {app_id} is in another account's proposal."),
            )
        })
    };
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM catalog_apps UNION SELECT name FROM developer_apps WHERE deleted_at IS NULL",
    )
    .fetch_all(db)
    .await?;
    let same_names = names.into_iter().filter(|n| same_name(n, name)).collect();
    Ok(Context {
        app_id_problem,
        same_names,
    })
}

async fn app_taken(db: &Db, app_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM developer_apps WHERE app_id = $1)
             OR EXISTS (SELECT 1 FROM catalog_apps WHERE id = $1)",
    )
    .bind(app_id)
    .fetch_one(db)
    .await
}

// ---------- Đề xuất ----------

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Proposal {
    pub id: Uuid,
    pub account_id: Uuid,
    pub account_name: String,
    pub account_kind: String,
    pub submitted_by: Uuid,
    pub submitter_email: String,
    pub app_id: String,
    pub name: String,
    pub summary: String,
    pub description: String,
    pub website: Option<String>,
    pub license: String,
    pub server_side: bool,
    pub redirect_uris: Vec<String>,
    pub origin: String,
    pub repository: Option<String>,
    pub commit: Option<String>,
    pub storage_path: Option<String>,
    pub size_bytes: Option<i64>,
    pub sha256: Option<String>,
    pub scan_status: String,
    pub scan_error: Option<Value>,
    pub scan_attempts: i32,
    pub report: Option<Value>,
    pub checks: Option<Value>,
    pub scanned_at: Option<OffsetDateTime>,
    pub status: String,
    pub manual_checks: Value,
    pub acknowledged: Value,
    pub decision_note: Option<String>,
    pub decided_by: Option<String>,
    pub decided_at: Option<OffsetDateTime>,
    pub created_app_id: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

const SELECT: &str =
    "SELECT p.id, p.account_id, a.display_name AS account_name, a.kind AS account_kind,
    p.submitted_by, p.submitter_email, p.app_id, p.name, p.summary, p.description, p.website,
    p.license, p.server_side, p.redirect_uris, p.origin, p.repository, p.commit, p.storage_path,
    p.size_bytes, p.sha256, p.scan_status, p.scan_error, p.scan_attempts, p.report, p.checks,
    p.scanned_at, p.status, p.manual_checks, p.acknowledged, p.decision_note, p.decided_by,
    p.decided_at, p.created_app_id, p.created_at, p.updated_at
    FROM integration_proposals p JOIN developer_accounts a ON a.id = p.account_id";

impl Proposal {
    pub fn is_open(&self) -> bool {
        OPEN.contains(&self.status.as_str())
    }

    /// Người đề xuất sửa và gửi lại được: khi được yêu cầu sửa, hoặc khi quét thất bại.
    pub fn can_resubmit(&self) -> bool {
        self.status == "changes_requested"
            || (matches!(self.status.as_str(), "submitted" | "in_review")
                && self.scan_status == "failed")
    }

    pub fn report(&self) -> Option<Report> {
        self.report
            .clone()
            .and_then(|v| serde_json::from_value(v).ok())
    }

    pub fn checks(&self) -> Vec<Check> {
        self.checks
            .clone()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    /// Lý do quét thất bại theo ngôn ngữ.
    pub fn scan_error(&self, lang: Lang) -> Option<String> {
        let e = self.scan_error.as_ref()?;
        let key = if lang == Lang::Vi { "vi" } else { "en" };
        e[key].as_str().or(e["vi"].as_str()).map(str::to_owned)
    }

    /// Phát hiện mức `high` người duyệt phải xác nhận.
    pub fn high_findings(&self) -> Vec<Finding> {
        self.report()
            .map(|r| {
                r.findings
                    .into_iter()
                    .filter(|f| f.severity == Severity::High)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Nguồn mã để hiện: `https://gitlab.com/a/b @ 0a3b8b7` hoặc `source.zip (12 MB)`.
    pub fn source_label(&self) -> String {
        match (&self.repository, &self.commit) {
            (Some(r), Some(c)) => format!("{r} @ {}", &c[..c.len().min(12)]),
            _ => format!(
                "source.zip ({})",
                human_size(self.size_bytes.unwrap_or_default() as u64)
            ),
        }
    }
}

fn human_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

pub async fn get(db: &Db, id: Uuid) -> sqlx::Result<Option<Proposal>> {
    sqlx::query_as(&format!("{SELECT} WHERE p.id = $1"))
        .bind(id)
        .fetch_optional(db)
        .await
}

/// Đề xuất của một tài khoản (đề xuất của tài khoản khác: `None`).
pub async fn get_for_account(db: &Db, account: Uuid, id: Uuid) -> sqlx::Result<Option<Proposal>> {
    sqlx::query_as(&format!("{SELECT} WHERE p.id = $1 AND p.account_id = $2"))
        .bind(id)
        .bind(account)
        .fetch_optional(db)
        .await
}

pub async fn list_for_account(db: &Db, account: Uuid) -> sqlx::Result<Vec<Proposal>> {
    sqlx::query_as(&format!(
        "{SELECT} WHERE p.account_id = $1 ORDER BY p.created_at DESC"
    ))
    .bind(account)
    .fetch_all(db)
    .await
}

/// Mọi đề xuất, đề xuất chờ lâu nhất trước.
pub async fn list_all(db: &Db) -> sqlx::Result<Vec<Proposal>> {
    sqlx::query_as(&format!("{SELECT} ORDER BY p.created_at"))
        .fetch_all(db)
        .await
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Event {
    pub actor: String,
    pub action: String,
    pub note: Option<String>,
    pub internal: bool,
    pub created_at: OffsetDateTime,
}

/// Lịch sử của đề xuất; `internal = false` bỏ ghi chú nội bộ (trang của người đề xuất).
pub async fn events(db: &Db, id: Uuid, internal: bool) -> sqlx::Result<Vec<Event>> {
    sqlx::query_as(
        "SELECT actor, action, note, internal, created_at FROM integration_proposal_events
         WHERE proposal_id = $1 AND (internal = false OR $2) ORDER BY id",
    )
    .bind(id)
    .bind(internal)
    .fetch_all(db)
    .await
}

async fn event<'e>(
    db: impl sqlx::PgExecutor<'e>,
    id: Uuid,
    actor: &str,
    action: &str,
    note: Option<&str>,
    internal: bool,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO integration_proposal_events (proposal_id, actor, action, note, internal)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(actor)
    .bind(action)
    .bind(note)
    .bind(internal)
    .execute(db)
    .await?;
    Ok(())
}

// ---------- Gửi, gửi lại, rút (người đề xuất) ----------

/// Thông tin app trong biểu mẫu đề xuất.
#[derive(Debug, Clone, Default)]
pub struct Draft {
    pub app_id: String,
    pub name: String,
    pub summary: String,
    pub description: String,
    pub website: String,
    pub license: String,
    pub server_side: bool,
    /// Địa chỉ chuyển hướng OAuth, cách nhau bằng khoảng trắng hoặc dấu phẩy.
    pub redirects: String,
}

/// Nguồn mã gửi kèm.
#[derive(Debug)]
pub enum Source {
    Git {
        repository: String,
        commit: String,
    },
    /// Tệp zip đã nhận vào file tạm (tự xóa khi bỏ giá trị).
    Upload {
        path: crate::storage::TempFile,
        sha256: String,
        size: u64,
    },
    /// Giữ nguồn cũ (chỉ khi gửi lại).
    Keep,
}

struct Valid {
    app_id: String,
    name: String,
    summary: String,
    description: String,
    website: Option<String>,
    license: String,
    redirects: Vec<String>,
}

fn validate(d: &Draft) -> DevResult<Valid> {
    let app_id = d.app_id.trim().to_owned();
    if !feco_manifest::valid_app_id(&app_id) {
        return Err(invalid(
            "Mã app chỉ dùng chữ thường, số, '.', '-', '_' (tối đa 63 ký tự).",
            "The app ID may only use lowercase letters, digits, '.', '-', '_' (63 characters at most).",
        ));
    }
    let name = d.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(invalid(
            "Tên app cần từ 1 đến 80 ký tự.",
            "The app name needs 1 to 80 characters.",
        ));
    }
    let summary = d.summary.trim().to_owned();
    if summary.is_empty() || summary.chars().count() > 200 {
        return Err(invalid(
            "Tóm tắt cần từ 1 đến 200 ký tự.",
            "The summary needs 1 to 200 characters.",
        ));
    }
    let description = d.description.trim().to_owned();
    if description.chars().count() > 5000 {
        return Err(invalid(
            "Mô tả tối đa 5000 ký tự.",
            "The description is limited to 5000 characters.",
        ));
    }
    let website = match d.website.trim() {
        "" => None,
        w if w.len() <= 300 && w.starts_with("https://") && url::Url::parse(w).is_ok() => {
            Some(w.to_owned())
        }
        _ => {
            return Err(invalid(
                "Trang web phải là địa chỉ https:// hợp lệ.",
                "The website must be a valid https:// address.",
            ))
        }
    };
    let license = d.license.trim().to_owned();
    if license.is_empty()
        || license.len() > 100
        || !license
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " .+-()".contains(c))
    {
        return Err(invalid(
            "Giấy phép phải là mã SPDX (ví dụ MIT, Apache-2.0, MIT OR Apache-2.0) hoặc Proprietary.",
            "The licence must be an SPDX expression (for example MIT, Apache-2.0, MIT OR Apache-2.0) or Proprietary.",
        ));
    }
    let redirects = dev::parse_redirects(&d.redirects)?;
    Ok(Valid {
        app_id,
        name,
        summary,
        description,
        website,
        license,
        redirects,
    })
}

/// Repo GitHub hoặc GitLab.com chuẩn hóa: `(origin, repository, commit)`.
pub fn parse_git(repository: &str, commit: &str) -> DevResult<(&'static str, String, String)> {
    let commit = commit.trim().to_ascii_lowercase();
    let (origin, repo) = if let Some((owner, repo)) = feco_manifest::github_repo(repository) {
        ("github", format!("https://github.com/{owner}/{repo}"))
    } else if let Some(project) = feco_codescan::gitlab_project(repository) {
        ("gitlab", format!("https://gitlab.com/{project}"))
    } else {
        return Err(invalid(
            "Chỉ nhận repo công khai trên github.com hoặc gitlab.com, dạng https://github.com/<chủ>/<repo> hoặc https://gitlab.com/<nhóm>/<project>.",
            "Only public repositories on github.com or gitlab.com are accepted, like https://github.com/<owner>/<repo> or https://gitlab.com/<group>/<project>.",
        ));
    };
    if !feco_codescan::archive::valid_commit(&commit) {
        return Err(invalid(
            "Commit phải đủ 40 ký tự hex.",
            "The commit must be the full 40-character hex hash.",
        ));
    }
    Ok((origin, repo, commit))
}

/// Khóa của zip mã nguồn trong nơi lưu tệp riêng tư ([`storage::files_store`]: Blob khi triển khai,
/// đĩa ở máy dev).
fn upload_key(id: Uuid) -> String {
    format!("integrations/{id}/source.zip")
}

/// Xóa zip đã lưu của đề xuất; không xóa được thì chỉ ghi log.
async fn drop_upload(state: &AppState, id: Uuid) {
    let stored = Stored::new(storage::files_store(state), &upload_key(id));
    if let Err(e) = stored.delete().await {
        tracing::warn!(error = %e, proposal = %id, "không xóa được mã nguồn của đề xuất");
    }
}

/// Kiểm tệp zip đã nhận rồi lưu vào nơi lưu tệp riêng tư; trả giá trị cột `storage_path`.
async fn store_zip(state: &AppState, id: Uuid, path: &Path, sha256: &str) -> DevResult<String> {
    let p = path.to_path_buf();
    let checked = tokio::task::spawn_blocking(move || {
        feco_codescan::archive::validate(&p, feco_codescan::MAX_FILES)
    })
    .await
    .map_err(|e| DevError::Upstream(e.to_string()))?;
    if let Err(e) = checked {
        return Err(invalid(
            format!("Mã nguồn phải là tệp zip hợp lệ: {e}"),
            format!("The source code must be a valid zip file: {e}"),
        ));
    }
    storage::save_upload(&storage::files_store(state), &upload_key(id), path, sha256)
        .await
        .map(|stored| stored.raw())
        .map_err(|e| DevError::Upstream(e.to_string()))
}

fn not_found() -> DevError {
    problem(
        StatusCode::NOT_FOUND,
        "not_found",
        "Không tìm thấy đề xuất.",
        "Proposal not found.",
    )
}

fn conflict(vi: impl Into<String>, en: impl Into<String>) -> DevError {
    problem(StatusCode::CONFLICT, "conflict", vi, en)
}

fn taken() -> DevError {
    invalid(
        "Mã app này đã có người dùng.",
        "This app ID is already taken.",
    )
}

fn open_app_conflict(e: sqlx::Error) -> DevError {
    match &e {
        sqlx::Error::Database(d) if d.constraint() == Some("integration_proposals_open_app") => {
            invalid(
                "Mã app này đang nằm trong một đề xuất khác.",
                "This app ID is already in another proposal.",
            )
        }
        _ => DevError::Db(e),
    }
}

/// Gửi đề xuất mới (spec "Ai gửi được đề xuất", "Nguồn mã của đề xuất").
pub async fn submit(
    state: &AppState,
    m: &Membership,
    d: &Draft,
    source: Source,
) -> DevResult<Uuid> {
    submit_inner(state, m, d, &source).await
}

async fn submit_inner(
    state: &AppState,
    m: &Membership,
    d: &Draft,
    source: &Source,
) -> DevResult<Uuid> {
    m.need_agreement()?;
    dev::need_edit(m.role)?;
    let v = validate(d)?;
    let open: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM integration_proposals WHERE account_id = $1
           AND status IN ('submitted', 'in_review', 'changes_requested')",
    )
    .bind(m.account.id)
    .fetch_one(&state.db)
    .await?;
    if open >= MAX_OPEN {
        return Err(invalid(
            format!("Tài khoản đã có {MAX_OPEN} đề xuất đang mở."),
            format!("The account already has {MAX_OPEN} open proposals."),
        ));
    }
    if app_taken(&state.db, &v.app_id).await? {
        return Err(taken());
    }
    let id = Uuid::new_v4();
    let (origin, repository, commit, storage, size, sha) = match source {
        Source::Git { repository, commit } => {
            let (o, r, c) = parse_git(repository, commit)?;
            (o, Some(r), Some(c), None, None, None)
        }
        Source::Upload { path, sha256, size } => {
            let dest = store_zip(state, id, path, sha256).await?;
            (
                "upload",
                None,
                None,
                Some(dest),
                Some(*size as i64),
                Some(sha256.clone()),
            )
        }
        Source::Keep => {
            return Err(invalid(
                "Cần repo kèm commit, hoặc tệp zip mã nguồn.",
                "A repository with a commit, or a source zip, is required.",
            ))
        }
    };
    let inserted = sqlx::query(
        "INSERT INTO integration_proposals (id, account_id, submitted_by, submitter_email, app_id,
             name, summary, description, website, license, server_side, redirect_uris, origin,
             repository, commit, storage_path, size_bytes, sha256)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)",
    )
    .bind(id)
    .bind(m.account.id)
    .bind(m.subject)
    .bind(&m.email)
    .bind(&v.app_id)
    .bind(&v.name)
    .bind(&v.summary)
    .bind(&v.description)
    .bind(&v.website)
    .bind(&v.license)
    .bind(d.server_side)
    .bind(&v.redirects)
    .bind(origin)
    .bind(&repository)
    .bind(&commit)
    .bind(&storage)
    .bind(size)
    .bind(&sha)
    .execute(&state.db)
    .await;
    if let Err(e) = inserted {
        drop_upload(state, id).await;
        return Err(open_app_conflict(e));
    }
    event(&state.db, id, &m.email, "submitted", None, false).await?;
    audit::record(
        &state.db,
        Actor::User(m.subject),
        "integration.submit",
        Some(&id.to_string()),
        None,
        json!({ "app_id": v.app_id, "origin": origin }),
    )
    .await;
    Ok(id)
}

/// Sửa và gửi lại đề xuất (khi được yêu cầu sửa, hoặc quét thất bại): quét lại, xóa xác nhận cũ.
pub async fn resubmit(
    state: &AppState,
    m: &Membership,
    id: Uuid,
    d: &Draft,
    source: Source,
) -> DevResult<()> {
    resubmit_inner(state, m, id, d, &source).await
}

async fn resubmit_inner(
    state: &AppState,
    m: &Membership,
    id: Uuid,
    d: &Draft,
    source: &Source,
) -> DevResult<()> {
    m.need_agreement()?;
    dev::need_edit(m.role)?;
    let p = get_for_account(&state.db, m.account.id, id)
        .await?
        .ok_or_else(not_found)?;
    if !p.can_resubmit() {
        return Err(conflict(
            "Đề xuất này không sửa được lúc này.",
            "This proposal can't be changed right now.",
        ));
    }
    let v = validate(d)?;
    if app_taken(&state.db, &v.app_id).await? {
        return Err(taken());
    }
    let (origin, repository, commit, storage, size, sha) = match source {
        Source::Git { repository, commit } => {
            let (o, r, c) = parse_git(repository, commit)?;
            (o.to_owned(), Some(r), Some(c), None, None, None)
        }
        Source::Upload { path, sha256, size } => {
            let dest = store_zip(state, id, path, sha256).await?;
            (
                "upload".to_owned(),
                None,
                None,
                Some(dest),
                Some(*size as i64),
                Some(sha256.clone()),
            )
        }
        Source::Keep => (
            p.origin.clone(),
            p.repository.clone(),
            p.commit.clone(),
            p.storage_path.clone(),
            p.size_bytes,
            p.sha256.clone(),
        ),
    };
    let updated = sqlx::query(
        "UPDATE integration_proposals SET app_id = $3, name = $4, summary = $5, description = $6,
             website = $7, license = $8, server_side = $9, redirect_uris = $10, origin = $11,
             repository = $12, commit = $13, storage_path = $14, size_bytes = $15, sha256 = $16,
             status = 'submitted', scan_status = 'pending', scan_error = NULL, scan_attempts = 0,
             scan_run = NULL, scan_not_before = NULL, report = NULL, checks = NULL,
             scanned_at = NULL, manual_checks = '[]', acknowledged = '{}', updated_at = now()
         WHERE id = $1 AND account_id = $2 AND status = $17",
    )
    .bind(id)
    .bind(m.account.id)
    .bind(&v.app_id)
    .bind(&v.name)
    .bind(&v.summary)
    .bind(&v.description)
    .bind(&v.website)
    .bind(&v.license)
    .bind(d.server_side)
    .bind(&v.redirects)
    .bind(&origin)
    .bind(&repository)
    .bind(&commit)
    .bind(&storage)
    .bind(size)
    .bind(&sha)
    .bind(&p.status)
    .execute(&state.db)
    .await
    .map_err(open_app_conflict)?;
    if updated.rows_affected() == 0 {
        return Err(conflict(
            "Đề xuất vừa thay đổi, hãy tải lại trang.",
            "The proposal just changed; reload the page.",
        ));
    }
    // Đổi từ zip sang repo: xóa tệp zip cũ.
    if storage.is_none() {
        drop_upload(state, id).await;
    }
    event(&state.db, id, &m.email, "resubmitted", None, false).await?;
    Ok(())
}

/// Người đề xuất rút đề xuất còn mở.
pub async fn withdraw(state: &AppState, m: &Membership, id: Uuid) -> DevResult<()> {
    dev::need_edit(m.role)?;
    let done = sqlx::query(
        "UPDATE integration_proposals SET status = 'withdrawn', updated_at = now()
         WHERE id = $1 AND account_id = $2 AND status IN ('submitted', 'in_review', 'changes_requested')",
    )
    .bind(id)
    .bind(m.account.id)
    .execute(&state.db)
    .await?;
    if done.rows_affected() == 0 {
        return match get_for_account(&state.db, m.account.id, id).await? {
            None => Err(not_found()),
            Some(_) => Err(conflict(
                "Đề xuất đã kết thúc, không rút được.",
                "The proposal is closed and can't be withdrawn.",
            )),
        };
    }
    event(&state.db, id, &m.email, "withdrawn", None, false).await?;
    Ok(())
}

// ---------- Worker quét (design I3) ----------

enum Scanned {
    /// Lỗi tạm thời (mạng, 429, 5xx): thử lại sau.
    Retry(String, String),
    /// Lỗi của người đề xuất (repo riêng tư, commit không có, zip hỏng).
    Failed(String, String),
    Done(Report),
}

async fn fetch_and_scan(state: &AppState, p: &Proposal) -> Scanned {
    let mut fetched: Option<TempFile> = None;
    let mut local: Option<LocalCopy> = None;
    let zip = match (p.origin.as_str(), &p.repository, &p.commit) {
        (origin @ ("github" | "gitlab"), Some(repository), Some(commit)) => {
            let dir = storage::temp_dir(state);
            if let Err(e) = tokio::fs::create_dir_all(&dir).await {
                return Scanned::Retry(e.to_string(), e.to_string());
            }
            let dest = dir.join(format!("integration-{}.zip", Uuid::new_v4()));
            let guard = TempFile::new(dest.clone());
            let http = match reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(600))
                .build()
            {
                Ok(h) => h,
                Err(e) => return Scanned::Retry(e.to_string(), e.to_string()),
            };
            let got = if origin == "github" {
                match feco_manifest::github_repo(repository) {
                    Some((owner, repo)) => {
                        feco_codescan::download_github_zip(
                            &http,
                            state.source_fetch_url.as_str(),
                            &owner,
                            &repo,
                            commit,
                            &dest,
                            MAX_SOURCE_BYTES,
                        )
                        .await
                    }
                    None => Err(FetchError::Io(format!("repo không hợp lệ: {repository}"))),
                }
            } else {
                match feco_codescan::gitlab_project(repository) {
                    Some(project) => {
                        feco_codescan::download_gitlab_zip(
                            &http,
                            state.gitlab_url.as_str(),
                            &project,
                            commit,
                            &dest,
                            MAX_SOURCE_BYTES,
                        )
                        .await
                    }
                    None => Err(FetchError::Io(format!("repo không hợp lệ: {repository}"))),
                }
            };
            if let Err(e) = got {
                return match e {
                    FetchError::Status(code) => Scanned::Failed(
                        format!("Không tải được mã nguồn từ {repository} tại commit {commit} (HTTP {code}): repo phải công khai và commit phải tồn tại."),
                        format!("Could not download the source from {repository} at commit {commit} (HTTP {code}): the repository must be public and the commit must exist."),
                    ),
                    FetchError::TooLarge(_) => Scanned::Failed(
                        "Mã nguồn lớn hơn 200 MB.".to_owned(),
                        "The source code is larger than 200 MB.".to_owned(),
                    ),
                    FetchError::Blocked(e) => Scanned::Failed(
                        format!("Địa chỉ mã nguồn bị chặn: {e}"),
                        format!("The source address is blocked: {e}"),
                    ),
                    FetchError::Network(e) | FetchError::Io(e) => Scanned::Retry(
                        format!("Chưa tải được mã nguồn ({e}); sẽ thử lại."),
                        format!("The source could not be downloaded yet ({e}); will retry."),
                    ),
                };
            }
            fetched = Some(guard);
            dest
        }
        _ => match &p.storage_path {
            Some(raw) => {
                let stored = Stored::new(storage::files_store(state), raw);
                match stored.local(&storage::temp_dir(state)).await {
                    Ok(copy) => local.insert(copy).path().to_path_buf(),
                    Err(e) => {
                        return Scanned::Retry(
                            format!("Không đọc được mã nguồn đã lưu ({e}); sẽ thử lại."),
                            format!("The stored source could not be read ({e}); will retry."),
                        )
                    }
                }
            }
            None => {
                return Scanned::Failed(
                    "Đề xuất không có nguồn mã.".to_owned(),
                    "The proposal has no source code.".to_owned(),
                )
            }
        },
    };
    let opts = ScanOptions {
        osv: state.osv_url.as_ref().map(|u| OsvClient::new(u.as_str())),
        ..ScanOptions::default()
    };
    let scanned = feco_codescan::scan(&zip, &opts).await;
    drop(fetched);
    drop(local);
    match scanned {
        Ok(report) => Scanned::Done(report),
        Err(e) => Scanned::Failed(
            format!("Tệp mã nguồn không quét được: {e}"),
            format!("The source code could not be scanned: {e}"),
        ),
    }
}

/// Quét các đề xuất đang chờ; trả số đề xuất đã xử lý. Kết quả của một lượt quét chỉ được ghi
/// khi đề xuất chưa được gửi lại trong lúc quét (`scan_run`).
pub async fn process_due(state: &AppState) -> sqlx::Result<usize> {
    let mut done = 0;
    loop {
        let run = Uuid::new_v4();
        let claimed: Option<(Uuid, i32)> = sqlx::query_as(
            "UPDATE integration_proposals SET scan_status = 'running', scan_run = $1,
                 scan_attempts = scan_attempts + 1, updated_at = now()
             WHERE id = (SELECT id FROM integration_proposals
                         WHERE status = 'submitted'
                           AND ((scan_status = 'pending'
                                 AND (scan_not_before IS NULL OR scan_not_before <= now()))
                             OR (scan_status = 'running' AND updated_at < now() - interval '30 minutes'))
                         ORDER BY updated_at FOR UPDATE SKIP LOCKED LIMIT 1)
             RETURNING id, scan_attempts",
        )
        .bind(run)
        .fetch_optional(&state.db)
        .await?;
        let Some((id, attempts)) = claimed else {
            return Ok(done);
        };
        done += 1;
        let Some(p) = get(&state.db, id).await? else {
            continue;
        };
        match fetch_and_scan(state, &p).await {
            Scanned::Done(report) => {
                let ctx = context(&state.db, Some(id), p.account_id, &p.app_id, &p.name).await?;
                let result = checks(&report, &p.license, &p.name, &ctx);
                let saved = sqlx::query(
                    "UPDATE integration_proposals SET scan_status = 'scanned', status = 'in_review',
                         report = $3, checks = $4, scan_error = NULL, scanned_at = now(),
                         updated_at = now()
                     WHERE id = $1 AND scan_run = $2 AND scan_status = 'running'",
                )
                .bind(id)
                .bind(run)
                .bind(serde_json::to_value(&report).unwrap_or(Value::Null))
                .bind(serde_json::to_value(&result).unwrap_or(Value::Null))
                .execute(&state.db)
                .await?;
                if saved.rows_affected() == 1 {
                    let blocks = result.iter().filter(|c| c.level == Level::Block).count();
                    let reviews = result.iter().filter(|c| c.level == Level::Review).count();
                    let note = format!("block={blocks} review={reviews}");
                    event(&state.db, id, "system", "scanned", Some(&note), false).await?;
                }
            }
            Scanned::Retry(vi, en) if attempts < MAX_ATTEMPTS => {
                sqlx::query(
                    "UPDATE integration_proposals SET scan_status = 'pending', scan_error = $3,
                         scan_not_before = now() + make_interval(mins => $4), updated_at = now()
                     WHERE id = $1 AND scan_run = $2 AND scan_status = 'running'",
                )
                .bind(id)
                .bind(run)
                .bind(json!({ "vi": vi, "en": en }))
                .bind(RETRY_MINUTES)
                .execute(&state.db)
                .await?;
                tracing::warn!(proposal = %id, attempts, "quét đề xuất tích hợp: thử lại sau");
            }
            Scanned::Retry(vi, en) | Scanned::Failed(vi, en) => {
                let saved = sqlx::query(
                    "UPDATE integration_proposals SET scan_status = 'failed', scan_error = $3,
                         updated_at = now()
                     WHERE id = $1 AND scan_run = $2 AND scan_status = 'running'",
                )
                .bind(id)
                .bind(run)
                .bind(json!({ "vi": vi, "en": en }))
                .execute(&state.db)
                .await?;
                if saved.rows_affected() == 1 {
                    event(&state.db, id, "system", "scan_failed", Some(&vi), false).await?;
                    tell(
                        state,
                        &p,
                        Note::vi(
                            format!("Không quét được đề xuất tích hợp {}", p.name),
                            format!("{vi}\nHãy sửa nguồn mã và gửi lại đề xuất."),
                            link(id),
                        )
                        .en(
                            format!("Integration proposal {} could not be scanned", p.name),
                            format!("{en}\nFix the source and send the proposal again."),
                        ),
                    )
                    .await;
                }
            }
        }
    }
}

// ---------- Quyết định của người duyệt (design I5) ----------

fn link(id: Uuid) -> String {
    format!("/developer/integrations/{id}")
}

async fn tell(state: &AppState, p: &Proposal, note: Note) {
    notifications::notify(
        state,
        p.submitted_by,
        Some(&p.submitter_email),
        Category::Developer,
        &note,
    )
    .await;
}

/// Người duyệt là thành viên của tài khoản đề xuất thì không quyết định được (design I6).
pub async fn is_member(db: &Db, subject: Uuid, account: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM developer_members
                        WHERE subject = $1 AND account_id = $2 AND status = 'active')",
    )
    .bind(subject)
    .bind(account)
    .fetch_one(db)
    .await
}

async fn decidable(state: &AppState, a: &Admin, id: Uuid) -> DevResult<Proposal> {
    let p = get(&state.db, id).await?.ok_or_else(not_found)?;
    if is_member(&state.db, a.subject, p.account_id).await? {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "conflict_of_interest",
            "Bạn là thành viên của tài khoản đề xuất nên không quyết định được đề xuất này.",
            "You are a member of the proposing account, so you can't decide this proposal.",
        ));
    }
    Ok(p)
}

fn need_note(note: &str) -> DevResult<String> {
    let note = note.trim();
    if note.is_empty() || note.chars().count() > 2000 {
        return Err(invalid(
            "Cần ghi chú (tối đa 2000 ký tự).",
            "A note is required (2000 characters at most).",
        ));
    }
    Ok(note.to_owned())
}

/// Quét lại đề xuất đã gửi hoặc đang duyệt.
pub async fn rescan(state: &AppState, a: &Admin, id: Uuid) -> DevResult<()> {
    let done = sqlx::query(
        "UPDATE integration_proposals SET status = 'submitted', scan_status = 'pending',
             scan_attempts = 0, scan_run = NULL, scan_not_before = NULL, scan_error = NULL,
             updated_at = now()
         WHERE id = $1 AND status IN ('submitted', 'in_review')",
    )
    .bind(id)
    .execute(&state.db)
    .await?;
    if done.rows_affected() == 0 {
        get(&state.db, id).await?.ok_or_else(not_found)?;
        return Err(conflict(
            "Chỉ quét lại được đề xuất đã gửi hoặc đang duyệt.",
            "Only submitted or in-review proposals can be rescanned.",
        ));
    }
    event(&state.db, id, &a.email, "rescan", None, false).await?;
    Ok(())
}

/// Ghi chú nội bộ của người duyệt (không hiện cho người đề xuất).
pub async fn add_note(state: &AppState, a: &Admin, id: Uuid, note: &str) -> DevResult<()> {
    let note = need_note(note)?;
    get(&state.db, id).await?.ok_or_else(not_found)?;
    event(&state.db, id, &a.email, "note", Some(&note), true).await?;
    Ok(())
}

pub async fn request_changes(state: &AppState, a: &Admin, id: Uuid, note: &str) -> DevResult<()> {
    let note = need_note(note)?;
    let p = decidable(state, a, id).await?;
    let done = sqlx::query(
        "UPDATE integration_proposals SET status = 'changes_requested', decision_note = $2,
             decided_by = $3, decided_at = now(), updated_at = now()
         WHERE id = $1 AND status IN ('submitted', 'in_review')",
    )
    .bind(id)
    .bind(&note)
    .bind(&a.email)
    .execute(&state.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(conflict(
            "Chỉ yêu cầu sửa được đề xuất đã gửi hoặc đang duyệt.",
            "Changes can only be requested for submitted or in-review proposals.",
        ));
    }
    event(
        &state.db,
        id,
        &a.email,
        "changes_requested",
        Some(&note),
        false,
    )
    .await?;
    audit::record(
        &state.db,
        Actor::Admin(a.email.clone()),
        "integration.request_changes",
        Some(&id.to_string()),
        None,
        json!({ "app_id": p.app_id }),
    )
    .await;
    tell(
        state,
        &p,
        Note::vi(
            format!("Đề xuất tích hợp {} cần sửa", p.name),
            format!("Người duyệt ghi: {note}"),
            link(id),
        )
        .en(
            format!("Integration proposal {} needs changes", p.name),
            format!("The reviewer wrote: {note}"),
        ),
    )
    .await;
    Ok(())
}

pub async fn reject(state: &AppState, a: &Admin, id: Uuid, reason: &str) -> DevResult<()> {
    let reason = need_note(reason)?;
    let p = decidable(state, a, id).await?;
    let done = sqlx::query(
        "UPDATE integration_proposals SET status = 'rejected', decision_note = $2,
             decided_by = $3, decided_at = now(), updated_at = now()
         WHERE id = $1 AND status IN ('submitted', 'in_review', 'changes_requested')",
    )
    .bind(id)
    .bind(&reason)
    .bind(&a.email)
    .execute(&state.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(conflict(
            "Đề xuất đã kết thúc.",
            "The proposal is already closed.",
        ));
    }
    event(&state.db, id, &a.email, "rejected", Some(&reason), false).await?;
    audit::record(
        &state.db,
        Actor::Admin(a.email.clone()),
        "integration.reject",
        Some(&id.to_string()),
        None,
        json!({ "app_id": p.app_id }),
    )
    .await;
    tell(
        state,
        &p,
        Note::vi(
            format!("Đề xuất tích hợp {} bị từ chối", p.name),
            format!("Lý do: {reason}"),
            link(id),
        )
        .en(
            format!("Integration proposal {} was rejected", p.name),
            format!("Reason: {reason}"),
        ),
    )
    .await;
    Ok(())
}

/// Thông tin người duyệt gửi kèm khi duyệt.
#[derive(Debug, Clone, Default)]
pub struct Approval {
    /// Mục kiểm tra tay đã đánh dấu (xem [`MANUAL_CHECKS`]).
    pub manual: Vec<String>,
    /// Lý do xác nhận theo [`finding_key`].
    pub acks: BTreeMap<String, String>,
    pub note: String,
}

/// Duyệt: kiểm điều kiện (spec "Điều kiện duyệt"), tạo app và OAuth client cho tài khoản người
/// đề xuất, rồi đánh dấu đã duyệt. Trả mã app đã tạo.
pub async fn approve(state: &AppState, a: &Admin, id: Uuid, ap: &Approval) -> DevResult<String> {
    decidable(state, a, id).await?;
    let mut tx = state.db.begin().await?;
    let locked: Option<(String, String)> = sqlx::query_as(
        "SELECT status, scan_status FROM integration_proposals WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((status, scan_status)) = locked else {
        return Err(not_found());
    };
    if status != "in_review" || scan_status != "scanned" {
        return Err(conflict(
            "Chỉ duyệt được đề xuất đã quét xong và đang duyệt.",
            "Only scanned proposals that are in review can be approved.",
        ));
    }
    let p = get(&state.db, id).await?.ok_or_else(not_found)?;
    let report = p.report().ok_or_else(|| {
        conflict(
            "Đề xuất chưa có báo cáo quét.",
            "The proposal has no scan report.",
        )
    })?;
    // Mã app và tên được kiểm lại: có thể đã có người lấy trong lúc chờ.
    let ctx = context(&state.db, Some(id), p.account_id, &p.app_id, &p.name).await?;
    let result = checks(&report, &p.license, &p.name, &ctx);
    let blocks: Vec<&str> = result
        .iter()
        .filter(|c| c.level == Level::Block)
        .map(|c| c.code.as_str())
        .collect();
    if !blocks.is_empty() {
        let list = blocks.join(", ");
        return Err(invalid(
            format!("Còn vi phạm chặn: {list}"),
            format!("Blocking violations remain: {list}"),
        ));
    }
    let mut acknowledged = BTreeMap::new();
    let mut missing = 0;
    for f in p.high_findings() {
        let key = finding_key(&f);
        match ap.acks.get(&key).map(|r| r.trim()) {
            Some(r) if !r.is_empty() => {
                acknowledged.insert(key, r.chars().take(500).collect::<String>());
            }
            _ => missing += 1,
        }
    }
    if missing > 0 {
        return Err(invalid(
            format!("Cần xác nhận kèm lý do cho {missing} phát hiện mức high."),
            format!("{missing} high finding(s) need an acknowledgement with a reason."),
        ));
    }
    if !MANUAL_CHECKS
        .iter()
        .all(|c| ap.manual.iter().any(|m| m == c))
    {
        return Err(invalid(
            "Cần đánh dấu đủ bốn mục kiểm tra tay.",
            "All four manual checks must be ticked.",
        ));
    }
    let account = dev::account_by_id(&state.db, p.account_id)
        .await?
        .ok_or_else(not_found)?;
    if account.suspended {
        return Err(conflict(
            "Tài khoản nhà phát triển đang bị tạm khóa.",
            "The developer account is suspended.",
        ));
    }
    // Không tạo được OAuth client hay app thì giao dịch bị hủy, đề xuất giữ nguyên.
    let created = dev::create_app_for(
        state,
        &account,
        &p.app_id,
        &p.name,
        p.server_side,
        &p.redirect_uris,
    )
    .await?;
    let note = ap.note.trim();
    sqlx::query(
        "UPDATE integration_proposals SET status = 'approved', created_app_id = $2,
             manual_checks = $3, acknowledged = $4, checks = $5, decision_note = NULLIF($6, ''),
             decided_by = $7, decided_at = now(), updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(&created.app.app_id)
    .bind(json!(MANUAL_CHECKS))
    .bind(serde_json::to_value(&acknowledged).unwrap_or(Value::Null))
    .bind(serde_json::to_value(&result).unwrap_or(Value::Null))
    .bind(note)
    .bind(&a.email)
    .execute(&mut *tx)
    .await?;
    event(
        &mut *tx,
        id,
        &a.email,
        "approved",
        (!note.is_empty()).then_some(note),
        false,
    )
    .await?;
    tx.commit().await?;
    audit::record(
        &state.db,
        Actor::Admin(a.email.clone()),
        "integration.approve",
        Some(&id.to_string()),
        None,
        json!({ "app_id": created.app.app_id, "account": p.account_id }),
    )
    .await;
    tell(
        state,
        &p,
        Note::vi(
            "Đề xuất tích hợp đã được duyệt",
            format!(
                "App {} ({}) đã được tạo trong Developer Portal. Hãy nộp gói phiên bản đầu tiên để duyệt và phát hành.",
                p.name, created.app.app_id
            ),
            format!("/developer/apps/{}", created.app.app_id),
        )
        .en(
            "Integration proposal approved",
            format!(
                "The app {} ({}) was created in the Developer Portal. Submit the first version package for review and release.",
                p.name, created.app.app_id
            ),
        ),
    )
    .await;
    Ok(created.app.app_id)
}

#[cfg(test)]
mod tests {
    use feco_codescan::DetectedLicense;

    use super::*;

    fn finding(rule: &str, kind: Kind, severity: Severity) -> Finding {
        Finding {
            rule: rule.into(),
            category: kind,
            severity,
            path: "src/config.ts".into(),
            line: 3,
            message: String::new(),
            excerpt: Some("ghp_…".into()),
        }
    }

    fn report(findings: Vec<Finding>, licenses: &[(&str, &str)]) -> Report {
        Report {
            findings,
            licenses: licenses
                .iter()
                .map(|(spdx, path)| DetectedLicense {
                    path: (*path).into(),
                    spdx: (*spdx).into(),
                })
                .collect(),
            osv: OsvStatus::Checked,
            ..Report::default()
        }
    }

    fn level(checks: &[Check], code: &str) -> Level {
        checks.iter().find(|c| c.code == code).unwrap().level
    }

    #[test]
    fn findings_by_severity() {
        let ctx = Context::default();
        let clean = report(vec![], &[("MIT", "LICENSE")]);
        let c = checks(&clean, "MIT", "Notes", &ctx);
        assert!(c.iter().all(|c| c.level == Level::Ok), "{c:?}");

        let leaked = report(
            vec![finding(
                "secret.github_token",
                Kind::Secret,
                Severity::Critical,
            )],
            &[("MIT", "LICENSE")],
        );
        let c = checks(&leaked, "MIT", "Notes", &ctx);
        assert_eq!(level(&c, "secrets"), Level::Block);
        let text = &c.iter().find(|c| c.code == "secrets").unwrap().vi;
        assert!(
            text.contains("secret.github_token (src/config.ts:3)"),
            "{text}"
        );
        assert!(!text.contains("ghp_"), "không chép bí mật: {text}");

        let vuln = report(
            vec![finding("vuln.osv", Kind::Vulnerability, Severity::High)],
            &[("MIT", "LICENSE")],
        );
        assert_eq!(
            level(&checks(&vuln, "MIT", "Notes", &ctx), "vulnerabilities"),
            Level::Review
        );

        let miner = report(
            vec![finding(
                "suspicious.miner",
                Kind::Suspicious,
                Severity::Critical,
            )],
            &[("MIT", "LICENSE")],
        );
        assert_eq!(
            level(&checks(&miner, "MIT", "Notes", &ctx), "suspicious"),
            Level::Block
        );

        let mut no_osv = report(vec![], &[("MIT", "LICENSE")]);
        no_osv.osv = OsvStatus::Failed("timeout".into());
        assert_eq!(
            level(&checks(&no_osv, "MIT", "Notes", &ctx), "vulnerabilities"),
            Level::Review
        );
    }

    #[test]
    fn licenses() {
        let lic = |declared: &str, found: &[(&str, &str)]| {
            level(
                &checks(
                    &report(vec![], found),
                    declared,
                    "Notes",
                    &Context::default(),
                ),
                "license",
            )
        };
        assert_eq!(lic("MIT", &[("MIT", "LICENSE")]), Level::Ok);
        assert_eq!(
            lic("MIT OR Apache-2.0", &[("Apache-2.0", "LICENSE-APACHE")]),
            Level::Ok
        );
        assert_eq!(
            lic(
                "Apache-2.0 WITH LLVM-exception",
                &[("Apache-2.0", "LICENSE")]
            ),
            Level::Ok
        );
        assert_eq!(lic("Proprietary", &[]), Level::Ok);
        // Copyleft: chặn, kể cả khi chỉ có trong mã nguồn.
        assert_eq!(lic("MIT", &[("GPL-3.0", "COPYING")]), Level::Block);
        assert_eq!(
            lic("AGPL-3.0-only", &[("AGPL-3.0", "LICENSE")]),
            Level::Block
        );
        assert_eq!(
            lic("Proprietary", &[("LGPL-2.1", "COPYING.LESSER")]),
            Level::Block
        );
        // Hai giấy phép để chọn: dùng được theo MIT.
        assert_eq!(lic("MIT OR GPL-3.0", &[("MIT", "LICENSE")]), Level::Ok);
        // Cần xem.
        assert_eq!(lic("MIT", &[]), Level::Review);
        assert_eq!(lic("MIT", &[("Apache-2.0", "LICENSE")]), Level::Review);
        assert_eq!(lic("WTFPL", &[("WTFPL", "LICENSE")]), Level::Review);
        assert_eq!(lic("Proprietary", &[("MIT", "LICENSE")]), Level::Review);
        let c = checks(
            &report(vec![], &[("GPL-3.0", "COPYING")]),
            "MIT",
            "Notes",
            &Context::default(),
        );
        let text = &c.iter().find(|c| c.code == "license").unwrap().vi;
        assert!(text.contains("GPL-3.0 (COPYING)"), "{text}");
    }

    #[test]
    fn brand_names() {
        for bad in [
            "V-Store Pro",
            "V Eco Notes",
            "VEco",
            "v-eco",
            "VLauncherX",
            "V-Coin Wallet",
            "V-EcoSystem tools",
            "Ví V-Coin",
        ] {
            assert!(uses_brand(bad), "{bad}");
        }
        for ok in ["Notes", "Revecon", "Vstoria", "Eco Notes", "Covecoin"] {
            assert!(!uses_brand(ok), "{ok}");
        }
        let ctx = Context {
            same_names: vec!["Ghi Chú".into()],
            ..Context::default()
        };
        let clean = report(vec![], &[("MIT", "LICENSE")]);
        assert_eq!(
            level(&checks(&clean, "MIT", "ghi chu", &ctx), "name"),
            Level::Review
        );
        assert_eq!(
            level(
                &checks(&clean, "MIT", "V-Store Pro", &Context::default()),
                "name"
            ),
            Level::Block
        );
        assert!(same_name("Ghi Chú", "ghi-chu"));
        assert!(!same_name("Ghi Chú", "Ghi Chú Pro"));
    }

    #[test]
    fn app_id_problem_blocks() {
        let ctx = Context {
            app_id_problem: Some(("đã có".into(), "taken".into())),
            ..Context::default()
        };
        let clean = report(vec![], &[("MIT", "LICENSE")]);
        assert_eq!(
            level(&checks(&clean, "MIT", "Notes", &ctx), "app_id"),
            Level::Block
        );
    }

    #[test]
    fn git_sources() {
        let commit = "0A3B8B708CF435F730A77453B8203FBFF280D198";
        let (o, r, c) = parse_git("https://github.com/acme/notes.git", commit).unwrap();
        assert_eq!((o, r.as_str()), ("github", "https://github.com/acme/notes"));
        assert_eq!(c, commit.to_ascii_lowercase());
        let (o, r, _) = parse_git("https://gitlab.com/acme/tools/notes/", commit).unwrap();
        assert_eq!(
            (o, r.as_str()),
            ("gitlab", "https://gitlab.com/acme/tools/notes")
        );
        assert!(parse_git("https://bitbucket.org/acme/notes", commit).is_err());
        assert!(parse_git("https://github.com/acme/notes", "main").is_err());
    }
}
