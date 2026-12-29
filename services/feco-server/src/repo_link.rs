//! Liên kết repo của app (thay đổi repo-linked-submission; spec repo-linked-submission).
//!
//! - **Hộp thoại "Nộp app"** ([`submit_new`]): URL repo (GitHub, GitLab, Azure DevOps), token chỉ
//!   đọc tùy chọn, nhánh đích, mẫu tên tệp release, gói cho mỗi nền tảng, tên và mô tả. Máy chủ đọc
//!   `f-app.toml` ở đầu nhánh, tạo app, liên kết và phiên bản đầu rồi gửi duyệt.
//! - **Theo dõi** ([`poll_due`]): mỗi liên kết được hỏi 15 phút một lần (hoặc ngay khi có webhook,
//!   [`webhook`]). Release mới trên nhánh đích thành phiên bản mới, qua đúng luồng kiểm duyệt như
//!   phiên bản nộp tay; commit mới không kèm release chỉ được quét mã nguồn (quét sớm).
//! - **Gọi nhà cung cấp** ([`RepoClient`]) bằng API HTTP, không chạy `git` (design L1). Mọi yêu cầu
//!   đi qua [`fetcher`]: bộ phân giải DNS chỉ trả địa chỉ công cộng (chặn SSRF, kể cả DNS
//!   rebinding), URL có IP trực tiếp cũng được kiểm, ở mỗi bước chuyển hướng.
//! - **Token** mã hóa khi lưu (AAD `repo-token:<id>`), chỉ gửi tới máy API của chính repo, không
//!   bao giờ hiện lại hay ghi vào nhật ký.

use std::{
    collections::HashSet,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::Path,
    sync::Arc,
    time::Duration,
};

use axum::{
    body::Bytes,
    extract::{Path as UrlPath, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use feco_codescan::{
    fetch::{self, Fetcher},
    FetchError, RepoAuth, ScanOptions,
};
use feco_config::RepoConfig;
use feco_manifest::Manifest;
use hmac::{Hmac, KeyInit, Mac};
use reqwest::Url;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    audit::{self, Actor},
    developer::{self as dev, problem, DevApp, DevError, DevResult, Membership},
    notifications::{self, Category, Note},
    storage::TempFile,
    store::Db,
    AppState,
};

/// Khoảng giữa hai lần hỏi một liên kết.
pub const POLL_MINUTES: i64 = 15;
/// Khoảng tối thiểu giữa hai lần webhook kích hoạt việc hỏi.
pub const HOOK_GAP_SECS: i64 = 30;
/// Số liên kết tối đa mỗi lượt của worker.
const BATCH: i64 = 20;
/// Tệp manifest ở gốc repo.
pub const MANIFEST_FILE: &str = "f-app.toml";
/// Địa chỉ chuyển hướng mặc định của app tạo bằng hộp thoại (loopback, PKCE); nhà phát triển sửa
/// được ở trang app.
pub const DEFAULT_REDIRECT: &str = "http://127.0.0.1/callback";

// ---------------------------------------------------------------------------------------------
// URL repo
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    GitHub,
    GitLab,
    Azure,
}

impl Provider {
    pub fn as_str(self) -> &'static str {
        match self {
            Provider::GitHub => "github",
            Provider::GitLab => "gitlab",
            Provider::Azure => "azure",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "github" => Some(Provider::GitHub),
            "gitlab" => Some(Provider::GitLab),
            "azure" => Some(Provider::Azure),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::GitHub => "GitHub",
            Provider::GitLab => "GitLab",
            Provider::Azure => "Azure DevOps",
        }
    }

    /// Nhà cung cấp có release kèm tệp (GitHub, GitLab); Azure DevOps chỉ có tag.
    pub fn has_assets(self) -> bool {
        self != Provider::Azure
    }
}

/// Repo đã chuẩn hóa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRef {
    pub provider: Provider,
    /// URL hiển thị, ví dụ `https://github.com/acme/app`.
    pub repository: String,
    /// Gốc API: `https://api.github.com`, `https://<máy>/api/v4`, `https://dev.azure.com/<tổ chức>`.
    pub api_base: String,
    /// `owner/repo` (GitHub), `nhóm/.../repo` (GitLab), `<dự án>/<repo>` (Azure DevOps).
    pub project_ref: String,
}

fn invalid_field(code: &'static str, vi: impl Into<String>, en: impl Into<String>) -> DevError {
    problem(StatusCode::UNPROCESSABLE_ENTITY, code, vi, en)
}

/// Trường của hộp thoại mà một mã lỗi nói tới (để hiện lỗi cạnh trường đó).
pub fn field_of(code: &str) -> &'static str {
    match code {
        "invalid_repo_url" | "repo_not_public" | "repo_unreachable" => "repo_url",
        "repo_auth" => "token",
        "invalid_branch" | "branch_not_found" => "branch",
        "invalid_asset_pattern" => "asset_pattern",
        "invalid_name" | "name_mismatch" => "name",
        "invalid_description" => "description",
        "missing_package" | "unknown_platform" | "invalid_package" | "package_too_large" => {
            "packages"
        }
        "manifest_not_found" | "invalid_manifest" | "invalid_app_id" => "manifest",
        _ => "",
    }
}

fn bad_url() -> DevError {
    invalid_field(
        "invalid_repo_url",
        "URL repo phải là repo GitHub (https://github.com/<chủ>/<repo>), GitLab (https://<máy>/<nhóm>/<repo>) hoặc Azure DevOps (https://dev.azure.com/<tổ chức>/<dự án>/_git/<repo>).",
        "The repository URL must be a GitHub (https://github.com/<owner>/<repo>), GitLab (https://<host>/<group>/<repo>) or Azure DevOps (https://dev.azure.com/<org>/<project>/_git/<repo>) repository.",
    )
}

/// Giải mã `%XX` trong một đoạn đường dẫn URL.
fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Tên một đoạn đường dẫn repo: chữ, số, `.`, `-`, `_` (Azure cho thêm dấu cách trong tên dự án).
fn valid_segment(s: &str, allow_space: bool) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s != "."
        && s != ".."
        && s.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') || (allow_space && c == ' ')
        })
}

fn loopback_host(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        None => false,
    }
}

/// Chuẩn hóa URL repo (spec "Nhà cung cấp repo"). Chỉ nhận HTTPS; `http://127.0.0.1` chỉ khi
/// `allow_loopback` (dev, kiểm thử).
/// Azure DevOps tạm tắt (`FECO_REPO_AZURE_DEVOPS`, thay đổi disable-azure-devops-repos).
fn azure_disabled() -> DevError {
    invalid_field("invalid_repo_url", AZURE_OFF_VI, AZURE_OFF_EN)
}

const AZURE_OFF_VI: &str = "Tạm chưa nhận repo Azure DevOps; dùng repo GitHub hoặc GitLab.";
const AZURE_OFF_EN: &str =
    "Azure DevOps repositories are not accepted for now; use a GitHub or GitLab repository.";

pub fn parse_repo_url(cfg: &RepoConfig, raw: &str) -> DevResult<RepoRef> {
    let raw = raw.trim();
    if raw.starts_with("git@") || raw.starts_with("ssh://") || raw.starts_with("git://") {
        return Err(invalid_field(
            "invalid_repo_url",
            "Chỉ nhận URL HTTPS của repo, không nhận URL SSH.",
            "Only HTTPS repository URLs are accepted, not SSH URLs.",
        ));
    }
    let url = Url::parse(raw).map_err(|_| bad_url())?;
    match url.scheme() {
        "https" => {}
        "http" if cfg.allow_loopback && loopback_host(&url) => {}
        "http" => {
            return Err(invalid_field(
                "invalid_repo_url",
                "Chỉ nhận URL HTTPS của repo.",
                "Only HTTPS repository URLs are accepted.",
            ))
        }
        _ => return Err(bad_url()),
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(invalid_field(
            "invalid_repo_url",
            "Không ghi tên đăng nhập hay token trong URL repo; dùng ô token.",
            "Don't put a user name or token in the repository URL; use the token field.",
        ));
    }
    let host = url.host_str().ok_or_else(bad_url)?.to_ascii_lowercase();
    let segments: Vec<String> = url
        .path_segments()
        .map(|s| {
            s.filter(|p| !p.is_empty())
                .map(|p| percent_decode(p).unwrap_or_default())
                .collect()
        })
        .unwrap_or_default();
    let strip_git = |s: &str| s.strip_suffix(".git").unwrap_or(s).to_owned();
    match host.as_str() {
        "github.com" | "www.github.com" => {
            let [owner, repo, ..] = segments.as_slice() else {
                return Err(bad_url());
            };
            let repo = strip_git(repo);
            if !valid_segment(owner, false) || !valid_segment(&repo, false) {
                return Err(bad_url());
            }
            Ok(RepoRef {
                provider: Provider::GitHub,
                repository: format!("https://github.com/{owner}/{repo}"),
                api_base: cfg.github_api_url.as_str().trim_end_matches('/').to_owned(),
                project_ref: format!("{owner}/{repo}"),
            })
        }
        "dev.azure.com" => {
            if !cfg.azure_devops {
                return Err(azure_disabled());
            }
            let [org, project, git, repo, ..] = segments.as_slice() else {
                return Err(bad_url());
            };
            let repo = strip_git(repo);
            if git != "_git"
                || !valid_segment(org, false)
                || !valid_segment(project, true)
                || !valid_segment(&repo, true)
            {
                return Err(bad_url());
            }
            let encode = |s: &str| s.replace(' ', "%20");
            Ok(RepoRef {
                provider: Provider::Azure,
                repository: format!(
                    "https://dev.azure.com/{org}/{}/_git/{}",
                    encode(project),
                    encode(&repo)
                ),
                api_base: format!(
                    "{}/{org}",
                    cfg.azure_devops_url.as_str().trim_end_matches('/')
                ),
                project_ref: format!("{project}/{repo}"),
            })
        }
        _ => {
            // GitLab (gitlab.com hoặc tự cài): đường dẫn đến trước `/-/` là nhóm/.../repo.
            let path: Vec<&String> = segments.iter().take_while(|s| *s != "-").collect();
            if path.len() < 2 || path.len() > 20 {
                return Err(bad_url());
            }
            let mut parts: Vec<String> = path.iter().map(|s| s.to_string()).collect();
            let last = parts.len() - 1;
            parts[last] = strip_git(&parts[last]);
            if !parts.iter().all(|p| valid_segment(p, false)) {
                return Err(bad_url());
            }
            let origin = match url.port() {
                Some(port) => format!("{}://{host}:{port}", url.scheme()),
                None => format!("{}://{host}", url.scheme()),
            };
            let project_ref = parts.join("/");
            Ok(RepoRef {
                provider: Provider::GitLab,
                repository: format!("{origin}/{project_ref}"),
                api_base: format!("{origin}/api/v4"),
                project_ref,
            })
        }
    }
}

/// Tên nhánh hợp lệ (tập con an toàn của quy tắc ref của git).
pub fn valid_branch(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 200
        && !b.starts_with(['-', '/', '.'])
        && !b.ends_with(['/', '.'])
        && !b.contains("..")
        && !b.contains("//")
        && !b.ends_with(".lock")
        && b.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
}

/// Mẫu tên tệp release: phải có `{version}`; chỉ chữ, số, `.`, `-`, `_`, `+` và các ô
/// `{app}`, `{version}`, `{platform}`.
pub fn valid_asset_pattern(p: &str) -> bool {
    if p.is_empty() || p.len() > 200 || !p.contains("{version}") {
        return false;
    }
    let rest = p
        .replace("{app}", "")
        .replace("{version}", "")
        .replace("{platform}", "");
    rest.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
}

/// Tên tệp release của một nền tảng theo mẫu.
pub fn asset_name(pattern: &str, app: &str, version: &str, platform: &str) -> String {
    pattern
        .replace("{app}", app)
        .replace("{version}", version)
        .replace("{platform}", platform)
}

/// Phiên bản SemVer từ tên tag (`v1.2.3` hoặc `1.2.3`).
pub fn tag_version(tag: &str) -> Option<semver::Version> {
    semver::Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()
}

// ---------------------------------------------------------------------------------------------
// Chặn SSRF
// ---------------------------------------------------------------------------------------------

/// Địa chỉ được phép gọi: địa chỉ công cộng; loopback chỉ khi `allow_loopback`.
pub fn ip_allowed(ip: IpAddr, allow_loopback: bool) -> bool {
    match ip {
        IpAddr::V4(v4) => v4_allowed(v4, allow_loopback),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return v4_allowed(v4, allow_loopback);
            }
            if v6.is_loopback() {
                return allow_loopback;
            }
            let s = v6.segments();
            let nat64 = s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0, 0, 0, 0];
            if nat64 {
                let v4 =
                    Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8);
                return v4_allowed(v4, false);
            }
            !(v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // fc00::/7 địa chỉ nội bộ
                || (s[0] & 0xffc0) == 0xfe80 // fe80::/10 link-local
                || (s[0] & 0xffc0) == 0xfec0 // fec0::/10 site-local cũ
                || (s[0] == 0x2001 && s[1] == 0x0db8) // tài liệu
                || (s[0] == 0x2001 && s[1] < 0x0200) // 2001::/23 dành riêng
                || s[0] == 0x0100 && s[1..4] == [0, 0, 0]) // 100::/64 bỏ đi
        }
    }
}

