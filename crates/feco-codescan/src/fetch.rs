//! Tải mã nguồn từ GitHub, GitLab và Azure DevOps qua API HTTP (thay đổi repo-linked-submission,
//! design L1), kể cả repo riêng tư.
//!
//! Token gửi bằng header và **chỉ** tới đúng máy chủ đã gọi: chuyển hướng được theo tay (client phải
//! tạo bằng [`http_client`], không tự theo chuyển hướng), và khi đích chuyển hướng khác scheme, máy
//! hoặc cổng thì header token bị bỏ. Lý do: `reqwest` bỏ `Authorization` khi đổi máy nhưng không bỏ
//! header riêng như `PRIVATE-TOKEN` của GitLab; GitHub chuyển `zipball` sang `codeload.github.com`.

use std::{io::Write, path::Path, time::Duration};

use reqwest::{
    header::{HeaderName, HeaderValue, AUTHORIZATION, LOCATION},
    Url,
};

use crate::archive::FetchError;

/// Số lần chuyển hướng tối đa.
const MAX_REDIRECTS: usize = 5;

/// Kiểm một URL trước khi gửi (kể cả mỗi bước chuyển hướng), ví dụ chặn địa chỉ nội bộ.
pub type UrlGuard = dyn Fn(&Url) -> Result<(), String> + Send + Sync;

/// Client HTTP không tự theo chuyển hướng, kèm bộ kiểm URL tùy chọn.
#[derive(Clone)]
pub struct Fetcher {
    pub http: reqwest::Client,
    guard: Option<std::sync::Arc<UrlGuard>>,
}

impl Fetcher {
    /// `builder` nên đặt sẵn timeout, bộ phân giải DNS...; chuyển hướng luôn bị tắt.
    pub fn new(
        builder: reqwest::ClientBuilder,
        guard: Option<std::sync::Arc<UrlGuard>>,
    ) -> Result<Self, String> {
        let http = builder
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("veco-source-scan")
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { http, guard })
    }

    fn check(&self, url: &Url) -> Result<(), FetchError> {
        match &self.guard {
            Some(guard) => guard(url).map_err(FetchError::Blocked),
            None => Ok(()),
        }
    }
}

/// Client cho [`download`] không có bộ kiểm URL.
pub fn http_client(timeout: Duration) -> Result<Fetcher, String> {
    Fetcher::new(reqwest::Client::builder().timeout(timeout), None)
}

/// Header xác thực tới máy chủ repo. `Debug` không in giá trị.
#[derive(Clone)]
pub struct RepoAuth {
    name: HeaderName,
    value: HeaderValue,
}

impl std::fmt::Debug for RepoAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RepoAuth({}: ***)", self.name)
    }
}

impl RepoAuth {
    fn new(name: HeaderName, value: &str) -> Option<Self> {
        let mut value = HeaderValue::from_str(value).ok()?;
        value.set_sensitive(true);
        Some(Self { name, value })
    }

    /// GitHub: `Authorization: Bearer <token>`.
    pub fn github(token: &str) -> Option<Self> {
        Self::new(AUTHORIZATION, &format!("Bearer {}", token.trim()))
    }

    /// GitLab: `PRIVATE-TOKEN: <token>`.
    pub fn gitlab(token: &str) -> Option<Self> {
        Self::new(HeaderName::from_static("private-token"), token.trim())
    }

    /// Azure DevOps: Basic với tên rỗng và mật khẩu là PAT.
    pub fn azure(token: &str) -> Option<Self> {
        use base64::Engine;
        let basic = base64::engine::general_purpose::STANDARD.encode(format!(":{}", token.trim()));
        Self::new(AUTHORIZATION, &format!("Basic {basic}"))
    }

    pub fn header(&self) -> (&HeaderName, &HeaderValue) {
        (&self.name, &self.value)
    }
}

fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

