//! Thông báo (spec notifications, task 14.3): email và trung tâm thông báo trên web
//! (`/notifications`) và trong VietLauncher (`GET /v1/notifications`).
//!
//! - Loại bắt buộc (bảo mật, thanh toán, hóa đơn, đơn hàng, điều khoản) luôn được gửi.
//! - Loại tùy chọn (cập nhật app, gợi ý app, bản tin) tắt được từng loại; bản tin mặc định tắt.
//!   Email loại tùy chọn có liên kết hủy đăng ký dùng được mà không cần đăng nhập.
//! - Thông báo theo ngôn ngữ người dùng chọn (`traits.language`), có liên kết tới đúng màn hình,
//!   và không chứa mật khẩu, mã xác thực, số thẻ hay nội dung tin nhắn trong đơn.

use std::sync::Arc;

use askama::Template;
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use serde::Serialize;
use serde_json::{json, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{connected::current_subject, csrf, i18n::Lang, AppState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Security,
    Payment,
    Invoice,
    Order,
    Terms,
    AppUpdates,
    Recommendations,
    Newsletter,
    /// Tin nhắn chat (thay đổi chat-and-source-scan): tùy chọn, bật mặc định.
    Messages,
    /// Việc của nhà phát triển: kiểm duyệt, liên kết repo (repo-linked-submission), kết quả duyệt
    /// đề xuất tích hợp (integration-proposals). Bắt buộc.
    Developer,
}

impl Category {
    pub const OPTIONAL: [Category; 4] = [
        Category::AppUpdates,
        Category::Recommendations,
        Category::Newsletter,
        Category::Messages,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Category::Security => "security",
            Category::Payment => "payment",
            Category::Invoice => "invoice",
            Category::Order => "order",
            Category::Terms => "terms",
            Category::AppUpdates => "app_updates",
            Category::Recommendations => "recommendations",
            Category::Newsletter => "newsletter",
            Category::Messages => "messages",
            Category::Developer => "developer",
        }
    }

    pub fn parse(s: &str) -> Option<Category> {
        [
            Category::Security,
            Category::Payment,
            Category::Invoice,
            Category::Order,
            Category::Terms,
            Category::AppUpdates,
            Category::Recommendations,
            Category::Newsletter,
            Category::Messages,
            Category::Developer,
        ]
        .into_iter()
        .find(|c| c.as_str() == s)
    }

    /// Bắt buộc: luôn gửi, không tắt được.
    pub fn mandatory(self) -> bool {
        !Category::OPTIONAL.contains(&self)
    }

    /// Mặc định khi người dùng chưa chọn: bản tin tắt, các loại tùy chọn khác bật.
    pub fn default_enabled(self) -> bool {
        self != Category::Newsletter
    }

    fn label_key(self) -> &'static str {
        match self {
            Category::AppUpdates => "notify.cat.app_updates",
            Category::Recommendations => "notify.cat.recommendations",
            Category::Newsletter => "notify.cat.newsletter",
            Category::Messages => "notify.cat.messages",
            _ => "notify.cat.mandatory",
        }
    }
}

/// Nội dung một thông báo, theo hai ngôn ngữ (thiếu tiếng Anh thì dùng tiếng Việt).
#[derive(Debug, Clone)]
pub struct Note {
    pub title_vi: String,
    pub body_vi: String,
    pub title_en: Option<String>,
    pub body_en: Option<String>,
    /// Đường dẫn tương đối tới màn hình liên quan, ví dụ `/orders/{id}#quote`.
    pub link: String,
}

impl Note {
    pub fn vi(title: impl Into<String>, body: impl Into<String>, link: impl Into<String>) -> Self {
        Note {
            title_vi: title.into(),
            body_vi: body.into(),
            title_en: None,
            body_en: None,
            link: link.into(),
        }
    }

    pub fn en(mut self, title: impl Into<String>, body: impl Into<String>) -> Self {
        self.title_en = Some(title.into());
        self.body_en = Some(body.into());
        self
    }

    fn pick(&self, lang: Lang) -> (&str, &str) {
        match (lang, &self.title_en, &self.body_en) {
            (Lang::En | Lang::Ja | Lang::Fr, Some(t), Some(b)) => (t, b),
            _ => (&self.title_vi, &self.body_vi),
        }
    }
}

