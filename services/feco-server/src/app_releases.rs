//! Phát hành app con từ bảng quản trị (thay đổi admin-app-releases).
//!
//! - Quản trị thêm app vào Cửa hàng ([`add_app`]): app hiện là "sắp ra mắt" tới khi có bản đầu.
//! - Mỗi giờ máy chủ tìm bản mới ([`poll_due`]): từ GitHub Releases của app, hoặc, khi có
//!   `FECO_APP_RELEASES_FROM` (máy prod), từ Cửa hàng dev qua metadata TUF đã ký. Bản mới được tải,
//!   kiểm và chép vào nơi lưu gói (container Blob `downloads`), chưa phát hành.
//! - Quản trị chọn phiên bản ([`publish`]): mỗi nền tảng là một yêu cầu trong hàng đợi ký
//!   ([`crate::tuf_queue`]), như `veco-catalog tuf-enqueue publish --launch`.
//!
//! Quy tắc đặt tên: tag `v<phiên bản>`, tệp `<app>-<phiên bản>-<nền tảng>.zip` chứa chính app
//! (không phải bộ cài). Các app có trước quy tắc còn được nhận tên cũ ([`LEGACY`]).

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
};

use axum::http::StatusCode;
use semver::Version;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use uuid::Uuid;

use crate::{
    audit::{self, Actor},
    catalog,
    developer::{self as dev, problem, DevError, DevResult},
    repo_link::{self, Asset, Provider, Release, RepoClient, RepoError, RepoRef},
    scan, source_scan,
    storage::{self, TempFile},
    tuf_queue, upcoming, AppState,
};

/// Nền tảng của Cửa hàng, theo thứ tự hiện trên trang.
pub const PLATFORMS: [&str; 3] = ["windows-x64", "macos-arm64", "linux-x64"];
/// Số phiên bản mới nhất được chép về cho mỗi app.
pub const MAX_VERSIONS: usize = 5;
/// VietLauncher phát hành bằng đường riêng (`deploy/publish-launcher.sh`).
const LAUNCHER_APP: &str = "feco-launcher";
const MAX_NOTES: usize = 1200;
const MAX_ENTRIES: usize = 50;
/// Số phát hiện quét mã nguồn hiện trên trang.
const MAX_FINDINGS: usize = 8;

// ---------------------------------------------------------------------------------------------
// Quy tắc đặt tên
// ---------------------------------------------------------------------------------------------

/// Tên cũ của app có trước quy tắc: (app, tiền tố tag, (nền tảng, mẫu tên tệp)). Tiền tố tag không
/// kết thúc bằng `v` thì phiên bản lấy từ tên tệp. Tag có đuôi `-macos` (VietMail phát hành gói Mac
/// ở release riêng) được gộp vào phiên bản cùng số. Bỏ dòng của app khi nhóm app đã phát hành theo quy tắc.
type Legacy = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);
const LEGACY: &[Legacy] = &[
    (
        "vietcalendar",
        "v",
        &[
            ("windows-x64", "VietCalendar-windows-x64-feco.zip"),
            ("macos-arm64", "VietCalendar-macos-arm64-feco.zip"),
            ("linux-x64", "VietCalendar-linux-x64-feco.zip"),
        ],
    ),
    (
        "vietcell",
        "handoff-",
        &[
            ("windows-x64", "VietCell-v{version}-Windows-x64.zip"),
            (
                "windows-x64",
                "VietCell-v{version}-Windows-x64-worktree.zip",
            ),
        ],
    ),
    (
        "vietmail",
        "v",
        &[
            ("windows-x64", "VietMail-v{version}-windows-x64.zip"),
            ("macos-arm64", "VietMail-v{version}-macos-universal.zip"),
        ],
    ),
    ("vietnotion", "VietNotion-v", &[]),
    (
        "vietpdf",
        "v",
        &[
            ("windows-x64", "VietPDF-v{version}-windows-x64.zip"),
            ("macos-arm64", "vietpdf-{version}-macos-aarch64.zip"),
            ("linux-x64", "VietPDF-v{version}-linux-x64.zip"),
        ],
    ),
    (
        "vietslide",
        "v",
        &[("windows-x64", "VietSlide-v{version}-win64.zip")],
    ),
    (
        "vietword",
        "v",
        &[
            ("windows-x64", "VietWord-v{version}-windows-x64.zip"),
            ("macos-arm64", "VietWord-v{version}-macos-arm64.zip"),
        ],
    ),
];

/// Phiên bản có đủ ba số; `0.3-beta` thành `0.3.0-beta` (chỉ cho tên cũ). Không nhận phần `+build`:
/// nó không phân biệt được hai phiên bản khi so sánh.
fn parse_version(raw: &str, pad: bool) -> Option<Version> {
    let version = Version::parse(raw).ok().or_else(|| {
        let (core, pre) = match raw.split_once('-') {
            Some((c, p)) => (c, format!("-{p}")),
            None => (raw, String::new()),
        };
        (pad && core.split('.').count() == 2)
            .then(|| Version::parse(&format!("{core}.0{pre}")).ok())
            .flatten()
    })?;
    version.build.is_empty().then_some(version)
}

/// Phần khớp `{version}` của `name` theo `pattern`; `Some("")` khi mẫu không có `{version}`.
fn match_pattern<'a>(pattern: &str, name: &'a str) -> Option<&'a str> {
    match pattern.split_once("{version}") {
        None => (pattern == name).then_some(""),
        Some((head, tail)) => name
            .strip_prefix(head)?
            .strip_suffix(tail)
            .filter(|v| !v.is_empty()),
    }
}

/// Một tệp của bản tìm thấy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundFile {
    pub platform: &'static str,
    pub name: String,
    pub url: String,
    pub sha256: Option<String>,
    pub size: i64,
    /// Tệp chạy, khi nguồn đã biết (Cửa hàng dev).
    pub entry: Option<String>,
}

/// Một phiên bản tìm thấy ở nguồn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub version: Version,
    pub tag: String,
    pub notes: String,
    pub published_at: Option<OffsetDateTime>,
    pub files: Vec<FoundFile>,
    pub odd_files: Vec<String>,
}

/// Tệp có vẻ là gói cho người dùng (để nhắc khi tên không theo quy tắc).
fn looks_like_package(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [".zip", ".msi", ".exe", ".dmg", ".pkg", ".deb", ".appimage"]
        .iter()
        .any(|ext| n.ends_with(ext))
}

/// Đọc danh sách release của GitHub theo quy tắc đặt tên. Trả các phiên bản và tag mới nhất không
/// đọc được phiên bản (nếu nó mới hơn mọi bản đọc được).
pub fn read_releases(app: &str, releases: &Value) -> (Vec<Found>, Option<String>) {
    let legacy = LEGACY.iter().find(|l| l.0 == app);
    let mut out: Vec<Found> = Vec::new();
    let mut odd_tag = None;
    for r in releases.as_array().into_iter().flatten() {
        if r["draft"].as_bool() == Some(true) {
            continue;
        }
        let tag = r["tag_name"].as_str().unwrap_or_default();
        let raw_tag = tag.strip_prefix('v').or_else(|| {
            legacy
                .filter(|l| l.1.ends_with('v'))
                .and_then(|l| tag.strip_prefix(l.1))
        });
        let mut version = raw_tag.and_then(|raw| match legacy {
            Some(_) => parse_version(raw.strip_suffix("-macos").unwrap_or(raw), true),
            None => parse_version(raw, false),
        });
        let mut files: Vec<FoundFile> = Vec::new();
        let mut odd_files = Vec::new();
        for a in r["assets"].as_array().into_iter().flatten() {
            let (Some(name), Some(url)) = (a["name"].as_str(), a["url"].as_str()) else {
                continue;
            };
            let by_rule = version.as_ref().and_then(|v| {
                PLATFORMS
                    .into_iter()
                    .find(|p| name == dev::target_name(app, &v.to_string(), p))
            });
            let platform = by_rule.or_else(|| {
                let (_, prefix, patterns) = legacy?;
                patterns.iter().find_map(|(platform, pattern)| {
                    let raw = match_pattern(pattern, name)?;
                    if !prefix.ends_with('v') && tag.starts_with(prefix) {
                        // Phiên bản chỉ có trong tên tệp.
                        version = parse_version(raw, true);
                        version.as_ref()?;
                    } else if version.is_none()
                        || !raw.is_empty() && parse_version(raw, true) != version
                    {
                        return None;
                    }
                    Some(*platform)
                })
            });
            match platform {
                // Tên theo quy tắc thắng tên cũ khi release có cả hai.
                Some(p) if by_rule.is_some() || !files.iter().any(|f| f.platform == p) => {
                    files.retain(|f| f.platform != p);
                    files.push(FoundFile {
                        platform: p,
                        name: name.to_owned(),
                        url: url.to_owned(),
                        sha256: a["digest"]
                            .as_str()
                            .and_then(|d| d.strip_prefix("sha256:"))
                            .map(str::to_ascii_lowercase),
                        size: a["size"].as_i64().unwrap_or(0),
                        entry: None,
                    });
                }
                Some(_) => {}
                None if looks_like_package(name) => odd_files.push(name.to_owned()),
                None => {}
            }
        }
        let Some(version) = version else {
            // GitHub trả bản mới nhất trước.
            if out.is_empty() && odd_tag.is_none() {
                odd_tag = Some(tag.to_owned());
            }
            continue;
        };
        // Cùng phiên bản ở hai release: gộp nền tảng còn thiếu.
        if let Some(same) = out.iter_mut().find(|f| f.version == version) {
            files.retain(|x| !same.files.iter().any(|y| y.platform == x.platform));
            same.files.append(&mut files);
            same.odd_files.append(&mut odd_files);
            continue;
        }
        out.push(Found {
            version,
            tag: tag.to_owned(),
            notes: clean_notes(r["body"].as_str().unwrap_or_default()),
            published_at: r["published_at"]
                .as_str()
                .and_then(|t| OffsetDateTime::parse(t, &Rfc3339).ok()),
            files,
            odd_files,
        });
    }
    out.sort_by(|a, b| b.version.cmp(&a.version));
    (out, odd_tag)
}

