//! Đăng nhập launcher (spec launcher, "Đăng nhập trong launcher"; design D4).
//!
//! - Mở trang đăng nhập V-Eco trong trình duyệt mặc định (OAuth 2.0 Authorization Code + PKCE,
//!   client công khai, địa chỉ chuyển hướng loopback `http://127.0.0.1:47201/callback`).
//!   Launcher không có ô nhập mật khẩu.
//! - Refresh token nằm trong kho bảo mật của hệ điều hành (Windows Credential Manager, macOS
//!   Keychain, Secret Service trên Linux) qua `keyring-core` và kho gốc của từng hệ điều hành;
//!   không có kho thì không lưu ra tệp. Access token chỉ nằm trong bộ nhớ. Khởi động lại máy rồi
//!   mở launcher thì dùng refresh token để vào lại, không phải đăng nhập lại.

use crate::broker::LaunchCode;
use crate::chat::{self, ChatError, Conversation, Message};
use base64::Engine;
use jiff::{SignedDuration, Timestamp};
use serde_json::Value;
use sha2::Digest;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use url::Url;

pub const REDIRECT_PORT: u16 = 47201;
pub const SCOPE: &str = "openid offline_access profile";
// Tên dịch vụ trong kho khóa giữ như trước khi đổi tên thành V-Eco: đổi sẽ mất phiên đăng nhập đã lưu.
const KEYRING_SERVICE: &str = "F-Eco Launcher";

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("Đang ngoại tuyến ({0})")]
    Offline(String),
    #[error("Phiên đăng nhập đã hết hạn hoặc bị thu hồi, hãy đăng nhập lại")]
    Expired,
    #[error("Đăng nhập không thành công: {0}")]
    Failed(String),
    #[error("Kho bảo mật của hệ điều hành: {0}")]
    Store(String),
}

/// Nơi giữ refresh token.
pub trait SecretStore: Send + Sync {
    fn load(&self) -> Result<Option<String>, String>;
    fn save(&self, value: &str) -> Result<(), String>;
    fn clear(&self) -> Result<(), String>;
}

/// Kho bảo mật của hệ điều hành; mỗi client là một mục riêng.
pub struct KeyringStore {
    user: String,
}

impl KeyringStore {
    pub fn for_client(client_id: &str) -> Self {
        Self {
            user: format!("refresh-token:{client_id}"),
        }
    }

    fn entry(&self) -> Result<keyring_core::Entry, String> {
        os_store()?;
        keyring_core::Entry::new(KEYRING_SERVICE, &self.user).map_err(|e| e.to_string())
    }
}

impl SecretStore for KeyringStore {
    fn load(&self) -> Result<Option<String>, String> {
        match self.entry()?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(store_error(&e)),
        }
    }

    fn save(&self, value: &str) -> Result<(), String> {
        self.entry()?
            .set_password(value)
            .map_err(|e| store_error(&e))
    }

    fn clear(&self) -> Result<(), String> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(store_error(&e)),
        }
    }
}

/// Lời nhắc khi Linux không có Secret Service dùng được (launcher-linux-keyring).
const LINUX_STORE_HINT: &str = "cần GNOME Keyring, KWallet hoặc KeePassXC (Secret Service) đang chạy và đã mở khóa; launcher không lưu phiên đăng nhập ra tệp";

/// Diễn giải lỗi của kho bảo mật. Kho bị khóa hoặc người dùng từ chối thì nói rõ cần mở khóa.
fn store_error(e: &keyring_core::Error) -> String {
    match e {
        keyring_core::Error::NoStorageAccess(_) if cfg!(target_os = "linux") => {
            format!("kho bảo mật đang khóa hoặc bị từ chối truy cập; {LINUX_STORE_HINT} ({e})")
        }
        _ => e.to_string(),
    }
}

/// Chọn kho bảo mật của hệ điều hành làm kho mặc định. Chỉ ghi nhớ khi thành công: trên Linux,
/// người dùng có thể mở GNOME Keyring hay KeePassXC sau khi launcher đã chạy.
fn os_store() -> Result<(), String> {
    static READY: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    static INIT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    init_once(&READY, &INIT, install_os_store)
}

/// Chạy `install` cho tới khi thành công một lần; lỗi thì lần gọi sau thử lại.
fn init_once(
    ready: &std::sync::OnceLock<()>,
    lock: &std::sync::Mutex<()>,
    install: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if ready.get().is_some() {
        return Ok(());
    }
    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if ready.get().is_some() {
        return Ok(());
    }
    install()?;
    let _ = ready.set(());
    Ok(())
}

#[cfg(windows)]
fn install_os_store() -> Result<(), String> {
    let store = windows_native_keyring_store::Store::new().map_err(|e| e.to_string())?;
    keyring_core::set_default_store(store);
    Ok(())
}

#[cfg(target_os = "macos")]
fn install_os_store() -> Result<(), String> {
    let store = apple_native_keyring_store::keychain::Store::new().map_err(|e| e.to_string())?;
    keyring_core::set_default_store(store);
    Ok(())
}

/// Linux: Secret Service qua D-Bus phiên (GNOME Keyring, KWallet, KeePassXC).
#[cfg(target_os = "linux")]
fn install_os_store() -> Result<(), String> {
    let store = zbus_secret_service_keyring_store::Store::new()
        .map_err(|e| format!("không kết nối được Secret Service: {LINUX_STORE_HINT} ({e})"))?;
    keyring_core::set_default_store(store);
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn install_os_store() -> Result<(), String> {
    Err(
        "VietLauncher chỉ hỗ trợ Windows, macOS và Linux: chưa có kho bảo mật cho hệ điều hành này"
            .into(),
    )
}

/// Kho trong bộ nhớ (kiểm thử).
#[derive(Default)]
pub struct MemoryStore(Mutex<Option<String>>);

impl SecretStore for MemoryStore {
    fn load(&self) -> Result<Option<String>, String> {
        Ok(self.0.lock().expect("khóa").clone())
    }

    fn save(&self, value: &str) -> Result<(), String> {
        *self.0.lock().expect("khóa") = Some(value.to_owned());
        Ok(())
    }

    fn clear(&self) -> Result<(), String> {
        *self.0.lock().expect("khóa") = None;
        Ok(())
    }
}

/// PKCE (RFC 7636) và `state` chống CSRF.
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
}

impl Pkce {
    pub fn new() -> Self {
        let mut buf = [0u8; 32];
        getrandom::fill(&mut buf).expect("nguồn ngẫu nhiên");
        let verifier = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf);
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(sha2::Sha256::digest(verifier.as_bytes()));
        Self {
            verifier,
            challenge,
            state: crate::random_hex(16),
        }
    }
}

impl Default for Pkce {
    fn default() -> Self {
        Self::new()
    }
}

