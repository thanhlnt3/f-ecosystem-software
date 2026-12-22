//! Client mỏng cho Ory Kratos (design D2). veco-server không tự xử lý mật khẩu hay
//! phiên: nó chỉ chuyển yêu cầu của trình duyệt sang Kratos (kèm cookie) và trả lại
//! cookie Kratos đặt, để chèn được các bước của V-Eco (làm chậm, chống bot, không lộ
//! email đã tồn tại) vào giữa.

use axum::http::{header, HeaderValue, StatusCode};
use reqwest::redirect::Policy;
use serde_json::Value;
use url::Url;

/// Các luồng tự phục vụ của Kratos mà V-Eco hiển thị.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowKind {
    Login,
    Registration,
    Verification,
    Recovery,
    Settings,
}

impl FlowKind {
    pub const fn path(self) -> &'static str {
        match self {
            FlowKind::Login => "login",
            FlowKind::Registration => "registration",
            FlowKind::Verification => "verification",
            FlowKind::Recovery => "recovery",
            FlowKind::Settings => "settings",
        }
    }
}

/// Phản hồi của Kratos cho một lần gửi biểu mẫu.
#[derive(Debug)]
pub struct KratosResponse {
    pub status: StatusCode,
    pub body: Value,
    /// Các header `Set-Cookie` cần chuyển nguyên cho trình duyệt.
    pub set_cookies: Vec<HeaderValue>,
}

impl KratosResponse {
    /// Mã các thông báo cấp luồng và cấp trường (ví dụ 4000006: sai thông tin đăng nhập).
    pub fn message_ids(&self) -> Vec<i64> {
        message_ids(&self.body)
    }
}