pub async fn enabled(state: &AppState, subject: Uuid, category: Category) -> bool {
    if category.mandatory() {
        return true;
    }
    sqlx::query_scalar::<_, bool>(
        "SELECT enabled FROM notification_preferences WHERE subject = $1 AND category = $2",
    )
    .bind(subject)
    .bind(category.as_str())
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten()
    .unwrap_or(category.default_enabled())
}

pub async fn set_enabled(
    state: &AppState,
    subject: Uuid,
    category: Category,
    on: bool,
) -> sqlx::Result<()> {
    if category.mandatory() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO notification_preferences (subject, category, enabled) VALUES ($1, $2, $3)
         ON CONFLICT (subject, category) DO UPDATE SET enabled = $3, updated_at = now()",
    )
    .bind(subject)
    .bind(category.as_str())
    .bind(on)
    .execute(&state.db)
    .await?;
    Ok(())
}

/// Mã hủy đăng ký một loại thông báo (không cần đăng nhập): `{subject}.{loại}.{chữ ký}`.
pub fn unsubscribe_token(state: &AppState, subject: Uuid, category: Category) -> String {
    let sig = state.pairwise.subject(
        &format!("unsubscribe:{}", category.as_str()),
        &subject.to_string(),
    );
    format!("{subject}.{}.{sig}", category.as_str())
}

fn check_token(state: &AppState, token: &str) -> Option<(Uuid, Category)> {
    let mut parts = token.splitn(3, '.');
    let subject: Uuid = parts.next()?.parse().ok()?;
    let category = Category::parse(parts.next()?)?;
    let sig = parts.next()?;
    let expected = unsubscribe_token(state, subject, category);
    let ok = expected.len() == token.len()
        && expected
            .bytes()
            .zip(token.bytes())
            .fold(0u8, |a, (x, y)| a | (x ^ y))
            == 0;
    (ok && !category.mandatory() && !sig.is_empty()).then_some((subject, category))
}

/// Ngôn ngữ người dùng chọn khi đăng ký hoặc trong Cài đặt: trait `locale` của lược đồ danh tính
/// (`infra/kratos/identity.schema.json`). Mặc định tiếng Việt.
pub fn identity_language(identity: &Value) -> Lang {
    identity["traits"]["locale"]
        .as_str()
        .and_then(Lang::parse)
        .unwrap_or_default()
}

/// Ngôn ngữ và email của người dùng (từ Kratos).
async fn recipient(state: &AppState, subject: Uuid) -> (Lang, Option<String>) {
    match state.kratos.get_identity(&subject.to_string()).await {
        Ok(Some(i)) => (
            identity_language(&i),
            i["traits"]["email"].as_str().map(str::to_owned),
        ),
        _ => (Lang::Vi, None),
    }
}

/// Ngôn ngữ người dùng đã chọn (trait `locale`), mặc định tiếng Việt.
pub async fn language_of(state: &AppState, subject: Uuid) -> Lang {
    recipient(state, subject).await.0
}

/// Gửi một thông báo: luôn vào trung tâm thông báo; email nếu loại bắt buộc hoặc người dùng bật.
/// `email` dùng khi đã biết địa chỉ (đỡ một lần hỏi Kratos).
pub async fn notify(
    state: &AppState,
    subject: Uuid,
    email: Option<&str>,
    category: Category,
    note: &Note,
) {
    let (lang, kratos_email) = recipient(state, subject).await;
    let (title, body) = note.pick(lang);
    if let Err(e) = sqlx::query("INSERT INTO notifications (subject, category, title, body, link) VALUES ($1, $2, $3, $4, $5)")
        .bind(subject)
        .bind(category.as_str())
        .bind(title)
        .bind(body)
        .bind(&note.link)
        .execute(&state.db)
        .await
    {
        tracing::error!(error = %e, "không lưu được thông báo");
    }
    if !enabled(state, subject, category).await {
        return;
    }
    let Some(to) = email.map(str::to_owned).or(kratos_email) else {
        return;
    };
    let link = format!("{}{}", state.public_url, note.link.trim_start_matches('/'));
    let mut text = format!("{body}\n\n{} {link}\n", lang.t("notify.open"));
    if !category.mandatory() {
        text.push_str(&format!(
            "\n{} {}notifications/unsubscribe/{}\n",
            lang.t("notify.unsubscribe"),
            state.public_url,
            unsubscribe_token(state, subject, category)
        ));
    }
    if let Err(e) = state.mailer.send(&to, title, &text).await {
        tracing::warn!(error = %e, "không gửi được email thông báo");
    }
}