/// Trả lời của `GET /v1/catalog/{app}/update`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rollout {
    pub version: String,
    /// Bản đang cài đã bị quản trị rút: chuyển về `version` dù nhỏ hơn.
    pub rollback: bool,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub access_token: String,
    pub name: Option<String>,
    /// Nơi chạy AI của tài khoản (`cloud` hoặc `local`, `GET /v1/ai/preference`); `None` khi
    /// máy chủ chưa trả lời.
    pub ai_mode: Option<String>,
    pub expires_at: Timestamp,
}

impl Session {
    /// Còn dùng được ít nhất 1 phút nữa.
    pub fn is_fresh(&self, now: Timestamp) -> bool {
        self.expires_at > now + SignedDuration::from_mins(1)
    }
}

pub struct Auth {
    hydra: Url,
    server: Url,
    client_id: String,
    redirect_port: u16,
    http: reqwest::Client,
    store: Arc<dyn SecretStore>,
}

impl Auth {
    pub fn new(
        hydra: Url,
        server: Url,
        client_id: impl Into<String>,
        redirect_port: u16,
        store: Arc<dyn SecretStore>,
    ) -> Self {
        Self {
            hydra,
            server,
            client_id: client_id.into(),
            redirect_port,
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(15))
                .build()
                .expect("tạo HTTP client"),
            store,
        }
    }

    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}/callback", self.redirect_port)
    }

    pub fn authorize_url(&self, pkce: &Pkce) -> Url {
        let mut url = self.hydra.join("oauth2/auth").expect("URL Hydra hợp lệ");
        url.query_pairs_mut()
            .append_pair("client_id", &self.client_id)
            .append_pair("response_type", "code")
            .append_pair("scope", SCOPE)
            .append_pair("redirect_uri", &self.redirect_uri())
            .append_pair("state", &pkce.state)
            .append_pair("code_challenge", &pkce.challenge)
            .append_pair("code_challenge_method", "S256");
        url
    }

    /// Đăng nhập qua trình duyệt: mở `authorize_url` bằng `open_browser`, chờ callback ở
    /// 127.0.0.1 (tối đa 10 phút), đổi code lấy token, lưu refresh token.
    pub async fn login(
        &self,
        open_browser: impl FnOnce(&Url) -> Result<(), String>,
    ) -> Result<Session, AuthError> {
        let pkce = Pkce::new();
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", self.redirect_port))
            .await
            .map_err(|e| AuthError::Failed(format!("cổng {} đang bận: {e}", self.redirect_port)))?;
        open_browser(&self.authorize_url(&pkce)).map_err(AuthError::Failed)?;
        let code = wait_for_callback(listener, &pkce.state, Duration::from_secs(600)).await?;
        let redirect_uri = self.redirect_uri();
        let tokens = self
            .token_request(&[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", &redirect_uri),
                ("client_id", &self.client_id),
                ("code_verifier", &pkce.verifier),
            ])
            .await?;
        self.finish(tokens).await
    }

    /// Vào lại bằng refresh token đã lưu. `Ok(None)`: chưa đăng nhập. `Offline`: giữ nguyên
    /// refresh token để thử lại khi có mạng. `Expired`: token đã bị thu hồi, đã xóa khỏi kho.
    pub async fn restore(&self) -> Result<Option<Session>, AuthError> {
        let Some(refresh) = self.store.load().map_err(AuthError::Store)? else {
            return Ok(None);
        };
        let tokens = match self
            .token_request(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", &refresh),
                ("client_id", &self.client_id),
            ])
            .await
        {
            Err(AuthError::Expired) => {
                self.store.clear().map_err(AuthError::Store)?;
                return Err(AuthError::Expired);
            }
            other => other?,
        };
        self.finish(tokens).await.map(Some)
    }

    /// Đăng xuất: thu hồi refresh token ở máy chủ (nếu có mạng) và xóa khỏi kho.
    pub async fn logout(&self) -> Result<(), AuthError> {
        if let Ok(Some(refresh)) = self.store.load() {
            let url = self.hydra.join("oauth2/revoke").expect("URL Hydra hợp lệ");
            let _ = self
                .http
                .post(url)
                .form(&[("token", refresh.as_str()), ("client_id", &self.client_id)])
                .send()
                .await;
        }
        self.store.clear().map_err(AuthError::Store)
    }

    async fn finish(&self, tokens: Value) -> Result<Session, AuthError> {
        let access = tokens["access_token"]
            .as_str()
            .ok_or_else(|| AuthError::Failed(format!("không có access token: {tokens}")))?
            .to_owned();
        // Hydra xoay refresh token mỗi lần dùng: luôn lưu bản mới.
        if let Some(refresh) = tokens["refresh_token"].as_str() {
            self.store.save(refresh).map_err(AuthError::Store)?;
        }
        let expires_in = tokens["expires_in"].as_i64().unwrap_or(3600);
        let name = self.me(&access).await.unwrap_or(None);
        let ai_mode = self.ai_mode(&access).await.ok();
        Ok(Session {
            access_token: access,
            name,
            ai_mode,
            expires_at: Timestamp::now() + SignedDuration::from_secs(expires_in),
        })
    }

    async fn token_request(&self, form: &[(&str, &str)]) -> Result<Value, AuthError> {
        // Đổi token qua điểm nhận token của V-Eco (chuyển tiếp tới Hydra), để V-Eco nhận ra
        // refresh token bị dùng lại (thay đổi oidc-login-and-token-reuse, design T1).
        let url = self
            .server
            .join("oauth2/token")
            .expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .post(url)
            .form(form)
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        let status = res.status();
        let body: Value = res
            .json()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        if status.is_success() {
            Ok(body)
        } else if body["error"] == "invalid_grant" || body["error"] == "token_inactive" {
            Err(AuthError::Expired)
        } else {
            Err(AuthError::Failed(format!("{status}: {body}")))
        }
    }

    /// Tên người dùng từ `GET /v1/me` (scope `profile`).
    pub async fn me(&self, access: &str) -> Result<Option<String>, AuthError> {
        let url = self.server.join("v1/me").expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .get(url)
            .bearer_auth(access)
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        if !res.status().is_success() {
            return Err(AuthError::Failed(format!("/v1/me trả {}", res.status())));
        }
        let body: Value = res
            .json()
            .await
            .map_err(|e| AuthError::Failed(e.to_string()))?;
        Ok(body["name"].as_str().map(str::to_owned))
    }

    /// Nơi chạy AI của tài khoản: `cloud` (mặc định) hoặc `local` (thay đổi ai-cloud-or-local).
    pub async fn ai_mode(&self, access: &str) -> Result<String, AuthError> {
        let url = self
            .server
            .join("v1/ai/preference")
            .expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .get(url)
            .bearer_auth(access)
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        Self::mode_from(res).await
    }

    /// Đổi nơi chạy AI của tài khoản; mọi app con và mọi thiết bị theo lựa chọn này.
    pub async fn set_ai_mode(&self, access: &str, mode: &str) -> Result<String, AuthError> {
        let url = self
            .server
            .join("v1/ai/preference")
            .expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .put(url)
            .bearer_auth(access)
            .json(&serde_json::json!({ "mode": mode }))
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        Self::mode_from(res).await
    }

    async fn mode_from(res: reqwest::Response) -> Result<String, AuthError> {
        let status = res.status();
        if !status.is_success() {
            return Err(AuthError::Failed(format!("/v1/ai/preference trả {status}")));
        }
        let body: Value = res
            .json()
            .await
            .map_err(|e| AuthError::Failed(e.to_string()))?;
        match body["mode"].as_str() {
            Some(m @ ("cloud" | "local")) => Ok(m.to_owned()),
            _ => Err(AuthError::Failed(format!("lựa chọn AI lạ: {body}"))),
        }
    }

    /// Phiên bản máy chủ cho thiết bị này nhận. `installed` là bản đang cài: máy chủ trả
    /// `rollback: true` khi bản đó đã bị quản trị rút (thay đổi repo-linked-submission).
    /// `Ok(None)`: app không có trong danh mục của máy chủ.
    pub async fn rollout_version(
        &self,
        app_id: &str,
        platform: &str,
        device: &str,
        installed: Option<&str>,
    ) -> Result<Option<Rollout>, AuthError> {
        let mut url = self
            .server
            .join(&format!("v1/catalog/{app_id}/update"))
            .map_err(|e| AuthError::Failed(e.to_string()))?;
        url.query_pairs_mut()
            .append_pair("platform", platform)
            .append_pair("device", device);
        if let Some(installed) = installed {
            url.query_pairs_mut().append_pair("installed", installed);
        }
        let res = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        if res.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !res.status().is_success() {
            return Err(AuthError::Failed(format!("máy chủ trả {}", res.status())));
        }
        let body: Value = res
            .json()
            .await
            .map_err(|e| AuthError::Failed(e.to_string()))?;
        Ok(body["version"].as_str().map(|v| Rollout {
            version: v.to_owned(),
            rollback: body["rollback"].as_bool() == Some(true),
        }))
    }

    /// Trung tâm thông báo của người dùng (spec notifications: báo giá, đơn hàng, cập nhật app...).
    pub async fn notifications(&self, access: &str) -> Result<Vec<Notification>, AuthError> {
        let url = self
            .server
            .join("v1/notifications")
            .expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .get(url)
            .bearer_auth(access)
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        match res.status() {
            s if s.is_success() => {}
            reqwest::StatusCode::UNAUTHORIZED => return Err(AuthError::Expired),
            s => return Err(AuthError::Failed(format!("/v1/notifications trả {s}"))),
        }
        let body: Value = res
            .json()
            .await
            .map_err(|e| AuthError::Failed(e.to_string()))?;
        Ok(parse_notifications(&body))
    }

    /// Vai trò nền tảng của người dùng (`GET /v1/account/role`, chỉ token của launcher).
    pub async fn account_role(&self, access: &str) -> Result<AccountRole, AuthError> {
        let url = self
            .server
            .join("v1/account/role")
            .expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .get(url)
            .bearer_auth(access)
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        match res.status() {
            s if s.is_success() => {}
            reqwest::StatusCode::UNAUTHORIZED => return Err(AuthError::Expired),
            s => return Err(AuthError::Failed(format!("/v1/account/role trả {s}"))),
        }
        let body: Value = res
            .json()
            .await
            .map_err(|e| AuthError::Failed(e.to_string()))?;
        Ok(AccountRole::from_json(&body))
    }

    /// Phần mềm sắp ra mắt (`GET /v1/upcoming`), cùng danh sách với trang chủ và `/upcoming` trên
    /// web (thay đổi launcher-store-sync).
    pub async fn upcoming(&self) -> Result<Vec<UpcomingApp>, AuthError> {
        let url = self.server.join("v1/upcoming").expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        if !res.status().is_success() {
            return Err(AuthError::Failed(format!(
                "/v1/upcoming trả {}",
                res.status()
            )));
        }
        let body: Value = res
            .json()
            .await
            .map_err(|e| AuthError::Failed(e.to_string()))?;
        Ok(parse_upcoming(&body, &self.server))
    }

    /// Giá V-Coin của các app có giá, từ danh mục công khai (`GET /v1/catalog`), để hiện giá cả
    /// khi chưa đăng nhập.
    /// Giá V-Coin và trạng thái V-Coin của máy chủ (`fcoin`, thay đổi hide-fcoin).
    pub async fn catalog_prices(&self) -> Result<CatalogPrices, AuthError> {
        let url = self.server.join("v1/catalog").expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        if !res.status().is_success() {
            return Err(AuthError::Failed(format!(
                "/v1/catalog trả {}",
                res.status()
            )));
        }
        let body: Value = res
            .json()
            .await
            .map_err(|e| AuthError::Failed(e.to_string()))?;
        Ok(CatalogPrices {
            coin: parse_catalog_prices(&body),
            vnd: parse_catalog_vnd(&body),
            fcoin: parse_catalog_fcoin(&body),
            local_ai: parse_catalog_local_ai(&body),
            hidden_apps: parse_catalog_hidden_apps(&body),
        })
    }

    /// Ví V-Coin của người dùng (`GET /v1/wallet`, chỉ token của launcher).
    pub async fn wallet(&self, access: &str) -> Result<WalletInfo, AuthError> {
        let url = self.server.join("v1/wallet").expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .get(url)
            .bearer_auth(access)
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        match res.status() {
            s if s.is_success() => {}
            reqwest::StatusCode::UNAUTHORIZED => return Err(AuthError::Expired),
            s => return Err(AuthError::Failed(format!("/v1/wallet trả {s}"))),
        }
        let body: Value = res
            .json()
            .await
            .map_err(|e| AuthError::Failed(e.to_string()))?;
        Ok(WalletInfo::from_json(&body))
    }

    /// Mua app bằng V-Coin (`POST /v1/wallet/purchases`). Trả số dư sau khi mua; lỗi nghiệp vụ
    /// (không đủ V-Coin, giá đổi...) trả mã lỗi của máy chủ.
    pub async fn purchase(
        &self,
        access: &str,
        app_id: &str,
        expected_price: i64,
    ) -> Result<i64, PurchaseError> {
        let url = self
            .server
            .join("v1/wallet/purchases")
            .expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .post(url)
            .bearer_auth(access)
            .json(&serde_json::json!({ "app_id": app_id, "expected_price": expected_price }))
            .send()
            .await
            .map_err(|e| PurchaseError::Auth(AuthError::Offline(e.to_string())))?;
        let status = res.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(PurchaseError::Auth(AuthError::Expired));
        }
        let body: Value = res.json().await.unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(body["balance"].as_i64().unwrap_or(0));
        }
        Err(PurchaseError::Api {
            code: body["error"].as_str().unwrap_or("unknown").to_owned(),
            message: body["message_vi"]
                .as_str()
                .or(body["message"].as_str())
                .unwrap_or_default()
                .to_owned(),
        })
    }

    /// App riêng tư của người dùng (ví dụ bản build bàn giao của đơn xây app).
    pub async fn private_apps(&self, access: &str) -> Result<Vec<String>, AuthError> {
        let url = self
            .server
            .join("v1/catalog/private")
            .expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .get(url)
            .bearer_auth(access)
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        match res.status() {
            s if s.is_success() => {}
            reqwest::StatusCode::UNAUTHORIZED => return Err(AuthError::Expired),
            s => return Err(AuthError::Failed(format!("/v1/catalog/private trả {s}"))),
        }
        let body: Value = res
            .json()
            .await
            .map_err(|e| AuthError::Failed(e.to_string()))?;
        Ok(body["apps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a["id"].as_str().map(str::to_owned))
            .collect())
    }

    /// Báo Store rằng người dùng đã cài app (điều kiện để đánh giá; spec app-catalog).
    pub async fn record_install(
        &self,
        access: &str,
        app_id: &str,
        version: &str,
    ) -> Result<(), AuthError> {
        let url = self
            .server
            .join("v1/catalog/installs")
            .expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .post(url)
            .bearer_auth(access)
            .json(&serde_json::json!({ "app_id": app_id, "version": version }))
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        match res.status() {
            s if s.is_success() => Ok(()),
            reqwest::StatusCode::UNAUTHORIZED => Err(AuthError::Expired),
            s => Err(AuthError::Failed(format!("/v1/catalog/installs trả {s}"))),
        }
    }

    /// Báo Store đã gỡ app (`DELETE /v1/catalog/installs/{app}`, thay đổi app-update-notices).
    pub async fn remove_install(&self, access: &str, app_id: &str) -> Result<(), AuthError> {
        let mut url = self
            .server
            .join("v1/catalog/installs/")
            .expect("URL máy chủ hợp lệ");
        url.path_segments_mut()
            .expect("URL máy chủ có đường dẫn")
            .pop_if_empty()
            .push(app_id);
        let res = self
            .http
            .delete(url)
            .bearer_auth(access)
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        match res.status() {
            s if s.is_success() => Ok(()),
            reqwest::StatusCode::UNAUTHORIZED => Err(AuthError::Expired),
            s => Err(AuthError::Failed(format!("/v1/catalog/installs trả {s}"))),
        }
    }

    /// Xin giấy phép cài `app_id` cho máy `device` (`POST /v1/licenses`, thay đổi
    /// vnd-prices-and-device-licenses). Trả giấy phép và khóa công khai kiểm tra nó.
    pub async fn issue_license(
        &self,
        access: &str,
        app_id: &str,
        device: &str,
        device_name: &str,
    ) -> Result<(crate::license::InstallLicense, String), LicenseError> {
        let url = self.server.join("v1/licenses").expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .post(url)
            .bearer_auth(access)
            .json(&serde_json::json!({"app_id": app_id, "device": device, "device_name": device_name}))
            .send()
            .await
            .map_err(|e| LicenseError::Auth(AuthError::Offline(e.to_string())))?;
        let status = res.status();
        let body: Value = res.json().await.unwrap_or(Value::Null);
        match status {
            s if s.is_success() => {
                let key = body["key"].as_str().unwrap_or_default().to_owned();
                let license: crate::license::InstallLicense = serde_json::from_value(body.clone())
                    .map_err(|_| LicenseError::Failed(format!("{status}: {body}")))?;
                Ok((license, key))
            }
            reqwest::StatusCode::UNAUTHORIZED => Err(LicenseError::Auth(AuthError::Expired)),
            reqwest::StatusCode::PAYMENT_REQUIRED => Err(LicenseError::PurchaseRequired),
            s => Err(LicenseError::Failed(
                body["message_vi"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("/v1/licenses trả {s}")),
            )),
        }
    }

    /// App có giấy phép còn hiệu lực trên máy `device` (`GET /v1/licenses`), kèm khóa công khai.
    pub async fn licensed_apps(
        &self,
        access: &str,
        device: &str,
    ) -> Result<(std::collections::BTreeSet<String>, String), AuthError> {
        let mut url = self.server.join("v1/licenses").expect("URL máy chủ hợp lệ");
        url.query_pairs_mut().append_pair("device", device);
        let res = self
            .http
            .get(url)
            .bearer_auth(access)
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        match res.status() {
            s if s.is_success() => {
                let body: Value = res
                    .json()
                    .await
                    .map_err(|e| AuthError::Failed(e.to_string()))?;
                let apps = body["apps"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|a| a.as_str().map(str::to_owned))
                    .collect();
                Ok((apps, body["key"].as_str().unwrap_or_default().to_owned()))
            }
            reqwest::StatusCode::UNAUTHORIZED => Err(AuthError::Expired),
            s => Err(AuthError::Failed(format!("/v1/licenses trả {s}"))),
        }
    }

    /// Xin mã khởi chạy cho app `client_id` (spec launcher, "Mở app con và truyền phiên đăng nhập").
    /// `device`: mã máy, để máy chủ kiểm tra giấy phép cài (vnd-prices-and-device-licenses).
    pub async fn launch_code(
        &self,
        access: &str,
        client_id: &str,
        device: Option<&str>,
    ) -> Result<LaunchCode, AuthError> {
        let url = self
            .server
            .join("v1/launch-codes")
            .expect("URL máy chủ hợp lệ");
        let res = self
            .http
            .post(url)
            .bearer_auth(access)
            .json(&serde_json::json!({ "client_id": client_id, "device": device }))
            .send()
            .await
            .map_err(|e| AuthError::Offline(e.to_string()))?;
        let status = res.status();
        let body: Value = res
            .json()
            .await
            .map_err(|e| AuthError::Failed(e.to_string()))?;
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(AuthError::Expired);
        }
        if body["error"] == "license_required" {
            return Err(AuthError::Failed(
                body["message_vi"]
                    .as_str()
                    .unwrap_or("Máy này không có giấy phép cài app.")
                    .to_owned(),
            ));
        }
        serde_json::from_value(body.clone())
            .map_err(|_| AuthError::Failed(format!("{status}: {body}")))
    }

    // ---- Tin nhắn (`/v1/chat`, thay đổi chat-and-source-scan, design C4).

    fn chat_url(&self, path: &str) -> Result<Url, ChatError> {
        self.server
            .join(&format!("v1/chat/{path}"))
            .map_err(|e| ChatError::Auth(AuthError::Failed(e.to_string())))
    }

    fn conversation_url(&self, id: &str, tail: &str) -> Result<Url, ChatError> {
        if !chat::safe_id(id) {
            return Err(ChatError::Api {
                status: 404,
                code: "chat_not_found".into(),
            });
        }
        self.chat_url(&format!("conversations/{id}/{tail}"))
    }

    /// Gửi yêu cầu chat; 401 thành [`AuthError::Expired`], lỗi khác thành mã `{"error": …}`.
    async fn chat_send_request(
        &self,
        req: reqwest::RequestBuilder,
        access: &str,
    ) -> Result<Value, ChatError> {
        let res = req
            .bearer_auth(access)
            .send()
            .await
            .map_err(|e| ChatError::Auth(AuthError::Offline(e.to_string())))?;
        let status = res.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(ChatError::Auth(AuthError::Expired));
        }
        if status == reqwest::StatusCode::NO_CONTENT {
            return Ok(Value::Null);
        }
        let body: Value = res.json().await.unwrap_or(Value::Null);
        if status.is_success() {
            Ok(body)
        } else {
            Err(ChatError::Api {
                status: status.as_u16(),
                code: body["error"].as_str().unwrap_or("unknown").to_owned(),
            })
        }
    }

    /// Tổng số tin chưa đọc (`GET /v1/chat/unread`).
    pub async fn chat_unread(&self, access: &str) -> Result<usize, ChatError> {
        let url = self.chat_url("unread")?;
        let body = self.chat_send_request(self.http.get(url), access).await?;
        Ok(chat::parse_unread(&body))
    }

    /// Các hội thoại, mới nhất trước (`GET /v1/chat/conversations`).
    pub async fn chat_conversations(&self, access: &str) -> Result<Vec<Conversation>, ChatError> {
        let url = self.chat_url("conversations")?;
        let body = self.chat_send_request(self.http.get(url), access).await?;
        Ok(chat::parse_conversations(&body))
    }

    /// Một trang tin sau tin `after`, cũ trước (`GET …/messages?after=&limit=`).
    pub async fn chat_messages(
        &self,
        access: &str,
        conversation: &str,
        after: i64,
        limit: usize,
    ) -> Result<Vec<Message>, ChatError> {
        let mut url = self.conversation_url(conversation, "messages")?;
        url.query_pairs_mut()
            .append_pair("after", &after.max(0).to_string())
            .append_pair("limit", &limit.clamp(1, chat::PAGE_LIMIT).to_string());
        let body = self.chat_send_request(self.http.get(url), access).await?;
        Ok(chat::parse_messages(&body))
    }

    /// Mọi tin sau tin `after`: tải từng trang 200 tin tới khi trang cuối không đầy (tối đa 50
    /// trang mỗi lần, phần còn lại lấy ở lần hỏi sau).
    pub async fn chat_messages_after(
        &self,
        access: &str,
        conversation: &str,
        after: i64,
    ) -> Result<Vec<Message>, ChatError> {
        let mut out: Vec<Message> = Vec::new();
        let mut cursor = after;
        for _ in 0..50 {
            let page = self
                .chat_messages(access, conversation, cursor, chat::PAGE_LIMIT)
                .await?;
            let full = page.len() >= chat::PAGE_LIMIT;
            let last = page.iter().map(|m| m.id).max().unwrap_or(cursor);
            chat::merge_messages(&mut out, page);
            if !full || last <= cursor {
                break;
            }
            cursor = last;
        }
        Ok(out)
    }

    /// Gửi tin văn bản (`POST …/messages`); trả tin máy chủ đã lưu.
    pub async fn chat_send(
        &self,
        access: &str,
        conversation: &str,
        body: &str,
    ) -> Result<Message, ChatError> {
        let url = self.conversation_url(conversation, "messages")?;
        let req = self
            .http
            .post(url)
            .json(&serde_json::json!({ "body": body }));
        let res = self.chat_send_request(req, access).await?;
        chat::parse_message(&res)
            .ok_or_else(|| ChatError::Auth(AuthError::Failed(format!("tin không hợp lệ: {res}"))))
    }

    /// Đánh dấu đã đọc tới tin `up_to` (`POST …/read`).
    pub async fn chat_read(
        &self,
        access: &str,
        conversation: &str,
        up_to: i64,
    ) -> Result<(), ChatError> {
        let url = self.conversation_url(conversation, "read")?;
        let req = self
            .http
            .post(url)
            .json(&serde_json::json!({ "up_to": up_to }));
        self.chat_send_request(req, access).await.map(|_| ())
    }
}