/// Ghi chú phát hành dạng chữ thường: bỏ ký hiệu Markdown, tối đa [`MAX_NOTES`] ký tự.
pub fn clean_notes(body: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut fence = false;
    for line in body.lines() {
        let line = line.trim();
        if line.starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence || line.starts_with("<!--") || line.starts_with('|') {
            continue;
        }
        let bullet = line.starts_with("- ") || line.starts_with("* ");
        let text = line
            .trim_start_matches('#')
            .trim_start_matches("- ")
            .trim_start_matches("* ")
            .replace("**", "")
            .replace('`', "");
        // `[chữ](địa chỉ)` thành `chữ`.
        let mut plain = String::new();
        let mut rest = text.trim();
        while let Some(open) = rest.find('[') {
            let Some(mid) = rest[open..].find("](").map(|i| open + i) else {
                break;
            };
            let Some(end) = rest[mid..].find(')').map(|i| mid + i) else {
                break;
            };
            plain.push_str(&rest[..open]);
            plain.push_str(&rest[open + 1..mid]);
            rest = &rest[end + 1..];
        }
        plain.push_str(rest);
        if plain.is_empty() {
            continue;
        }
        lines.push(if bullet {
            format!("• {plain}")
        } else {
            plain
        });
    }
    let text = lines.join("\n");
    if text.chars().count() <= MAX_NOTES {
        return text;
    }
    let cut: String = text.chars().take(MAX_NOTES).collect();
    let end = cut.rfind(char::is_whitespace).unwrap_or(cut.len());
    format!("{}…", cut[..end].trim_end())
}

/// Trạng thái một phiên bản trong danh mục: (phiên bản, nền tảng, trạng thái).
type Released = (String, String, String);

/// Bản cần chép về: mới hơn bản đang phát hành, hoặc chính bản đó khi còn nền tảng chưa phát hành;
/// bỏ phiên bản đã thu hồi hay rút. Mới nhất trước, tối đa [`MAX_VERSIONS`].
pub fn wanted(found: Vec<Found>, released: &[Released]) -> Vec<Found> {
    let current = current_version(released);
    let mut out: Vec<Found> = found
        .into_iter()
        .filter_map(|mut f| {
            let v = f.version.to_string();
            if released.iter().any(|r| r.0 == v && r.2 != "released") {
                return None;
            }
            match &current {
                Some(c) if f.version < *c => return None,
                Some(c) if f.version == *c => {
                    f.files
                        .retain(|x| !released.iter().any(|r| r.0 == v && r.1 == x.platform));
                    if f.files.is_empty() {
                        return None;
                    }
                }
                _ => {}
            }
            Some(f)
        })
        .collect();
    out.truncate(MAX_VERSIONS);
    out
}

/// Phiên bản lớn nhất đang phát hành.
pub fn current_version(released: &[Released]) -> Option<Version> {
    released
        .iter()
        .filter(|r| r.2 == "released")
        .filter_map(|r| Version::parse(&r.0).ok())
        .max()
}

// ---------------------------------------------------------------------------------------------
// Kiểm gói
// ---------------------------------------------------------------------------------------------

/// Phần cuối của đường dẫn tệp chạy, giữ nguyên giữa các phiên bản dù thư mục gốc của gói đổi tên:
/// tên tệp, hoặc từ `X.app/` trên macOS.
fn entry_tail(platform: &str, path: &str) -> String {
    if platform.starts_with("macos") {
        if let Some(i) = path.find(".app/") {
            let start = path[..i].rfind('/').map_or(0, |s| s + 1);
            return path[start..].to_owned();
        }
    }
    path.rsplit('/').next().unwrap_or(path).to_owned()
}

/// Câu báo cho quản trị, hai ngôn ngữ.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Note {
    pub vi: String,
    pub en: String,
}

fn note(vi: impl Into<String>, en: impl Into<String>) -> Note {
    Note {
        vi: vi.into(),
        en: en.into(),
    }
}

/// Lỗi kỹ thuật, không dịch.
fn raw(e: impl std::fmt::Display) -> Note {
    note(e.to_string(), e.to_string())
}

fn is_installer(path: &str) -> bool {
    let n = entry_tail("", path).to_ascii_lowercase();
    n.contains("setup") || n.contains("install")
}

/// Các tệp chạy có thể mở app trong gói, gần gốc nhất trước. Lỗi là câu cho quản trị.
pub fn find_entries(zip_path: &Path, platform: &str) -> Result<Vec<String>, Note> {
    let file = std::fs::File::open(zip_path).map_err(raw)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| {
        note(
            format!("Tệp không phải zip: {e}"),
            format!("Not a zip file: {e}"),
        )
    })?;
    scan::check_layout(&mut zip).map_err(|p| note(p.vi(), p.en()))?;
    let (os, arch) = platform.split_once('-').unwrap_or((platform, ""));
    let mut out = Vec::new();
    let mut other_arch = BTreeSet::new();
    for i in 0..zip.len() {
        let item = zip.by_index(i).map_err(raw)?;
        if item.is_dir() {
            continue;
        }
        // Một số công cụ trên Windows ghi đường dẫn bằng `\`.
        let name = item
            .name()
            .map(|n| n.replace('\\', "/"))
            .unwrap_or_default();
        let lower = name.to_ascii_lowercase();
        let magic: &[&[u8]] = match os {
            "windows" if lower.ends_with(".exe") => &[b"MZ"],
            "macos"
                if name.matches(".app/").count() == 1
                    && name
                        .split_once(".app/Contents/MacOS/")
                        .is_some_and(|(_, rest)| !rest.contains('/')) =>
            {
                &[b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe"]
            }
            "linux" if !lower.contains(".so") => &[b"\x7fELF"],
            _ => continue,
        };
        let mut head = Vec::new();
        item.take(64 * 1024).read_to_end(&mut head).map_err(|e| {
            note(
                format!("Không đọc được {name}: {e}"),
                format!("Could not read {name}: {e}"),
            )
        })?;
        if !magic.iter().any(|m| head.starts_with(m)) {
            continue;
        }
        match scan::executable_archs(&head) {
            Some(archs) if archs.contains(&arch) => out.push(name),
            Some(archs) => other_arch.extend(archs),
            None => {}
        }
    }
    if out.is_empty() {
        return Err(if other_arch.is_empty() {
            note(
                format!("Gói không có tệp chạy cho {platform}"),
                format!("The package has no program file for {platform}"),
            )
        } else {
            let found = other_arch.into_iter().collect::<Vec<_>>().join(", ");
            note(
                format!("Tệp chạy trong gói là loại {found}, không phải {platform}"),
                format!("The program file in the package is {found}, not {platform}"),
            )
        });
    }
    if out.iter().all(|p| is_installer(p)) {
        return Err(note(
            format!(
                "Gói chứa bộ cài ({}), không phải app: cần zip thư mục app đã dựng",
                out[0]
            ),
            format!(
                "The package contains an installer ({}), not the app: zip the built app folder instead",
                out[0]
            ),
        ));
    }
    out.retain(|p| !is_installer(p));
    out.sort_by_key(|p| (p.matches('/').count(), p.clone()));
    out.truncate(MAX_ENTRIES);
    Ok(out)
}

/// Tệp chạy chọn sẵn: tệp đã dùng ở bản trước, tệp duy nhất, hoặc tệp trùng tên app.
pub fn choose_entry(
    entries: &[String],
    platform: &str,
    saved: Option<&str>,
    app: &str,
) -> Option<String> {
    if let Some(saved) = saved {
        let tail = entry_tail(platform, saved);
        let same: Vec<_> = entries
            .iter()
            .filter(|e| entry_tail(platform, e) == tail)
            .collect();
        if let Some(e) = entries.iter().find(|e| *e == saved) {
            return Some(e.clone());
        }
        if let [only] = same.as_slice() {
            return Some((*only).clone());
        }
    }
    if let [only] = entries {
        return Some(only.clone());
    }
    let named: Vec<_> = entries
        .iter()
        .filter(|e| {
            let file = entry_tail("", e).to_ascii_lowercase();
            file.strip_suffix(".exe").unwrap_or(&file) == app
        })
        .collect();
    match named.as_slice() {
        [only] => Some((*only).clone()),
        _ => None,
    }
}

fn sha256_file(path: &Path) -> std::io::Result<(String, u64)> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hasher.update(&buf[..n]);
    }
    let hex = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((hex, total))
}

// ---------------------------------------------------------------------------------------------
// Theo dõi
// ---------------------------------------------------------------------------------------------

#[derive(sqlx::FromRow, Clone)]
pub struct Link {
    pub app_id: String,
    pub repository: String,
    pub token_enc: Option<String>,
    pub entries: Value,
    pub checking_at: Option<OffsetDateTime>,
    pub last_checked_at: Option<OffsetDateTime>,
    pub last_error: Option<String>,
    pub odd_tag: Option<String>,
}

const LINK_COLUMNS: &str = "app_id, repository, token_enc, entries, checking_at, last_checked_at, \
     last_error, odd_tag";

/// Máy chủ lấy bản từ Cửa hàng dev (máy prod), không phải từ GitHub.
pub fn from_dev(state: &AppState) -> bool {
    state.release_source.is_some()
}

