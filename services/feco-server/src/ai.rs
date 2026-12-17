//! API AI cho app con (spec `local-ai`, "API AI của máy chủ"): `GET /v1/ai/models` và
//! `POST /v1/ai/chat/completions` theo dạng OpenAI, có stream.
//!
//! - Chỉ nhận access token có scope `ai`.
//! - Chuyển yêu cầu tới máy suy luận tự host `FECO_AI_UPSTREAM`; không bao giờ tới dịch vụ AI
//!   đám mây. Máy suy luận không có, bận, lỗi hoặc quản trị viên tắt AI: `503 ai_busy` kèm
//!   `Retry-After`, không chuyển yêu cầu đi nơi khác.
//! - Giới hạn số yêu cầu mỗi phút và số yêu cầu đồng thời theo người dùng.
//! - Chỉ ghi số token vào `ai_usage`; không lưu câu hỏi hay câu trả lời.
//! - Nơi chạy AI theo tài khoản (thay đổi ai-cloud-or-local): `GET/PUT /v1/ai/preference` và trang
//!   `/account/ai`. Mặc định đám mây; người dùng chọn "trên máy này" thì máy chủ trả `409
//!   ai_local_only`, không trả lời thay.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    body::{Body, Bytes},
    extract::State,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use feco_config::AiConfig;
use serde_json::{json, Map, Value};
use uuid::Uuid;

use crate::{
    api::{api_error, bearer, invalid_token},
    store::Db,
    AppState,
};

pub const SCOPE: &str = "ai";
const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(600);
/// Câu trả lời không stream lớn hơn mức này bị coi là lỗi của máy suy luận.
const MAX_UPSTREAM_BODY: usize = 8 << 20;
const RETRY_AFTER_SECS: u16 = 5;
/// Công tắc bật/tắt đọc lại từ cơ sở dữ liệu sau khoảng này.
const SWITCH_TTL: Duration = Duration::from_secs(10);

/// Trạng thái AI của máy chủ: cấu hình, số yêu cầu đang chạy, công tắc của quản trị viên.
pub struct Ai {
    pub config: AiConfig,
    inflight: Arc<Mutex<HashMap<Uuid, u32>>>,
    switch: Mutex<Option<(Instant, bool)>>,
}

impl Ai {
    pub fn new(config: AiConfig) -> Self {
        Self {
            config,
            inflight: Arc::default(),
            switch: Mutex::new(None),
        }
    }

    /// Giữ một chỗ chạy cho người dùng; `None` khi đã đủ `max_concurrent`.
    fn take_slot(&self, user: Uuid) -> Option<Slot> {
        let mut m = self.inflight.lock().unwrap_or_else(|e| e.into_inner());
        let n = m.entry(user).or_insert(0);
        if *n >= self.config.max_concurrent {
            return None;
        }
        *n += 1;
        Some(Slot {
            map: self.inflight.clone(),
            user,
        })
    }

    /// Quản trị viên có bật AI không. Không đọc được thì giữ giá trị cũ (mặc định bật).
    pub async fn enabled(&self, db: &Db) -> bool {
        let cached = *self.switch.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, on)) = cached {
            if at.elapsed() < SWITCH_TTL {
                return on;
            }
        }
        let on = match sqlx::query_scalar::<_, bool>("SELECT enabled FROM ai_settings")
            .fetch_optional(db)
            .await
        {
            Ok(v) => v.unwrap_or(true),
            Err(e) => {
                tracing::warn!(error = %e, "không đọc được công tắc AI");
                cached.is_none_or(|(_, on)| on)
            }
        };
        *self.switch.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), on));
        on
    }

    /// Quên giá trị công tắc đã nhớ (sau khi quản trị viên đổi).
    pub fn forget_switch(&self) {
        *self.switch.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Chỗ chạy của một yêu cầu; trả lại khi yêu cầu xong (kể cả khi app ngắt stream giữa chừng).
struct Slot {
    map: Arc<Mutex<HashMap<Uuid, u32>>>,
    user: Uuid,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut m = self.map.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = m.get_mut(&self.user) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                m.remove(&self.user);
            }
        }
    }
}