/// Chờ trình duyệt quay về `http://127.0.0.1:<cổng>/callback?code=...&state=...`.
pub async fn wait_for_callback(
    listener: tokio::net::TcpListener,
    expected_state: &str,
    timeout: Duration,
) -> Result<String, AuthError> {
    use axum::{extract::Query, http::StatusCode, response::Html, routing::get, Router};

    let (tx, rx) = tokio::sync::oneshot::channel::<HashMap<String, String>>();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let expected = expected_state.to_owned();
    let router = Router::new().route(
        "/callback",
        get(move |Query(q): Query<HashMap<String, String>>| {
            let tx = tx.clone();
            let expected = expected.clone();
            async move {
                // Yêu cầu có state lạ (trang khác gọi vào cổng loopback) bị bỏ qua; vẫn chờ
                // callback đúng tới hết thời gian.
                if q.get("state") != Some(&expected) {
                    return (
                        StatusCode::BAD_REQUEST,
                        Html(
                            "<!doctype html><meta charset=utf-8><title>VietLauncher</title>\
                             <p>Yêu cầu không hợp lệ.</p><p>Invalid request.</p>",
                        ),
                    );
                }
                if let Some(tx) = tx.lock().expect("khóa").take() {
                    let _ = tx.send(q);
                }
                (
                    StatusCode::OK,
                    Html(
                        "<!doctype html><meta charset=utf-8><title>VietLauncher</title>\
                         <p>Đã đăng nhập. Hãy quay lại VietLauncher.</p>\
                         <p>Signed in. Return to VietLauncher.</p>",
                    ),
                )
            }
        }),
    );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    let result = tokio::time::timeout(timeout, rx).await;
    server.abort();
    let query = result
        .map_err(|_| AuthError::Failed("hết thời gian chờ đăng nhập".into()))?
        .map_err(|_| AuthError::Failed("không nhận được kết quả từ trình duyệt".into()))?;
    if let Some(error) = query.get("error") {
        return Err(AuthError::Failed(format!(
            "{error}: {}",
            query.get("error_description").cloned().unwrap_or_default()
        )));
    }
    if query.get("state").map(String::as_str) != Some(expected_state) {
        return Err(AuthError::Failed("state không khớp, bỏ qua kết quả".into()));
    }
    query
        .get("code")
        .cloned()
        .ok_or_else(|| AuthError::Failed("callback không có code".into()))
}