/// Báo bản cập nhật (loại tùy chọn "cập nhật app"), thay đổi app-update-notices design U1.
///
/// Với mỗi app (một app, hoặc mọi app khi `app` là `None`), lấy bản mới nhất đang phát hành cho
/// mọi người (kênh `stable`, 100%). Bản đó chưa có trong `app_update_notices` thì ghi vào và báo
/// cho người đang cài bản cũ hơn (hoặc chưa rõ bản). Trả số thông báo đã gửi.
pub async fn announce_updates(state: &AppState, app: Option<&str>) -> sqlx::Result<usize> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT DISTINCT v.app_id, a.name, v.version FROM catalog_versions v
         JOIN catalog_apps a ON a.id = v.app_id
         WHERE v.status = 'released' AND v.channel = 'stable' AND v.rollout_percent = 100
           AND a.status = 'listed' AND ($1::text IS NULL OR v.app_id = $1)",
    )
    .bind(app)
    .fetch_all(&state.db)
    .await?;
    // Bản mới nhất của mỗi app: không báo bản trung gian.
    let mut latest: std::collections::BTreeMap<String, (String, String)> = Default::default();
    for (id, name, version) in rows {
        match latest.get(&id) {
            Some((_, v)) if !crate::catalog::newer(&version, v) => {}
            _ => {
                latest.insert(id, (name, version));
            }
        }
    }
    let mut sent = 0;
    for (app_id, (name, version)) in latest {
        let inserted = sqlx::query(
            "INSERT INTO app_update_notices (app_id, version) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(&app_id)
        .bind(&version)
        .execute(&state.db)
        .await?
        .rows_affected();
        if inserted == 0 {
            continue;
        }
        let installs: Vec<(Uuid, Option<String>)> =
            sqlx::query_as("SELECT subject, version FROM catalog_installs WHERE app_id = $1")
                .bind(&app_id)
                .fetch_all(&state.db)
                .await?;
        let note = Note::vi(
            format!("{name} có bản cập nhật {version}"),
            format!("{name} {version} đã sẵn sàng trong VietLauncher."),
            format!("/store/{app_id}"),
        )
        .en(
            format!("{name} {version} is available"),
            format!("{name} {version} is ready in VietLauncher."),
        );
        for (subject, installed) in installs {
            if installed.is_some_and(|i| !crate::catalog::newer(&version, &i)) {
                continue;
            }
            notify(state, subject, None, Category::AppUpdates, &note).await;
            sent += 1;
        }
    }
    Ok(sent)
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub id: i64,
    pub category: String,
    pub title: String,
    pub body: String,
    pub link: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub read: bool,
}

type ItemRow = (
    i64,
    String,
    String,
    String,
    String,
    OffsetDateTime,
    Option<OffsetDateTime>,
);

pub async fn list(state: &AppState, subject: Uuid) -> sqlx::Result<Vec<Item>> {
    let rows: Vec<ItemRow> = sqlx::query_as(
        "SELECT id, category, title, body, link, created_at, read_at FROM notifications WHERE subject = $1 ORDER BY id DESC LIMIT 100",
    )
    .bind(subject)
    .fetch_all(&state.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Item {
            id: r.0,
            category: r.1,
            title: r.2,
            body: r.3,
            link: format!("{}{}", state.public_url, r.4.trim_start_matches('/')),
            created_at: r.5,
            read: r.6.is_some(),
        })
        .collect())
}