pub fn busy() -> Response {
    let mut res = api_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "ai_busy",
        "The AI is busy or not available right now. Retry after the time in the Retry-After header.",
        "AI đang bận hoặc chưa sẵn sàng. Hãy thử lại sau khoảng thời gian trong header Retry-After.",
    );
    res.headers_mut()
        .insert(header::RETRY_AFTER, HeaderValue::from(RETRY_AFTER_SECS));
    res
}

fn invalid(en: &str, vi: &str) -> Response {
    api_error(StatusCode::BAD_REQUEST, "invalid_request", en, vi)
}

struct Caller {
    user: Uuid,
    client_id: String,
    /// Token có scope `ai`.
    ai_scope: bool,
}

/// Token hợp lệ và có scope `ai`.
async fn authorize(state: &AppState, headers: &HeaderMap) -> Result<Caller, Box<Response>> {
    let caller = identify(state, headers).await?;
    if !caller.ai_scope {
        return Err(Box::new(api_error(
            StatusCode::FORBIDDEN,
            "insufficient_scope",
            "The AI API requires the `ai` scope.",
            "API AI cần scope `ai`.",
        )));
    }
    Ok(caller)
}

/// Người gọi theo access token (chưa kiểm tra scope).
async fn identify(state: &AppState, headers: &HeaderMap) -> Result<Caller, Box<Response>> {
    let Some(token) = bearer(headers) else {
        return Err(Box::new(invalid_token()));
    };
    let info = match state.hydra.introspect(token).await {
        Ok(Some(i)) => i,
        Ok(None) => return Err(Box::new(invalid_token())),
        Err(e) => {
            tracing::error!(error = %e, "không kiểm tra được token");
            return Err(Box::new(api_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "temporarily_unavailable",
                "The service is temporarily unavailable.",
                "Dịch vụ đang tạm gián đoạn.",
            )));
        }
    };
    let (Some(user), Some(client_id)) = (
        info["sub"].as_str().and_then(|s| s.parse::<Uuid>().ok()),
        info["client_id"].as_str(),
    ) else {
        return Err(Box::new(invalid_token()));
    };
    let ai_scope = info["scope"]
        .as_str()
        .unwrap_or_default()
        .split(' ')
        .any(|s| s == SCOPE);
    Ok(Caller {
        user,
        client_id: client_id.to_owned(),
        ai_scope,
    })
}

// ---------- Nơi chạy AI của tài khoản (thay đổi ai-cloud-or-local) ----------

/// Nơi chạy AI cho mọi app con của một tài khoản. Mặc định đám mây.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Máy chủ V-Eco chuyển yêu cầu tới máy suy luận `FECO_AI_UPSTREAM`.
    #[default]
    Cloud,
    /// VietLauncher chạy mô hình trên máy người dùng; máy chủ không trả lời thay.
    Local,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Cloud => "cloud",
            Mode::Local => "local",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "cloud" => Some(Mode::Cloud),
            "local" => Some(Mode::Local),
            _ => None,
        }
    }
}

/// Nơi chạy AI có hiệu lực: khi Local AI ẩn (`FECO_LOCAL_AI=false`, thay đổi
/// hide-local-ai-and-binhai) luôn là đám mây, lựa chọn đã lưu giữ nguyên để bật lại.
pub async fn effective_mode(state: &AppState, user: Uuid) -> sqlx::Result<Mode> {
    if !state.local_ai_enabled {
        return Ok(Mode::Cloud);
    }
    mode_of(&state.db, user).await
}

/// Nơi chạy AI người dùng đã lưu; chưa chọn thì đám mây.
pub async fn mode_of(db: &Db, user: Uuid) -> sqlx::Result<Mode> {
    let m: Option<String> =
        sqlx::query_scalar("SELECT mode FROM ai_preferences WHERE user_id = $1")
            .bind(user)
            .fetch_optional(db)
            .await?;
    Ok(m.as_deref().and_then(Mode::parse).unwrap_or_default())
}