/// Liên kết máy chủ gửi về mà launcher được mở: `https://` (máy chủ bất kỳ), hoặc `http://` chỉ
/// tới máy dev (`127.0.0.1`, `localhost`, `[::1]`); không có tên đăng nhập, mật khẩu. Phân tích
/// bằng `url::Url` và so đúng scheme, host (không so tiền tố chuỗi: `http://127.0.0.1.evil.example`
/// không qua được).
pub fn web_link(s: &str) -> bool {
    let Ok(u) = Url::parse(s) else {
        return false;
    };
    if !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    match u.scheme() {
        "https" => u.host_str().is_some_and(|h| !h.is_empty()),
        "http" => matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")),
        _ => false,
    }
}

/// Một thông báo trong trung tâm thông báo của launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub title: String,
    pub body: String,
    /// Địa chỉ màn hình liên quan (mở trong trình duyệt).
    pub link: String,
    pub created_at: String,
    pub read: bool,
}

/// Vai trò nền tảng (thay đổi platform-roles): người sử dụng ứng dụng, lập trình viên, quản trị
/// viên. Chỉ để hiển thị và gợi lối tắt; mọi kiểm soát quyền nằm ở máy chủ.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AccountRole {
    /// `user`, `customer`, `business_customer`, `developer`, `dev_company` hoặc `admin`.
    pub role: String,
    #[serde(default)]
    pub developer_portal: Option<String>,
    #[serde(default)]
    pub admin_console: Option<String>,
    /// Các mục quản trị được vào: (khóa, địa chỉ), ví dụ `("reviews", "https://…/admin/reviews")`
    /// (thay đổi admin-list-tools, design L5). Chỉ nhận liên kết https hoặc máy dev.
    #[serde(default)]
    pub admin_sections: Vec<(String, String)>,
}