fn token_aad(app: &str) -> String {
    format!("app-release-token:{app}")
}

fn github(state: &AppState, raw: &str) -> DevResult<RepoRef> {
    let repo = repo_link::parse_repo_url(&state.repo, raw).map_err(|e| match e {
        DevError::Problem(p) => problem(p.status, "repo_url", p.vi, p.en),
        e => e,
    })?;
    if repo.provider != Provider::GitHub {
        return Err(problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "repo_url",
            "Chỉ nhận repo GitHub, ví dụ https://github.com/to-chuc/app.",
            "Only GitHub repositories are accepted, e.g. https://github.com/org/app.",
        ));
    }
    Ok(repo)
}

async fn released(state: &AppState, app: &str) -> sqlx::Result<Vec<Released>> {
    sqlx::query_as("SELECT version, platform, status FROM catalog_versions WHERE app_id = $1")
        .bind(app)
        .fetch_all(&state.db)
        .await
}

/// Lúc khởi động: lần kiểm của tiến trình trước đã dừng thì chạy lại.
pub async fn reset_checks(state: &AppState) -> sqlx::Result<()> {
    for table in ["app_release_links", "app_release_source"] {
        sqlx::query(&format!(
            "UPDATE {table} SET checking_at = NULL, next_check_at = now() WHERE checking_at IS NOT NULL"
        ))
        .execute(&state.db)
        .await?;
    }
    Ok(())
}

/// Một lượt của worker: kiểm mọi app tới hạn (mỗi app một giờ một lần). Trả số lần kiểm.
pub async fn poll_due(state: &AppState) -> sqlx::Result<usize> {
    if from_dev(state) {
        let claimed = sqlx::query(
            "UPDATE app_release_source SET checking_at = now(), next_check_at = now() + interval '1 hour'
             WHERE next_check_at <= now() AND checking_at IS NULL",
        )
        .execute(&state.db)
        .await?
        .rows_affected();
        if claimed == 0 {
            return Ok(0);
        }
        let error = check_dev_store(state).await.err();
        if let Some(e) = &error {
            tracing::warn!(error = %e, "không đọc được Cửa hàng dev");
        }
        sqlx::query(
            "UPDATE app_release_source SET checking_at = NULL, last_checked_at = now(), last_error = $1",
        )
        .bind(error)
        .execute(&state.db)
        .await?;
        return Ok(1);
    }
    let mut n = 0;
    while let Some(link) = sqlx::query_as::<_, Link>(&format!(
        "UPDATE app_release_links SET checking_at = now(), next_check_at = now() + interval '1 hour'
         WHERE app_id = (SELECT app_id FROM app_release_links
                         WHERE next_check_at <= now() AND checking_at IS NULL AND repository <> ''
                         ORDER BY next_check_at LIMIT 1 FOR UPDATE SKIP LOCKED)
         RETURNING {LINK_COLUMNS}"
    ))
    .fetch_optional(&state.db)
    .await?
    {
        let error = check_github(state, &link).await.err();
        if let Some(e) = &error {
            tracing::warn!(error = %e, app = %link.app_id, "không kiểm được bản mới của app");
        }
        sqlx::query(
            "UPDATE app_release_links SET checking_at = NULL, last_checked_at = now(), last_error = $2
             WHERE app_id = $1",
        )
        .bind(&link.app_id)
        .bind(error)
        .execute(&state.db)
        .await?;
        n += 1;
    }
    Ok(n)
}

/// Kiểm ngay (nút trên trang): một app, hoặc mọi app khi `app` là `None`. Tệp lỗi được tải lại.
pub async fn check_now(state: &AppState, app: Option<&str>) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE app_release_files SET status = 'pending', error = '', error_en = ''
         WHERE status = 'failed' AND ($1::text IS NULL OR app_id = $1)",
    )
    .bind(app)
    .execute(&state.db)
    .await?;
    if from_dev(state) {
        sqlx::query("UPDATE app_release_source SET next_check_at = now()")
            .execute(&state.db)
            .await?;
    } else {
        sqlx::query(
            "UPDATE app_release_links SET next_check_at = now() WHERE $1::text IS NULL OR app_id = $1",
        )
        .bind(app)
        .execute(&state.db)
        .await?;
    }
    Ok(())
}