pub async fn set_mode(db: &Db, user: Uuid, mode: Mode) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO ai_preferences (user_id, mode) VALUES ($1, $2)
         ON CONFLICT (user_id) DO UPDATE SET mode = EXCLUDED.mode, updated_at = now()",
    )
    .bind(user)
    .bind(mode.as_str())
    .execute(db)
    .await
    .map(|_| ())
}

/// Người dùng chọn AI trên máy: máy chủ không trả lời thay (không tự chuyển lên đám mây).
pub fn local_only() -> Response {
    api_error(
        StatusCode::CONFLICT,
        "ai_local_only",
        "This account runs AI on the user's computer only. Use the local AI that VietLauncher provides, or change the choice at /account/ai.",
        "Tài khoản này chỉ chạy AI trên máy người dùng. Hãy dùng AI tại chỗ của VietLauncher, hoặc đổi lựa chọn ở /account/ai.",
    )
}

fn unavailable() -> Response {
    api_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "temporarily_unavailable",
        "The service is temporarily unavailable.",
        "Dịch vụ đang tạm gián đoạn.",
    )
}

/// GET /v1/ai/preference: nơi chạy AI và mô hình dùng chung. App có scope `ai` và VietLauncher
/// (desktop, di động) đọc được.
pub async fn preference(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let caller = match identify(&state, &headers).await {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if !caller.ai_scope && !state.is_launcher_client(&caller.client_id) {
        return api_error(
            StatusCode::FORBIDDEN,
            "insufficient_scope",
            "Reading the AI choice requires the `ai` scope.",
            "Đọc lựa chọn AI cần scope `ai`.",
        );
    }
    match effective_mode(&state, caller.user).await {
        Ok(m) => Json(json!({"mode": m.as_str(), "model": state.ai.config.model})).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "không đọc được lựa chọn AI");
            unavailable()
        }
    }
}

/// PUT /v1/ai/preference `{"mode": "cloud"|"local"}`: chỉ VietLauncher (desktop, di động) đổi được;
/// app con chỉ đọc.
pub async fn set_preference(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let caller = match identify(&state, &headers).await {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if !state.is_launcher_client(&caller.client_id) {
        return api_error(
            StatusCode::FORBIDDEN,
            "forbidden",
            "Only VietLauncher and the V-Eco website can change the AI choice.",
            "Chỉ VietLauncher và trang web V-Eco đổi được lựa chọn AI.",
        );
    }
    let mode = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|v| v["mode"].as_str().and_then(Mode::parse));
    let Some(mode) = mode else {
        return invalid(
            "`mode` must be \"cloud\" or \"local\".",
            "`mode` phải là \"cloud\" hoặc \"local\".",
        );
    };
    if mode == Mode::Local && !state.local_ai_enabled {
        return api_error(
            StatusCode::NOT_FOUND,
            "local_ai_hidden",
            "Local AI is temporarily hidden on this server.",
            "Local AI đang tạm ẩn trên máy chủ này.",
        );
    }
    if let Err(e) = set_mode(&state.db, caller.user, mode).await {
        tracing::error!(error = %e, "không lưu được lựa chọn AI");
        return unavailable();
    }
    record_mode_change(&state, caller.user, mode, &caller.client_id).await;
    Json(json!({"mode": mode.as_str(), "model": state.ai.config.model})).into_response()
}

async fn record_mode_change(state: &AppState, user: Uuid, mode: Mode, via: &str) {
    crate::audit::record(
        &state.db,
        crate::audit::Actor::User(user),
        "ai.mode_changed",
        None,
        None,
        json!({"mode": mode.as_str(), "via": via}),
    )
    .await;
}

#[derive(askama::Template)]
#[template(path = "account_ai.html")]
struct AccountAiPage {
    i18n: crate::i18n::Lang,
    messages: Vec<crate::views::Msg>,
    csrf: String,
    local: bool,
    model: String,
}