impl AccountRole {
    pub fn from_json(body: &Value) -> Self {
        let role = match body["role"].as_str() {
            Some(
                r @ ("customer" | "business_customer" | "developer" | "dev_company" | "admin"),
            ) => r.to_owned(),
            _ => "user".to_owned(),
        };
        let https_or_local = |v: &Value| v.as_str().filter(|u| web_link(u)).map(str::to_owned);
        let admin_sections = body["admin_sections"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| {
                let key = s["key"].as_str().filter(|k| {
                    !k.is_empty()
                        && k.len() <= 32
                        && k.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                })?;
                Some((key.to_owned(), https_or_local(&s["url"])?))
            })
            .collect();
        AccountRole {
            role,
            developer_portal: https_or_local(&body["developer_portal"]),
            admin_console: https_or_local(&body["admin_console"]),
            admin_sections,
        }
    }

    pub fn can_develop(&self) -> bool {
        matches!(self.role.as_str(), "developer" | "dev_company" | "admin")
    }

    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }
}

/// V-Coin có bật trên máy chủ không (`"fcoin"` của `GET /v1/catalog`). Máy chủ cũ không có
/// trường này: coi như bật.
pub fn parse_catalog_fcoin(body: &Value) -> bool {
    body["fcoin"].as_bool().unwrap_or(true)
}