/// Gửi `GET url`, theo tối đa 5 chuyển hướng; `auth` chỉ đi kèm khi cùng nguồn với `url`. Chuyển
/// hướng từ HTTPS sang HTTP bị từ chối. Trả phản hồi cuối (chưa kiểm mã trạng thái).
pub async fn get(
    http: &Fetcher,
    url: &str,
    auth: Option<&RepoAuth>,
    accept: Option<&str>,
) -> Result<reqwest::Response, FetchError> {
    let origin = Url::parse(url).map_err(|e| FetchError::Io(format!("URL không hợp lệ: {e}")))?;
    let mut current = origin.clone();
    for _ in 0..=MAX_REDIRECTS {
        http.check(&current)?;
        let mut req = http.http.get(current.clone());
        if let Some(accept) = accept {
            req = req.header(reqwest::header::ACCEPT, accept);
        }
        if let Some(auth) = auth.filter(|_| same_origin(&origin, &current)) {
            req = req.header(auth.name.clone(), auth.value.clone());
        }
        let res = req
            .send()
            .await
            .map_err(|e| FetchError::Network(e.without_url().to_string()))?;
        if !res.status().is_redirection() {
            return Ok(res);
        }
        let Some(next) = res
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|loc| current.join(loc).ok())
        else {
            return Err(FetchError::Status(res.status().as_u16()));
        };
        if current.scheme() == "https" && next.scheme() != "https" {
            return Err(FetchError::Io(
                "chuyển hướng từ HTTPS sang HTTP bị từ chối".into(),
            ));
        }
        current = next;
    }
    Err(FetchError::Io("quá nhiều chuyển hướng".into()))
}

/// Tải `url` vào `dest`, tối đa `max_bytes`. Lỗi 5xx/429 là [`FetchError::Network`] (thử lại
/// sau), 4xx là [`FetchError::Status`].
pub async fn download(
    http: &Fetcher,
    url: &str,
    auth: Option<&RepoAuth>,
    accept: Option<&str>,
    dest: &Path,
    max_bytes: u64,
) -> Result<u64, FetchError> {
    let mut res = get(http, url, auth, accept).await?;
    let status = res.status();
    if status.is_server_error() || status.as_u16() == 429 {
        return Err(FetchError::Network(format!("HTTP {}", status.as_u16())));
    }
    if !status.is_success() {
        return Err(FetchError::Status(status.as_u16()));
    }
    if res.content_length().is_some_and(|n| n > max_bytes) {
        return Err(FetchError::TooLarge(max_bytes));
    }
    let mut file = std::fs::File::create(dest).map_err(|e| FetchError::Io(e.to_string()))?;
    let mut total = 0u64;
    while let Some(chunk) = res
        .chunk()
        .await
        .map_err(|e| FetchError::Network(e.without_url().to_string()))?
    {
        total += chunk.len() as u64;
        if total > max_bytes {
            drop(file);
            let _ = std::fs::remove_file(dest);
            return Err(FetchError::TooLarge(max_bytes));
        }
        file.write_all(&chunk)
            .map_err(|e| FetchError::Io(e.to_string()))?;
    }
    file.flush().map_err(|e| FetchError::Io(e.to_string()))?;
    Ok(total)
}

/// Ghép `base` với các đoạn đường dẫn (mỗi đoạn được mã hóa, `/` thành `%2F`).
pub fn api_url(base: &str, segments: &[&str]) -> Result<Url, FetchError> {
    let mut url = Url::parse(base.trim_end_matches('/'))
        .map_err(|e| FetchError::Io(format!("URL không hợp lệ: {e}")))?;
    url.path_segments_mut()
        .map_err(|_| FetchError::Io("URL không có đường dẫn".into()))?
        .pop_if_empty()
        .extend(segments);
    Ok(url)
}

fn check_commit(commit: &str) -> Result<(), FetchError> {
    if crate::archive::valid_commit(commit) {
        Ok(())
    } else {
        Err(FetchError::Io(format!("commit không hợp lệ: {commit}")))
    }
}

/// GitHub qua API: `GET {api}/repos/{owner}/{repo}/zipball/{commit}` (chuyển hướng sang
/// codeload, token bị bỏ khi đổi máy).
#[allow(clippy::too_many_arguments)]
pub async fn download_github_api_zip(
    http: &Fetcher,
    api_base: &str,
    owner: &str,
    repo: &str,
    commit: &str,
    auth: Option<&RepoAuth>,
    dest: &Path,
    max_bytes: u64,
) -> Result<u64, FetchError> {
    check_commit(commit)?;
    let url = api_url(api_base, &["repos", owner, repo, "zipball", commit])?;
    download(http, url.as_str(), auth, None, dest, max_bytes).await
}