async fn check_github(state: &AppState, link: &Link) -> Result<(), String> {
    let db = |e: sqlx::Error| e.to_string();
    let repo = github(state, &link.repository).map_err(|e| e.to_string())?;
    let token = match &link.token_enc {
        Some(enc) => Some(
            state
                .data_key
                .decrypt_text(enc, &token_aad(&link.app_id))
                .map_err(|_| "không giải mã được token của repo: nhập lại token".to_owned())?,
        ),
        None => None,
    };
    let client = RepoClient::new(state, repo, token.as_deref());
    let releases = client.github_releases().await.map_err(|e| e.to_string())?;
    let (found, odd_tag) = read_releases(&link.app_id, &releases);
    sqlx::query("UPDATE app_release_links SET odd_tag = $2 WHERE app_id = $1")
        .bind(&link.app_id)
        .bind(odd_tag)
        .execute(&state.db)
        .await
        .map_err(db)?;
    flag_changed(state, &link.app_id, &found)
        .await
        .map_err(db)?;
    let list = wanted(found, &released(state, &link.app_id).await.map_err(db)?);
    save(state, &link.app_id, &list, "pending")
        .await
        .map_err(db)?;
    let mut errors = Vec::new();
    for f in &list {
        if let Err(e) = scan_source(state, &client, &link.app_id, f).await {
            errors.push(format!("{}: {e}", f.tag));
        }
        for file in &f.files {
            let asset = Asset {
                name: file.name.clone(),
                url: file.url.clone(),
                octet: true,
            };
            let get = |dest: std::path::PathBuf| {
                let (client, asset) = (&client, asset.clone());
                async move {
                    client
                        .asset(&asset, &dest, dev::MAX_PACKAGE_BYTES)
                        .await
                        .map(|_| ())
                        .map_err(denied)
                }
            };
            if let Err(e) = fetch_file(state, &link.app_id, f, file, get).await {
                errors.push(format!("{}: {e}", file.name));
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// GitHub trả 403 cả khi hết hạn mức yêu cầu, không chỉ khi token sai.
fn denied(e: feco_codescan::FetchError) -> RepoError {
    match RepoError::from(e) {
        RepoError::Auth(code) => RepoError::Retry(format!(
            "GitHub từ chối (HTTP {code}): hết hạn mức yêu cầu (đặt FECO_GITHUB_TOKEN) hoặc token hết hạn"
        )),
        e => e,
    }
}

/// Tệp đã phát hành mà GitHub nay có nội dung khác: đánh dấu, không thay bản đã phát hành.
async fn flag_changed(state: &AppState, app: &str, found: &[Found]) -> sqlx::Result<()> {
    for f in found {
        for file in f.files.iter().filter(|x| x.sha256.is_some()) {
            sqlx::query(
                "UPDATE app_release_files f SET changed = (f.sha256 <> $4)
                 WHERE app_id = $1 AND version = $2 AND platform = $3 AND f.sha256 IS NOT NULL
                   AND EXISTS (SELECT 1 FROM catalog_versions v WHERE v.app_id = $1
                               AND v.version = $2 AND v.platform = $3)",
            )
            .bind(app)
            .bind(f.version.to_string())
            .bind(file.platform)
            .bind(&file.sha256)
            .execute(&state.db)
            .await?;
        }
    }
    Ok(())
}

/// Ghi danh sách bản cần chép, bỏ bản không còn cần (chưa phát hành, không đang ký) và gói của nó.
async fn save(state: &AppState, app: &str, list: &[Found], scan: &str) -> sqlx::Result<()> {
    let mut tx = state.db.begin().await?;
    for f in list {
        let version = f.version.to_string();
        sqlx::query(
            "INSERT INTO app_release_versions (app_id, version, tag, notes, published_at, odd_files, scan)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (app_id, version) DO UPDATE SET tag = $3, notes = $4, published_at = $5,
                 odd_files = $6",
        )
        .bind(app)
        .bind(&version)
        .bind(&f.tag)
        .bind(&f.notes)
        .bind(f.published_at)
        .bind(&f.odd_files)
        .bind(scan)
        .execute(&mut *tx)
        .await?;
        for file in &f.files {
            // Nhóm app thay tệp trước khi phát hành: tải lại. Tệp đang ký giữ nguyên.
            sqlx::query(
                "INSERT INTO app_release_files (app_id, version, platform, name, source_url, expected, size_bytes)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (app_id, version, platform) DO UPDATE SET name = $4, source_url = $5,
                     expected = $6, size_bytes = $7, status = 'pending', error = '', error_en = '', sha256 = NULL,
                     entries = '{}', entry = NULL, job_id = NULL
                 WHERE (app_release_files.source_url, app_release_files.expected)
                           IS DISTINCT FROM ($5::text, $6::text)
                   AND NOT EXISTS (SELECT 1 FROM tuf_jobs j WHERE j.id = app_release_files.job_id
                                   AND j.status IN ('queued', 'running', 'done'))",
            )
            .bind(app)
            .bind(&version)
            .bind(file.platform)
            .bind(&file.name)
            .bind(&file.url)
            .bind(&file.sha256)
            .bind(file.size)
            .execute(&mut *tx)
            .await?;
        }
    }
    // Tệp không còn ở nguồn, hoặc phiên bản cũ hơn bản đang phát hành.
    let keep: Vec<String> = list
        .iter()
        .flat_map(|f| {
            f.files
                .iter()
                .map(move |x| format!("{}/{}", f.version, x.platform))
        })
        .collect();
    let gone: Vec<Option<String>> = sqlx::query_scalar(
        "DELETE FROM app_release_files f WHERE f.app_id = $1
             AND NOT (f.version || '/' || f.platform = ANY($2))
             AND NOT EXISTS (SELECT 1 FROM catalog_versions v WHERE v.app_id = f.app_id
                             AND v.version = f.version AND v.platform = f.platform)
             AND NOT EXISTS (SELECT 1 FROM tuf_jobs j WHERE j.id = f.job_id
                             AND j.status IN ('queued', 'running'))
         RETURNING storage_key",
    )
    .bind(app)
    .bind(&keep)
    .fetch_all(&mut *tx)
    .await?;
    let versions: Vec<String> = list.iter().map(|f| f.version.to_string()).collect();
    sqlx::query(
        "DELETE FROM app_release_versions v WHERE v.app_id = $1 AND NOT (v.version = ANY($2))
             AND NOT EXISTS (SELECT 1 FROM app_release_files f WHERE f.app_id = v.app_id
                             AND f.version = v.version)",
    )
    .bind(app)
    .bind(&versions)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let store = storage::packages_store(state);
    for key in gone.into_iter().flatten() {
        if let Err(e) = store.delete(&key).await {
            tracing::warn!(error = %e, key, "không xóa được gói chưa phát hành");
        }
    }
    Ok(())
}

/// Kết quả quét mã nguồn. Mã có dấu hiệu độc hại thì chặn. Bí mật nghi bị lộ và lỗ hổng thư viện chỉ
/// cảnh báo: chúng là rủi ro của repo, thường là dữ liệu của test, và quản trị xem được tệp nào.
fn source_verdict(report: &feco_codescan::Report) -> (&'static str, Note) {
    use feco_codescan::{Category, OsvStatus, Severity};
    let shown: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.severity >= Severity::High)
        .collect();
    let osv_failed = matches!(report.osv, OsvStatus::Failed(_));
    if shown.is_empty() && !osv_failed {
        return ("passed", Note::default());
    }
    let blocked = shown
        .iter()
        .any(|f| f.severity == Severity::Critical && f.category == Category::Suspicious);
    let mut text = if osv_failed {
        note(
            "Quét mã nguồn: không tra được lỗ hổng thư viện (OSV.dev)",
            "Source scan: library vulnerabilities could not be looked up (OSV.dev)",
        )
    } else {
        note(
            "Quét mã nguồn: xem các chỗ sau trước khi phát hành",
            "Source scan: look at these before publishing",
        )
    };
    let mut lines: Vec<String> = Vec::new();
    for f in &shown {
        // Bỏ thư mục gốc `<repo>-<commit>/` của gói mã nguồn.
        let path = f.path.split_once('/').map_or(f.path.as_str(), |(_, p)| p);
        let line = format!("\n• {}: {path}:{}", f.rule, f.line);
        // Một thư viện có nhiều lỗ hổng thì chỉ một dòng.
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    for line in lines.iter().take(MAX_FINDINGS) {
        text.vi.push_str(line);
        text.en.push_str(line);
    }
    if lines.len() > MAX_FINDINGS {
        text.vi.push_str("\n• …");
        text.en.push_str("\n• …");
    }
    (if blocked { "blocked" } else { "review" }, text)
}

/// Quét mã nguồn ở commit của tag, một lần cho mỗi phiên bản.
async fn scan_source(
    state: &AppState,
    client: &RepoClient<'_>,
    app: &str,
    f: &Found,
) -> Result<(), String> {
    let version = f.version.to_string();
    let (scan, license): (String, String) = sqlx::query_as(
        "SELECT v.scan, a.license FROM app_release_versions v JOIN catalog_apps a ON a.id = v.app_id
         WHERE v.app_id = $1 AND v.version = $2",
    )
    .bind(app)
    .bind(&version)
    .fetch_one(&state.db)
    .await
    .map_err(|e| e.to_string())?;
    if scan != "pending" {
        return Ok(());
    }
    let commit = client
        .tag_commit(&Release {
            tag: f.tag.clone(),
            version: f.version.clone(),
            commit: None,
            assets: Vec::new(),
        })
        .await
        .map_err(|e| e.to_string())?;
    let zip = temp(state).await?;
    client
        .archive(&commit, &zip, source_scan::MAX_SOURCE_BYTES)
        .await
        .map_err(|e| format!("không tải được mã nguồn: {}", denied(e)))?;
    let opts = feco_codescan::ScanOptions {
        osv: state
            .osv_url
            .as_ref()
            .map(|u| feco_codescan::OsvClient::new(u.as_str())),
        manifest_license: Some(license),
        ..Default::default()
    };
    let (status, text) = match feco_codescan::scan(&zip, &opts).await {
        Ok(report) => source_verdict(&report),
        Err(e) => (
            "blocked",
            note(
                format!("Mã nguồn không quét được: {e}"),
                format!("The source code could not be scanned: {e}"),
            ),
        ),
    };
    sqlx::query(
        "UPDATE app_release_versions SET scan = $3, scan_note = $4, scan_note_en = $5 WHERE app_id = $1 AND version = $2",
    )
    .bind(app)
    .bind(&version)
    .bind(status)
    .bind(text.vi)
    .bind(text.en)
    .execute(&state.db)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

async fn temp(state: &AppState) -> Result<TempFile, String> {
    let dir = storage::temp_dir(state);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| e.to_string())?;
    Ok(TempFile::new(
        dir.join(format!("release-{}.zip", Uuid::new_v4())),
    ))
}

/// Tải, kiểm và lưu một gói. Lỗi tạm thời trả `Err` (tệp vẫn `pending`, lần sau thử lại); gói hỏng
/// thì ghi `failed` kèm lý do.
async fn fetch_file<F, Fut>(
    state: &AppState,
    app: &str,
    f: &Found,
    file: &FoundFile,
    get: F,
) -> Result<(), String>
where
    F: FnOnce(std::path::PathBuf) -> Fut,
    Fut: std::future::Future<Output = Result<(), RepoError>>,
{
    let db = |e: sqlx::Error| e.to_string();
    let version = f.version.to_string();
    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM app_release_files WHERE app_id = $1 AND version = $2 AND platform = $3",
    )
    .bind(app)
    .bind(&version)
    .bind(file.platform)
    .fetch_optional(&state.db)
    .await
    .map_err(db)?;
    if status.as_deref() != Some("pending") {
        return Ok(());
    }
    let path = temp(state).await?;
    let checked: Result<(Vec<String>, String, u64), Note> = match get(path.to_path_buf()).await {
        Err(RepoError::Failed(e)) => Err(note(
            format!("Không tải được tệp: {e}"),
            format!("The file could not be downloaded: {e}"),
        )),
        Err(e) => return Err(e.to_string()),
        Ok(()) => {
            let engines = crate::review::engines(state).await.map_err(db)?;
            let report = scan::check_package(&path, file.platform, "", "", &engines, false).await;
            if let Some(e) = report.engine_errors.first() {
                return Err(format!("chưa quét được mã độc: {e}"));
            }
            let (p, platform) = (path.to_path_buf(), file.platform);
            let inspected = tokio::task::spawn_blocking(move || {
                let (sha, size) = sha256_file(&p).map_err(raw)?;
                find_entries(&p, platform).map(|entries| (entries, sha, size))
            })
            .await
            .map_err(|e| e.to_string())?;
            match (
                report.malware,
                report.problems.into_iter().next(),
                inspected,
            ) {
                (Some((engine, name, at)), _, _) => Err(note(
                    format!("Phát hiện mã độc {name} trong {at} ({engine})"),
                    format!("Malware {name} found in {at} ({engine})"),
                )),
                (None, Some(p), _) => Err(raw(p)),
                (None, None, Ok((_, sha, _)))
                    if file.sha256.as_ref().is_some_and(|x| *x != sha) =>
                {
                    Err(note(
                        "Tệp tải về không khớp SHA-256 của nguồn",
                        "The downloaded file does not match the source's SHA-256",
                    ))
                }
                (None, None, other) => other,
            }
        }
    };
    let (entries, sha, size) = match checked {
        Ok(x) => x,
        Err(error) => {
            sqlx::query(
                "UPDATE app_release_files SET status = 'failed', error = $4, error_en = $5
                 WHERE app_id = $1 AND version = $2 AND platform = $3",
            )
            .bind(app)
            .bind(&version)
            .bind(file.platform)
            .bind(error.vi)
            .bind(error.en)
            .execute(&state.db)
            .await
            .map_err(db)?;
            return Ok(());
        }
    };
    let saved: Value =
        sqlx::query_scalar("SELECT entries FROM app_release_links WHERE app_id = $1")
            .bind(app)
            .fetch_one(&state.db)
            .await
            .map_err(db)?;
    let saved = file.entry.as_deref().or(saved[file.platform].as_str());
    let entry = choose_entry(&entries, file.platform, saved, app);
    let key = storage::package_key(app, &version, file.platform);
    storage::save_upload(&storage::packages_store(state), &key, &path, &sha)
        .await
        .map_err(|e| format!("không lưu được gói: {e}"))?;
    sqlx::query(
        "UPDATE app_release_files SET status = 'ready', error = '', error_en = '', sha256 = $4, size_bytes = $5,
             storage_key = $6, entries = $7, entry = $8, changed = false
         WHERE app_id = $1 AND version = $2 AND platform = $3",
    )
    .bind(app)
    .bind(&version)
    .bind(file.platform)
    .bind(&sha)
    .bind(size as i64)
    .bind(&key)
    .bind(&entries)
    .bind(entry)
    .execute(&state.db)
    .await
    .map_err(db)?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Máy prod: Cửa hàng dev là nguồn
// ---------------------------------------------------------------------------------------------

/// Gói đã phát hành ở dev, theo app. Bỏ VietLauncher, app riêng tư và target không theo tên chuẩn.
pub fn read_store(
    sync: &feco_tuf::SyncState,
) -> BTreeMap<String, (Vec<Found>, feco_tuf::TargetMeta)> {
    let mut apps: BTreeMap<String, (Vec<Found>, feco_tuf::TargetMeta)> = BTreeMap::new();
    for t in sync.targets.values() {
        let Some(m) = &t.meta else { continue };
        let Some(platform) = PLATFORMS.into_iter().find(|p| *p == m.platform) else {
            continue;
        };
        let Ok(version) = Version::parse(&m.version) else {
            continue;
        };
        if m.private
            || m.app == LAUNCHER_APP
            || !feco_manifest::valid_app_id(&m.app)
            || t.name != dev::target_name(&m.app, &m.version, platform)
            || sync.revocation(&t.name).is_some()
        {
            continue;
        }
        let (list, newest) = apps
            .entry(m.app.clone())
            .or_insert_with(|| (Vec::new(), m.clone()));
        if Version::parse(&newest.version).is_ok_and(|v| v < version) {
            *newest = m.clone();
        }
        let file = FoundFile {
            platform,
            name: t.name.clone(),
            url: format!("tuf:{}", t.name),
            sha256: Some(t.sha256.clone()),
            size: t.length as i64,
            entry: m.entry.clone(),
        };
        match list.iter_mut().find(|f| f.version == version) {
            Some(f) => f.files.push(file),
            None => list.push(Found {
                tag: format!("v{version}"),
                notes: m.release_notes.clone().unwrap_or_default(),
                published_at: m
                    .released_at
                    .as_deref()
                    .and_then(|t| OffsetDateTime::parse(t, &Rfc3339).ok()),
                files: vec![file],
                odd_files: Vec::new(),
                version,
            }),
        }
    }
    for (list, _) in apps.values_mut() {
        list.sort_by(|a, b| b.version.cmp(&a.version));
    }
    apps
}

/// Thư mục metadata của một lần đọc, xóa khi xong.
struct TempDir(std::path::PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn check_dev_store(state: &AppState) -> Result<(), String> {
    let db = |e: sqlx::Error| e.to_string();
    let base = state.release_source.as_ref().ok_or("chưa cấu hình")?;
    let url = |p: &str| base.join(p).map_err(|e| e.to_string());
    // Root đầu tiên lấy qua HTTPS của máy dev; từ đó `tough` kiểm chữ ký, hạn và SHA-256.
    let root = state
        .http
        .get(url("tuf/metadata/1.root.json")?)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.without_url().to_string())?
        .bytes()
        .await
        .map_err(|e| e.without_url().to_string())?;
    let dir = TempDir(storage::temp_dir(state).join(format!("dev-store-{}", Uuid::new_v4())));
    let client = feco_tuf::Client::new(
        root.to_vec(),
        url("tuf/metadata/")?,
        url("tuf/targets/")?,
        dir.0.clone(),
    );
    let sync = client.sync().await.map_err(|e| e.to_string())?;
    let mut apps = read_store(&sync);
    let here: Vec<(String, String)> = sqlx::query_as("SELECT id, status FROM catalog_apps")
        .fetch_all(&state.db)
        .await
        .map_err(db)?;
    let mut tx = state.db.begin().await.map_err(db)?;
    sqlx::query("DELETE FROM app_release_imports")
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    for (app, (_, meta)) in &apps {
        if !here.iter().any(|h| h.0 == *app) {
            sqlx::query("INSERT INTO app_release_imports (app_id, meta) VALUES ($1, $2)")
                .bind(app)
                .bind(sqlx::types::Json(meta))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
    }
    tx.commit().await.map_err(db)?;
    let mut errors = Vec::new();
    for (app, _) in here.iter().filter(|h| h.1 != "removed") {
        let Some((found, _)) = apps.remove(app) else {
            continue;
        };
        sqlx::query(
            "INSERT INTO app_release_links (app_id, created_by) VALUES ($1, 'system') ON CONFLICT DO NOTHING",
        )
        .bind(app)
        .execute(&state.db)
        .await
        .map_err(db)?;
        let list = wanted(found, &released(state, app).await.map_err(db)?);
        save(state, app, &list, "dev").await.map_err(db)?;
        for f in &list {
            for file in &f.files {
                let get = |dest: std::path::PathBuf| {
                    let (client, name) = (&client, file.name.clone());
                    async move {
                        client
                            .download_to(&name, &dest)
                            .await
                            .map(|_| ())
                            .map_err(|e| RepoError::Retry(e.to_string()))
                    }
                };
                if let Err(e) = fetch_file(state, app, f, file, get).await {
                    errors.push(format!("{}: {e}", file.name));
                }
            }
        }
        sqlx::query("UPDATE app_release_links SET last_checked_at = now() WHERE app_id = $1")
            .bind(app)
            .execute(&state.db)
            .await
            .map_err(db)?;
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

// ---------------------------------------------------------------------------------------------
// Thêm app, liên kết GitHub
// ---------------------------------------------------------------------------------------------

/// Dữ liệu của hộp thoại "Thêm app".
#[derive(Debug, Clone, Default)]
pub struct NewApp {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub description: String,
    pub developer: String,
    pub license: String,
    pub category: String,
    pub price_vnd: String,
    pub repo_url: String,
    pub token: String,
    pub icon: Vec<u8>,
}

/// Danh mục chọn được, cùng mã với VietLauncher.
pub const CATEGORIES: [&str; 6] = [
    "other",
    "productivity",
    "business",
    "design",
    "education",
    "utilities",
];

fn bad(field: &'static str, vi: impl Into<String>, en: impl Into<String>) -> DevError {
    problem(StatusCode::UNPROCESSABLE_ENTITY, field, vi, en)
}

/// Repo đọc được (và token đúng), để báo lỗi ngay trong hộp thoại.
async fn check_repo(state: &AppState, raw: &str, token: Option<&str>) -> DevResult<String> {
    let repo = github(state, raw)?;
    let url = repo.repository.clone();
    match RepoClient::new(state, repo, token).github_releases().await {
        Ok(_) => Ok(url),
        Err(RepoError::NotFound) => Err(bad(
            "repo_url",
            "Không tìm thấy repo này trên GitHub. Repo riêng tư thì cần token chỉ đọc.",
            "This repository was not found on GitHub. A private repository needs a read-only token.",
        )),
        Err(RepoError::Auth(_)) => Err(bad(
            "token",
            "GitHub không chấp nhận token này.",
            "GitHub did not accept this token.",
        )),
        Err(e) => Err(bad(
            "repo_url",
            format!("Chưa đọc được GitHub, thử lại sau: {e}"),
            format!("GitHub could not be read, try again later: {e}"),
        )),
    }
}

fn token_of(raw: &str) -> Option<&str> {
    Some(raw.trim()).filter(|t| !t.is_empty())
}

/// Thêm app vào Cửa hàng ở trạng thái sắp ra mắt, tạo OAuth client và bắt đầu theo dõi.
pub async fn add_app(state: &AppState, by: &str, a: &NewApp) -> DevResult<String> {
    let id = a.id.trim();
    dev::check_app_id(id).map_err(|e| match e {
        DevError::Problem(p) => problem(p.status, "app_id", p.vi, p.en),
        e => e,
    })?;
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM catalog_apps WHERE id = $1)
             OR EXISTS (SELECT 1 FROM developer_apps WHERE app_id = $1)",
    )
    .bind(id)
    .fetch_one(&state.db)
    .await?;
    if taken || id == LAUNCHER_APP {
        return Err(bad(
            "app_id",
            "Mã app này đã có trong Cửa hàng.",
            "This app ID is already in the Store.",
        ));
    }
    for (field, value, max, vi, en) in [
        ("name", &a.name, 100, "Tên app", "App name"),
        ("summary", &a.summary, 200, "Mô tả ngắn", "Short summary"),
        (
            "description",
            &a.description,
            upcoming::MAX_DESCRIPTION,
            "Mô tả",
            "Description",
        ),
        (
            "developer",
            &a.developer,
            100,
            "Nhà phát triển",
            "Developer",
        ),
        ("license", &a.license, 100, "Giấy phép", "License"),
    ] {
        let n = value.trim().chars().count();
        if n == 0 || n > max {
            return Err(bad(
                field,
                format!("{vi} cần từ 1 tới {max} ký tự."),
                format!("{en} must have 1 to {max} characters."),
            ));
        }
    }
    let price_vnd: u64 = match a.price_vnd.trim() {
        "" => 0,
        p => p
            .parse()
            .ok()
            .filter(|p| *p <= 1_000_000_000)
            .ok_or_else(|| {
                bad(
                    "price",
                    "Giá là số nguyên từ 0 tới 1.000.000.000 ₫.",
                    "The price must be a whole number from 0 to 1,000,000,000 VND.",
                )
            })?,
    };
    if !CATEGORIES.contains(&a.category.as_str()) {
        return Err(bad("category", "Chọn một danh mục.", "Choose a category."));
    }
    if a.icon.is_empty() {
        return Err(bad("icon", "Chọn logo của app.", "Choose the app icon."));
    }
    let icon = feco_tuf::repo::icon_from_png(&a.icon).map_err(|_| {
        bad(
            "icon",
            "Logo phải là ảnh PNG, tối đa 64 KB và 1024×1024 pixel.",
            "The icon must be a PNG image, at most 64 KB and 1024×1024 pixels.",
        )
    })?;
    let token = token_of(&a.token);
    let repository = if from_dev(state) {
        String::new()
    } else {
        check_repo(state, &a.repo_url, token).await?
    };
    let client_id = dev::create_oauth_client(
        state,
        a.name.trim(),
        a.developer.trim(),
        true,
        false,
        &[repo_link::DEFAULT_REDIRECT.to_owned()],
    )
    .await?["client_id"]
        .as_str()
        .ok_or_else(|| DevError::Upstream("Hydra không trả client_id".into()))?
        .to_owned();
    let input = catalog::AppInput {
        id: id.to_owned(),
        client_id: client_id.clone(),
        name: a.name.trim().to_owned(),
        developer: a.developer.trim().to_owned(),
        developer_verified: true,
        summary: a.summary.trim().to_owned(),
        description: a.description.trim().replace("\r\n", "\n"),
        category: a.category.clone(),
        price_vnd,
        license: a.license.trim().to_owned(),
        icon: Some(icon),
        ..Default::default()
    };
    let saved: sqlx::Result<()> = async {
        let mut tx = state.db.begin().await?;
        catalog::insert_upcoming_in(&mut tx, &input).await?;
        sqlx::query(
            "INSERT INTO app_release_links (app_id, repository, token_enc, created_by)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(&repository)
        .bind(token.map(|t| state.data_key.encrypt_text(t, &token_aad(id))))
        .bind(by)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM app_release_imports WHERE app_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await
    }
    .await;
    if let Err(e) = saved {
        if let Err(e) = state.hydra.delete_client(&client_id).await {
            tracing::warn!(error = %e, client_id, "không xóa được OAuth client của app chưa thêm xong");
        }
        return Err(e.into());
    }
    state.catalog.clear();
    upcoming::refresh_any(&state.db).await;
    check_now(state, Some(id)).await?;
    audit::record(
        &state.db,
        Actor::Admin(by.to_owned()),
        "store_app.add",
        Some(id),
        None,
        json!({ "repository": repository }),
    )
    .await;
    Ok(id.to_owned())
}

/// Repo của các app VietSoft có trong Cửa hàng từ trước trang "Quản lý ứng dụng".
const KNOWN_REPOS: [(&str, &str); 8] = [
    (
        "vietbrowser",
        "https://github.com/Qaci-Vietsoft/VietBrowser",
    ),
    (
        "vietcalendar",
        "https://github.com/Qaci-Vietsoft/VietCalendar",
    ),
    ("vietcell", "https://github.com/Qaci-Vietsoft/VietCell"),
    ("vietmail", "https://github.com/Qaci-Vietsoft/VietMail"),
    ("vietnotion", "https://github.com/Qaci-Vietsoft/VietNotion"),
    ("vietpdf", "https://github.com/Qaci-Vietsoft/VietPDF"),
    ("vietslide", "https://github.com/Qaci-Vietsoft/VietSlide"),
    ("vietword", "https://github.com/Qaci-Vietsoft/VietWord"),
];

/// Lúc khởi động: thêm liên kết GitHub cho các app đang có mà chưa có liên kết, để quản trị không phải
/// nhập tay. Không đổi liên kết quản trị đã đặt. Máy lấy bản từ Cửa hàng dev thì không làm gì. Trả số
/// liên kết đã thêm.
pub async fn link_known_apps(state: &AppState) -> sqlx::Result<u64> {
    if from_dev(state) {
        return Ok(0);
    }
    let linked: Vec<String> = sqlx::query_scalar("SELECT app_id FROM app_release_links")
        .fetch_all(&state.db)
        .await?;
    let mut added = 0;
    for (app, repository) in KNOWN_REPOS {
        if linked.iter().any(|l| l == app) {
            continue;
        }
        let entries = published_entries(state, app).await;
        added += sqlx::query(
            "INSERT INTO app_release_links (app_id, repository, entries, created_by)
             SELECT a.id, $2, $3, 'system' FROM catalog_apps a
             WHERE a.id = $1 AND a.status <> 'removed' AND a.web_url IS NULL AND a.private_to IS NULL
               AND NOT EXISTS (
                   SELECT 1 FROM developer_apps d WHERE d.app_id = a.id AND d.deleted_at IS NULL)
             ON CONFLICT (app_id) DO NOTHING",
        )
        .bind(app)
        .bind(repository)
        .bind(entries)
        .execute(&state.db)
        .await?
        .rows_affected();
    }
    Ok(added)
}

/// Đặt hoặc đổi repo GitHub của app đã có trong Cửa hàng.
pub async fn link_app(
    state: &AppState,
    by: &str,
    app: &str,
    repo_url: &str,
    token: &str,
) -> DevResult<()> {
    if from_dev(state) {
        return Err(bad(
            "repo_url",
            "Máy chủ này lấy bản từ Cửa hàng dev, không từ GitHub.",
            "This server takes versions from the dev Store, not from GitHub.",
        ));
    }
    let managed: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM developer_apps WHERE app_id = $1 AND deleted_at IS NULL)",
    )
    .bind(app)
    .fetch_one(&state.db)
    .await?;
    if managed {
        return Err(bad(
            "repo_url",
            "App này do nhà phát triển quản lý ở cổng nhà phát triển.",
            "This app is managed by its developer in the developer portal.",
        ));
    }
    let token = token_of(token);
    let repository = check_repo(state, repo_url, token).await?;
    let entries = published_entries(state, app).await;
    let mut tx = state.db.begin().await?;
    // Repo khác thì bỏ các bản chưa phát hành của repo cũ; gói của chúng được ghi đè hoặc dọn ở
    // lần kiểm tới.
    sqlx::query(
        "INSERT INTO app_release_links (app_id, repository, token_enc, entries, created_by)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (app_id) DO UPDATE SET repository = $2, token_enc = $3, last_error = NULL,
             odd_tag = NULL, next_check_at = now()",
    )
    .bind(app)
    .bind(&repository)
    .bind(token.map(|t| state.data_key.encrypt_text(t, &token_aad(app))))
    .bind(entries)
    .bind(by)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    check_now(state, Some(app)).await?;
    audit::record(
        &state.db,
        Actor::Admin(by.to_owned()),
        "store_app.link",
        Some(app),
        None,
        json!({ "repository": repository }),
    )
    .await;
    Ok(())
}

/// Tệp chạy của bản đang phát hành, đọc từ kho TUF, để chọn sẵn cho bản mới.
async fn published_entries(state: &AppState, app: &str) -> Value {
    let mut out: BTreeMap<String, (Version, String)> = BTreeMap::new();
    if let Some(tuf) = &state.tuf {
        match storage::tuf_repo(state, tuf).published().await {
            Ok(list) => {
                for m in list.into_iter().map(|p| p.meta).filter(|m| m.app == app) {
                    if let (Ok(v), Some(entry)) = (Version::parse(&m.version), m.entry) {
                        if out.get(&m.platform).is_none_or(|(old, _)| *old < v) {
                            out.insert(m.platform, (v, entry));
                        }
                    }
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, app, "không đọc được tệp chạy của bản đang phát hành")
            }
        }
    }
    json!(out
        .into_iter()
        .map(|(p, (_, e))| (p, e))
        .collect::<BTreeMap<_, _>>())
}

// ---------------------------------------------------------------------------------------------
// Phát hành
// ---------------------------------------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct ReadyFile {
    platform: String,
    sha256: String,
    size_bytes: i64,
    storage_key: String,
    entries: Vec<String>,
    entry: Option<String>,
}

fn conflict(vi: impl Into<String>, en: impl Into<String>) -> DevError {
    problem(StatusCode::CONFLICT, "publish", vi, en)
}

/// Phát hành `version`: mọi nền tảng đã sẵn sàng và chưa phát hành, mỗi nền tảng một yêu cầu ký.
/// `chosen` là tệp chạy quản trị chọn theo nền tảng. Trả các nền tảng đã xếp hàng.
pub async fn publish(
    state: &AppState,
    by: &str,
    app: &str,
    version: &str,
    chosen: &BTreeMap<String, String>,
) -> DevResult<Vec<String>> {
    let mut tx = state.db.begin().await?;
    // Khóa liên kết: hai lần bấm cùng lúc chỉ xếp hàng một lần.
    let link: Option<Value> =
        sqlx::query_scalar("SELECT entries FROM app_release_links WHERE app_id = $1 FOR UPDATE")
            .bind(app)
            .fetch_optional(&mut *tx)
            .await?;
    let row: Option<(String, String, String, String)> = sqlx::query_as(
        "SELECT scan, scan_note, scan_note_en, notes FROM app_release_versions WHERE app_id = $1 AND version = $2",
    )
    .bind(app)
    .bind(version)
    .fetch_optional(&mut *tx)
    .await?;
    let (Some(mut entries), Some((scan, scan_note, scan_note_en, notes))) = (link, row) else {
        return Err(conflict(
            "Phiên bản này không còn trong danh sách.",
            "This version is no longer listed.",
        ));
    };
    match scan.as_str() {
        "pending" => {
            return Err(conflict(
                "Mã nguồn của phiên bản này chưa quét xong.",
                "The source code of this version has not been scanned yet.",
            ))
        }
        "blocked" => {
            return Err(conflict(
                format!("Không phát hành được: {scan_note}"),
                format!("Cannot publish: {scan_note_en}"),
            ))
        }
        _ => {}
    }
    let done: Vec<Released> =
        sqlx::query_as("SELECT version, platform, status FROM catalog_versions WHERE app_id = $1")
            .bind(app)
            .fetch_all(&mut *tx)
            .await?;
    let parsed = Version::parse(version).ok();
    if done.iter().any(|r| r.0 == version && r.2 != "released") {
        return Err(conflict(
            "Phiên bản này đã bị thu hồi.",
            "This version was withdrawn.",
        ));
    }
    if parsed < current_version(&done) {
        return Err(conflict(
            "Cửa hàng đã có phiên bản mới hơn.",
            "The Store already has a newer version.",
        ));
    }
    let files: Vec<ReadyFile> = sqlx::query_as(
        "SELECT f.platform, f.sha256, f.size_bytes, f.storage_key, f.entries, f.entry
         FROM app_release_files f WHERE f.app_id = $1 AND f.version = $2 AND f.status = 'ready'
           AND NOT EXISTS (SELECT 1 FROM catalog_versions v WHERE v.app_id = $1 AND v.version = $2
                           AND v.platform = f.platform)
           AND NOT EXISTS (SELECT 1 FROM tuf_jobs j WHERE j.id = f.job_id
                           AND j.status IN ('queued', 'running'))
         ORDER BY f.platform DESC",
    )
    .bind(app)
    .bind(version)
    .fetch_all(&mut *tx)
    .await?;
    if files.is_empty() {
        return Err(conflict(
            "Không có gói nào sẵn sàng để phát hành.",
            "No package is ready to publish.",
        ));
    }
    let value = catalog::merge_with_current(&state.db, json!({ "id": app }))
        .await
        .map_err(DevError::Upstream)?;
    let input = catalog::app_from_value(value).map_err(DevError::Upstream)?;
    catalog::check_launch(&state.db, app, &input)
        .await
        .map_err(|e| conflict(e.clone(), e))?;
    let icon = catalog::launch_icon(&state.db, &input).await?;
    let (intro, groups) = upcoming::parse_description(&input.description);
    let some = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
    let mut queued = Vec::new();
    for f in files {
        let entry = match chosen.get(&f.platform).filter(|e| !e.is_empty()) {
            Some(e) if f.entries.contains(e) => Some(e.clone()),
            Some(_) => None,
            None => f.entry.clone(),
        };
        let Some(entry) = entry else {
            return Err(conflict(
                format!("Chọn tệp chạy cho {}.", f.platform),
                format!("Choose the program file for {}.", f.platform),
            ));
        };
        let name = dev::target_name(app, version, &f.platform);
        let meta = feco_tuf::TargetMeta {
            app: app.to_owned(),
            version: version.to_owned(),
            platform: f.platform.clone(),
            title: some(&input.name),
            entry: Some(entry.clone()),
            client_id: some(&input.client_id),
            summary: some(&input.summary),
            category: some(&input.category),
            developer: some(&input.developer),
            description: some(&intro.join("\n")),
            features: groups
                .iter()
                .flat_map(|g| &g.items)
                .map(|i| match i.desc.as_str() {
                    "" => i.title.clone(),
                    d => format!("{}: {d}", i.title),
                })
                .collect(),
            release_notes: some(&notes),
            license: some(&input.license),
            released_at: Some(jiff::Timestamp::now().to_string()),
            icon: icon.clone(),
            ..Default::default()
        };
        let payload = tuf_queue::Payload {
            changes: vec![feco_tuf::Change::Publish {
                file: Default::default(),
                name: name.clone(),
                meta,
                length: Some(f.size_bytes as u64),
                sha256: Some(f.sha256.clone()),
                source: Some(f.storage_key.clone()),
            }],
            release: None,
            launch: Some(tuf_queue::LaunchHook {
                app: input.clone(),
                version: version.to_owned(),
                platform: f.platform.clone(),
                size_bytes: f.size_bytes as u64,
                tuf_target: name,
                changelog: notes.clone(),
            }),
        };
        let job = tuf_queue::enqueue(
            &mut *tx,
            tuf_queue::PUBLISH,
            &payload,
            &format!("admin:{by}"),
        )
        .await?;
        sqlx::query(
            "UPDATE app_release_files SET job_id = $4, entry = $5
             WHERE app_id = $1 AND version = $2 AND platform = $3",
        )
        .bind(app)
        .bind(version)
        .bind(&f.platform)
        .bind(job)
        .bind(&entry)
        .execute(&mut *tx)
        .await?;
        entries[&f.platform] = json!(entry);
        queued.push(f.platform);
    }
    sqlx::query("UPDATE app_release_links SET entries = $2 WHERE app_id = $1")
        .bind(app)
        .bind(&entries)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    state.tuf_queue.wake();
    audit::record(
        &state.db,
        Actor::Admin(by.to_owned()),
        "store_app.publish",
        Some(app),
        None,
        json!({ "version": version, "platforms": queued, "scan": scan }),
    )
    .await;
    Ok(queued)
}

// ---------------------------------------------------------------------------------------------
// Hiển thị
// ---------------------------------------------------------------------------------------------

/// Trạng thái một nền tảng của một phiên bản trên trang.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub platform: &'static str,
    /// `published`, `withdrawn`, `publishing`, `ready`, `pending`, `failed` hoặc `missing`.
    pub state: &'static str,
    pub error: Note,
    pub entries: Vec<String>,
    pub entry: String,
    pub changed: bool,
}

#[derive(Debug, Clone)]
pub struct VersionView {
    pub version: String,
    pub published_at: Option<OffsetDateTime>,
    pub scan: String,
    pub scan_note: Note,
    pub notes: String,
    pub odd_files: Vec<String>,
    pub cells: Vec<Cell>,
    /// Cũ hơn bản đang phát hành.
    pub old: bool,
}

impl VersionView {
    pub fn has(&self, state: &str) -> bool {
        self.cells.iter().any(|c| c.state == state)
    }

    /// Quản trị bấm phát hành được.
    pub fn can_publish(&self) -> bool {
        !self.old
            && self.has("ready")
            && !self.has("publishing")
            && !self.blocked()
            && self.scan != "pending"
    }

    pub fn blocked(&self) -> bool {
        self.scan == "blocked"
    }

    pub fn missing(&self) -> Vec<&'static str> {
        self.cells
            .iter()
            .filter(|c| c.state == "missing")
            .map(|c| c.platform)
            .collect()
    }

    /// Có điều cần báo dưới dòng của phiên bản.
    pub fn noted(&self) -> bool {
        !self.odd_files.is_empty()
            || !self.scan_note.vi.is_empty()
            || self
                .cells
                .iter()
                .any(|c| c.state == "missing" || c.changed || !c.error.vi.is_empty())
    }

    /// Chưa phát hành nền tảng nào.
    pub fn is_new(&self) -> bool {
        !self.old && !self.has("published") && !self.has("withdrawn")
    }
}

#[derive(sqlx::FromRow)]
struct FileRow {
    version: String,
    platform: String,
    status: String,
    error: String,
    error_en: String,
    entries: Vec<String>,
    entry: Option<String>,
    changed: bool,
    job_status: Option<String>,
    job_error: Option<String>,
}

/// Các phiên bản của app: đã phát hành và chưa phát hành, mới nhất trước.
pub async fn versions(state: &AppState, app: &str) -> sqlx::Result<Vec<VersionView>> {
    let done: Vec<(String, String, String, OffsetDateTime)> = sqlx::query_as(
        "SELECT version, platform, status, released_at FROM catalog_versions WHERE app_id = $1",
    )
    .bind(app)
    .fetch_all(&state.db)
    .await?;
    type Row = (
        String,
        Option<OffsetDateTime>,
        String,
        String,
        String,
        String,
        Vec<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT version, published_at, scan, scan_note, scan_note_en, notes, odd_files
         FROM app_release_versions WHERE app_id = $1",
    )
    .bind(app)
    .fetch_all(&state.db)
    .await?;
    let files: Vec<FileRow> = sqlx::query_as(
        "SELECT f.version, f.platform, f.status, f.error, f.error_en, f.entries, f.entry, f.changed,
                j.status AS job_status, j.last_error AS job_error
         FROM app_release_files f LEFT JOIN tuf_jobs j ON j.id = f.job_id WHERE f.app_id = $1",
    )
    .bind(app)
    .fetch_all(&state.db)
    .await?;
    let released: Vec<Released> = done
        .iter()
        .map(|d| (d.0.clone(), d.1.clone(), d.2.clone()))
        .collect();
    let current = current_version(&released);
    let mut names: BTreeSet<String> = rows.iter().map(|r| r.0.clone()).collect();
    names.extend(done.iter().map(|d| d.0.clone()));
    let mut out: Vec<VersionView> = names
        .into_iter()
        .map(|version| {
            let row = rows.iter().find(|r| r.0 == version);
            let cells = PLATFORMS
                .into_iter()
                .map(|platform| {
                    let catalog = done.iter().find(|d| d.0 == version && d.1 == platform);
                    let file = files
                        .iter()
                        .find(|f| f.version == version && f.platform == platform);
                    let job = file.and_then(|f| f.job_status.as_deref());
                    let (state, error) = match (catalog, file, job) {
                        (Some(c), ..) if c.2 == "released" => ("published", Note::default()),
                        (Some(_), ..) => ("withdrawn", Note::default()),
                        (None, _, Some("queued" | "running")) => ("publishing", Note::default()),
                        (None, Some(f), Some("failed" | "cancelled")) if f.status == "ready" => {
                            ("ready", raw(f.job_error.as_deref().unwrap_or_default()))
                        }
                        (None, Some(f), _) => (
                            match f.status.as_str() {
                                "ready" => "ready",
                                "failed" => "failed",
                                _ => "pending",
                            },
                            note(&f.error, &f.error_en),
                        ),
                        (None, None, _) => ("missing", Note::default()),
                    };
                    Cell {
                        platform,
                        state,
                        error,
                        entries: file.map(|f| f.entries.clone()).unwrap_or_default(),
                        entry: file.and_then(|f| f.entry.clone()).unwrap_or_default(),
                        changed: file.is_some_and(|f| f.changed),
                    }
                })
                .collect();
            VersionView {
                published_at: row
                    .and_then(|r| r.1)
                    .or_else(|| done.iter().filter(|d| d.0 == version).map(|d| d.3).min()),
                scan: row.map(|r| r.2.clone()).unwrap_or_default(),
                scan_note: row.map(|r| note(&r.3, &r.4)).unwrap_or_default(),
                notes: row.map(|r| r.5.clone()).unwrap_or_default(),
                odd_files: row.map(|r| r.6.clone()).unwrap_or_default(),
                old: Version::parse(&version).ok() < current,
                cells,
                version,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        Version::parse(&b.version)
            .ok()
            .cmp(&Version::parse(&a.version).ok())
    });
    Ok(out)
}

pub async fn link(state: &AppState, app: &str) -> sqlx::Result<Option<Link>> {
    sqlx::query_as(&format!(
        "SELECT {LINK_COLUMNS} FROM app_release_links WHERE app_id = $1"
    ))
    .bind(app)
    .fetch_optional(&state.db)
    .await
}

/// Lần đọc Cửa hàng dev gần nhất: (đang đọc hoặc sắp đọc, lúc đọc, lỗi).
pub async fn source_status(
    state: &AppState,
) -> sqlx::Result<(bool, Option<OffsetDateTime>, Option<String>)> {
    sqlx::query_as(
        "SELECT checking_at IS NOT NULL OR next_check_at <= now(), last_checked_at, last_error
         FROM app_release_source",
    )
    .fetch_one(&state.db)
    .await
}

/// App có ở Cửa hàng dev mà chưa có ở đây.
pub async fn imports(state: &AppState) -> sqlx::Result<Vec<feco_tuf::TargetMeta>> {
    let rows: Vec<sqlx::types::Json<feco_tuf::TargetMeta>> =
        sqlx::query_scalar("SELECT meta FROM app_release_imports ORDER BY app_id")
            .fetch_all(&state.db)
            .await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, files: &[&str]) -> Value {
        json!({
            "tag_name": tag, "draft": false, "body": "", "published_at": "2026-12-28T08:00:00Z",
            "assets": files.iter().map(|n| json!({
                "name": n, "url": format!("https://api.github.com/{n}"), "size": 1,
            })).collect::<Vec<_>>(),
        })
    }

    fn read(app: &str, releases: Vec<Value>) -> Vec<(String, Vec<&'static str>)> {
        read_releases(app, &Value::Array(releases))
            .0
            .into_iter()
            .map(|f| {
                (
                    f.version.to_string(),
                    f.files.iter().map(|x| x.platform).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn standard_names() {
        let list = Value::Array(vec![
            rel("nightly", &["vietmeet-1.3.0-windows-x64.zip"]),
            rel(
                "v1.2.0",
                &[
                    "vietmeet-1.2.0-windows-x64.zip",
                    "vietmeet-1.2.0-macos-arm64.zip",
                    "vietmeet-1.1.0-linux-x64.zip",
                    "VietMeet-Setup.exe",
                    "SHA256SUMS.txt",
                ],
            ),
            rel("v1.10.0-beta.1", &["vietmeet-1.10.0-beta.1-linux-x64.zip"]),
            rel("v1.2", &["vietmeet-1.2-linux-x64.zip"]),
        ]);
        let (found, odd_tag) = read_releases("vietmeet", &list);
        assert_eq!(odd_tag.as_deref(), Some("nightly"));
        assert_eq!(found.len(), 2, "v1.2 không đủ ba số");
        assert_eq!(
            found[0].version.to_string(),
            "1.10.0-beta.1",
            "mới nhất trước"
        );
        assert_eq!(found[1].files.len(), 2);
        assert_eq!(
            found[1].odd_files,
            ["vietmeet-1.1.0-linux-x64.zip", "VietMeet-Setup.exe"]
        );
    }

    /// Scenario "Tên cũ của app hiện có": tên release thật của các nhóm app tháng 12/2026.
    #[test]
    fn legacy_names() {
        let one = |app, tag, files: &[&str]| read(app, vec![rel(tag, files)]);
        let v = |s: &str, p: &[&'static str]| vec![(s.to_owned(), p.to_vec())];
        assert_eq!(
            one(
                "vietcalendar",
                "v0.4.1",
                &[
                    "VietCalendar-linux-x64-feco.zip",
                    "VietCalendar-windows-x64-feco.zip",
                    "VietCalendar-macos-arm64-feco.zip"
                ]
            ),
            v("0.4.1", &["linux-x64", "windows-x64", "macos-arm64"])
        );
        assert_eq!(
            one(
                "vietcell",
                "handoff-2026.12.17-cce5fcf",
                &["VietCell-v0.1.0-handoff.9-Windows-x64-worktree.zip"]
            ),
            v("0.1.0-handoff.9", &["windows-x64"])
        );
        assert_eq!(
            one(
                "vietpdf",
                "v0.2.6",
                &[
                    "vietpdf-0.2.6-macos-aarch64.dmg",
                    "vietpdf-0.2.6-macos-aarch64.zip",
                    "VietPDF-v0.2.6-linux-x64.zip",
                    "VietPDF-v0.2.6-windows-x64.zip"
                ]
            ),
            v("0.2.6", &["macos-arm64", "linux-x64", "windows-x64"])
        );
        // Gói Mac ở release riêng.
        assert_eq!(
            read(
                "vietmail",
                vec![
                    rel("v0.2.1-macos", &["VietMail-v0.2.1-macos-universal.zip"]),
                    rel("v0.2.1", &["VietMail-v0.2.1-windows-x64.zip"]),
                ]
            ),
            v("0.2.1", &["macos-arm64", "windows-x64"])
        );
        // VietNotion chưa có zip: thấy phiên bản, tệp là "không theo quy tắc".
        let (found, odd_tag) = read_releases(
            "vietnotion",
            &json!([rel("VietNotion-v1.8", &["VietNotion_1.8.0_x64_en-US.msi"])]),
        );
        assert_eq!(
            (found[0].version.to_string(), odd_tag),
            ("1.8.0".into(), None)
        );
        assert!(found[0].files.is_empty() && found[0].odd_files.len() == 1);
        assert_eq!(
            one("vietslide", "v0.3-beta", &["VietSlide-v0.3-beta-win64.zip"]),
            v("0.3.0-beta", &["windows-x64"])
        );
        // Khi nhóm app chuyển sang quy tắc chung thì tên mới được nhận ngay.
        assert_eq!(
            one(
                "vietpdf",
                "v0.3.0",
                &[
                    "VietPDF-v0.3.0-windows-x64.zip",
                    "vietpdf-0.3.0-windows-x64.zip"
                ]
            ),
            v("0.3.0", &["windows-x64"])
        );
    }

    #[test]
    fn wanted_versions() {
        let found = || {
            read_releases(
                "a",
                &Value::Array(vec![
                    rel("v2.0.0", &["a-2.0.0-windows-x64.zip"]),
                    rel(
                        "v1.1.0",
                        &["a-1.1.0-windows-x64.zip", "a-1.1.0-linux-x64.zip"],
                    ),
                    rel("v1.0.0", &["a-1.0.0-windows-x64.zip"]),
                ]),
            )
            .0
        };
        let r = |v: &str, p: &str, s: &str| (v.to_owned(), p.to_owned(), s.to_owned());
        let names = |released: &[Released]| {
            wanted(found(), released)
                .iter()
                .map(|f| (f.version.to_string(), f.files.len()))
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&[]).len(), 3);
        // Bản đang phát hành chỉ còn Linux; bản cũ hơn không chép.
        assert_eq!(
            names(&[r("1.1.0", "windows-x64", "released")]),
            [("2.0.0".into(), 1), ("1.1.0".into(), 1)]
        );
        // Bản đã thu hồi không quay lại.
        assert_eq!(
            names(&[
                r("1.1.0", "windows-x64", "released"),
                r("2.0.0", "windows-x64", "revoked")
            ]),
            [("1.1.0".into(), 1)]
        );
    }

    #[test]
    fn entries() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let list = s(&["App-1.1/bin/helper.exe", "App-1.1/VietPdf.exe"]);
        // Thư mục gốc đổi tên theo phiên bản: so phần cuối.
        assert_eq!(
            choose_entry(&list, "windows-x64", Some("App-1.0/VietPdf.exe"), "x").as_deref(),
            Some("App-1.1/VietPdf.exe")
        );
        assert_eq!(
            choose_entry(&list, "windows-x64", None, "vietpdf").as_deref(),
            Some("App-1.1/VietPdf.exe")
        );
        assert_eq!(choose_entry(&list, "windows-x64", None, "khac"), None);
        assert_eq!(
            choose_entry(
                &s(&["d/A.app/Contents/MacOS/A", "d/A.app/Contents/MacOS/b"]),
                "macos-arm64",
                Some("c/A.app/Contents/MacOS/b"),
                "a"
            )
            .as_deref(),
            Some("d/A.app/Contents/MacOS/b")
        );
    }

    #[test]
    fn notes_are_plain_text() {
        assert_eq!(
            clean_notes(
                "## Mới\r\n\r\n- **Họp** với [khách](https://x.y)\n```\nmã\n```\n* `sửa` lỗi"
            ),
            "Mới\n• Họp với khách\n• sửa lỗi"
        );
        let long = clean_notes(&"chữ ".repeat(2000));
        assert!(long.chars().count() <= MAX_NOTES + 1 && long.ends_with('…'));
    }
}