fn v4_allowed(ip: Ipv4Addr, allow_loopback: bool) -> bool {
    if ip.is_loopback() {
        return allow_loopback;
    }
    let o = ip.octets();
    !(ip.is_unspecified()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0xc0) == 64) // 100.64.0.0/10 CGNAT
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0.0/24
        || (o[0] == 198 && (o[1] & 0xfe) == 18) // 198.18.0.0/15
        || o[0] >= 240)
}

/// Bộ phân giải DNS chỉ trả địa chỉ được phép (chặn cả DNS rebinding vì kết nối dùng chính các
/// địa chỉ đã kiểm).
struct SafeResolver {
    allow_loopback: bool,
}

impl reqwest::dns::Resolve for SafeResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let allow_loopback = self.allow_loopback;
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await?
                .filter(|a| ip_allowed(a.ip(), allow_loopback))
                .collect();
            if addrs.is_empty() {
                return Err(format!("{host} không trỏ tới địa chỉ công cộng").into());
            }
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// Client cho mọi lời gọi tới máy repo: DNS an toàn, kiểm IP trực tiếp và scheme ở mỗi bước.
pub fn fetcher(cfg: &RepoConfig) -> Result<Fetcher, String> {
    let allow_loopback = cfg.allow_loopback;
    let guard = move |url: &Url| -> Result<(), String> {
        match url.scheme() {
            "https" => {}
            "http" if allow_loopback && loopback_host(url) => {}
            other => return Err(format!("scheme {other} không được phép")),
        }
        let ip = match url.host() {
            Some(url::Host::Ipv4(ip)) => Some(IpAddr::V4(ip)),
            Some(url::Host::Ipv6(ip)) => Some(IpAddr::V6(ip)),
            Some(url::Host::Domain(_)) => None,
            None => return Err("URL không có máy".into()),
        };
        match ip {
            Some(ip) if !ip_allowed(ip, allow_loopback) => {
                Err(format!("{ip} không phải địa chỉ công cộng"))
            }
            _ => Ok(()),
        }
    };
    Fetcher::new(
        reqwest::Client::builder()
            .timeout(Duration::from_secs(600))
            .connect_timeout(Duration::from_secs(15))
            .dns_resolver(Arc::new(SafeResolver { allow_loopback })),
        Some(Arc::new(guard)),
    )
}

/// Kiểm trước (khi nộp) rằng máy API của repo trỏ tới địa chỉ công cộng, để báo lỗi rõ ràng
/// (scenario "URL nội bộ bị chặn"). Lời gọi thật vẫn qua [`fetcher`].
pub async fn check_public_host(cfg: &RepoConfig, repo: &RepoRef) -> DevResult<()> {
    let url = Url::parse(&repo.api_base).map_err(|_| bad_url())?;
    let host = url.host_str().unwrap_or_default().to_owned();
    let port = url.port_or_known_default().unwrap_or(443);
    let not_public = || {
        invalid_field(
            "repo_not_public",
            "URL repo phải trỏ tới máy chủ công cộng.",
            "The repository URL must point to a public server.",
        )
    };
    let addrs: Vec<SocketAddr> = match url.host() {
        Some(url::Host::Ipv4(ip)) => vec![SocketAddr::new(IpAddr::V4(ip), port)],
        Some(url::Host::Ipv6(ip)) => vec![SocketAddr::new(IpAddr::V6(ip), port)],
        _ => tokio::net::lookup_host((host.as_str(), port))
            .await
            .map_err(|_| {
                invalid_field(
                    "repo_unreachable",
                    format!("Không phân giải được tên máy {host}."),
                    format!("Could not resolve the host name {host}."),
                )
            })?
            .collect(),
    };
    if addrs.is_empty()
        || addrs
            .iter()
            .any(|a| !ip_allowed(a.ip(), cfg.allow_loopback))
    {
        return Err(not_public());
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Gọi nhà cung cấp
// ---------------------------------------------------------------------------------------------

/// Lỗi khi gọi nhà cung cấp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoError {
    /// 404: repo, nhánh hay tệp không có (hoặc token không thấy được repo).
    NotFound,
    /// 401/403: token sai, hết hạn hay thiếu quyền.
    Auth(u16),
    /// Lỗi mạng, 5xx, 429: thử lại lần sau.
    Retry(String),
    /// Lỗi khác (phản hồi lạ, địa chỉ bị chặn, quá lớn).
    Failed(String),
}

impl std::fmt::Display for RepoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RepoError::NotFound => write!(f, "không tìm thấy (HTTP 404)"),
            RepoError::Auth(code) => write!(f, "token không được chấp nhận (HTTP {code})"),
            RepoError::Retry(e) => write!(f, "lỗi tạm thời: {e}"),
            RepoError::Failed(e) => write!(f, "{e}"),
        }
    }
}

impl From<FetchError> for RepoError {
    fn from(e: FetchError) -> Self {
        match e {
            FetchError::Network(e) => RepoError::Retry(e),
            FetchError::Status(404) => RepoError::NotFound,
            FetchError::Status(code @ (401 | 403)) => RepoError::Auth(code),
            FetchError::Status(code) => RepoError::Failed(format!("HTTP {code}")),
            FetchError::TooLarge(n) => RepoError::Failed(format!("lớn hơn {n} byte")),
            FetchError::Io(e) | FetchError::Blocked(e) => RepoError::Failed(e),
        }
    }
}

/// Tệp đính kèm của một release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    /// GitHub: URL API, tải với `Accept: application/octet-stream`.
    pub octet: bool,
}

/// Một release (GitHub, GitLab) hay tag (Azure DevOps).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub version: semver::Version,
    /// Commit của tag; GitHub không trả trong danh sách release, xem [`RepoClient::tag_commit`].
    pub commit: Option<String>,
    pub assets: Vec<Asset>,
}

/// Client của một repo.
pub struct RepoClient<'a> {
    fetcher: &'a Fetcher,
    pub repo: RepoRef,
    auth: Option<RepoAuth>,
}

impl<'a> RepoClient<'a> {
    /// `token` của nhà phát triển; repo GitHub không có token thì dùng token của nền tảng (nếu có).
    pub fn new(state: &'a AppState, repo: RepoRef, token: Option<&str>) -> Self {
        let token = token.map(str::to_owned).or_else(|| match repo.provider {
            Provider::GitHub => state.repo.github_token.clone(),
            _ => None,
        });
        Self::with(&state.repo_fetcher, repo, token.as_deref())
    }

    pub fn with(fetcher: &'a Fetcher, repo: RepoRef, token: Option<&str>) -> Self {
        let auth = token.and_then(|t| match repo.provider {
            Provider::GitHub => RepoAuth::github(t),
            Provider::GitLab => RepoAuth::gitlab(t),
            Provider::Azure => RepoAuth::azure(t),
        });
        RepoClient {
            fetcher,
            repo,
            auth,
        }
    }

    fn url(&self, segments: &[&str]) -> Result<Url, RepoError> {
        let (owner_or_project, repo) = self
            .repo
            .project_ref
            .split_once('/')
            .unwrap_or((&self.repo.project_ref, ""));
        let mut all: Vec<&str> = Vec::new();
        match self.repo.provider {
            Provider::GitHub => all.extend(["repos", owner_or_project, repo]),
            Provider::GitLab => all.extend(["projects", self.repo.project_ref.as_str()]),
            Provider::Azure => {
                // Tên dự án có thể có `/`? Không: Azure không cho, nên tách ở `/` đầu là đúng.
                all.extend([owner_or_project, "_apis", "git", "repositories", repo])
            }
        }
        all.extend(segments);
        fetch::api_url(&self.repo.api_base, &all).map_err(RepoError::from)
    }

    fn azure_query(url: &mut Url) {
        url.query_pairs_mut().append_pair("api-version", "7.1");
    }

    async fn send(&self, url: &Url, accept: Option<&str>) -> Result<reqwest::Response, RepoError> {
        let res = fetch::get(self.fetcher, url.as_str(), self.auth.as_ref(), accept).await?;
        let status = res.status().as_u16();
        match status {
            200..=299 => Ok(res),
            404 => Err(RepoError::NotFound),
            401 | 403 => {
                // GitHub trả 403 khi hết hạn mức API: lỗi tạm thời, không phải token sai.
                let limited = res
                    .headers()
                    .get("x-ratelimit-remaining")
                    .is_some_and(|v| v.as_bytes() == b"0");
                if limited {
                    Err(RepoError::Retry("hết hạn mức API".into()))
                } else {
                    Err(RepoError::Auth(status))
                }
            }
            429 | 500..=599 => Err(RepoError::Retry(format!("HTTP {status}"))),
            // Azure DevOps chuyển về trang đăng nhập (203 hoặc 3xx đã theo) khi token sai.
            _ => Err(RepoError::Failed(format!("HTTP {status}"))),
        }
    }

    async fn json(&self, url: &Url) -> Result<Value, RepoError> {
        let res = self.send(url, Some("application/json")).await?;
        if res.status().as_u16() == 203 {
            // Azure DevOps: 203 kèm trang đăng nhập HTML khi token không hợp lệ.
            return Err(RepoError::Auth(203));
        }
        let text = res
            .text()
            .await
            .map_err(|e| RepoError::Retry(e.without_url().to_string()))?;
        serde_json::from_str(&text)
            .map_err(|_| RepoError::Failed("phản hồi không phải JSON".into()))
    }