async fn account_page(
    state: &AppState,
    lang: crate::i18n::Lang,
    headers: &HeaderMap,
    messages: Vec<crate::views::Msg>,
    status: StatusCode,
) -> Response {
    let user = match crate::connected::current_subject(state, lang, headers, "/account/ai").await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let mode = match effective_mode(state, user).await {
        Ok(m) => m,
        Err(e) => {
            tracing::error!(error = %e, "không đọc được lựa chọn AI");
            return (StatusCode::SERVICE_UNAVAILABLE, lang.t("error.unavailable")).into_response();
        }
    };
    let (token, set) = crate::csrf::issue(headers, state.public_url.scheme() == "https");
    crate::wallet_web::render(
        AccountAiPage {
            i18n: lang,
            messages,
            csrf: token,
            local: mode == Mode::Local,
            model: state.ai.config.model.clone(),
        },
        lang,
        status,
        set,
    )
}

/// GET /account/ai
pub async fn account_show(
    State(state): State<Arc<AppState>>,
    lang: crate::i18n::Lang,
    headers: HeaderMap,
) -> Response {
    account_page(&state, lang, &headers, Vec::new(), StatusCode::OK).await
}

/// POST /account/ai
pub async fn account_save(
    State(state): State<Arc<AppState>>,
    lang: crate::i18n::Lang,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = crate::wallet_web::form(&body);
    if !crate::csrf::verify(
        &headers,
        Some(crate::wallet_web::get(&f, crate::csrf::FIELD)),
    ) {
        let msg = vec![crate::views::Msg::error(lang.t("error.csrf"))];
        return account_page(&state, lang, &headers, msg, StatusCode::FORBIDDEN).await;
    }
    let user = match crate::connected::current_subject(&state, lang, &headers, "/account/ai").await
    {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let Some(mode) = Mode::parse(crate::wallet_web::get(&f, "mode")) else {
        let msg = vec![crate::views::Msg::error(lang.t("aipref.invalid"))];
        return account_page(&state, lang, &headers, msg, StatusCode::BAD_REQUEST).await;
    };
    if let Err(e) = set_mode(&state.db, user, mode).await {
        tracing::error!(error = %e, "không lưu được lựa chọn AI");
        return (StatusCode::SERVICE_UNAVAILABLE, lang.t("error.unavailable")).into_response();
    }
    record_mode_change(&state, user, mode, "web").await;
    let msg = vec![crate::views::Msg::success(lang.t("aipref.saved"))];
    account_page(&state, lang, &headers, msg, StatusCode::OK).await
}

/// GET /v1/ai/models
pub async fn models(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Err(r) = authorize(&state, &headers).await {
        return *r;
    }
    if state.ai.config.upstream.is_none() || !state.ai.enabled(&state.db).await {
        return busy();
    }
    Json(json!({
        "object": "list",
        "data": [{"id": state.ai.config.model, "object": "model", "created": 0, "owned_by": "v-eco"}],
    }))
    .into_response()
}

/// Kiểm tra và chuẩn hóa yêu cầu trước khi chuyển đi: tên mô hình của máy chủ, trần
/// `max_tokens`, một câu trả lời, xin số token khi stream.
pub fn prepare(
    req: &mut Map<String, Value>,
    ai: &AiConfig,
) -> Result<bool, (&'static str, &'static str)> {
    match req.get("messages") {
        Some(Value::Array(m)) if !m.is_empty() => {}
        _ => {
            return Err((
                "`messages` must be a non-empty array.",
                "`messages` phải là mảng không rỗng.",
            ))
        }
    }
    let stream = match req.get("stream") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err((
                "`stream` must be true or false.",
                "`stream` phải là true hoặc false.",
            ))
        }
    };
    let cap = u64::from(ai.max_tokens);
    let mut has_limit = false;
    for key in ["max_tokens", "max_completion_tokens"] {
        let n = match req.get(key) {
            None | Some(Value::Null) => continue,
            Some(v) => v.as_u64().filter(|n| *n > 0).ok_or((
                "`max_tokens` must be a positive integer.",
                "`max_tokens` phải là số nguyên dương.",
            ))?,
        };
        has_limit = true;
        req.insert(key.into(), json!(n.min(cap)));
    }
    if !has_limit {
        req.insert("max_tokens".into(), json!(cap));
    }
    req.insert("model".into(), json!(ai.model));
    if req.contains_key("n") {
        req.insert("n".into(), json!(1));
    }
    if stream {
        req.insert("stream_options".into(), json!({"include_usage": true}));
    } else {
        req.remove("stream_options");
    }
    Ok(stream)
}