/// Local AI có hiện trên máy chủ không (`"local_ai"` của `GET /v1/catalog`, thay đổi
/// hide-local-ai-and-binhai). Máy chủ cũ không có trường này: coi như hiện.
pub fn parse_catalog_local_ai(body: &Value) -> bool {
    body["local_ai"].as_bool().unwrap_or(true)
}

/// Mẫu mã app máy chủ đang ẩn (`"hidden_apps"`; `*` ở cuối là tiền tố). Máy chủ cũ: không ẩn gì.
pub fn parse_catalog_hidden_apps(body: &Value) -> Vec<String> {
    body["hidden_apps"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .filter(|s| !s.is_empty() && s.len() <= 65)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Giá app của danh mục công khai.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogPrices {
    /// Giá V-Coin (> 0).
    pub coin: HashMap<String, i64>,
    /// Giá bằng ₫ (> 0, vnd-prices-and-device-licenses).
    pub vnd: HashMap<String, i64>,
    pub fcoin: bool,
    /// Local AI có hiện (hide-local-ai-and-binhai).
    pub local_ai: bool,
    /// Mẫu mã app bị ẩn khỏi Cửa hàng và Thư viện.
    pub hidden_apps: Vec<String>,
}

/// Lỗi khi xin giấy phép cài.
#[derive(Debug, thiserror::Error)]
pub enum LicenseError {
    #[error(transparent)]
    Auth(AuthError),
    #[error("App này có giá. Hãy mua trong V-Store trước khi cài.")]
    PurchaseRequired,
    #[error("Không cấp được giấy phép cài: {0}")]
    Failed(String),
}

/// Giá bằng ₫ (> 0) theo app từ `GET /v1/catalog`.
pub fn parse_catalog_vnd(body: &Value) -> HashMap<String, i64> {
    body["apps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let price = a["price_vnd"].as_i64().filter(|p| *p > 0)?;
            Some((a["id"].as_str()?.to_owned(), price))
        })
        .collect()
}

/// Phần mềm sắp ra mắt hiện trong Cửa hàng của launcher (thay đổi launcher-store-sync). Chưa cài
/// được; bấm vào thì mở trang giới thiệu trên web.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UpcomingApp {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub developer: String,
    #[serde(default)]
    pub tagline: String,
    /// Màu nền logo `#RRGGBB`.
    #[serde(default)]
    pub tint: String,
    /// Trang giới thiệu trên web (chỉ https, hoặc máy dev).
    #[serde(default)]
    pub url: Option<String>,
    /// Logo PNG mã hóa base64.
    #[serde(default)]
    pub icon: Option<String>,
}

impl UpcomingApp {
    /// Màu nền logo (RGB); sai dạng thì màu xám đậm.
    pub fn tint_rgb(&self) -> [u8; 3] {
        let h = self.tint.trim_start_matches('#');
        let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
        match (h.len(), byte(0), byte(2), byte(4)) {
            (6, Some(r), Some(g), Some(b)) => [r, g, b],
            _ => [0x47, 0x55, 0x69],
        }
    }
}