    /// Commit đầu nhánh; `None` khi nhánh không có.
    pub async fn head(&self, branch: &str) -> Result<Option<String>, RepoError> {
        let result = match self.repo.provider {
            Provider::GitHub => {
                let v = self.json(&self.url(&["branches", branch])?).await;
                v.map(|v| v["commit"]["sha"].as_str().map(str::to_owned))
            }
            Provider::GitLab => {
                let v = self
                    .json(&self.url(&["repository", "branches", branch])?)
                    .await;
                v.map(|v| v["commit"]["id"].as_str().map(str::to_owned))
            }
            Provider::Azure => {
                let mut url = self.url(&["refs"])?;
                url.query_pairs_mut()
                    .append_pair("filter", &format!("heads/{branch}"));
                Self::azure_query(&mut url);
                let full = format!("refs/heads/{branch}");
                self.json(&url).await.map(|v| {
                    v["value"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|r| r["name"] == full.as_str())
                        .and_then(|r| r["objectId"].as_str().map(str::to_owned))
                })
            }
        };
        match result {
            Ok(Some(c)) if feco_codescan::archive::valid_commit(&c) => {
                Ok(Some(c.to_ascii_lowercase()))
            }
            Ok(Some(_)) => Err(RepoError::Failed("mã commit lạ".into())),
            Ok(None) | Err(RepoError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Nội dung một tệp ở gốc repo tại `commit`; `None` khi không có. Tối đa 1 MB.
    pub async fn file(&self, commit: &str, path: &str) -> Result<Option<String>, RepoError> {
        let (url, accept) = match self.repo.provider {
            Provider::GitHub => {
                let mut url = self.url(&["contents", path])?;
                url.query_pairs_mut().append_pair("ref", commit);
                (url, "application/vnd.github.raw")
            }
            Provider::GitLab => {
                let mut url = self.url(&["repository", "files", path, "raw"])?;
                url.query_pairs_mut().append_pair("ref", commit);
                (url, "text/plain")
            }
            Provider::Azure => {
                let mut url = self.url(&["items"])?;
                url.query_pairs_mut()
                    .append_pair("path", &format!("/{path}"))
                    .append_pair("versionDescriptor.versionType", "commit")
                    .append_pair("versionDescriptor.version", commit)
                    .append_pair("$format", "octetStream");
                Self::azure_query(&mut url);
                (url, "application/octet-stream")
            }
        };
        let res = match self.send(&url, Some(accept)).await {
            Ok(res) => res,
            Err(RepoError::NotFound) => return Ok(None),
            Err(e) => return Err(e),
        };
        if res.content_length().is_some_and(|n| n > 1024 * 1024) {
            return Err(RepoError::Failed(format!("{path} lớn hơn 1 MB")));
        }
        let bytes = res
            .bytes()
            .await
            .map_err(|e| RepoError::Retry(e.without_url().to_string()))?;
        if bytes.len() > 1024 * 1024 {
            return Err(RepoError::Failed(format!("{path} lớn hơn 1 MB")));
        }
        String::from_utf8(bytes.to_vec())
            .map(Some)
            .map_err(|_| RepoError::Failed(format!("{path} không phải UTF-8")))
    }

    /// Danh sách release dạng JSON của GitHub, mới nhất trước (thay đổi admin-app-releases: cần cả
    /// ghi chú, kích thước và SHA-256 của tệp).
    pub(crate) async fn github_releases(&self) -> Result<Value, RepoError> {
        let mut url = self.url(&["releases"])?;
        url.query_pairs_mut().append_pair("per_page", "30");
        self.json(&url).await
    }

    /// Release (GitHub, GitLab; bỏ bản nháp) hoặc tag (Azure DevOps) có tên là phiên bản SemVer,
    /// tối đa 30 mục mới nhất.
    pub async fn releases(&self) -> Result<Vec<Release>, RepoError> {
        let mut out = Vec::new();
        match self.repo.provider {
            Provider::GitHub => {
                let mut url = self.url(&["releases"])?;
                url.query_pairs_mut().append_pair("per_page", "30");
                let v = self.json(&url).await?;
                for r in v.as_array().into_iter().flatten() {
                    if r["draft"].as_bool() == Some(true) {
                        continue;
                    }
                    let tag = r["tag_name"].as_str().unwrap_or_default();
                    let Some(version) = tag_version(tag) else {
                        continue;
                    };
                    let assets = r["assets"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|a| {
                            Some(Asset {
                                name: a["name"].as_str()?.to_owned(),
                                url: a["url"].as_str()?.to_owned(),
                                octet: true,
                            })
                        })
                        .collect();
                    out.push(Release {
                        tag: tag.to_owned(),
                        version,
                        commit: None,
                        assets,
                    });
                }
            }
            Provider::GitLab => {
                let mut url = self.url(&["releases"])?;
                url.query_pairs_mut().append_pair("per_page", "30");
                let v = self.json(&url).await?;
                for r in v.as_array().into_iter().flatten() {
                    let tag = r["tag_name"].as_str().unwrap_or_default();
                    let Some(version) = tag_version(tag) else {
                        continue;
                    };
                    let assets = r["assets"]["links"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|a| {
                            let url = a["direct_asset_url"]
                                .as_str()
                                .or_else(|| a["url"].as_str())?;
                            Some(Asset {
                                name: a["name"].as_str()?.to_owned(),
                                url: url.to_owned(),
                                octet: false,
                            })
                        })
                        .collect();
                    out.push(Release {
                        tag: tag.to_owned(),
                        version,
                        commit: r["commit"]["id"].as_str().map(|c| c.to_ascii_lowercase()),
                        assets,
                    });
                }
            }
            Provider::Azure => {
                let mut url = self.url(&["refs"])?;
                url.query_pairs_mut()
                    .append_pair("filter", "tags/")
                    .append_pair("peelTags", "true");
                Self::azure_query(&mut url);
                let v = self.json(&url).await?;
                for r in v["value"].as_array().into_iter().flatten() {
                    let Some(tag) = r["name"]
                        .as_str()
                        .and_then(|n| n.strip_prefix("refs/tags/"))
                    else {
                        continue;
                    };
                    let Some(version) = tag_version(tag) else {
                        continue;
                    };
                    // Tag có chú thích: `peeledObjectId` là commit; tag nhẹ: `objectId`.
                    let commit = r["peeledObjectId"]
                        .as_str()
                        .or_else(|| r["objectId"].as_str())
                        .map(|c| c.to_ascii_lowercase());
                    out.push(Release {
                        tag: tag.to_owned(),
                        version,
                        commit,
                        assets: Vec::new(),
                    });
                }
                out.sort_by(|a, b| b.version.cmp(&a.version));
                out.truncate(30);
            }
        }
        Ok(out)
    }

    /// Commit của một tag (GitHub).
    pub async fn tag_commit(&self, release: &Release) -> Result<String, RepoError> {
        if let Some(c) = &release.commit {
            return Ok(c.clone());
        }
        let v = self.json(&self.url(&["commits", &release.tag])?).await?;
        v["sha"]
            .as_str()
            .filter(|c| feco_codescan::archive::valid_commit(c))
            .map(|c| c.to_ascii_lowercase())
            .ok_or_else(|| RepoError::Failed("không đọc được commit của tag".into()))
    }

    /// `commit` nằm trong lịch sử nhánh `branch` (đầu nhánh là `head`).
    pub async fn contains(
        &self,
        commit: &str,
        branch: &str,
        head: &str,
    ) -> Result<bool, RepoError> {
        if commit == head {
            return Ok(true);
        }
        match self.repo.provider {
            Provider::GitHub => {
                // base...head: "ahead"/"identical" nghĩa là nhánh chứa commit.
                let v = self
                    .json(&self.url(&["compare", &format!("{commit}...{branch}")])?)
                    .await?;
                Ok(matches!(v["status"].as_str(), Some("ahead" | "identical")))
            }
            Provider::GitLab => {
                let mut url = self.url(&["repository", "merge_base"])?;
                url.query_pairs_mut()
                    .append_pair("refs[]", commit)
                    .append_pair("refs[]", branch);
                let v = self.json(&url).await?;
                Ok(v["id"]
                    .as_str()
                    .is_some_and(|id| id.eq_ignore_ascii_case(commit)))
            }
            Provider::Azure => {
                let mut url = self.url(&["commits", commit, "mergebases"])?;
                url.query_pairs_mut()
                    .append_pair("otherCommitId", head)
                    .append_pair("api-version", "7.1-preview.1");
                let v = self.json(&url).await?;
                Ok(v["value"].as_array().into_iter().flatten().any(|b| {
                    b["commitId"]
                        .as_str()
                        .is_some_and(|id| id.eq_ignore_ascii_case(commit))
                }))
            }
        }
    }

    /// Tải mã nguồn tại `commit` (zip) vào `dest`.
    pub async fn archive(&self, commit: &str, dest: &Path, max: u64) -> Result<u64, FetchError> {
        let (first, rest) = self
            .repo
            .project_ref
            .split_once('/')
            .unwrap_or((&self.repo.project_ref, ""));
        match self.repo.provider {
            Provider::GitHub => {
                fetch::download_github_api_zip(
                    self.fetcher,
                    &self.repo.api_base,
                    first,
                    rest,
                    commit,
                    self.auth.as_ref(),
                    dest,
                    max,
                )
                .await
            }
            Provider::GitLab => {
                fetch::download_gitlab_zip(
                    self.fetcher,
                    &self.repo.api_base,
                    &self.repo.project_ref,
                    commit,
                    self.auth.as_ref(),
                    dest,
                    max,
                )
                .await
            }
            Provider::Azure => {
                fetch::download_azure_zip(
                    self.fetcher,
                    &self.repo.api_base,
                    first,
                    rest,
                    commit,
                    self.auth.as_ref(),
                    dest,
                    max,
                )
                .await
            }
        }
    }

    /// Tải một tệp release vào `dest`. Token chỉ đi kèm khi tệp nằm trên chính máy API.
    pub async fn asset(&self, asset: &Asset, dest: &Path, max: u64) -> Result<u64, FetchError> {
        let accept = asset.octet.then_some("application/octet-stream");
        fetch::download(
            self.fetcher,
            &asset.url,
            self.auth.as_ref(),
            accept,
            dest,
            max,
        )
        .await
    }
}

// ---------------------------------------------------------------------------------------------
// Liên kết trong CSDL
// ---------------------------------------------------------------------------------------------

#[derive(sqlx::FromRow, Clone)]
pub struct Link {
    pub id: Uuid,
    pub app_id: String,
    pub provider: String,
    pub repository: String,
    pub api_base: String,
    pub project_ref: String,
    pub branch: String,
    pub asset_pattern: Option<String>,
    pub token_enc: Option<String>,
    pub webhook_secret_enc: String,
    pub state: String,
    pub last_commit: Option<String>,
    pub last_release: Option<String>,
    pub processed_tags: Vec<String>,
    pub last_checked_at: Option<OffsetDateTime>,
    pub last_error: Option<String>,
    pub commit_scan: Option<Value>,
    pub created_by: Uuid,
}

const LINK_COLUMNS: &str = "id, app_id, provider, repository, api_base, project_ref, branch, \
     asset_pattern, token_enc, webhook_secret_enc, state, last_commit, last_release, \
     processed_tags, last_checked_at, last_error, commit_scan, created_by";

impl Link {
    pub fn repo_ref(&self) -> RepoRef {
        RepoRef {
            provider: Provider::parse(&self.provider).unwrap_or(Provider::GitHub),
            repository: self.repository.clone(),
            api_base: self.api_base.clone(),
            project_ref: self.project_ref.clone(),
        }
    }

    pub fn provider(&self) -> Provider {
        Provider::parse(&self.provider).unwrap_or(Provider::GitHub)
    }
}

/// Không in token hay khóa webhook (kể cả bản mã), chỉ cho biết đã lưu hay chưa.
impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link")
            .field("id", &self.id)
            .field("app_id", &self.app_id)
            .field("provider", &self.provider)
            .field("repository", &self.repository)
            .field("branch", &self.branch)
            .field("token", &self.token_enc.as_ref().map(|_| "<redacted>"))
            .field("webhook_secret", &"<redacted>")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for RepoClient<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RepoClient")
            .field("repo", &self.repo.repository)
            .field("auth", &self.auth)
            .finish_non_exhaustive()
    }
}

fn token_aad(id: Uuid) -> String {
    format!("repo-token:{id}")
}

fn hook_aad(id: Uuid) -> String {
    format!("repo-hook:{id}")
}

pub async fn link_for_app(db: &Db, app_id: &str) -> sqlx::Result<Option<Link>> {
    sqlx::query_as(&format!(
        "SELECT {LINK_COLUMNS} FROM repo_links WHERE app_id = $1"
    ))
    .bind(app_id)
    .fetch_optional(db)
    .await
}

async fn link_by_id(db: &Db, id: Uuid) -> sqlx::Result<Option<Link>> {
    sqlx::query_as(&format!(
        "SELECT {LINK_COLUMNS} FROM repo_links WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(db)
    .await
}

/// Token đã giải mã của liên kết (nếu có).
fn token_of(state: &AppState, link: &Link) -> Option<String> {
    let enc = link.token_enc.as_deref()?;
    match state.data_key.decrypt_text(enc, &token_aad(link.id)) {
        Ok(t) => Some(t),
        Err(_) => {
            tracing::error!(link = %link.id, "không giải mã được token repo");
            None
        }
    }
}

pub fn client_for<'a>(state: &'a AppState, link: &Link) -> RepoClient<'a> {
    RepoClient::new(state, link.repo_ref(), token_of(state, link).as_deref())
}

/// Khóa webhook ngẫu nhiên (32 byte, hex).
fn new_secret() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("nguồn ngẫu nhiên");
    hex(&bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn webhook_url(state: &AppState, id: Uuid) -> String {
    format!("{}v1/repo-hooks/{id}", state.public_url)
}

/// Báo Chủ sở hữu và Quản trị của tài khoản sở hữu app (thông báo trong ứng dụng và email).
pub async fn notify_developers(state: &AppState, app_id: &str, note: &Note) {
    let rows: Result<Vec<(Uuid, String)>, _> = sqlx::query_as(
        "SELECT m.subject, m.email FROM developer_members m
         JOIN developer_apps a ON a.account_id = m.account_id
         WHERE a.app_id = $1 AND m.status = 'active' AND m.role IN ('owner', 'admin')
           AND m.subject IS NOT NULL",
    )
    .bind(app_id)
    .fetch_all(&state.db)
    .await;
    match rows {
        Ok(rows) => {
            for (subject, email) in rows {
                notifications::notify(state, subject, Some(&email), Category::Developer, note)
                    .await;
            }
        }
        Err(e) => tracing::error!(error = %e, "không đọc được thành viên nhà phát triển"),
    }
}

fn app_link(app_id: &str) -> String {
    format!("/developer/apps/{app_id}#repo")
}

/// Mọi phiên bản của app (mọi trạng thái), lớn nhất.
async fn max_version(db: &Db, app_id: &str) -> sqlx::Result<Option<semver::Version>> {
    let versions: Vec<String> =
        sqlx::query_scalar("SELECT version FROM app_versions WHERE app_id = $1")
            .bind(app_id)
            .fetch_all(db)
            .await?;
    Ok(versions
        .iter()
        .filter_map(|v| semver::Version::parse(v).ok())
        .max())
}

/// Ghi mã nguồn của phiên bản: liên kết repo tại `commit`.
pub async fn set_source(
    db: &Db,
    version_id: Uuid,
    repository: &str,
    commit: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO source_submissions (version_id, origin, repository, commit)
         VALUES ($1, 'repo_link', $2, $3)
         ON CONFLICT (version_id) DO UPDATE SET origin = 'repo_link', repository = $2, commit = $3,
             storage_path = NULL, size_bytes = NULL, sha256 = NULL, status = 'pending',
             report = NULL, scanned_at = NULL, submitted_at = now()",
    )
    .bind(version_id)
    .bind(repository)
    .bind(commit)
    .execute(db)
    .await?;
    Ok(())
}

/// Tải mã nguồn của liên kết repo của `app_id` tại `commit` (dùng khi quét mã nguồn phiên bản).
pub async fn download_source(
    state: &AppState,
    app_id: &str,
    repository: &str,
    commit: &str,
    dest: &Path,
    max: u64,
) -> Result<u64, FetchError> {
    let link = link_for_app(&state.db, app_id)
        .await
        .map_err(|e| FetchError::Network(e.to_string()))?
        .filter(|l| l.repository == repository)
        .ok_or_else(|| FetchError::Io(format!("app không còn liên kết với repo {repository}")))?;
    client_for(state, &link).archive(commit, dest, max).await
}

// ---------------------------------------------------------------------------------------------
// Hộp thoại "Nộp app"
// ---------------------------------------------------------------------------------------------

/// Gói đính kèm trong hộp thoại.
pub struct NewPackage<'a> {
    pub platform: String,
    pub path: &'a Path,
    pub sha256: String,
    pub size: u64,
}