/// POST /v1/ai/chat/completions
pub async fn chat_completions(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let caller = match authorize(&state, &headers).await {
        Ok(c) => c,
        Err(r) => return *r,
    };
    match effective_mode(&state, caller.user).await {
        Ok(Mode::Cloud) => {}
        Ok(Mode::Local) => return local_only(),
        Err(e) => {
            tracing::error!(error = %e, "không đọc được lựa chọn AI");
            return busy();
        }
    }
    let Some(upstream) = state.ai.config.upstream.clone() else {
        return busy();
    };
    let mut req = match serde_json::from_slice::<Value>(&body) {
        Ok(Value::Object(m)) => m,
        _ => {
            return invalid(
                "The body must be a JSON object.",
                "Nội dung yêu cầu phải là đối tượng JSON.",
            )
        }
    };
    let stream = match prepare(&mut req, &state.ai.config) {
        Ok(s) => s,
        Err((en, vi)) => return invalid(en, vi),
    };
    if let Err(wait) = state.ratelimit.check(
        &format!("ai:{}", caller.user),
        state.ai.config.user_per_min,
        Duration::from_secs(60),
        Instant::now(),
    ) {
        return crate::security::too_many("/v1/ai/chat/completions", wait);
    }
    if !state.ai.enabled(&state.db).await {
        return busy();
    }
    let Some(slot) = state.ai.take_slot(caller.user) else {
        return busy();
    };
    let url = match upstream.join("chat/completions") {
        Ok(u) => u,
        Err(_) => return busy(),
    };
    let mut r = state
        .http
        .post(url)
        .timeout(UPSTREAM_TIMEOUT)
        .json(&Value::Object(req));
    if let Some(k) = &state.ai.config.upstream_key {
        r = r.bearer_auth(k.expose());
    }
    let res = match r.send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, "máy suy luận không trả lời");
            return busy();
        }
    };
    let status = res.status();
    if status == StatusCode::BAD_REQUEST {
        return invalid(
            "The AI model rejected the request (for example, it is too long).",
            "Mô hình AI từ chối yêu cầu (ví dụ quá dài).",
        );
    }
    if !status.is_success() {
        tracing::warn!(%status, "máy suy luận báo lỗi");
        return busy();
    }
    let usage = Usage {
        db: state.db.clone(),
        user: caller.user,
        client_id: caller.client_id,
        tokens: (0, 0),
        done: false,
    };
    if stream {
        return stream_back(res, slot, usage);
    }
    let bytes = match read_limited(res).await {
        Some(b) => b,
        None => return busy(),
    };
    drop(slot);
    let Ok(Value::Object(mut answer)) = serde_json::from_slice::<Value>(&bytes) else {
        tracing::warn!("máy suy luận trả nội dung không phải JSON");
        return busy();
    };
    let mut usage = usage;
    usage.tokens = usage_of(&answer).unwrap_or((0, 0));
    usage.finish();
    answer.insert("model".into(), json!(state.ai.config.model));
    Json(Value::Object(answer)).into_response()
}

async fn read_limited(mut res: reqwest::Response) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        match res.chunk().await {
            Ok(Some(c)) => {
                if out.len() + c.len() > MAX_UPSTREAM_BODY {
                    tracing::warn!("câu trả lời của máy suy luận quá lớn");
                    return None;
                }
                out.extend_from_slice(&c);
            }
            Ok(None) => return Some(out),
            Err(e) => {
                tracing::warn!(error = %e, "đứt kết nối với máy suy luận");
                return None;
            }
        }
    }
}