/// Một trang thông báo cho dropdown chuông: `limit` mục cũ hơn `before` (mới nhất trước) và còn
/// mục cũ hơn nữa hay không.
pub async fn list_page(
    state: &AppState,
    subject: Uuid,
    before: Option<i64>,
    limit: i64,
) -> sqlx::Result<(Vec<Item>, bool)> {
    let rows: Vec<ItemRow> = sqlx::query_as(
        "SELECT id, category, title, body, link, created_at, read_at FROM notifications
         WHERE subject = $1 AND ($2::bigint IS NULL OR id < $2) ORDER BY id DESC LIMIT $3",
    )
    .bind(subject)
    .bind(before)
    .bind(limit + 1)
    .fetch_all(&state.db)
    .await?;
    let more = rows.len() as i64 > limit;
    Ok((
        rows.into_iter()
            .take(limit as usize)
            .map(|r| Item {
                id: r.0,
                category: r.1,
                title: r.2,
                body: r.3,
                link: format!("{}{}", state.public_url, r.4.trim_start_matches('/')),
                created_at: r.5,
                read: r.6.is_some(),
            })
            .collect(),
        more,
    ))
}

// ---------- Web ----------

pub struct PrefView {
    pub code: &'static str,
    pub label: &'static str,
    pub on: bool,
}

pub struct ItemView {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub link: String,
    pub at: String,
    pub read: bool,
}

/// Danh sách thông báo trong dropdown chuông ở header (đoạn HTML, không có khung trang).
#[derive(Template)]
#[template(path = "notifications_panel.html")]
struct PanelFragment {
    i18n: Lang,
    items: Vec<ItemView>,
    /// Mã thông báo cũ nhất trong trang khi còn trang sau (nút "Tải thêm"); `None` khi hết.
    next: Option<i64>,
    /// Trang sau ("Tải thêm"): chỉ trả các mục, không có khung danh sách.
    more_page: bool,
}

/// Số thông báo mỗi lần tải trong dropdown.
const PANEL_PAGE: i64 = 10;

/// Số thông báo chưa đọc (chấm đỏ trên chuông ở header).
pub async fn unread_count(db: &crate::store::Db, subject: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM notifications WHERE subject = $1 AND read_at IS NULL")
        .bind(subject)
        .fetch_one(db)
        .await
        .unwrap_or(0)
}

/// Công tắc từng loại thông báo tùy chọn của người dùng (trang tài khoản `/account`).
pub async fn prefs(state: &AppState, lang: Lang, subject: Uuid) -> Vec<PrefView> {
    let mut out = Vec::new();
    for c in Category::OPTIONAL {
        out.push(PrefView {
            code: c.as_str(),
            label: lang.t(c.label_key()),
            on: enabled(state, subject, c).await,
        });
    }
    out
}

fn item_view(i: Item) -> ItemView {
    ItemView {
        id: i.id,
        title: i.title,
        body: i.body,
        link: i.link,
        at: i
            .created_at
            .format(&time::macros::format_description!(
                "[day]/[month]/[year] [hour]:[minute]"
            ))
            .unwrap_or_default(),
        read: i.read,
    }
}

async fn mark_all_read(state: &AppState, subject: Uuid) {
    let _ = sqlx::query(
        "UPDATE notifications SET read_at = now() WHERE subject = $1 AND read_at IS NULL",
    )
    .bind(subject)
    .execute(&state.db)
    .await;
}

fn html(
    t: impl Template,
    lang: Lang,
    status: StatusCode,
    set_cookie: Option<HeaderValue>,
) -> Response {
    let mut res = match t.render() {
        Ok(h) => (status, Html(h)).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "lỗi dựng trang");
            (StatusCode::INTERNAL_SERVER_ERROR, lang.t("error.render")).into_response()
        }
    };
    if let Some(c) = set_cookie {
        res.headers_mut().append(header::SET_COOKIE, c);
    }
    res
}

/// GET /notifications: trang thông báo cũ đã bỏ (thông báo nằm trong dropdown chuông ở header);
/// đường dẫn cũ chuyển về trang tài khoản.
pub async fn center() -> Response {
    axum::response::Redirect::permanent("/account").into_response()
}

#[derive(serde::Deserialize)]
pub struct PanelQuery {
    before: Option<i64>,
}