/// Dữ liệu của hộp thoại "Nộp app".
pub struct NewApp<'a> {
    pub repo_url: String,
    pub token: String,
    pub branch: String,
    pub asset_pattern: String,
    pub name: String,
    pub description: String,
    pub packages: Vec<NewPackage<'a>>,
}

/// Kết quả nộp: app, và khóa webhook (chỉ hiện một lần).
pub struct Submitted {
    pub app_id: String,
    pub webhook_url: String,
    pub webhook_secret: String,
}

fn repo_problem(e: RepoError, branch: &str) -> DevError {
    match e {
        RepoError::NotFound => invalid_field(
            "branch_not_found",
            format!("Không tìm thấy nhánh {branch} trong repo (hoặc token không đọc được repo)."),
            format!("Branch {branch} was not found in the repository (or the token can't read it)."),
        ),
        RepoError::Auth(_) => invalid_field(
            "repo_auth",
            "Repo không đọc được bằng token đã nhập. Hãy dùng token chỉ đọc còn hạn, có quyền đọc mã nguồn.",
            "The repository can't be read with this token. Use a valid read-only token that can read the code.",
        ),
        RepoError::Retry(e) | RepoError::Failed(e) => invalid_field(
            "repo_unreachable",
            format!("Không đọc được repo: {e}. Hãy thử lại sau."),
            format!("Could not read the repository: {e}. Please try again later."),
        ),
    }
}

/// Kiểm các trường không cần gọi mạng.
fn validate_fields(cfg: &RepoConfig, input: &NewApp<'_>) -> DevResult<RepoRef> {
    let repo = parse_repo_url(cfg, &input.repo_url)?;
    let branch = input.branch.trim();
    if !valid_branch(branch) {
        return Err(invalid_field(
            "invalid_branch",
            "Tên nhánh đích không hợp lệ.",
            "The target branch name is not valid.",
        ));
    }
    if repo.provider.has_assets() && !valid_asset_pattern(input.asset_pattern.trim()) {
        return Err(invalid_field(
            "invalid_asset_pattern",
            "Mẫu tên tệp release phải có {version}, ví dụ {app}-{version}-{platform}.zip, và chỉ dùng chữ, số, '.', '-', '_', '+'.",
            "The release file name pattern must include {version}, e.g. {app}-{version}-{platform}.zip, and only use letters, digits, '.', '-', '_', '+'.",
        ));
    }
    if input.name.trim().is_empty() || input.name.trim().chars().count() > 100 {
        return Err(invalid_field(
            "invalid_name",
            "Tên app là bắt buộc (tối đa 100 ký tự).",
            "An app name is required (100 characters at most).",
        ));
    }
    let description = input.description.trim().chars().count();
    if description == 0 || description > 5000 {
        return Err(invalid_field(
            "invalid_description",
            "Mô tả là bắt buộc (tối đa 5.000 ký tự).",
            "A description is required (5,000 characters at most).",
        ));
    }
    if input.token.trim().len() > 1000 || input.token.trim().contains(char::is_whitespace) {
        return Err(invalid_field(
            "repo_auth",
            "Token không hợp lệ.",
            "The token is not valid.",
        ));
    }
    Ok(repo)
}

/// Kiểm manifest đọc từ repo so với hộp thoại.
fn check_manifest(toml: &str, name: &str, packages: &[NewPackage<'_>]) -> DevResult<Manifest> {
    let manifest = feco_manifest::parse(toml).map_err(|errors| {
        invalid_field(
            "invalid_manifest",
            format!("f-app.toml không hợp lệ:\n{}", errors.join("\n")),
            format!("f-app.toml is not valid:\n{}", errors.join("\n")),
        )
    })?;
    if manifest.name.trim() != name.trim() {
        return Err(invalid_field(
            "name_mismatch",
            format!(
                "Tên app \"{}\" khác tên trong f-app.toml (\"{}\").",
                name.trim(),
                manifest.name
            ),
            format!(
                "The app name \"{}\" differs from the name in f-app.toml (\"{}\").",
                name.trim(),
                manifest.name
            ),
        ));
    }
    let declared: Vec<String> = manifest.platforms.iter().map(|p| p.key()).collect();
    if let Some(extra) = packages.iter().find(|p| !declared.contains(&p.platform)) {
        return Err(invalid_field(
            "unknown_platform",
            format!("f-app.toml không khai báo nền tảng {}.", extra.platform),
            format!(
                "f-app.toml does not declare the platform {}.",
                extra.platform
            ),
        ));
    }
    let missing: Vec<&str> = declared
        .iter()
        .filter(|d| !packages.iter().any(|p| &p.platform == *d))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        return Err(invalid_field(
            "missing_package",
            format!("Thiếu gói cho nền tảng: {}.", missing.join(", ")),
            format!("Missing package for platform: {}.", missing.join(", ")),
        ));
    }
    Ok(manifest)
}

/// Xóa hẳn app vừa tạo khi việc nộp thất bại giữa chừng (không để lại app dở dang, mã app được
/// dùng lại được).
async fn discard_app(state: &AppState, app: &DevApp) {
    let db = &state.db;
    let steps = [
        "DELETE FROM review_jobs WHERE version_id IN (SELECT id FROM app_versions WHERE app_id = $1)",
        "DELETE FROM source_submissions WHERE version_id IN (SELECT id FROM app_versions WHERE app_id = $1)",
        "DELETE FROM app_packages WHERE version_id IN (SELECT id FROM app_versions WHERE app_id = $1)",
        "DELETE FROM app_versions WHERE app_id = $1",
        "DELETE FROM repo_links WHERE app_id = $1",
        "DELETE FROM developer_apps WHERE app_id = $1",
    ];
    for sql in steps {
        if let Err(e) = sqlx::query(sql).bind(&app.app_id).execute(db).await {
            tracing::error!(error = %e, app = %app.app_id, "không dọn được app nộp dở");
        }
    }
    if let Err(e) = state.hydra.delete_client(&app.client_id).await {
        tracing::error!(error = %e, app = %app.app_id, "không xóa được client Hydra của app nộp dở");
    }
}

/// Hộp thoại "Nộp app" (scenario "Nộp lần đầu thành công" và các lỗi): tạo app, liên kết repo,
/// phiên bản đầu, lưu gói và gửi duyệt. Lỗi ở bất kỳ bước nào không để lại app.
pub async fn submit_new(
    state: &AppState,
    m: &Membership,
    input: NewApp<'_>,
) -> DevResult<Submitted> {
    m.need_agreement()?;
    dev::need_edit(m.role)?;
    let repo = validate_fields(&state.repo, &input)?;
    check_public_host(&state.repo, &repo).await?;
    let branch = input.branch.trim().to_owned();
    let token = Some(input.token.trim()).filter(|t| !t.is_empty());
    let client = RepoClient::new(state, repo.clone(), token);
    let head = match client.head(&branch).await {
        Ok(Some(head)) => head,
        Ok(None) => return Err(repo_problem(RepoError::NotFound, &branch)),
        Err(e) => return Err(repo_problem(e, &branch)),
    };
    let toml = match client.file(&head, MANIFEST_FILE).await {
        Ok(Some(t)) => t,
        Ok(None) => {
            return Err(invalid_field(
                "manifest_not_found",
                format!("Không tìm thấy f-app.toml ở gốc nhánh {branch}."),
                format!("f-app.toml was not found at the root of branch {branch}."),
            ))
        }
        Err(e) => return Err(repo_problem(e, &branch)),
    };
    let manifest = check_manifest(&toml, &input.name, &input.packages)?;
    // Release (tag) đã có lúc nộp không tạo phiên bản về sau.
    let existing = client
        .releases()
        .await
        .map_err(|e| repo_problem(e, &branch))?;
    let latest_tag = existing
        .iter()
        .max_by(|a, b| a.version.cmp(&b.version))
        .map(|r| r.tag.clone());
    let existing_tags: Vec<String> = existing.into_iter().map(|r| r.tag).collect();

    let created = dev::create_app(
        state,
        m,
        &manifest.id,
        input.name.trim(),
        false,
        DEFAULT_REDIRECT,
    )
    .await
    .map_err(|e| match e {
        DevError::Problem(mut p) if p.code == "invalid_request" => {
            p.code = "invalid_app_id";
            p.vi = format!("id trong f-app.toml: {}", p.vi);
            p.en = format!("id in f-app.toml: {}", p.en);
            DevError::Problem(p)
        }
        e => e,
    })?;
    let app = created.app;
    let result: DevResult<Submitted> = async {
        let id = Uuid::new_v4();
        let secret = new_secret();
        let token_enc = token.map(|t| state.data_key.encrypt_text(t, &token_aad(id)));
        let pattern = repo
            .provider
            .has_assets()
            .then(|| input.asset_pattern.trim().to_owned());
        sqlx::query(
            "INSERT INTO repo_links (id, app_id, provider, repository, api_base, project_ref, branch,
                 asset_pattern, token_enc, webhook_secret_enc, last_commit, last_release,
                 processed_tags, last_checked_at, next_check_at, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $15, now(),
                 now() + make_interval(mins => $13), $14)",
        )
        .bind(id)
        .bind(&app.app_id)
        .bind(repo.provider.as_str())
        .bind(&repo.repository)
        .bind(&repo.api_base)
        .bind(&repo.project_ref)
        .bind(&branch)
        .bind(pattern)
        .bind(token_enc)
        .bind(state.data_key.encrypt_text(&secret, &hook_aad(id)))
        .bind(&head)
        .bind(&latest_tag)
        .bind(POLL_MINUTES as i32)
        .bind(m.subject)
        .bind(&existing_tags)
        .execute(&state.db)
        .await?;
        sqlx::query("UPDATE developer_apps SET store_description = $2 WHERE app_id = $1")
            .bind(&app.app_id)
            .bind(input.description.trim())
            .execute(&state.db)
            .await?;
        let version = dev::save_manifest(&state.db, m, &app, &toml).await?;
        sqlx::query("UPDATE app_versions SET origin_ref = 'upload' WHERE id = $1")
            .bind(version.id)
            .execute(&state.db)
            .await?;
        for p in &input.packages {
            dev::store_package(
                state,
                m,
                version.id,
                &p.platform,
                dev::Upload {
                    path: p.path,
                    declared_sha256: None,
                    sha256: &p.sha256,
                    size: p.size,
                },
            )
            .await?;
        }
        set_source(&state.db, version.id, &repo.repository, &head).await?;
        dev::submit(&state.db, m, version.id).await?;
        audit::record(
            &state.db,
            Actor::User(m.subject),
            "repo_link.create",
            Some(&app.app_id),
            None,
            json!({ "repository": repo.repository, "branch": branch, "commit": head }),
        )
        .await;
        Ok(Submitted {
            app_id: app.app_id.clone(),
            webhook_url: webhook_url(state, id),
            webhook_secret: secret,
        })
    }
    .await;
    if result.is_err() {
        discard_app(state, &app).await;
    }
    result
}

// ---------------------------------------------------------------------------------------------
// Theo dõi nhánh đích
// ---------------------------------------------------------------------------------------------

/// Hỏi các liên kết đến hạn. Trả số liên kết đã xử lý.
pub async fn poll_due(state: &AppState) -> sqlx::Result<usize> {
    let mut tx = state.db.begin().await?;
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM repo_links WHERE state = 'active' AND next_check_at <= now()
         ORDER BY next_check_at LIMIT $1 FOR UPDATE SKIP LOCKED",
    )
    .bind(BATCH)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE repo_links SET next_check_at = now() + make_interval(mins => $2) WHERE id = ANY($1)",
    )
    .bind(&ids)
    .bind(POLL_MINUTES as i32)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut done = 0;
    for id in ids {
        if check_now(state, id).await? {
            done += 1;
        }
    }
    Ok(done)
}

/// Hỏi một liên kết, giữ khóa tư vấn của liên kết trong lúc xử lý để hai máy chủ không xử lý cùng
/// lúc. Trả `false` nếu liên kết đang được xử lý ở nơi khác.
pub async fn check_now(state: &AppState, id: Uuid) -> sqlx::Result<bool> {
    let mut conn = state.db.acquire().await?;
    let key = format!("repo_link:{id}");
    let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(hashtext($1))")
        .bind(&key)
        .fetch_one(&mut *conn)
        .await?;
    if !locked {
        return Ok(false);
    }
    let result = match link_by_id(&state.db, id).await {
        Ok(Some(link)) if link.state == "active" => check_link(state, &link).await,
        Ok(_) => Ok(()),
        Err(e) => Err(e),
    };
    let _ = sqlx::query("SELECT pg_advisory_unlock(hashtext($1))")
        .bind(&key)
        .execute(&mut *conn)
        .await;
    result.map(|()| true)
}