/// Chuyển nguyên luồng SSE của máy suy luận về app; đọc số token ở gói `usage` cuối.
fn stream_back(res: reqwest::Response, slot: Slot, usage: Usage) -> Response {
    struct St {
        res: reqwest::Response,
        _slot: Slot,
        scan: SseUsage,
        usage: Usage,
    }
    let st = St {
        res,
        _slot: slot,
        scan: SseUsage::default(),
        usage,
    };
    let body = futures_util::stream::unfold(st, |mut st| async move {
        match st.res.chunk().await {
            Ok(Some(c)) => {
                st.scan.feed(&c);
                st.usage.tokens = st.scan.tokens;
                Some((Ok::<Bytes, std::io::Error>(c), st))
            }
            Ok(None) => None,
            Err(e) => {
                tracing::warn!(error = %e, "đứt luồng với máy suy luận");
                None
            }
        }
    });
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .header("x-accel-buffering", "no")
        .body(Body::from_stream(body))
        .unwrap_or_else(|_| busy())
}

/// Số token của một yêu cầu; ghi vào `ai_usage` một lần khi xong hoặc khi luồng bị bỏ giữa chừng.
struct Usage {
    db: Db,
    user: Uuid,
    client_id: String,
    tokens: (i64, i64),
    done: bool,
}

impl Usage {
    fn finish(&mut self) {
        if std::mem::replace(&mut self.done, true) {
            return;
        }
        let (db, user, client_id, (prompt, completion)) = (
            self.db.clone(),
            self.user,
            std::mem::take(&mut self.client_id),
            self.tokens,
        );
        let Ok(rt) = tokio::runtime::Handle::try_current() else {
            return;
        };
        rt.spawn(async move {
            if let Err(e) = sqlx::query(
                "INSERT INTO ai_usage (user_id, client_id, prompt_tokens, completion_tokens) VALUES ($1, $2, $3, $4)",
            )
            .bind(user)
            .bind(&client_id)
            .bind(prompt.max(0))
            .bind(completion.max(0))
            .execute(&db)
            .await
            {
                tracing::warn!(error = %e, "không ghi được số lượt AI");
            }
        });
    }
}

impl Drop for Usage {
    fn drop(&mut self) {
        self.finish();
    }
}