/// GET /notifications/panel[?before=ID]: một trang thông báo cho dropdown chuông ở header (đoạn
/// HTML). Lần mở đầu coi mọi thông báo là đã đọc; `before` cho nút "Tải thêm". Chưa đăng nhập
/// thì trả 401.
pub async fn panel(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    Query(q): Query<PanelQuery>,
) -> Response {
    let subject = match current_subject(&state, lang, &headers, "/account").await {
        Ok(s) => s,
        Err(_) => return StatusCode::UNAUTHORIZED.into_response(),
    };
    let (items, more) = match list_page(&state, subject, q.before, PANEL_PAGE).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!(error = %e, "không đọc được thông báo");
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
    };
    if q.before.is_none() {
        mark_all_read(&state, subject).await;
    }
    let next = if more {
        items.last().map(|i| i.id)
    } else {
        None
    };
    let mut res = html(
        PanelFragment {
            i18n: lang,
            items: items.into_iter().map(item_view).collect(),
            next,
            more_page: q.before.is_some(),
        },
        lang,
        StatusCode::OK,
        None,
    );
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

/// POST /notifications/settings: bật hoặc tắt từng loại tùy chọn (ô được đánh dấu là bật).
pub async fn save_settings(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let form: Vec<(String, String)> = form_urlencoded::parse(&body).into_owned().collect();
    let token = form
        .iter()
        .find(|(k, _)| k == csrf::FIELD)
        .map(|(_, v)| v.as_str());
    if !csrf::verify(&headers, token) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let subject = match current_subject(&state, lang, &headers, "/account").await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    for c in Category::OPTIONAL {
        let on = form.iter().any(|(k, v)| k == "on" && v == c.as_str());
        if let Err(e) = set_enabled(&state, subject, c, on).await {
            tracing::error!(error = %e, "không lưu được tùy chọn thông báo");
        }
    }
    // Cài đặt thông báo nằm ở trang tài khoản.
    axum::response::Redirect::to("/account?notice=notify_saved#notify-settings").into_response()
}

#[derive(Template)]
#[template(path = "unsubscribe.html")]
struct UnsubscribePage {
    i18n: Lang,
    csrf: String,
    token: String,
    category: &'static str,
    done: bool,
}

/// GET /notifications/unsubscribe/{token}: trang xác nhận (không cần đăng nhập).
pub async fn unsubscribe_page(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Some((_, category)) = check_token(&state, &token) else {
        return (StatusCode::NOT_FOUND, lang.t("notify.bad_link")).into_response();
    };
    let (csrf_token, set) = csrf::issue(&headers, state.public_url.scheme() == "https");
    html(
        UnsubscribePage {
            i18n: lang,
            csrf: csrf_token,
            token,
            category: lang.t(category.label_key()),
            done: false,
        },
        lang,
        StatusCode::OK,
        set,
    )
}

/// POST /notifications/unsubscribe/{token}: tắt loại thông báo đó.
pub async fn unsubscribe(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(token): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let form: Vec<(String, String)> = form_urlencoded::parse(&body).into_owned().collect();
    if !csrf::verify(
        &headers,
        form.iter()
            .find(|(k, _)| k == csrf::FIELD)
            .map(|(_, v)| v.as_str()),
    ) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let Some((subject, category)) = check_token(&state, &token) else {
        return (StatusCode::NOT_FOUND, lang.t("notify.bad_link")).into_response();
    };
    if let Err(e) = set_enabled(&state, subject, category, false).await {
        tracing::error!(error = %e, "không hủy được đăng ký");
        return (StatusCode::SERVICE_UNAVAILABLE, lang.t("error.unavailable")).into_response();
    }
    crate::audit::record(
        &state.db,
        crate::audit::Actor::User(subject),
        "notify.unsubscribe",
        Some(category.as_str()),
        None,
        json!({}),
    )
    .await;
    html(
        UnsubscribePage {
            i18n: lang,
            csrf: String::new(),
            token,
            category: lang.t(category.label_key()),
            done: true,
        },
        lang,
        StatusCode::OK,
        None,
    )
}