/// Người mà việc tự động chạy với quyền của họ: người tạo liên kết nếu còn quyền sửa app, không thì
/// Chủ sở hữu.
async fn automation_member(state: &AppState, link: &Link) -> DevResult<Option<Membership>> {
    let app_account: Option<Uuid> = sqlx::query_scalar(
        "SELECT account_id FROM developer_apps WHERE app_id = $1 AND deleted_at IS NULL",
    )
    .bind(&link.app_id)
    .fetch_optional(&state.db)
    .await?;
    let Some(account) = app_account else {
        return Ok(None);
    };
    if let Some(m) = dev::membership(&state.db, link.created_by).await? {
        if m.account.id == account && m.role.can_edit() {
            return Ok(Some(m));
        }
    }
    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT subject FROM developer_members WHERE account_id = $1 AND role = 'owner'
             AND status = 'active' AND subject IS NOT NULL ORDER BY joined_at LIMIT 1",
    )
    .bind(account)
    .fetch_optional(&state.db)
    .await?;
    match owner {
        Some(s) => dev::membership(&state.db, s).await,
        None => Ok(None),
    }
}

async fn set_state(db: &Db, link: &Link, st: &str, error: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE repo_links SET state = $2, last_error = $3, last_checked_at = now() WHERE id = $1",
    )
    .bind(link.id)
    .bind(st)
    .bind(error)
    .execute(db)
    .await?;
    Ok(())
}

/// Lỗi khi hỏi: token sai thì `token_invalid`, repo không còn thì `paused` (báo nhà phát triển
/// một lần, vì liên kết không được hỏi nữa); lỗi khác chỉ ghi lại.
async fn record_failure(state: &AppState, link: &Link, e: &RepoError) -> sqlx::Result<()> {
    match e {
        RepoError::Auth(_) => {
            set_state(&state.db, link, "token_invalid", &e.to_string()).await?;
            notify_developers(
                state,
                &link.app_id,
                &Note::vi(
                    format!("{}: cần cập nhật token repo", link.app_id),
                    format!(
                        "Repo {} trả lỗi xác thực khi V-Eco kiểm tra bản mới. Việc theo dõi đã tạm dừng; hãy cập nhật token ở trang app.",
                        link.repository
                    ),
                    app_link(&link.app_id),
                )
                .en(
                    format!("{}: repository token needs updating", link.app_id),
                    format!(
                        "The repository {} refused authentication when V-Eco checked for new versions. Watching is paused; update the token on the app page.",
                        link.repository
                    ),
                ),
            )
            .await;
        }
        RepoError::NotFound => {
            set_state(&state.db, link, "paused", &e.to_string()).await?;
            notify_developers(
                state,
                &link.app_id,
                &Note::vi(
                    format!("{}: không tìm thấy repo hoặc nhánh {}", link.app_id, link.branch),
                    format!(
                        "V-Eco không tìm thấy repo {} hoặc nhánh {}. Việc theo dõi đã tạm dừng; hãy kiểm tra rồi tiếp tục ở trang app.",
                        link.repository, link.branch
                    ),
                    app_link(&link.app_id),
                )
                .en(
                    format!("{}: repository or branch {} not found", link.app_id, link.branch),
                    format!(
                        "V-Eco could not find the repository {} or the branch {}. Watching is paused; check it and resume on the app page.",
                        link.repository, link.branch
                    ),
                ),
            )
            .await;
        }
        RepoError::Retry(_) | RepoError::Failed(_) => {
            sqlx::query(
                "UPDATE repo_links SET last_error = $2, last_checked_at = now() WHERE id = $1",
            )
            .bind(link.id)
            .bind(e.to_string())
            .execute(&state.db)
            .await?;
        }
    }
    Ok(())
}

/// Kết quả xử lý một release.
enum ReleaseOutcome {
    /// Đã tạo phiên bản (và gửi duyệt, trừ Azure DevOps chờ tải tệp).
    Created,
    /// Không đủ điều kiện; nhà phát triển đã được báo (hoặc tag không liên quan).
    Skipped,
}

async fn check_link(state: &AppState, link: &Link) -> sqlx::Result<()> {
    if link.provider() == Provider::Azure && !state.repo.azure_devops {
        // Liên kết có từ trước khi tắt Azure DevOps: dừng, báo một lần, không gọi Azure DevOps.
        set_state(&state.db, link, "paused", AZURE_OFF_VI).await?;
        notify_developers(
            state,
            &link.app_id,
            &Note::vi(
                format!("{}: tạm dừng theo dõi repo Azure DevOps", link.app_id),
                format!(
                    "V-Eco tạm ngừng hỗ trợ repo Azure DevOps nên đã dừng theo dõi {}. Bạn vẫn tải phiên bản mới lên được ở trang app.",
                    link.repository
                ),
                app_link(&link.app_id),
            )
            .en(
                format!("{}: watching the Azure DevOps repository is paused", link.app_id),
                format!(
                    "V-Eco has paused support for Azure DevOps repositories, so it stopped watching {}. You can still upload new versions on the app page.",
                    link.repository
                ),
            ),
        )
        .await;
        return Ok(());
    }
    let m = match automation_member(state, link).await {
        Ok(Some(m)) => m,
        Ok(None) => {
            return set_state(
                &state.db,
                link,
                "paused",
                "không còn thành viên có quyền sửa app",
            )
            .await
        }
        Err(DevError::Db(e)) => return Err(e),
        Err(e) => {
            tracing::error!(error = %e, "không đọc được thành viên nhà phát triển");
            return Ok(());
        }
    };
    let client = client_for(state, link);
    let head = match client.head(&link.branch).await {
        Ok(Some(head)) => head,
        Ok(None) => return record_failure(state, link, &RepoError::NotFound).await,
        Err(e) => return record_failure(state, link, &e).await,
    };
    let releases = match client.releases().await {
        Ok(r) => r,
        Err(e) => return record_failure(state, link, &e).await,
    };
    // Mỗi release xử lý đúng một lần, kể cả release có phiên bản nhỏ hơn tạo sau (để báo lý do).
    let mut pending: Vec<Release> = releases
        .into_iter()
        .filter(|r| !link.processed_tags.contains(&r.tag))
        .collect();
    pending.sort_by(|a, b| a.version.cmp(&b.version));
    let mut release_commits = HashSet::new();
    for release in pending {
        match process_release(state, link, &m, &client, &release, &head).await {
            Ok((_, commit)) => {
                if let Some(c) = commit {
                    release_commits.insert(c);
                }
                // Giữ 500 tag gần nhất (danh sách release chỉ trả 30 mục mới nhất).
                sqlx::query(
                    "UPDATE repo_links SET last_release = $2,
                         processed_tags = (array_append(processed_tags, $2))[greatest(1, cardinality(processed_tags) - 498):]
                     WHERE id = $1",
                )
                    .bind(link.id)
                    .bind(&release.tag)
                    .execute(&state.db)
                    .await?;
            }
            Err(e @ (RepoError::Auth(_) | RepoError::NotFound)) => {
                return record_failure(state, link, &e).await
            }
            Err(e) => {
                // Lỗi tạm thời: chưa ghi tag là đã xử lý, lần hỏi sau thử lại release này.
                tracing::warn!(error = %e, app = %link.app_id, tag = %release.tag, "chưa xử lý được release");
                return record_failure(state, link, &e).await;
            }
        }
    }
    // Commit mới không kèm release: quét sớm.
    let mut last_commit = link.last_commit.clone();
    if link.last_commit.as_deref() != Some(head.as_str()) {
        if release_commits.contains(&head) {
            last_commit = Some(head.clone());
        } else {
            match prescan(state, link, &client, &head).await {
                Ok(true) => last_commit = Some(head.clone()),
                Ok(false) => {}
                Err(e @ (RepoError::Auth(_) | RepoError::NotFound)) => {
                    return record_failure(state, link, &e).await
                }
                Err(e) => {
                    tracing::warn!(error = %e, app = %link.app_id, "chưa quét sớm được commit");
                }
            }
        }
    }
    sqlx::query(
        "UPDATE repo_links SET last_commit = $2, last_checked_at = now(), last_error = NULL
         WHERE id = $1",
    )
    .bind(link.id)
    .bind(last_commit)
    .execute(&state.db)
    .await?;
    Ok(())
}

async fn skip_release(state: &AppState, link: &Link, tag: &str, vi: String, en: String) {
    tracing::info!(app = %link.app_id, tag, reason = %vi, "bỏ qua release");
    notify_developers(
        state,
        &link.app_id,
        &Note::vi(
            format!("{}: release {tag} không tạo được phiên bản", link.app_id),
            format!("Release {tag} trên {}: {vi}", link.repository),
            app_link(&link.app_id),
        )
        .en(
            format!("{}: release {tag} did not create a version", link.app_id),
            format!("Release {tag} on {}: {en}", link.repository),
        ),
    )
    .await;
}

/// Tạo phiên bản từ một release (design L5). Trả commit của release khi đã xử lý.
async fn process_release(
    state: &AppState,
    link: &Link,
    m: &Membership,
    client: &RepoClient<'_>,
    release: &Release,
    head: &str,
) -> Result<(ReleaseOutcome, Option<String>), RepoError> {
    let tag = release.tag.as_str();
    let db_err = |e: sqlx::Error| RepoError::Retry(e.to_string());
    let commit = client.tag_commit(release).await?;
    if !client.contains(&commit, &link.branch, head).await? {
        skip_release(
            state,
            link,
            tag,
            format!("commit {} không thuộc nhánh {}.", &commit[..7], link.branch),
            format!("commit {} is not on branch {}.", &commit[..7], link.branch),
        )
        .await;
        return Ok((ReleaseOutcome::Skipped, Some(commit)));
    }
    let Some(toml) = client.file(&commit, MANIFEST_FILE).await? else {
        skip_release(
            state,
            link,
            tag,
            "không có f-app.toml ở gốc repo tại commit của tag.".into(),
            "there is no f-app.toml at the repository root at the tag's commit.".into(),
        )
        .await;
        return Ok((ReleaseOutcome::Skipped, Some(commit)));
    };
    let manifest = match feco_manifest::parse(&toml) {
        Ok(m) => m,
        Err(errors) => {
            skip_release(
                state,
                link,
                tag,
                format!("f-app.toml không hợp lệ:\n{}", errors.join("\n")),
                format!("f-app.toml is not valid:\n{}", errors.join("\n")),
            )
            .await;
            return Ok((ReleaseOutcome::Skipped, Some(commit)));
        }
    };
    if manifest.semver() != release.version || manifest.id != link.app_id {
        skip_release(
            state,
            link,
            tag,
            format!(
                "f-app.toml khai id {} phiên bản {}, phải là {} phiên bản {}.",
                manifest.id, manifest.version, link.app_id, release.version
            ),
            format!(
                "f-app.toml declares id {} version {}, it must be {} version {}.",
                manifest.id, manifest.version, link.app_id, release.version
            ),
        )
        .await;
        return Ok((ReleaseOutcome::Skipped, Some(commit)));
    }
    // Scenario "Phiên bản không tăng", "Bản mới sau khi quay lại": lớn hơn mọi phiên bản đã có,
    // kể cả bản đã rút hay bị từ chối.
    if let Some(max) = max_version(&state.db, &link.app_id)
        .await
        .map_err(db_err)?
        .filter(|max| release.version <= *max)
    {
        skip_release(
            state,
            link,
            tag,
            format!("phiên bản phải lớn hơn {max}."),
            format!("the version must be greater than {max}."),
        )
        .await;
        return Ok((ReleaseOutcome::Skipped, Some(commit)));
    }
    // Scenario "Thiếu tệp release": kiểm đủ tệp trước khi tạo phiên bản.
    let mut assets = Vec::new();
    if link.provider().has_assets() {
        let pattern = link.asset_pattern.clone().unwrap_or_default();
        let mut missing = Vec::new();
        for p in &manifest.platforms {
            let name = asset_name(&pattern, &manifest.id, &manifest.version, &p.key());
            match release.assets.iter().find(|a| a.name == name) {
                Some(a) => assets.push((p.key(), a.clone())),
                None => missing.push(name),
            }
        }
        if !missing.is_empty() {
            skip_release(
                state,
                link,
                tag,
                format!("thiếu tệp {}.", missing.join(", ")),
                format!("missing file {}.", missing.join(", ")),
            )
            .await;
            return Ok((ReleaseOutcome::Skipped, Some(commit)));
        }
    }
    let app = match dev::app(&state.db, m, &link.app_id).await {
        Ok(app) => app,
        Err(_) => return Err(RepoError::Failed("app không còn".into())),
    };
    // Tải mọi tệp trước khi tạo phiên bản: lỗi mạng thì chưa tạo gì, lần sau thử lại.
    let dir = crate::storage::temp_dir(state);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| RepoError::Retry(e.to_string()))?;
    let mut files = Vec::new();
    for (platform, asset) in &assets {
        let tmp = TempFile::new(dir.join(format!("asset-{}.zip", Uuid::new_v4())));
        let size = client
            .asset(asset, tmp.path(), dev::MAX_PACKAGE_BYTES)
            .await?;
        let path = tmp.path().to_path_buf();
        let sha = tokio::task::spawn_blocking(move || sha256_file(&path))
            .await
            .map_err(|e| RepoError::Retry(e.to_string()))?
            .map_err(|e| RepoError::Retry(e.to_string()))?;
        files.push((platform.clone(), tmp, sha, size));
    }
    let version = match dev::save_manifest(&state.db, m, &app, &toml).await {
        Ok(v) => v,
        Err(DevError::Db(e)) => return Err(db_err(e)),
        Err(e) => {
            let (vi, en) = describe(&e);
            skip_release(state, link, tag, vi, en).await;
            return Ok((ReleaseOutcome::Skipped, Some(commit)));
        }
    };
    sqlx::query("UPDATE app_versions SET origin_ref = $2 WHERE id = $1")
        .bind(version.id)
        .bind(tag)
        .execute(&state.db)
        .await
        .map_err(db_err)?;
    set_source(&state.db, version.id, &link.repository, &commit)
        .await
        .map_err(db_err)?;
    let mut failure = None;
    for (platform, tmp, sha, size) in &files {
        if let Err(e) = dev::store_package(
            state,
            m,
            version.id,
            platform,
            dev::Upload {
                path: tmp.path(),
                declared_sha256: None,
                sha256: sha,
                size: *size,
            },
        )
        .await
        {
            failure = Some(e);
            break;
        }
    }
    if failure.is_none() && link.provider().has_assets() {
        if let Err(e) = dev::submit(&state.db, m, version.id).await {
            failure = Some(e);
        }
    }
    if let Some(e) = failure {
        // Gói không qua kiểm tra (chưa ký, thiếu tệp chạy...): không giữ phiên bản dở.
        let (vi, en) = describe(&e);
        delete_version(&state.db, version.id)
            .await
            .map_err(db_err)?;
        skip_release(state, link, tag, vi, en).await;
        return Ok((ReleaseOutcome::Skipped, Some(commit)));
    }
    audit::record(
        &state.db,
        Actor::System,
        "repo_link.release",
        Some(&link.app_id),
        None,
        json!({ "tag": tag, "version": manifest.version, "commit": commit }),
    )
    .await;
    if !link.provider().has_assets() {
        // Azure DevOps: phiên bản nháp, chờ nhà phát triển tải tệp app lên.
        notify_developers(
            state,
            &link.app_id,
            &Note::vi(
                format!("{}: tải tệp app cho {}", link.app_id, manifest.version),
                format!(
                    "Tag {tag} trên {} đã tạo phiên bản nháp {}. Hãy tải tệp app cho từng nền tảng rồi bấm Gửi duyệt.",
                    link.repository, manifest.version
                ),
                format!("/developer/apps/{}", link.app_id),
            )
            .en(
                format!("{}: upload the app file for {}", link.app_id, manifest.version),
                format!(
                    "Tag {tag} on {} created draft version {}. Upload the app file for each platform, then click Submit for review.",
                    link.repository, manifest.version
                ),
            ),
        )
        .await;
    }
    Ok((ReleaseOutcome::Created, Some(commit)))
}