pub fn message_ids(flow: &Value) -> Vec<i64> {
    let ui = &flow["ui"];
    let flow_msgs = ui["messages"].as_array().into_iter().flatten();
    let node_msgs = ui["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|n| n["messages"].as_array().into_iter().flatten());
    flow_msgs
        .chain(node_msgs)
        .filter_map(|m| m["id"].as_i64())
        .collect()
}

/// Thông tin trình duyệt gửi kèm cho Kratos, để Kratos ghi đúng thiết bị và địa chỉ IP
/// của người dùng vào phiên (thay vì của chính veco-server).
///
/// IP lấy từ địa chỉ kết nối; chỉ khi kết nối tới từ proxy trong `FECO_TRUSTED_PROXIES` mới
/// dùng `X-Forwarded-For` (xem [`crate::security::client_ip`]).
#[derive(Debug, Clone, Default)]
pub struct ClientInfo {
    pub user_agent: Option<String>,
    pub ip: Option<String>,
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for ClientInfo {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        let header_str = |name: &str| {
            parts
                .headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        // IP do lớp bảo vệ tính (chỉ tin X-Forwarded-For từ proxy tin cậy); không có thì
        // dùng địa chỉ kết nối.
        let ip = parts
            .extensions
            .get::<crate::security::ClientIp>()
            .map(|c| c.0)
            .or_else(|| {
                parts
                    .extensions
                    .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
                    .map(|c| c.0.ip())
            })
            .map(|ip| ip.to_string());
        Ok(ClientInfo {
            user_agent: header_str("user-agent"),
            ip,
        })
    }
}

/// Tùy chọn khi khởi tạo luồng.
#[derive(Debug, Clone, Default)]
pub struct InitOptions {
    pub return_to: Option<String>,
    /// `aal2` để yêu cầu bước xác thực thứ hai.
    pub aal: Option<String>,
    /// Bắt đăng nhập lại dù đang có phiên (để có phiên đặc quyền).
    pub refresh: bool,
}

/// Kết quả hỏi phiên hiện tại.
#[derive(Debug)]
pub enum Whoami {
    Anonymous,
    Session(Value),
    /// Phiên mới qua bước một; cần bước thứ hai trước khi dùng. Chứa địa chỉ chuyển hướng.
    NeedsSecondFactor(String),
}

#[derive(Debug, thiserror::Error)]
pub enum KratosError {
    #[error("không gọi được Kratos: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Kratos trả về dữ liệu không hợp lệ: {0}")]
    Body(String),
}

#[derive(Clone)]
pub struct KratosClient {
    http: reqwest::Client,
    public: Url,
    admin: Url,
    /// `/auth/after-login` của veco-server: đích sau đăng nhập và đăng ký (thay đổi
    /// oidc-login-and-token-reuse, design O3). `None` thì giữ nguyên `return_to`.
    after_login: Option<Url>,
}

impl KratosClient {
    pub fn new(public: Url, admin: Url) -> Self {
        let http = reqwest::Client::builder()
            // Proxy tự xử lý mọi chuyển hướng (303, 422) để trả đúng cho trình duyệt.
            .redirect(Policy::none())
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .expect("tạo HTTP client");
        KratosClient {
            http,
            public,
            admin,
            after_login: None,
        }
    }

    /// Đưa trình duyệt qua `after_login` sau khi đăng nhập hoặc đăng ký, kèm đích cũ ở
    /// tham số `next`. Đăng nhập bằng Google/GitHub về thẳng Kratos, không qua bước gửi
    /// biểu mẫu của veco-server, nên các việc sau đăng nhập được làm ở đó.
    pub fn with_after_login(mut self, url: Url) -> Self {
        self.after_login = Some(url);
        self
    }

    fn public_url(&self, path: &str) -> Url {
        self.public.join(path).expect("đường dẫn Kratos hợp lệ")
    }

    /// Địa chỉ để trình duyệt khởi tạo một luồng mới (Kratos sẽ chuyển hướng lại UI).
    pub fn browser_init_url(&self, kind: FlowKind, opts: &InitOptions) -> Url {
        let mut url = self.public_url(&format!("self-service/{}/browser", kind.path()));
        {
            let mut q = url.query_pairs_mut();
            let return_to = match (kind, &self.after_login) {
                (FlowKind::Login | FlowKind::Registration, Some(after)) => {
                    let mut u = after.clone();
                    if let Some(r) = &opts.return_to {
                        u.query_pairs_mut().append_pair("next", r);
                    }
                    Some(u.to_string())
                }
                _ => opts.return_to.clone(),
            };
            if let Some(r) = &return_to {
                q.append_pair("return_to", r);
            }
            if kind == FlowKind::Login {
                if let Some(aal) = &opts.aal {
                    q.append_pair("aal", aal);
                }
                if opts.refresh {
                    q.append_pair("refresh", "true");
                }
            }
        }
        if url.query() == Some("") {
            url.set_query(None);
        }
        url
    }

    async fn into_response(res: reqwest::Response) -> Result<KratosResponse, KratosError> {
        let status = StatusCode::from_u16(res.status().as_u16())
            .map_err(|e| KratosError::Body(e.to_string()))?;
        let set_cookies = res
            .headers()
            .get_all(reqwest::header::SET_COOKIE)
            .iter()
            .filter_map(|v| HeaderValue::from_bytes(v.as_bytes()).ok())
            .collect();
        let bytes = res.bytes().await?;
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).map_err(|e| KratosError::Body(e.to_string()))?
        };
        Ok(KratosResponse {
            status,
            body,
            set_cookies,
        })
    }

    fn with_cookie(req: reqwest::RequestBuilder, cookie: Option<&str>) -> reqwest::RequestBuilder {
        let req = req.header(header::ACCEPT.as_str(), "application/json");
        match cookie {
            Some(c) => req.header(header::COOKIE.as_str(), c),
            None => req,
        }
    }

    /// Lấy một luồng theo id (luồng kiểu browser cần cookie CSRF của trình duyệt).
    pub async fn get_flow(
        &self,
        kind: FlowKind,
        id: &str,
        cookie: Option<&str>,
    ) -> Result<KratosResponse, KratosError> {
        let mut url = self.public_url(&format!("self-service/{}/flows", kind.path()));
        url.query_pairs_mut().append_pair("id", id);
        let res = Self::with_cookie(self.http.get(url), cookie).send().await?;
        Self::into_response(res).await
    }

    /// Gửi biểu mẫu của một luồng, dạng `application/x-www-form-urlencoded`.
    pub async fn submit(
        &self,
        kind: FlowKind,
        id: &str,
        cookie: Option<&str>,
        form: &[(String, String)],
        client: &ClientInfo,
    ) -> Result<KratosResponse, KratosError> {
        let mut url = self.public_url(&format!("self-service/{}", kind.path()));
        url.query_pairs_mut().append_pair("flow", id);
        let body = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(form.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .finish();
        let res = Self::with_cookie(self.http.post(url), cookie)
            .header(
                header::CONTENT_TYPE.as_str(),
                "application/x-www-form-urlencoded",
            )
            .body(body);
        let res = Self::with_client(res, client).send().await?;
        Self::into_response(res).await
    }

    fn with_client(req: reqwest::RequestBuilder, client: &ClientInfo) -> reqwest::RequestBuilder {
        let req = match &client.user_agent {
            Some(ua) => req.header(header::USER_AGENT.as_str(), ua),
            None => req,
        };
        match &client.ip {
            Some(ip) => req.header("x-forwarded-for", ip),
            None => req,
        }
    }

    /// Phiên hiện tại của trình duyệt.
    pub async fn whoami(&self, cookie: Option<&str>) -> Result<Whoami, KratosError> {
        let Some(cookie) = cookie else {
            return Ok(Whoami::Anonymous);
        };
        let res = Self::with_cookie(
            self.http.get(self.public_url("sessions/whoami")),
            Some(cookie),
        )
        .send()
        .await?;
        let r = Self::into_response(res).await?;
        Ok(match r.status {
            StatusCode::OK => {
                // Thanh trên cùng hiện số tin chưa đọc của người này (chat_web::nav_badge).
                if let Some(id) = r.body["identity"]["id"]
                    .as_str()
                    .and_then(|s| s.parse().ok())
                {
                    crate::chat_web::remember_viewer(id);
                }
                crate::chat_web::remember_profile(&r.body["identity"]);
                Whoami::Session(r.body)
            }
            StatusCode::FORBIDDEN if r.body["error"]["id"] == "session_aal2_required" => {
                Whoami::NeedsSecondFactor(
                    r.body["redirect_browser_to"]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| {
                            self.browser_init_url(
                                FlowKind::Login,
                                &InitOptions {
                                    aal: Some("aal2".into()),
                                    ..Default::default()
                                },
                            )
                            .to_string()
                        }),
                )
            }
            _ => Whoami::Anonymous,
        })
    }

    /// Các phiên đang hoạt động khác của người dùng hiện tại (không gồm phiên này).
    pub async fn other_sessions(&self, cookie: Option<&str>) -> Result<Vec<Value>, KratosError> {
        let mut url = self.public_url("sessions");
        url.query_pairs_mut()
            .append_pair("active", "true")
            .append_pair("page_size", "250");
        let res = Self::with_cookie(self.http.get(url), cookie).send().await?;
        let r = Self::into_response(res).await?;
        Ok(r.body.as_array().cloned().unwrap_or_default())
    }

    /// Thu hồi một phiên khác của chính người dùng hiện tại.
    pub async fn revoke_session(
        &self,
        cookie: Option<&str>,
        id: &str,
    ) -> Result<bool, KratosError> {
        let url = self.public_url(&format!(
            "sessions/{}",
            form_urlencoded::byte_serialize(id.as_bytes()).collect::<String>()
        ));
        let res = Self::with_cookie(self.http.delete(url), cookie)
            .send()
            .await?;
        Ok(res.status().is_success())
    }

    /// Thu hồi mọi phiên khác của người dùng hiện tại.
    pub async fn revoke_other_sessions(&self, cookie: Option<&str>) -> Result<bool, KratosError> {
        let res = Self::with_cookie(self.http.delete(self.public_url("sessions")), cookie)
            .send()
            .await?;
        Ok(res.status().is_success())
    }

    /// Kratos còn trả lời (`/health/alive` của cổng quản trị), dùng cho trang trạng thái.
    pub async fn alive(&self) -> Result<(), String> {
        let res = self
            .http
            .get(self.admin_url("admin/health/alive"))
            .timeout(std::time::Duration::from_secs(5))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if res.status().is_success() {
            Ok(())
        } else {
            Err(format!("HTTP {}", res.status()))
        }
    }

    fn admin_url(&self, path: &str) -> Url {
        self.admin.join(path).expect("đường dẫn hợp lệ")
    }

    fn identity_url(&self, id: &str, suffix: &str) -> Url {
        let id: String = form_urlencoded::byte_serialize(id.as_bytes()).collect();
        self.admin_url(&format!("admin/identities/{id}{suffix}"))
    }

    /// Danh tính đã bật xác thực hai lớp chưa: có TOTP, mã khôi phục, hoặc ít nhất một khóa
    /// bảo mật/passkey. Kratos luôn tạo mục `webauthn` rỗng khi đăng ký, nên phải xem danh sách
    /// khóa (chỉ là khóa công khai).
    pub async fn has_second_factor(&self, id: &str) -> Result<Option<bool>, KratosError> {
        let mut url = self.identity_url(id, "");
        url.query_pairs_mut()
            .append_pair("include_credential", "webauthn");
        let res = self.http.get(url).send().await?;
        let r = Self::into_response(res).await?;
        if r.status != StatusCode::OK {
            return Ok(None);
        }
        let creds = &r.body["credentials"];
        let keys = creds["webauthn"]["config"]["credentials"]
            .as_array()
            .is_some_and(|a| !a.is_empty());
        Ok(Some(
            keys || creds.get("totp").is_some() || creds.get("lookup_secret").is_some(),
        ))
    }

    /// Đọc danh tính (API quản trị), gồm cả `metadata_admin`.
    pub async fn get_identity(&self, id: &str) -> Result<Option<Value>, KratosError> {
        let res = self.http.get(self.identity_url(id, "")).send().await?;
        let r = Self::into_response(res).await?;
        Ok((r.status == StatusCode::OK).then_some(r.body))
    }

    /// Ghi đè `metadata_admin` của danh tính (JSON Patch).
    pub async fn set_metadata_admin(&self, id: &str, metadata: &Value) -> Result<(), KratosError> {
        let patch =
            serde_json::json!([{ "op": "replace", "path": "/metadata_admin", "value": metadata }]);
        let res = self
            .http
            .patch(self.identity_url(id, ""))
            .json(&patch)
            .send()
            .await?;
        if res.status().is_success() {
            Ok(())
        } else {
            Err(KratosError::Body(format!(
                "cập nhật metadata thất bại: {}",
                res.status()
            )))
        }
    }

    /// Mọi phiên của một danh tính (API quản trị), dùng khi xuất dữ liệu.
    pub async fn identity_sessions(&self, id: &str) -> Result<Vec<Value>, KratosError> {
        let res = self
            .http
            .get(self.identity_url(id, "/sessions"))
            .send()
            .await?;
        let r = Self::into_response(res).await?;
        Ok(r.body.as_array().cloned().unwrap_or_default())
    }

    /// Phiên còn hiệu lực của một danh tính (bỏ phiên đã đăng xuất hay hết hạn), khớp với trang
    /// "Thiết bị đang đăng nhập".
    pub async fn active_identity_sessions(&self, id: &str) -> Result<Vec<Value>, KratosError> {
        let mut url = self.identity_url(id, "/sessions");
        url.query_pairs_mut().append_pair("active", "true");
        let res = self.http.get(url).send().await?;
        let r = Self::into_response(res).await?;
        Ok(r.body
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| s["active"] == true)
            .cloned()
            .collect())
    }

    /// Gửi lại email xác minh cho một địa chỉ (luồng xác minh kiểu API, phương thức link).
    pub async fn send_verification(&self, email: &str) -> Result<bool, KratosError> {
        let res = self
            .http
            .get(self.public_url("self-service/verification/api"))
            .header(header::ACCEPT.as_str(), "application/json")
            .send()
            .await?;
        let flow = Self::into_response(res).await?;
        let Some(id) = flow.body["id"].as_str() else {
            return Ok(false);
        };
        let mut url = self.public_url("self-service/verification");
        url.query_pairs_mut().append_pair("flow", id);
        let res = self
            .http
            .post(url)
            .header(header::ACCEPT.as_str(), "application/json")
            .json(&serde_json::json!({"method": "link", "email": email}))
            .send()
            .await?;
        Ok(res.status().is_success())
    }

    /// Thu hồi mọi phiên của một danh tính (API quản trị).
    pub async fn revoke_identity_sessions(&self, id: &str) -> Result<(), KratosError> {
        self.http
            .delete(self.identity_url(id, "/sessions"))
            .send()
            .await?;
        Ok(())
    }

    /// Xóa hẳn một danh tính (API quản trị).
    pub async fn delete_identity(&self, id: &str) -> Result<bool, KratosError> {
        let res = self.http.delete(self.identity_url(id, "")).send().await?;
        Ok(res.status().is_success() || res.status() == reqwest::StatusCode::NOT_FOUND)
    }

    /// Duyệt toàn bộ danh tính, từng trang (API quản trị).
    pub async fn list_identities(&self) -> Result<Vec<Value>, KratosError> {
        let mut all = Vec::new();
        let mut url = self.admin_url("admin/identities");
        url.query_pairs_mut().append_pair("page_size", "500");
        loop {
            let res = self.http.get(url.clone()).send().await?;
            let next = res
                .headers()
                .get_all(reqwest::header::LINK)
                .iter()
                .filter_map(|v| v.to_str().ok())
                .flat_map(|v| v.split(','))
                .find(|p| p.contains("rel=\"next\""))
                .and_then(|p| p.split(['<', '>']).nth(1).map(str::to_owned));
            let r = Self::into_response(res).await?;
            all.extend(r.body.as_array().cloned().unwrap_or_default());
            match next.and_then(|n| self.admin.join(&n).ok()) {
                Some(n) => url = n,
                None => break,
            }
        }
        Ok(all)
    }

    /// Địa chỉ đăng xuất (kèm token chống CSRF) cho phiên hiện tại.
    pub async fn logout_url(&self, cookie: Option<&str>) -> Result<Option<String>, KratosError> {
        let res = Self::with_cookie(
            self.http
                .get(self.public_url("self-service/logout/browser")),
            cookie,
        )
        .send()
        .await?;
        let r = Self::into_response(res).await?;
        Ok(r.body["logout_url"].as_str().map(str::to_owned))
    }

    /// Chi tiết lỗi tự phục vụ theo id.
    pub async fn error(&self, id: &str) -> Result<Value, KratosError> {
        let mut url = self.public_url("self-service/errors");
        url.query_pairs_mut().append_pair("id", id);
        let res = self.http.get(url).send().await?;
        Ok(Self::into_response(res).await?.body)
    }

    /// Danh tính dùng email này làm định danh đăng nhập (API quản trị).
    pub async fn find_identity(&self, email: &str) -> Result<Option<Value>, KratosError> {
        let mut url = self.admin_url("admin/identities");
        url.query_pairs_mut()
            .append_pair("credentials_identifier", email.trim());
        let res = self.http.get(url).send().await?;
        let r = Self::into_response(res).await?;
        if r.status != StatusCode::OK {
            return Err(KratosError::Body(format!(
                "tìm danh tính thất bại: {}",
                r.status
            )));
        }
        Ok(r.body.as_array().and_then(|a| a.first()).cloned())
    }

    /// Tạo danh tính (API quản trị). Không ghi nội dung yêu cầu vào nhật ký vì có mật khẩu.
    pub async fn create_identity(&self, body: &Value) -> Result<Value, KratosError> {
        let res = self
            .http
            .post(self.admin_url("admin/identities"))
            .json(body)
            .send()
            .await?;
        let r = Self::into_response(res).await?;
        if r.status == StatusCode::CREATED || r.status == StatusCode::OK {
            Ok(r.body)
        } else {
            Err(KratosError::Body(format!(
                "tạo danh tính thất bại: {} {}",
                r.status, r.body["error"]["reason"]
            )))
        }
    }

    /// Đặt trạng thái danh tính (`active`, `inactive`).
    pub async fn set_identity_state(&self, id: &str, value: &str) -> Result<(), KratosError> {
        let patch = serde_json::json!([{ "op": "replace", "path": "/state", "value": value }]);
        let res = self
            .http
            .patch(self.identity_url(id, ""))
            .json(&patch)
            .send()
            .await?;
        if res.status().is_success() {
            Ok(())
        } else {
            Err(KratosError::Body(format!(
                "đổi trạng thái danh tính thất bại: {}",
                res.status()
            )))
        }
    }

    /// Có tài khoản nào dùng email này làm định danh đăng nhập không (API quản trị).
    pub async fn identity_exists(&self, email: &str) -> Result<bool, KratosError> {
        let mut url = self
            .admin
            .join("admin/identities")
            .expect("đường dẫn hợp lệ");
        url.query_pairs_mut()
            .append_pair("credentials_identifier", email);
        let res = self.http.get(url).send().await?;
        let r = Self::into_response(res).await?;
        Ok(r.body.as_array().is_some_and(|a| !a.is_empty()))
    }
}