/// Danh sách trong `GET /v1/upcoming`, giữ thứ tự của máy chủ. Mục thiếu mã hay tên bị bỏ; liên
/// kết không phải https (trừ máy dev) bị bỏ để launcher không mở địa chỉ lạ.
pub fn parse_upcoming(body: &Value, server: &Url) -> Vec<UpcomingApp> {
    body["apps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let text = |k: &str| a[k].as_str().unwrap_or_default().trim().to_owned();
            let slug = text("slug");
            let name = text("name");
            if slug.is_empty() || name.is_empty() {
                return None;
            }
            Some(UpcomingApp {
                slug,
                name,
                developer: text("developer"),
                tagline: text("tagline"),
                tint: text("tint"),
                // Chỉ mở trang giới thiệu trên chính nền tảng.
                url: a["url"]
                    .as_str()
                    .filter(|u| web_link(u))
                    .filter(|u| Url::parse(u).is_ok_and(|u| u.origin() == server.origin()))
                    .map(str::to_owned),
                icon: a["icon"].as_str().map(str::to_owned),
            })
        })
        .collect()
}

/// Giá V-Coin (> 0) theo app từ `GET /v1/catalog`.
pub fn parse_catalog_prices(body: &Value) -> HashMap<String, i64> {
    body["apps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let price = a["price_coin"].as_i64().filter(|p| *p > 0)?;
            Some((a["id"].as_str()?.to_owned(), price))
        })
        .collect()
}

/// Ví V-Coin như máy chủ trả về (thay đổi fcoin-wallet-and-marketplace).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WalletInfo {
    pub balance: i64,
    /// Số đồng cho 1 V-Coin.
    pub rate_vnd: i64,
    pub frozen: bool,
    /// App đã mua bằng V-Coin.
    pub owned: Vec<String>,
    /// Giá các app có giá (V-Coin).
    pub prices: HashMap<String, i64>,
    /// Trang ví trên web (nạp, rút).
    pub wallet_url: Option<String>,
}