fn describe(e: &DevError) -> (String, String) {
    match e {
        DevError::Problem(p) => (p.vi.clone(), p.en.clone()),
        other => (other.to_string(), other.to_string()),
    }
}

async fn delete_version(db: &Db, id: Uuid) -> sqlx::Result<()> {
    for sql in [
        "DELETE FROM review_jobs WHERE version_id = $1",
        "DELETE FROM source_submissions WHERE version_id = $1",
        "DELETE FROM app_packages WHERE version_id = $1",
        "DELETE FROM app_versions WHERE id = $1",
    ] {
        sqlx::query(sql).bind(id).execute(db).await?;
    }
    Ok(())
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

/// Quét sớm một commit (design L6). Trả `true` khi đã quét (hoặc bỏ qua vì vừa quét), `false`
/// khi chưa tới lượt (tối đa một lần mỗi 15 phút).
async fn prescan(
    state: &AppState,
    link: &Link,
    client: &RepoClient<'_>,
    commit: &str,
) -> Result<bool, RepoError> {
    let recent = link
        .commit_scan
        .as_ref()
        .and_then(|s| s["at"].as_i64())
        .is_some_and(|at| OffsetDateTime::now_utc().unix_timestamp() - at < POLL_MINUTES * 60);
    if recent {
        return Ok(false);
    }
    let license = match client.file(commit, MANIFEST_FILE).await? {
        Some(toml) => feco_manifest::parse(&toml).ok().map(|m| m.license),
        None => None,
    };
    let dir = crate::storage::temp_dir(state);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| RepoError::Retry(e.to_string()))?;
    let zip = TempFile::new(dir.join(format!("prescan-{}.zip", Uuid::new_v4())));
    client
        .archive(commit, zip.path(), crate::source_scan::MAX_SOURCE_BYTES)
        .await?;
    let opts = ScanOptions {
        osv: state
            .osv_url
            .as_ref()
            .map(|u| feco_codescan::OsvClient::new(u.as_str())),
        manifest_license: license,
        ..ScanOptions::default()
    };
    let report = feco_codescan::scan(zip.path(), &opts)
        .await
        .map_err(|e| RepoError::Failed(format!("mã nguồn không quét được: {e}")))?;
    drop(zip);
    let critical = report.count(feco_codescan::Severity::Critical);
    let summary = json!({
        "commit": commit,
        "at": OffsetDateTime::now_utc().unix_timestamp(),
        "counts": report.counts(),
    });
    sqlx::query("UPDATE repo_links SET commit_scan = $2 WHERE id = $1")
        .bind(link.id)
        .bind(&summary)
        .execute(&state.db)
        .await
        .map_err(|e| RepoError::Retry(e.to_string()))?;
    if critical > 0 {
        let short = &commit[..7];
        let note = crate::source_scan::rejection_note(&report);
        notify_developers(
            state,
            &link.app_id,
            &Note::vi(
                format!("Commit {short} trên {} có phát hiện nghiêm trọng", link.branch),
                format!(
                    "Quét sớm commit {commit} trên nhánh {} của {}:\n{note}\n\nHãy sửa trước khi tạo release.",
                    link.branch, link.repository
                ),
                app_link(&link.app_id),
            )
            .en(
                format!("Commit {short} on {} has critical findings", link.branch),
                format!(
                    "Early scan of commit {commit} on branch {} of {}:\n{note}\n\nFix it before creating a release.",
                    link.branch, link.repository
                ),
            ),
        )
        .await;
    }
    Ok(true)
}

// ---------------------------------------------------------------------------------------------
// Webhook
// ---------------------------------------------------------------------------------------------

fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Kiểm chữ ký webhook theo nhà cung cấp (design L7).
pub fn verify_hook(provider: Provider, secret: &str, headers: &HeaderMap, body: &[u8]) -> bool {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    match provider {
        Provider::GitHub => {
            let Some(sig) = header("x-hub-signature-256").and_then(|s| s.strip_prefix("sha256="))
            else {
                return false;
            };
            let Some(sig) = (0..sig.len())
                .step_by(2)
                .map(|i| {
                    sig.get(i..i + 2)
                        .and_then(|h| u8::from_str_radix(h, 16).ok())
                })
                .collect::<Option<Vec<u8>>>()
            else {
                return false;
            };
            let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())
                .expect("HMAC nhận khóa mọi độ dài");
            mac.update(body);
            mac.verify_slice(&sig).is_ok()
        }
        Provider::GitLab => {
            header("x-gitlab-token").is_some_and(|t| constant_eq(t.as_bytes(), secret.as_bytes()))
        }
        Provider::Azure => {
            use base64::Engine;
            let expected =
                base64::engine::general_purpose::STANDARD.encode(format!("veco:{secret}"));
            header("authorization")
                .and_then(|a| a.strip_prefix("Basic "))
                .is_some_and(|a| constant_eq(a.trim().as_bytes(), expected.as_bytes()))
        }
    }
}