fn usage_of(v: &Map<String, Value>) -> Option<(i64, i64)> {
    let u = v.get("usage")?.as_object()?;
    Some((
        u.get("prompt_tokens").and_then(Value::as_i64).unwrap_or(0),
        u.get("completion_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0),
    ))
}

/// Đọc từng dòng `data: {...}` của SSE để lấy gói `usage` (máy suy luận gửi ở cuối luồng).
#[derive(Default)]
struct SseUsage {
    line: Vec<u8>,
    overflow: bool,
    tokens: (i64, i64),
}

impl SseUsage {
    const MAX_LINE: usize = 1 << 20;

    fn feed(&mut self, chunk: &[u8]) {
        for &b in chunk {
            if b == b'\n' {
                if !self.overflow {
                    self.line_done();
                }
                self.line.clear();
                self.overflow = false;
            } else if self.line.len() < Self::MAX_LINE {
                self.line.push(b);
            } else {
                self.overflow = true;
            }
        }
    }

    fn line_done(&mut self) {
        let Some(data) = self.line.strip_prefix(b"data:") else {
            return;
        };
        if !data.windows(7).any(|w| w == b"\"usage\"") {
            return;
        }
        if let Ok(Value::Object(v)) = serde_json::from_slice::<Value>(data.trim_ascii()) {
            if let Some(t) = usage_of(&v) {
                self.tokens = t;
            }
        }
    }
}

/// Số lượt và token AI theo app trong `days` ngày gần nhất (trang quản trị).
pub async fn usage_by_app(db: &Db, days: i32) -> sqlx::Result<Vec<(String, i64, i64, i64)>> {
    sqlx::query_as(
        "SELECT client_id, count(*), COALESCE(sum(prompt_tokens), 0)::BIGINT, COALESCE(sum(completion_tokens), 0)::BIGINT
         FROM ai_usage WHERE created_at > now() - make_interval(days => $1)
         GROUP BY client_id ORDER BY count(*) DESC, client_id LIMIT 200",
    )
    .bind(days)
    .fetch_all(db)
    .await
}

pub async fn set_enabled(db: &Db, on: bool, by: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE ai_settings SET enabled = $1, updated_by = $2, updated_at = now()")
        .bind(on)
        .bind(by)
        .execute(db)
        .await
        .map(|_| ())
}

/// Xóa số lượt AI quá 90 ngày.
pub async fn purge_old_usage(db: &Db) -> sqlx::Result<u64> {
    sqlx::query("DELETE FROM ai_usage WHERE created_at <= now() - interval '90 days'")
        .execute(db)
        .await
        .map(|r| r.rows_affected())
}

// ---------- Trang quản trị /admin/ai (task 1.3) ----------

#[derive(askama::Template)]
#[template(path = "admin_ai.html")]
struct AdminAiPage {
    i18n: crate::i18n::Lang,
    messages: Vec<crate::views::Msg>,
    csrf: String,
    me: String,
    roles: String,
    nav: Vec<crate::admin::NavItem>,
    dev_no_passkey: bool,
    /// Máy suy luận, chỉ scheme và host:cổng (không hiện đường dẫn hay khóa).
    upstream: Option<String>,
    model: String,
    rpm: u32,
    concurrent: u32,
    max_tokens: u32,
    enabled: bool,
    usage: Vec<(String, i64, i64, i64)>,
}

async fn admin_gate(
    state: &AppState,
    lang: crate::i18n::Lang,
    headers: &HeaderMap,
) -> Result<crate::admin::Admin, Box<Response>> {
    crate::admin::gate(
        state,
        lang,
        headers,
        "/admin/ai",
        Some(crate::admin::Role::Sysadmin),
    )
    .await
}

async fn render_admin(
    state: &AppState,
    lang: crate::i18n::Lang,
    headers: &HeaderMap,
    a: &crate::admin::Admin,
    messages: Vec<crate::views::Msg>,
    status: StatusCode,
) -> Response {
    let usage = usage_by_app(&state.db, 30).await.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "không đọc được số lượt AI");
        Vec::new()
    });
    let c = &state.ai.config;
    let (token, set) = crate::csrf::issue(headers, state.public_url.scheme() == "https");
    crate::wallet_web::render(
        AdminAiPage {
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
            nav: crate::admin::nav(lang, a, "ai"),
            dev_no_passkey: state.admin_passkey_optional,
            upstream: c.upstream.as_ref().map(|u| {
                format!("{}://{}", u.scheme(), u.host_str().unwrap_or_default())
                    + &u.port().map(|p| format!(":{p}")).unwrap_or_default()
            }),
            model: c.model.clone(),
            rpm: c.user_per_min,
            concurrent: c.max_concurrent,
            max_tokens: c.max_tokens,
            enabled: state.ai.enabled(&state.db).await,
            usage,
        },
        lang,
        status,
        set,
    )
}

/// GET /admin/ai
pub async fn admin_page(
    State(state): State<Arc<AppState>>,
    lang: crate::i18n::Lang,
    headers: HeaderMap,
) -> Response {
    let a = match admin_gate(&state, lang, &headers).await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    render_admin(&state, lang, &headers, &a, Vec::new(), StatusCode::OK).await
}