/// GET /v1/notifications (access token của VietLauncher): trung tâm thông báo trong launcher.
pub async fn api_list(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let subject = match crate::launch::launcher_subject(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    match list(&state, subject).await {
        Ok(items) => Json(json!({ "notifications": items })).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "không đọc được thông báo");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_items() -> Vec<ItemView> {
        vec![
            ItemView {
                title: "Báo giá cho đơn VB-0001".into(),
                body: "Đội V-Eco đã gửi báo giá 3 mốc.".into(),
                link: "/orders/1".into(),
                id: 3,
                at: "16/12/2026 09:26".into(),
                read: false,
            },
            ItemView {
                title: "VietCalendar có bản <1.2>".into(),
                body: "Mở VietLauncher để cập nhật.".into(),
                link: "/library".into(),
                id: 2,
                at: "15/12/2026 18:02".into(),
                read: true,
            },
        ]
    }

    /// Dropdown chuông: thông báo chưa đọc được đánh dấu, nội dung được thoát HTML; không có
    /// thông báo thì hiện lời nhắn trống.
    #[test]
    fn panel_fragment_lists_items() {
        let html = PanelFragment {
            i18n: Lang::Vi,
            items: sample_items(),
            next: Some(2),
            more_page: false,
        }
        .render()
        .unwrap();
        assert!(
            html.contains(r#"<li class="is-unread"><a href="/orders/1">"#),
            "{html}"
        );
        assert!(
            html.contains("VietCalendar có bản &#60;1.2&#62;")
                || html.contains("VietCalendar có bản &lt;1.2&gt;"),
            "{html}"
        );
        assert!(!html.contains("<html"));
        assert!(
            html.contains(r#"data-before="2""#),
            "còn trang sau: có nút Tải thêm"
        );
        // Trang sau chỉ trả các mục <li>, không có khung danh sách; hết thì không có nút.
        let more = PanelFragment {
            i18n: Lang::Vi,
            items: sample_items(),
            next: None,
            more_page: true,
        }
        .render()
        .unwrap();
        assert!(more.trim_start().starts_with("<li"), "{more}");
        assert!(!more.contains("data-before") && !more.contains("hnotif__list"));
        let empty = PanelFragment {
            i18n: Lang::Vi,
            items: vec![],
            next: None,
            more_page: false,
        }
        .render()
        .unwrap();
        assert!(empty.contains("hnotif__empty"));
    }

    /// Ngôn ngữ thông báo lấy từ trait `locale` (trước đây đọc nhầm `language`, nên mọi người dùng
    /// đều nhận tiếng Việt).
    #[test]
    fn language_comes_from_the_locale_trait() {
        let en = serde_json::json!({"traits": {"email": "a@b.c", "locale": "en"}});
        assert_eq!(identity_language(&en), Lang::En);
        let vi = serde_json::json!({"traits": {"locale": "vi"}});
        assert_eq!(identity_language(&vi), Lang::Vi);
        let none = serde_json::json!({"traits": {"language": "en"}});
        assert_eq!(identity_language(&none), Lang::Vi);
    }

    #[test]
    fn categories() {
        for c in [
            Category::Security,
            Category::Payment,
            Category::Invoice,
            Category::Order,
            Category::Terms,
        ] {
            assert!(c.mandatory(), "{c:?}");
        }
        assert!(!Category::AppUpdates.mandatory() && Category::AppUpdates.default_enabled());
        assert!(
            !Category::Newsletter.default_enabled(),
            "bản tin mặc định tắt"
        );
        assert_eq!(Category::parse("newsletter"), Some(Category::Newsletter));
    }

    /// Spec notifications (chat-and-source-scan), "Thông báo tin nhắn": nhóm "Tin nhắn" bật mặc
    /// định và tắt được (nên có trong trang cài đặt, nơi liệt kê `Category::OPTIONAL`).
    #[test]
    fn messages_category_is_optional_and_on_by_default() {
        let c = Category::Messages;
        assert!(!c.mandatory() && c.default_enabled());
        assert!(Category::OPTIONAL.contains(&c));
        assert_eq!(Category::parse("messages"), Some(c));
        for lang in Lang::ALL {
            assert!(!lang.t(c.label_key()).is_empty());
        }
    }
}