impl WalletInfo {
    pub fn from_json(body: &Value) -> Self {
        WalletInfo {
            balance: body["balance"].as_i64().unwrap_or(0),
            rate_vnd: body["rate_vnd"].as_i64().unwrap_or(0),
            frozen: body["frozen"].as_bool().unwrap_or(false),
            owned: body["owned"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            prices: body["prices"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| Some((k.clone(), v.as_i64().filter(|p| *p > 0)?)))
                .collect(),
            wallet_url: body["wallet_url"]
                .as_str()
                .filter(|u| web_link(u))
                .map(str::to_owned),
        }
    }

    /// Giá của app (0: miễn phí hoặc không có trong danh sách).
    pub fn price(&self, app: &str) -> i64 {
        self.prices.get(app).copied().unwrap_or(0)
    }

    pub fn owns(&self, app: &str) -> bool {
        self.owned.iter().any(|a| a == app)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PurchaseError {
    #[error(transparent)]
    Auth(AuthError),
    /// Lỗi nghiệp vụ của máy chủ: `insufficient_funds`, `already_owned`, `price_changed`,
    /// `wallet_frozen`...
    #[error("{message}")]
    Api { code: String, message: String },
}

pub fn parse_notifications(body: &Value) -> Vec<Notification> {
    body["notifications"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| {
            Some(Notification {
                title: n["title"].as_str()?.to_owned(),
                body: n["body"].as_str().unwrap_or_default().to_owned(),
                link: n["link"]
                    .as_str()
                    .filter(|l| web_link(l))
                    .unwrap_or_default()
                    .to_owned(),
                created_at: n["created_at"].as_str().unwrap_or_default().to_owned(),
                read: n["read"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

#[cfg(test)]
mod notification_tests {
    use super::*;

    /// hide-local-ai-and-binhai: máy chủ cũ (không có trường) thì không ẩn gì.
    #[test]
    fn hidden_features_are_parsed_with_old_server_defaults() {
        let old = serde_json::json!({"apps": []});
        assert!(parse_catalog_local_ai(&old));
        assert!(parse_catalog_hidden_apps(&old).is_empty());
        let new = serde_json::json!({
            "apps": [], "local_ai": false,
            "hidden_apps": ["binhai-office", "veco-local-ai-*", 3, ""],
        });
        assert!(!parse_catalog_local_ai(&new));
        assert_eq!(
            parse_catalog_hidden_apps(&new),
            ["binhai-office", "veco-local-ai-*"]
        );
    }

    /// platform-roles: vai trò lạ coi như người sử dụng; chỉ nhận liên kết https (hoặc máy dev).
    #[test]
    fn account_role_is_parsed_safely() {
        let dev = AccountRole::from_json(&serde_json::json!({
            "role": "developer",
            "developer_portal": "https://f-eco.example/developer",
            "admin_console": "javascript:alert(1)",
        }));
        assert!(dev.can_develop() && !dev.is_admin());
        assert_eq!(
            dev.developer_portal.as_deref(),
            Some("https://f-eco.example/developer")
        );
        assert_eq!(dev.admin_console, None);
        let odd = AccountRole::from_json(&serde_json::json!({"role": "root"}));
        assert_eq!(odd.role, "user");
        assert!(!odd.can_develop());
        assert!(AccountRole::from_json(&serde_json::json!({"role": "admin"})).is_admin());
    }

    /// admin-list-tools: mục quản trị chỉ nhận khóa hợp lệ và liên kết https (hoặc máy dev).
    #[test]
    fn admin_sections_are_parsed_safely() {
        let admin = AccountRole::from_json(&serde_json::json!({
            "role": "admin",
            "admin_console": "https://f-eco.example/admin",
            "admin_sections": [
                {"key": "reviews", "url": "https://f-eco.example/admin/reviews"},
                {"key": "chat-reports", "url": "http://127.0.0.1:8080/admin/chat-reports"},
                {"key": "orders", "url": "javascript:alert(1)"},
                {"key": "<b>", "url": "https://f-eco.example/admin/x"},
                {"url": "https://f-eco.example/admin/y"},
            ],
        }));
        assert_eq!(
            admin.admin_sections,
            [
                (
                    "reviews".to_owned(),
                    "https://f-eco.example/admin/reviews".to_owned()
                ),
                (
                    "chat-reports".to_owned(),
                    "http://127.0.0.1:8080/admin/chat-reports".to_owned()
                ),
            ]
        );
        // Bản cũ của máy chủ không có trường này.
        assert!(
            AccountRole::from_json(&serde_json::json!({"role": "admin"}))
                .admin_sections
                .is_empty()
        );
    }

    /// Liên kết được phân tích và so đúng host, không so tiền tố chuỗi.
    /// launcher-store-sync: phần mềm sắp ra mắt từ `GET /v1/upcoming`, giữ thứ tự của máy chủ.
    #[test]
    fn upcoming_list_from_the_server() {
        let body = serde_json::json!({ "apps": [
            { "slug": "vietword", "name": "VietWord", "developer": "VietSoft",
              "tagline": "Soạn thảo văn bản tiếng Việt", "tint": "#2865F6",
              "url": "https://store.example/upcoming/vietword", "icon": "iVBORw0KGgo=" },
            { "slug": "vietcell", "name": "VietCell", "tint": "xanh",
              "url": "javascript:alert(1)" },
            { "slug": "vietmail", "name": "VietMail", "url": "https://evil.example/upcoming/vietmail" },
            { "slug": "", "name": "Không mã" },
            { "slug": "khong-ten" }
        ]});
        let server = Url::parse("https://store.example/").unwrap();
        let apps = parse_upcoming(&body, &server);
        assert_eq!(
            apps.iter().map(|a| a.slug.as_str()).collect::<Vec<_>>(),
            ["vietword", "vietcell", "vietmail"]
        );
        assert_eq!(apps[0].name, "VietWord");
        assert_eq!(apps[0].developer, "VietSoft");
        assert_eq!(apps[0].tagline, "Soạn thảo văn bản tiếng Việt");
        assert_eq!(
            apps[0].url.as_deref(),
            Some("https://store.example/upcoming/vietword")
        );
        assert_eq!(apps[0].icon.as_deref(), Some("iVBORw0KGgo="));
        assert_eq!(apps[0].tint_rgb(), [0x28, 0x65, 0xF6]);
        // Liên kết lạ hoặc tới máy chủ khác bị bỏ; màu sai dạng thì màu mặc định.
        assert_eq!(apps[1].url, None);
        assert_eq!(apps[1].tint_rgb(), [0x47, 0x55, 0x69]);
        assert_eq!(apps[2].url, None);
        assert!(parse_upcoming(&serde_json::json!({}), &server).is_empty());
    }

    #[test]
    fn web_links_compare_scheme_and_exact_host() {
        for ok in [
            "https://f-eco.vn/wallet",
            "http://127.0.0.1:8080/wallet",
            "http://localhost:8080/developer",
            "http://[::1]:8080/",
        ] {
            assert!(web_link(ok), "{ok}");
        }
        for bad in [
            "http://127.0.0.1.evil.example/wallet",
            "http://127.0.0.1@evil.example/",
            "https://user:pass@f-eco.vn/",
            "http://f-eco.vn/",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "https//f-eco.vn",
            "",
        ] {
            assert!(!web_link(bad), "{bad}");
        }
        let wallet = WalletInfo::from_json(&serde_json::json!({
            "wallet_url": "http://127.0.0.1.evil.example/wallet"
        }));
        assert_eq!(wallet.wallet_url, None);
        let role = AccountRole::from_json(&serde_json::json!({
            "role": "admin", "admin_console": "http://127.0.0.1:8080/admin"
        }));
        assert_eq!(
            role.admin_console.as_deref(),
            Some("http://127.0.0.1:8080/admin")
        );
    }

    #[test]
    fn notifications_keep_only_web_links() {
        let body = serde_json::json!({"notifications": [
            {"title": "Báo giá cho đơn DH-000001", "body": "Đội V-Eco đã gửi báo giá.", "link": "https://f-eco.vn/orders/1#quote", "created_at": "2026-11-12T03:00:00Z", "read": false},
            {"title": "Lạ", "body": "", "link": "file:///etc/passwd", "created_at": "", "read": true},
            {"body": "thiếu tiêu đề"}
        ]});
        let n = parse_notifications(&body);
        assert_eq!(n.len(), 2);
        assert_eq!(n[0].link, "https://f-eco.vn/orders/1#quote");
        assert!(n[1].link.is_empty(), "chỉ mở liên kết web");
    }
}

#[cfg(test)]
mod store_tests {
    use super::*;

    /// launcher-linux-keyring, scenario "Linux không có Secret Service": lỗi khởi tạo kho không
    /// bị ghi nhớ; khi người dùng mở GNOME Keyring hay KeePassXC, lần sau launcher thử lại được.
    #[test]
    fn failed_store_init_is_retried() {
        let ready = std::sync::OnceLock::new();
        let lock = std::sync::Mutex::new(());
        let err = init_once(&ready, &lock, || {
            Err("không kết nối được Secret Service".into())
        });
        assert!(err.is_err());
        let mut calls = 0;
        assert!(init_once(&ready, &lock, || {
            calls += 1;
            Ok(())
        })
        .is_ok());
        assert_eq!(calls, 1);
        // Đã thành công thì không khởi tạo lại.
        assert!(init_once(&ready, &lock, || panic!("không được gọi lại")).is_ok());
    }

    /// Kho bị khóa: trên Linux nói rõ cần mở khóa và launcher không lưu ra tệp.
    #[test]
    fn locked_store_error_explains_what_to_do() {
        let e = keyring_core::Error::NoStorageAccess("Locked".into());
        let msg = store_error(&e);
        if cfg!(target_os = "linux") {
            assert!(
                msg.contains("GNOME Keyring") && msg.contains("không lưu phiên đăng nhập ra tệp"),
                "{msg}"
            );
        } else {
            assert_eq!(msg, e.to_string());
        }
        assert_eq!(
            store_error(&keyring_core::Error::NoEntry),
            keyring_core::Error::NoEntry.to_string()
        );
    }
}

/// Chạy với Secret Service thật trên Linux (job CI `rust (ubuntu-latest)`):
/// `FECO_TEST_SECRET_SERVICE=present` khi GNOME Keyring đang chạy, `absent` khi không có D-Bus.
#[cfg(all(test, target_os = "linux"))]
mod secret_service_tests {
    use super::*;

    /// Scenario "Đăng nhập trên Linux" (phần lưu token) và "Linux không có Secret Service".
    #[test]
    fn secret_service_round_trip() {
        let mode = std::env::var("FECO_TEST_SECRET_SERVICE").unwrap_or_default();
        let store = KeyringStore::for_client("feco-ci-secret-service-test");
        match mode.as_str() {
            "present" => {
                store.clear().unwrap();
                assert_eq!(store.load().unwrap(), None);
                store.save("refresh-token-ci").unwrap();
                assert_eq!(store.load().unwrap().as_deref(), Some("refresh-token-ci"));
                // Mục của client khác là mục riêng.
                let other = KeyringStore::for_client("feco-ci-other-client");
                assert_eq!(other.load().unwrap(), None);
                store.clear().unwrap();
                assert_eq!(store.load().unwrap(), None);
                println!("Secret Service: lưu, đọc, xóa refresh token thành công");
            }
            "absent" => {
                let err = store.load().unwrap_err();
                assert!(
                    err.contains("GNOME Keyring")
                        && err.contains("không lưu phiên đăng nhập ra tệp"),
                    "{err}"
                );
                println!("Không có Secret Service: {err}");
            }
            _ => eprintln!(
                "bỏ qua: đặt FECO_TEST_SECRET_SERVICE=present|absent để chạy với D-Bus thật"
            ),
        }
    }
}