/// GitLab: `GET {api}/projects/{nhóm%2Frepo}/repository/archive.zip?sha={commit}`.
pub async fn download_gitlab_zip(
    http: &Fetcher,
    api_base: &str,
    project: &str,
    commit: &str,
    auth: Option<&RepoAuth>,
    dest: &Path,
    max_bytes: u64,
) -> Result<u64, FetchError> {
    check_commit(commit)?;
    let mut url = api_url(
        api_base,
        &["projects", project, "repository", "archive.zip"],
    )?;
    url.query_pairs_mut().append_pair("sha", commit);
    download(http, url.as_str(), auth, None, dest, max_bytes).await
}

/// Azure DevOps: `GET {org}/{dự án}/_apis/git/repositories/{repo}/items?path=/&$format=zip&…`.
#[allow(clippy::too_many_arguments)]
pub async fn download_azure_zip(
    http: &Fetcher,
    org_base: &str,
    project: &str,
    repo: &str,
    commit: &str,
    auth: Option<&RepoAuth>,
    dest: &Path,
    max_bytes: u64,
) -> Result<u64, FetchError> {
    check_commit(commit)?;
    let mut url = api_url(
        org_base,
        &[project, "_apis", "git", "repositories", repo, "items"],
    )?;
    url.query_pairs_mut()
        .append_pair("path", "/")
        .append_pair("$format", "zip")
        .append_pair("download", "true")
        .append_pair("versionDescriptor.versionType", "commit")
        .append_pair("versionDescriptor.version", commit)
        .append_pair("api-version", "7.1");
    download(
        http,
        url.as_str(),
        auth,
        Some("application/zip"),
        dest,
        max_bytes,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    };

    use axum::{
        extract::{Request, State},
        http::{HeaderMap, StatusCode},
        response::{IntoResponse, Response},
        Router,
    };

    type Seen = Arc<Mutex<Vec<(String, HashMap<String, String>)>>>;

    /// Máy chủ giả ghi lại đường dẫn và header của mỗi yêu cầu. `/redirect-other` chuyển sang
    /// `other` (máy khác), `/redirect-same` chuyển sang `/file` cùng máy.
    async fn server(other: Option<String>) -> (String, Seen) {
        let seen: Seen = Arc::default();
        async fn handle(
            State((seen, other)): State<(Seen, Option<String>)>,
            req: Request,
        ) -> Response {
            let headers: &HeaderMap = req.headers();
            let map = headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_owned()))
                .collect();
            let path = req
                .uri()
                .path_and_query()
                .map(|p| p.as_str().to_owned())
                .unwrap_or_default();
            seen.lock().unwrap().push((path.clone(), map));
            if path.starts_with("/redirect-other") {
                let to = format!("{}/file", other.unwrap_or_default());
                return (StatusCode::FOUND, [("location", to)]).into_response();
            }
            if path.starts_with("/redirect-same") {
                return (StatusCode::FOUND, [("location", "/file".to_owned())]).into_response();
            }
            if path.starts_with("/boom") {
                return StatusCode::BAD_GATEWAY.into_response();
            }
            if path.starts_with("/missing") {
                return StatusCode::NOT_FOUND.into_response();
            }
            (StatusCode::OK, b"PK-zip-bytes".to_vec()).into_response()
        }
        let app = Router::new()
            .fallback(handle)
            .with_state((seen.clone(), other));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (base, seen)
    }

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    #[tokio::test]
    async fn token_is_dropped_on_cross_host_redirect() {
        let (other, other_seen) = server(None).await;
        let (base, seen) = server(Some(other)).await;
        let http = http_client(Duration::from_secs(10)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.zip");
        let auth = RepoAuth::gitlab("glpat-secret").unwrap();
        let n = download(
            &http,
            &format!("{base}/redirect-other"),
            Some(&auth),
            None,
            &dest,
            1000,
        )
        .await
        .unwrap();
        assert_eq!(n, 12);
        assert_eq!(seen.lock().unwrap()[0].1["private-token"], "glpat-secret");
        let other_seen = other_seen.lock().unwrap();
        assert_eq!(other_seen.len(), 1);
        assert!(!other_seen[0].1.contains_key("private-token"));
        assert!(!other_seen[0].1.contains_key("authorization"));
    }

    #[tokio::test]
    async fn token_kept_on_same_host_redirect() {
        let (base, seen) = server(None).await;
        let http = http_client(Duration::from_secs(10)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.zip");
        let auth = RepoAuth::github("ghp_x").unwrap();
        download(
            &http,
            &format!("{base}/redirect-same"),
            Some(&auth),
            None,
            &dest,
            1000,
        )
        .await
        .unwrap();
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[1].1["authorization"], "Bearer ghp_x");
    }

    #[tokio::test]
    async fn errors_and_limits() {
        let (base, _) = server(None).await;
        let http = http_client(Duration::from_secs(10)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.zip");
        assert!(matches!(
            download(&http, &format!("{base}/boom"), None, None, &dest, 1000).await,
            Err(FetchError::Network(_))
        ));
        assert_eq!(
            download(&http, &format!("{base}/missing"), None, None, &dest, 1000).await,
            Err(FetchError::Status(404))
        );
        assert_eq!(
            download(&http, &format!("{base}/file"), None, None, &dest, 5).await,
            Err(FetchError::TooLarge(5))
        );
        assert!(!dest.exists());
    }

    #[tokio::test]
    async fn provider_urls() {
        let (base, seen) = server(None).await;
        let http = http_client(Duration::from_secs(10)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.zip");
        download_gitlab_zip(
            &http,
            &format!("{base}/api/v4"),
            "group/sub/app",
            COMMIT,
            RepoAuth::gitlab("t").as_ref(),
            &dest,
            1000,
        )
        .await
        .unwrap();
        download_azure_zip(
            &http,
            &format!("{base}/acme"),
            "Proj One",
            "app",
            COMMIT,
            RepoAuth::azure("pat").as_ref(),
            &dest,
            1000,
        )
        .await
        .unwrap();
        download_github_api_zip(&http, &base, "acme", "app", COMMIT, None, &dest, 1000)
            .await
            .unwrap();
        let seen = seen.lock().unwrap().clone();
        assert_eq!(
            seen[0].0,
            format!("/api/v4/projects/group%2Fsub%2Fapp/repository/archive.zip?sha={COMMIT}")
        );
        assert!(seen[1].0.starts_with(
            "/acme/Proj%20One/_apis/git/repositories/app/items?path=%2F&%24format=zip"
        ));
        assert!(seen[1]
            .0
            .contains(&format!("versionDescriptor.version={COMMIT}")));
        // Basic base64(":pat")
        assert_eq!(seen[1].1["authorization"], "Basic OnBhdA==");
        assert_eq!(seen[2].0, format!("/repos/acme/app/zipball/{COMMIT}"));
        assert!(!seen[2].1.contains_key("authorization"));
        // Commit không hợp lệ: không gửi gì.
        assert!(
            download_gitlab_zip(&http, &base, "a/b", "main", None, &dest, 10)
                .await
                .is_err()
        );
    }

    /// Bộ kiểm URL chạy ở mỗi bước chuyển hướng: chuyển sang máy bị chặn thì không gửi gì tới đó.
    #[tokio::test]
    async fn guard_checks_every_redirect() {
        let (other, other_seen) = server(None).await;
        let (base, _) = server(Some(other.clone())).await;
        let blocked = Url::parse(&other).unwrap().port();
        let fetcher = Fetcher::new(
            reqwest::Client::builder(),
            Some(std::sync::Arc::new(move |u: &Url| {
                if u.port() == blocked {
                    Err(format!("{u} bị chặn"))
                } else {
                    Ok(())
                }
            })),
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let err = download(
            &fetcher,
            &format!("{base}/redirect-other"),
            None,
            None,
            &dir.path().join("a.zip"),
            1000,
        )
        .await
        .unwrap_err();
        assert!(matches!(err, FetchError::Blocked(_)), "{err:?}");
        assert!(other_seen.lock().unwrap().is_empty());
    }

    #[test]
    fn auth_debug_hides_token() {
        let auth = RepoAuth::gitlab("glpat-very-secret").unwrap();
        assert!(!format!("{auth:?}").contains("secret"));
    }
}