/// POST /admin/ai/{on|off}
pub async fn admin_action(
    State(state): State<Arc<AppState>>,
    lang: crate::i18n::Lang,
    axum::extract::Path(action): axum::extract::Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = crate::wallet_web::form(&body);
    if !crate::csrf::verify(
        &headers,
        Some(crate::wallet_web::get(&f, crate::csrf::FIELD)),
    ) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let a = match admin_gate(&state, lang, &headers).await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let on = match action.as_str() {
        "on" => true,
        "off" => false,
        _ => return (StatusCode::NOT_FOUND, lang.t("error.not_found")).into_response(),
    };
    let (messages, status) = match set_enabled(&state.db, on, a.subject).await {
        Ok(()) => {
            state.ai.forget_switch();
            crate::audit::record(
                &state.db,
                crate::audit::Actor::Admin(a.email.clone()),
                if on { "ai.enabled" } else { "ai.disabled" },
                None,
                None,
                json!({}),
            )
            .await;
            (
                vec![crate::views::Msg::success(lang.t("admin.saved"))],
                StatusCode::OK,
            )
        }
        Err(e) => {
            tracing::error!(error = %e, "không lưu được công tắc AI");
            (
                vec![crate::views::Msg::error(lang.t("error.render"))],
                StatusCode::SERVICE_UNAVAILABLE,
            )
        }
    };
    render_admin(&state, lang, &headers, &a, messages, status).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> AiConfig {
        AiConfig {
            upstream: Some("http://127.0.0.1:9/v1/".parse().unwrap()),
            upstream_key: None,
            model: "muse-glimmer-30b".into(),
            user_per_min: 20,
            max_concurrent: 2,
            max_tokens: 1000,
        }
    }

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn prepare_sets_model_caps_tokens_and_asks_usage_when_streaming() {
        let mut r = obj(
            json!({"model": "gpt-x", "messages": [{"role": "user", "content": "hi"}],
                               "max_tokens": 99999, "n": 4, "stream": true}),
        );
        assert!(prepare(&mut r, &cfg()).unwrap());
        assert_eq!(r["model"], "muse-glimmer-30b");
        assert_eq!(r["max_tokens"], 1000);
        assert_eq!(r["n"], 1);
        assert_eq!(r["stream_options"]["include_usage"], true);

        let mut r = obj(
            json!({"messages": [{"role": "user", "content": "hi"}], "max_completion_tokens": 10}),
        );
        assert!(!prepare(&mut r, &cfg()).unwrap());
        assert_eq!(r["max_completion_tokens"], 10);
        assert!(r.get("max_tokens").is_none());

        let mut r = obj(json!({"messages": [{"role": "user", "content": "hi"}]}));
        prepare(&mut r, &cfg()).unwrap();
        assert_eq!(r["max_tokens"], 1000);
    }

    #[test]
    fn prepare_rejects_bad_requests() {
        for bad in [
            json!({}),
            json!({"messages": []}),
            json!({"messages": "hi"}),
            json!({"messages": [{"role": "user", "content": "hi"}], "stream": "yes"}),
            json!({"messages": [{"role": "user", "content": "hi"}], "max_tokens": 0}),
            json!({"messages": [{"role": "user", "content": "hi"}], "max_tokens": -5}),
        ] {
            assert!(prepare(&mut obj(bad.clone()), &cfg()).is_err(), "{bad}");
        }
    }

    #[test]
    fn slots_limit_concurrency_per_user_and_free_on_drop() {
        let ai = Ai::new(cfg());
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let s1 = ai.take_slot(a).unwrap();
        let s2 = ai.take_slot(a).unwrap();
        assert!(ai.take_slot(a).is_none(), "đủ 2 yêu cầu đồng thời");
        assert!(
            ai.take_slot(b).is_some(),
            "người dùng khác không bị ảnh hưởng"
        );
        drop(s1);
        let _s3 = ai.take_slot(a).unwrap();
        drop(s2);
        assert_eq!(ai.inflight.lock().unwrap().get(&a), Some(&1));
    }

    #[test]
    fn sse_usage_reads_final_usage_across_chunk_boundaries() {
        let mut s = SseUsage::default();
        s.feed(b"data: {\"choices\":[{\"delta\":{\"content\":\"Xin\"}}]}\n\ndata: {\"choices\":[],\"us");
        assert_eq!(s.tokens, (0, 0));
        s.feed(b"age\":{\"prompt_tokens\":12,\"completion_tokens\":34}}\n\ndata: [DONE]\n\n");
        assert_eq!(s.tokens, (12, 34));
    }
}