/// `POST /v1/repo-hooks/{id}`: webhook của nhà cung cấp. Không đọc nội dung (chỉ kích hoạt việc
/// hỏi lại qua API); sai chữ ký thì 401.
pub async fn webhook(
    State(state): State<Arc<AppState>>,
    UrlPath(id): UrlPath<Uuid>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let link = match link_by_id(&state.db, id).await {
        Ok(Some(l)) => l,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::error!(error = %e, "không đọc được liên kết repo");
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
    };
    let Ok(secret) = state
        .data_key
        .decrypt_text(&link.webhook_secret_enc, &hook_aad(link.id))
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !verify_hook(link.provider(), &secret, &headers, &body) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if link.state != "active" {
        return StatusCode::ACCEPTED.into_response();
    }
    let triggered = sqlx::query(
        "UPDATE repo_links SET next_check_at = now(), last_hook_at = now()
         WHERE id = $1 AND state = 'active'
           AND (last_hook_at IS NULL OR last_hook_at < now() - make_interval(secs => $2))",
    )
    .bind(id)
    .bind(HOOK_GAP_SECS as f64)
    .execute(&state.db)
    .await;
    if let Err(e) = triggered {
        tracing::error!(error = %e, "không ghi được webhook repo");
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    StatusCode::ACCEPTED.into_response()
}

/// Quản trị V-Eco bấm "Kiểm tra repo ngay" ở trang app quản trị: hỏi liên kết ngay, không đợi
/// 15 phút (chủ dự án yêu cầu ngày 08/12/2026, QUESTIONS.md 211). Dùng chung giới hạn 30 giây với
/// webhook. Trả `false` khi liên kết đang được xử lý ở nơi khác.
pub async fn check_by_admin(state: &AppState, app_id: &str) -> DevResult<bool> {
    let link = link_for_app(&state.db, app_id).await?.ok_or_else(|| {
        problem(
            StatusCode::NOT_FOUND,
            "not_found",
            "App chưa liên kết repo.",
            "The app has no linked repository.",
        )
    })?;
    if link.state != "active" {
        return Err(problem(
            StatusCode::CONFLICT,
            "repo_link_inactive",
            "Liên kết đang tạm dừng hoặc cần cập nhật token, nên không kiểm tra được.",
            "The link is paused or needs a new token, so it can't be checked.",
        ));
    }
    let claimed = sqlx::query(
        "UPDATE repo_links SET last_hook_at = now(),
                next_check_at = now() + make_interval(mins => $3)
         WHERE id = $1 AND state = 'active'
           AND (last_hook_at IS NULL OR last_hook_at < now() - make_interval(secs => $2))",
    )
    .bind(link.id)
    .bind(HOOK_GAP_SECS as f64)
    .bind(POLL_MINUTES as i32)
    .execute(&state.db)
    .await?
    .rows_affected();
    if claimed == 0 {
        return Err(problem(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "Liên kết vừa được kiểm tra. Hãy đợi 30 giây.",
            "The link was just checked. Wait 30 seconds.",
        ));
    }
    Ok(check_now(state, link.id).await?)
}

// ---------------------------------------------------------------------------------------------
// Quản lý liên kết (trang app)
// ---------------------------------------------------------------------------------------------

/// Thông tin liên kết hiện trên trang app (không có token hay khóa webhook).
pub struct LinkView {
    pub provider: String,
    pub repository: String,
    pub branch: String,
    pub asset_pattern: String,
    pub has_assets: bool,
    pub state: String,
    pub token_saved: bool,
    pub last_commit: String,
    pub last_release: String,
    pub last_checked: String,
    pub last_error: String,
    pub webhook_url: String,
    /// Quét sớm gần nhất: commit và số phát hiện critical/high.
    pub scan_commit: String,
    pub scan_critical: i64,
    pub scan_high: i64,
}

pub async fn view(state: &AppState, app_id: &str) -> sqlx::Result<Option<LinkView>> {
    let Some(link) = link_for_app(&state.db, app_id).await? else {
        return Ok(None);
    };
    let fmt_time = |t: Option<OffsetDateTime>| {
        t.and_then(|t| {
            t.format(time::macros::format_description!(
                "[year]-[month]-[day] [hour]:[minute] UTC"
            ))
            .ok()
        })
        .unwrap_or_default()
    };
    let scan = link.commit_scan.clone().unwrap_or(Value::Null);
    Ok(Some(LinkView {
        provider: link.provider().label().to_owned(),
        repository: link.repository.clone(),
        branch: link.branch.clone(),
        asset_pattern: link.asset_pattern.clone().unwrap_or_default(),
        has_assets: link.provider().has_assets(),
        state: link.state.clone(),
        token_saved: link.token_enc.is_some(),
        last_commit: link.last_commit.clone().unwrap_or_default(),
        last_release: link.last_release.clone().unwrap_or_default(),
        last_checked: fmt_time(link.last_checked_at),
        last_error: link.last_error.clone().unwrap_or_default(),
        webhook_url: webhook_url(state, link.id),
        scan_commit: scan["commit"].as_str().unwrap_or_default().to_owned(),
        scan_critical: scan["counts"]["critical"].as_i64().unwrap_or(0),
        scan_high: scan["counts"]["high"].as_i64().unwrap_or(0),
    }))
}

/// Thao tác trên liên kết (spec "Quản lý liên kết repo"). Trả khóa webhook mới khi tạo lại.
pub async fn manage(
    state: &AppState,
    m: &Membership,
    app: &DevApp,
    action: &str,
    branch: &str,
    pattern: &str,
    token: &str,
) -> DevResult<Option<String>> {
    if !m.role.can_release() {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "insufficient_role",
            "Chỉ Chủ sở hữu và Quản trị sửa được liên kết repo.",
            "Only Owners and Admins can change the repository link.",
        ));
    }
    let link = link_for_app(&state.db, &app.app_id).await?.ok_or_else(|| {
        problem(
            StatusCode::NOT_FOUND,
            "not_found",
            "App chưa liên kết repo.",
            "The app has no linked repository.",
        )
    })?;
    let mut secret = None;
    match action {
        "settings" => {
            let branch = branch.trim();
            if !valid_branch(branch) {
                return Err(invalid_field(
                    "invalid_branch",
                    "Tên nhánh đích không hợp lệ.",
                    "The target branch name is not valid.",
                ));
            }
            let pattern = pattern.trim();
            if link.provider().has_assets() && !valid_asset_pattern(pattern) {
                return Err(invalid_field(
                    "invalid_asset_pattern",
                    "Mẫu tên tệp release phải có {version} và chỉ dùng chữ, số, '.', '-', '_', '+'.",
                    "The release file name pattern must include {version} and only use letters, digits, '.', '-', '_', '+'.",
                ));
            }
            sqlx::query("UPDATE repo_links SET branch = $2, asset_pattern = $3 WHERE id = $1")
                .bind(link.id)
                .bind(branch)
                .bind(link.provider().has_assets().then_some(pattern))
                .execute(&state.db)
                .await?;
        }
        "token" => {
            let token = token.trim();
            if token.is_empty() || token.len() > 1000 || token.contains(char::is_whitespace) {
                return Err(invalid_field(
                    "repo_auth",
                    "Token không hợp lệ.",
                    "The token is not valid.",
                ));
            }
            // Token mới thì tiếp tục theo dõi nếu trước đó bị dừng vì token.
            sqlx::query(
                "UPDATE repo_links SET token_enc = $2,
                     state = CASE WHEN state = 'token_invalid' THEN 'active' ELSE state END,
                     next_check_at = now()
                 WHERE id = $1",
            )
            .bind(link.id)
            .bind(state.data_key.encrypt_text(token, &token_aad(link.id)))
            .execute(&state.db)
            .await?;
        }
        "remove-token" => {
            sqlx::query("UPDATE repo_links SET token_enc = NULL WHERE id = $1")
                .bind(link.id)
                .execute(&state.db)
                .await?;
        }
        "pause" => {
            sqlx::query("UPDATE repo_links SET state = 'paused' WHERE id = $1")
                .bind(link.id)
                .execute(&state.db)
                .await?;
        }
        "resume" => {
            if link.provider() == Provider::Azure && !state.repo.azure_devops {
                return Err(problem(
                    StatusCode::CONFLICT,
                    "repo_provider_disabled",
                    AZURE_OFF_VI,
                    AZURE_OFF_EN,
                ));
            }
            sqlx::query(
                "UPDATE repo_links SET state = 'active', next_check_at = now(), last_error = NULL
                 WHERE id = $1",
            )
            .bind(link.id)
            .execute(&state.db)
            .await?;
        }
        "webhook-secret" => {
            let s = new_secret();
            sqlx::query("UPDATE repo_links SET webhook_secret_enc = $2 WHERE id = $1")
                .bind(link.id)
                .bind(state.data_key.encrypt_text(&s, &hook_aad(link.id)))
                .execute(&state.db)
                .await?;
            secret = Some(s);
        }
        _ => {
            return Err(problem(
                StatusCode::NOT_FOUND,
                "not_found",
                "Không tìm thấy.",
                "Not found.",
            ))
        }
    }
    audit::record(
        &state.db,
        Actor::User(m.subject),
        "repo_link.update",
        Some(&app.app_id),
        None,
        json!({ "action": action }),
    )
    .await;
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> RepoConfig {
        RepoConfig {
            github_api_url: Url::parse("https://api.github.com").unwrap(),
            azure_devops_url: Url::parse("https://dev.azure.com").unwrap(),
            github_token: None,
            allow_loopback: false,
            azure_devops: true,
        }
    }

    fn code(e: DevError) -> &'static str {
        match e {
            DevError::Problem(p) => p.code,
            _ => "",
        }
    }

    #[test]
    fn parses_provider_urls() {
        let c = cfg();
        let gh = parse_repo_url(&c, " https://github.com/Acme/app.git/ ").unwrap();
        assert_eq!(gh.provider, Provider::GitHub);
        assert_eq!(gh.repository, "https://github.com/Acme/app");
        assert_eq!(gh.api_base, "https://api.github.com");
        assert_eq!(gh.project_ref, "Acme/app");

        let gl = parse_repo_url(&c, "https://gitlab.example.vn/team/sub/app/-/tree/main").unwrap();
        assert_eq!(gl.provider, Provider::GitLab);
        assert_eq!(gl.repository, "https://gitlab.example.vn/team/sub/app");
        assert_eq!(gl.api_base, "https://gitlab.example.vn/api/v4");
        assert_eq!(gl.project_ref, "team/sub/app");

        let az = parse_repo_url(&c, "https://dev.azure.com/acme/My%20Project/_git/app").unwrap();
        assert_eq!(az.provider, Provider::Azure);
        assert_eq!(az.api_base, "https://dev.azure.com/acme");
        assert_eq!(az.project_ref, "My Project/app");
        assert_eq!(
            az.repository,
            "https://dev.azure.com/acme/My%20Project/_git/app"
        );
    }

    /// Scenario "URL SSH" và các URL bị từ chối.
    #[test]
    fn rejects_bad_urls() {
        let c = cfg();
        for bad in [
            "git@github.com:acme/app.git",
            "ssh://git@gitlab.com/a/b.git",
            "http://gitlab.example.vn/a/b",
            "http://127.0.0.1:9000/a/b",
            "https://github.com/acme",
            "https://user:tok@github.com/acme/app",
            "https://dev.azure.com/acme/proj/app",
            "ftp://example.com/a/b",
            "https://gitlab.example.vn/only",
            "https://github.com/acme/../x",
        ] {
            assert_eq!(
                code(parse_repo_url(&c, bad).unwrap_err()),
                "invalid_repo_url",
                "{bad}"
            );
        }
        let mut dev = cfg();
        dev.allow_loopback = true;
        assert!(parse_repo_url(&dev, "http://127.0.0.1:9000/a/b").is_ok());
        assert!(parse_repo_url(&dev, "http://gitlab.example.vn/a/b").is_err());
    }

    /// disable-azure-devops-repos, scenario "Azure DevOps đang tắt": mọi URL Azure DevOps bị từ chối
    /// cạnh ô URL; GitHub và GitLab vẫn nhận.
    #[test]
    fn azure_devops_off_rejects_azure_urls() {
        let mut c = cfg();
        c.azure_devops = false;
        for url in [
            "https://dev.azure.com/acme/Proj/_git/app",
            "https://dev.azure.com/acme/proj/app",
        ] {
            match parse_repo_url(&c, url).unwrap_err() {
                DevError::Problem(p) => {
                    assert_eq!(p.code, "invalid_repo_url", "{url}");
                    assert_eq!(field_of(p.code), "repo_url");
                    assert_eq!(p.vi, AZURE_OFF_VI);
                }
                e => panic!("{url}: {e:?}"),
            }
        }
        assert!(parse_repo_url(&c, "https://github.com/acme/app").is_ok());
        assert!(parse_repo_url(&c, "https://gitlab.com/acme/app").is_ok());
    }

    /// Scenario "URL nội bộ bị chặn": địa chỉ nội bộ, loopback, link-local đều bị chặn.
    #[test]
    fn blocks_internal_addresses() {
        for ip in [
            "10.0.0.5",
            "172.16.1.1",
            "192.168.1.1",
            "127.0.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.5",
            "64:ff9b::a00:5",
            "224.0.0.1",
        ] {
            assert!(!ip_allowed(ip.parse().unwrap(), false), "{ip}");
        }
        for ip in ["140.82.112.3", "2606:4700::1111", "8.8.8.8"] {
            assert!(ip_allowed(ip.parse().unwrap(), false), "{ip}");
        }
        assert!(ip_allowed("127.0.0.1".parse().unwrap(), true));
        assert!(!ip_allowed("10.0.0.5".parse().unwrap(), true));
    }

    #[tokio::test]
    async fn literal_internal_host_is_refused_before_any_request() {
        let c = cfg();
        let repo = parse_repo_url(&c, "https://10.0.0.5/a/b").unwrap();
        assert_eq!(
            code(check_public_host(&c, &repo).await.unwrap_err()),
            "repo_not_public"
        );
        let fetcher = fetcher(&c).unwrap();
        let err = fetch::get(&fetcher, "https://10.0.0.5/api/v4/projects", None, None)
            .await
            .unwrap_err();
        assert!(matches!(err, FetchError::Blocked(_)), "{err:?}");
        // Tên máy trỏ về loopback cũng bị chặn ở bộ phân giải DNS.
        let err = fetch::get(&fetcher, "https://localhost:1/x", None, None)
            .await
            .unwrap_err();
        assert!(
            matches!(err, FetchError::Network(_) | FetchError::Blocked(_)),
            "{err:?}"
        );
    }

    #[test]
    fn branches_and_patterns() {
        for ok in ["releases", "release/v1", "main", "feature_x-1.2"] {
            assert!(valid_branch(ok), "{ok}");
        }
        for bad in [
            "", "-x", "a..b", "a b", "x/", "x.lock", "/x", "a//b", "x;rm",
        ] {
            assert!(!valid_branch(bad), "{bad}");
        }
        assert!(valid_asset_pattern("{app}-{version}-{platform}.zip"));
        assert!(valid_asset_pattern("app_{version}.zip"));
        assert!(!valid_asset_pattern("{app}.zip"));
        assert!(!valid_asset_pattern("../{version}.zip"));
        assert!(!valid_asset_pattern("{version}/x.zip"));
        assert_eq!(
            asset_name(
                "{app}-{version}-{platform}.zip",
                "soundlab",
                "1.3.0",
                "windows-x64"
            ),
            "soundlab-1.3.0-windows-x64.zip"
        );
        assert_eq!(tag_version("v1.3.0"), Some(semver::Version::new(1, 3, 0)));
        assert_eq!(tag_version("1.3.0"), Some(semver::Version::new(1, 3, 0)));
        assert_eq!(tag_version("nightly"), None);
    }

    /// Scenario "Webhook giả": chữ ký sai bị từ chối; đúng thì nhận.
    #[test]
    fn webhook_signatures() {
        let secret = "s3cret";
        let body = br#"{"ref":"refs/heads/releases"}"#;
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(body);
        let sig = format!("sha256={}", hex(&mac.finalize().into_bytes()));
        let mut h = HeaderMap::new();
        h.insert("x-hub-signature-256", sig.parse().unwrap());
        assert!(verify_hook(Provider::GitHub, secret, &h, body));
        assert!(!verify_hook(Provider::GitHub, "other", &h, body));
        assert!(!verify_hook(Provider::GitHub, secret, &h, b"{}"));
        assert!(!verify_hook(
            Provider::GitHub,
            secret,
            &HeaderMap::new(),
            body
        ));

        let mut h = HeaderMap::new();
        h.insert("x-gitlab-token", secret.parse().unwrap());
        assert!(verify_hook(Provider::GitLab, secret, &h, body));
        assert!(!verify_hook(Provider::GitLab, "s3cre", &h, body));

        use base64::Engine;
        let basic = base64::engine::general_purpose::STANDARD.encode(format!("veco:{secret}"));
        let mut h = HeaderMap::new();
        h.insert("authorization", format!("Basic {basic}").parse().unwrap());
        assert!(verify_hook(Provider::Azure, secret, &h, body));
        assert!(!verify_hook(Provider::Azure, "x", &h, body));
    }

    // ---------- Nhà cung cấp giả (task 1.3) ----------

    const HEAD: &str = "1111111111111111111111111111111111111111";
    const TAGGED: &str = "2222222222222222222222222222222222222222";
    const OFF_BRANCH: &str = "3333333333333333333333333333333333333333";
    const TOKEN: &str = "tok-secret";

    /// Máy chủ giả cho cả ba nhà cung cấp. Khi `private`, mọi yêu cầu phải mang đúng token theo
    /// kiểu của nhà cung cấp (GitHub 404, GitLab 401, Azure 203 khi thiếu).
    async fn fake(private: bool) -> String {
        use axum::{extract::Request, http::HeaderMap as H, response::IntoResponse, Router};
        async fn handle(
            axum::extract::State(private): axum::extract::State<bool>,
            req: Request,
        ) -> axum::response::Response {
            use axum::http::StatusCode as S;
            let h: &H = req.headers();
            let get = |k: &str| {
                h.get(k)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default()
                    .to_owned()
            };
            let path = req.uri().path().to_owned();
            let query = req.uri().query().unwrap_or_default().to_owned();
            let basic = {
                use base64::Engine;
                format!(
                    "Basic {}",
                    base64::engine::general_purpose::STANDARD.encode(format!(":{TOKEN}"))
                )
            };
            let json = |v: Value| axum::Json(v).into_response();
            // ---- GitHub: /repos/acme/app/...
            if let Some(rest) = path.strip_prefix("/repos/acme/app/") {
                if private && get("authorization") != format!("Bearer {TOKEN}") {
                    return S::NOT_FOUND.into_response();
                }
                return match rest {
                    "branches/releases" => json(json!({"commit": {"sha": HEAD}})),
                    "branches/nope" => S::NOT_FOUND.into_response(),
                    "contents/f-app.toml" if get("accept") == "application/vnd.github.raw" => {
                        "id = \"x\"".into_response()
                    }
                    "releases" => json(json!([
                        {"tag_name": "v1.1.0", "draft": false, "assets": [
                            {"name": "x-1.1.0-windows-x64.zip", "url": "ASSET_URL", "size": 3}
                        ]},
                        {"tag_name": "v9.9.9", "draft": true, "assets": []},
                        {"tag_name": "nightly", "draft": false, "assets": []}
                    ])),
                    "commits/v1.1.0" => json(json!({"sha": TAGGED})),
                    r if r == format!("compare/{TAGGED}...releases") => {
                        json(json!({"status": "ahead"}))
                    }
                    r if r == format!("compare/{OFF_BRANCH}...releases") => {
                        json(json!({"status": "diverged"}))
                    }
                    r if r.starts_with("zipball/") => b"PK-zip".to_vec().into_response(),
                    _ => S::NOT_FOUND.into_response(),
                };
            }
            if path == "/gh-asset" {
                if private && get("authorization") != format!("Bearer {TOKEN}") {
                    return S::NOT_FOUND.into_response();
                }
                return if get("accept") == "application/octet-stream" {
                    b"PK-asset".to_vec().into_response()
                } else {
                    S::NOT_ACCEPTABLE.into_response()
                };
            }
            // ---- GitLab: /api/v4/projects/team%2Fapp/...
            if let Some(rest) = path.strip_prefix("/api/v4/projects/team%2Fapp/") {
                if private && get("private-token") != TOKEN {
                    return S::UNAUTHORIZED.into_response();
                }
                return match rest {
                    "repository/branches/releases" => json(json!({"commit": {"id": HEAD}})),
                    "repository/files/f-app.toml/raw" if query == format!("ref={HEAD}") => {
                        "id = \"x\"".into_response()
                    }
                    "releases" => json(json!([
                        {"tag_name": "1.1.0", "commit": {"id": TAGGED},
                         "assets": {"links": [{"name": "x-1.1.0-linux-x64.zip", "url": "https://elsewhere.example/x", "direct_asset_url": "DIRECT"}]}}
                    ])),
                    "repository/merge_base" => {
                        let tagged = query.contains(TAGGED);
                        json(
                            json!({"id": if tagged { TAGGED } else { "0000000000000000000000000000000000000000" }}),
                        )
                    }
                    "repository/archive.zip" => b"PK-zip".to_vec().into_response(),
                    _ => S::NOT_FOUND.into_response(),
                };
            }
            // ---- Azure DevOps: /acme/Proj/_apis/git/repositories/app/...
            if let Some(rest) = path.strip_prefix("/acme/Proj/_apis/git/repositories/app/") {
                if private && get("authorization") != basic {
                    return (S::NON_AUTHORITATIVE_INFORMATION, "<html>sign in</html>")
                        .into_response();
                }
                return match rest {
                    "refs" if query.contains("filter=heads%2Freleases") => json(json!({"value": [
                        {"name": "refs/heads/releases-old", "objectId": OFF_BRANCH},
                        {"name": "refs/heads/releases", "objectId": HEAD}
                    ]})),
                    "refs" if query.contains("filter=tags%2F") => json(json!({"value": [
                        {"name": "refs/tags/v1.1.0", "objectId": "4444444444444444444444444444444444444444", "peeledObjectId": TAGGED},
                        {"name": "refs/tags/v1.0.0", "objectId": OFF_BRANCH}
                    ]})),
                    "items" if query.contains("path=%2Ff-app.toml") => "id = \"x\"".into_response(),
                    "items" if query.contains("%24format=zip") => {
                        b"PK-zip".to_vec().into_response()
                    }
                    r if r == format!("commits/{TAGGED}/mergebases") => {
                        json(json!({"value": [{"commitId": TAGGED}]}))
                    }
                    _ => S::NOT_FOUND.into_response(),
                };
            }
            S::NOT_FOUND.into_response()
        }
        let app = Router::new().fallback(handle).with_state(private);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        base
    }

    fn local_cfg(base: &str) -> RepoConfig {
        RepoConfig {
            github_api_url: Url::parse(base).unwrap(),
            azure_devops_url: Url::parse(base).unwrap(),
            github_token: None,
            allow_loopback: true,
            azure_devops: true,
        }
    }

    async fn exercise(provider: Provider, private: bool) {
        let base = fake(private).await;
        let cfg = local_cfg(&base);
        let url = match provider {
            Provider::GitHub => "https://github.com/acme/app".to_owned(),
            Provider::GitLab => format!("{base}/team/app"),
            Provider::Azure => "https://dev.azure.com/acme/Proj/_git/app".to_owned(),
        };
        let repo = parse_repo_url(&cfg, &url).unwrap();
        let f = fetcher(&cfg).unwrap();
        let token = private.then_some(TOKEN);
        let c = RepoClient::with(&f, repo.clone(), token);
        let label = format!("{provider:?} private={private}");

        assert_eq!(
            c.head("releases").await.unwrap().as_deref(),
            Some(HEAD),
            "{label}"
        );
        assert_eq!(c.head("nope").await.unwrap(), None, "{label}");
        assert_eq!(
            c.file(HEAD, MANIFEST_FILE).await.unwrap().as_deref(),
            Some("id = \"x\""),
            "{label}"
        );

        let releases = c.releases().await.unwrap();
        let r = releases
            .iter()
            .find(|r| r.version == semver::Version::new(1, 1, 0))
            .unwrap();
        assert_eq!(c.tag_commit(r).await.unwrap(), TAGGED, "{label}");
        assert!(
            c.contains(TAGGED, "releases", HEAD).await.unwrap(),
            "{label}"
        );
        assert!(c.contains(HEAD, "releases", HEAD).await.unwrap(), "{label}");
        match provider {
            Provider::GitHub => {
                // Bản nháp và tag không phải SemVer bị bỏ.
                assert_eq!(releases.len(), 1);
                assert!(!c.contains(OFF_BRANCH, "releases", HEAD).await.unwrap());
                let mut a = r.assets[0].clone();
                a.url = format!("{base}/gh-asset");
                let dir = tempfile::tempdir().unwrap();
                assert_eq!(c.asset(&a, &dir.path().join("a"), 100).await.unwrap(), 8);
            }
            Provider::GitLab => {
                assert_eq!(r.assets[0].url, "DIRECT");
                assert!(!c.contains(OFF_BRANCH, "releases", HEAD).await.unwrap());
            }
            Provider::Azure => {
                assert_eq!(releases.len(), 2);
                assert!(r.assets.is_empty());
                // Tag nhẹ: commit là objectId.
                let old = releases.iter().find(|r| r.tag == "v1.0.0").unwrap();
                assert_eq!(old.commit.as_deref(), Some(OFF_BRANCH));
            }
        }
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            c.archive(HEAD, &dir.path().join("src.zip"), 100)
                .await
                .unwrap(),
            6,
            "{label}"
        );

        if private {
            // Thiếu token: lỗi xác thực (GitLab, Azure) hoặc không thấy repo (GitHub).
            let anon = RepoClient::with(&f, repo.clone(), None);
            let err = anon.releases().await.unwrap_err();
            match provider {
                Provider::GitHub => assert_eq!(err, RepoError::NotFound),
                _ => assert!(matches!(err, RepoError::Auth(_)), "{label}: {err:?}"),
            }
            let wrong = RepoClient::with(&f, repo, Some("wrong"));
            assert!(wrong.releases().await.is_err(), "{label}");
        }
    }

    /// Task 1.3: ba nhà cung cấp, repo công khai và repo cần token.
    #[tokio::test]
    async fn providers_public_and_private() {
        for provider in [Provider::GitHub, Provider::GitLab, Provider::Azure] {
            exercise(provider, false).await;
            exercise(provider, true).await;
        }
    }

    /// Kiểm thử với GitHub thật, chạy tay (cần mạng):
    /// `FECO_GITHUB_LIVE_REPO=https://github.com/owner/repo FECO_GITHUB_LIVE_TOKEN=... cargo test
    /// -p feco-server --lib github_live -- --ignored --nocapture`. Token chỉ đọc từ biến môi trường.
    #[tokio::test]
    #[ignore = "cần mạng và repo GitHub thật"]
    async fn github_live() {
        let url = std::env::var("FECO_GITHUB_LIVE_REPO").expect("FECO_GITHUB_LIVE_REPO");
        let token = std::env::var("FECO_GITHUB_LIVE_TOKEN")
            .ok()
            .filter(|t| !t.is_empty());
        let branch = std::env::var("FECO_GITHUB_LIVE_BRANCH").unwrap_or_else(|_| "main".into());
        let cfg = cfg();
        let repo = parse_repo_url(&cfg, &url).unwrap();
        let f = fetcher(&cfg).unwrap();
        let c = RepoClient::with(&f, repo.clone(), token.as_deref());

        let head = c.head(&branch).await.unwrap().expect("nhánh có commit");
        println!("head {branch} = {head}");
        assert_eq!(head.len(), 40);
        assert_eq!(c.head("nhanh-khong-ton-tai-veco").await.unwrap(), None);
        let manifest = c.file(&head, MANIFEST_FILE).await.unwrap();
        println!(
            "{MANIFEST_FILE}: {}",
            manifest
                .as_deref()
                .map_or("không có".into(), |m| format!("{} byte", m.len()))
        );

        let releases = c.releases().await.unwrap();
        println!("{} release SemVer", releases.len());
        for (i, r) in releases.iter().enumerate().take(5) {
            let commit = c.tag_commit(r).await.unwrap();
            let on = c.contains(&commit, &branch, &head).await.unwrap();
            let assets: Vec<_> = r.assets.iter().map(|a| a.name.as_str()).collect();
            println!(
                "  {} ({}) commit {commit} trên {branch}: {on}; tệp: {assets:?}",
                r.tag, r.version
            );
            if let Some(a) = r
                .assets
                .iter()
                .filter(|_| i == 0)
                .min_by_key(|a| a.name.len())
            {
                let dir = tempfile::tempdir().unwrap();
                let n = c.asset(a, &dir.path().join("a"), 2 << 30).await.unwrap();
                println!("    tải {} = {n} byte", a.name);
                assert!(n > 0);
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let n = c
            .archive(&head, &dir.path().join("src.zip"), 2 << 30)
            .await
            .unwrap();
        println!("mã nguồn {head} = {n} byte");
        assert!(n > 0);
        let bytes = std::fs::read(dir.path().join("src.zip")).unwrap();
        assert_eq!(&bytes[..2], b"PK", "tệp mã nguồn là zip");

        let wrong = RepoClient::with(&f, repo, Some("github_pat_sai"));
        let err = wrong.head(&branch).await.unwrap_err();
        println!("token sai: {err:?}");
        assert!(matches!(err, RepoError::Auth(401)), "{err:?}");
    }

    /// Task 2.2: bản mã token/khóa webhook gắn với đúng liên kết; `Debug` không in bí mật.
    #[test]
    fn secrets_are_bound_to_their_link_and_never_printed() {
        let key = crate::crypto::DataKey::from_bytes(&[7u8; 32]).unwrap();
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let tok = key.encrypt_text(TOKEN, &token_aad(a));
        let hook = key.encrypt_text("hook-secret", &hook_aad(a));
        assert_eq!(key.decrypt_text(&tok, &token_aad(a)).unwrap(), TOKEN);
        assert_eq!(
            key.decrypt_text(&hook, &hook_aad(a)).unwrap(),
            "hook-secret"
        );
        // Chép bản mã sang liên kết khác, hoặc dùng token làm khóa webhook: không giải mã được.
        assert!(key.decrypt_text(&tok, &token_aad(b)).is_err());
        assert!(key.decrypt_text(&hook, &hook_aad(b)).is_err());
        assert!(key.decrypt_text(&tok, &hook_aad(a)).is_err());

        let link = Link {
            id: a,
            app_id: "x".into(),
            provider: "gitlab".into(),
            repository: "https://gitlab.com/team/app".into(),
            api_base: "https://gitlab.com/api/v4".into(),
            project_ref: "team/app".into(),
            branch: "releases".into(),
            asset_pattern: None,
            token_enc: Some(tok.clone()),
            webhook_secret_enc: hook.clone(),
            state: "active".into(),
            last_commit: None,
            last_release: None,
            processed_tags: Vec::new(),
            last_checked_at: None,
            last_error: None,
            commit_scan: None,
            created_by: Uuid::new_v4(),
        };
        let printed = format!("{link:?}");
        assert!(
            !printed.contains(&tok) && !printed.contains(&hook),
            "{printed}"
        );
        assert!(printed.contains("<redacted>"));

        let cfg = cfg();
        let f = fetcher(&cfg).unwrap();
        let client = RepoClient::with(&f, link.repo_ref(), Some(TOKEN));
        let printed = format!("{client:?}");
        assert!(!printed.contains(TOKEN), "{printed}");
    }

    #[test]
    fn field_mapping() {
        assert_eq!(field_of("branch_not_found"), "branch");
        assert_eq!(field_of("repo_not_public"), "repo_url");
        assert_eq!(field_of("missing_package"), "packages");
        assert_eq!(field_of("manifest_not_found"), "manifest");
    }
}
