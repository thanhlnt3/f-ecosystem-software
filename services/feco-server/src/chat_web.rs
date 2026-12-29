//! Trang web của chat (thay đổi chat-and-source-scan, design C3, C5):
//! - `GET /messages`: danh sách hội thoại (lọc trực tiếp, dự án);
//! - `POST /messages/start`: tạo hoặc mở hội thoại trực tiếp (`developer` hoặc `app_id`);
//! - `GET /messages/{id}`, `POST /messages/{id}`: luồng tin, gửi tin (kèm một tệp);
//! - `GET /messages/{id}/after/{last}`: HTML các tin mới (trang gọi khi nhận sự kiện);
//! - `POST /messages/{id}/{block|unblock|report}`, `GET /messages/{id}/files/{att}`;
//! - `GET /messages/events`: Server-Sent Events, `GET /messages/chat.js`: JavaScript nhỏ của trang;
//! - `GET /admin/chat-reports`, `GET /admin/chat-reports/{id}`, `POST /admin/chat-reports/{id}/handled`;
//! - số tin chưa đọc trên thanh trên cùng ([`nav_badge`]).
//!
//! Không có JavaScript thì form gửi tin vẫn chạy (gửi rồi chuyển hướng).

use std::{cell::Cell, collections::HashMap, convert::Infallible, sync::Arc, time::Duration};

use askama::Template;
use axum::{
    body::{Body, Bytes},
    extract::{Multipart, Path, Query, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::Next,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{
    admin::{self, Role as AdminRole},
    chat::{self, ChatError, Conversation, Role, Upload},
    connected::{current_subject, format_time},
    csrf,
    i18n::Lang,
    kratos::Whoami,
    listing::{self, Item, ListQuery as AdminListQuery, Toolbar},
    views::Msg,
    wallet_web::{form, get, render, see_other},
    AppState,
};

// ---------- Số chưa đọc trên thanh trên cùng ----------

tokio::task_local! {
    /// Người dùng của yêu cầu hiện tại, ghi khi phiên Kratos được đọc.
    static VIEWER: Cell<Option<Uuid>>;
    /// Tên và email của người đó (từ traits của phiên Kratos), cho menu Tài khoản ở header.
    static VIEWER_PROFILE: std::cell::RefCell<Option<(String, String)>>;
}

/// Ghi tên và email của người dùng hiện tại (gọi từ `KratosClient::whoami`).
pub fn remember_profile(identity: &serde_json::Value) {
    let _ = VIEWER_PROFILE.try_with(|p| *p.borrow_mut() = Some(profile_of(identity)));
}

/// Tên hiển thị và email trong traits của một danh tính Kratos.
fn profile_of(identity: &serde_json::Value) -> (String, String) {
    let t = &identity["traits"];
    let s = |v: &serde_json::Value| v.as_str().unwrap_or_default().trim().to_owned();
    (s(&t["name"]), s(&t["email"]))
}

/// Ghi người dùng của yêu cầu hiện tại (gọi từ `KratosClient::whoami`).
pub fn remember_viewer(subject: Uuid) {
    let _ = VIEWER.try_with(|v| v.set(Some(subject)));
}

/// Chỗ trong `base.html` được thay bằng số tin chưa đọc.
const MARKER: &[u8] = b"<!--feco-unread-->";

/// Trang HTML của người đã đăng nhập: bật phần header cần đăng nhập và thêm số tin chưa
/// đọc vào mục "Tin nhắn".
pub async fn nav_badge(State(state): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let cookie = req
        .headers()
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .filter(|c| c.contains("ory_kratos_session="))
        .map(str::to_owned);
    let (res, viewer, profile) = VIEWER_PROFILE
        .scope(
            std::cell::RefCell::new(None),
            VIEWER.scope(Cell::new(None), async move {
                let res = next.run(req).await;
                let profile = VIEWER_PROFILE.with(|p| p.borrow().clone());
                (res, VIEWER.with(Cell::get), profile)
            }),
        )
        .await;
    let is_html = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    if !is_html {
        return res;
    }
    // Trang công khai (cửa hàng, tài liệu...) không đọc phiên; hỏi Kratos khi trình duyệt có
    // cookie phiên để header vẫn hiện phần của người đã đăng nhập.
    let mut profile = profile;
    let viewer = match (viewer, cookie) {
        (Some(s), _) => Some(s),
        (None, Some(c)) => match state.kratos.whoami(Some(&c)).await {
            Ok(Whoami::Session(s)) => {
                profile = Some(profile_of(&s["identity"]));
                s["identity"]["id"].as_str().and_then(|id| id.parse().ok())
            }
            _ => None,
        },
        (None, None) => None,
    };
    let Some(subject) = viewer else {
        return res;
    };
    let profile = profile.unwrap_or_default();
    let n = chat::unread_total(&state.db, subject).await.unwrap_or(0);
    let notes = crate::notifications::unread_count(&state.db, subject).await;
    let (mut parts, body) = res.into_parts();
    let bytes = match axum::body::to_bytes(body, 16 * 1024 * 1024).await {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!(error = %e, "không đọc được trang để gắn số tin chưa đọc");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let mut page = fill_account(
        &notif_badge(&mark_signed_in(&bytes, n), notes),
        &profile.0,
        &profile.1,
    );
    if find(&page, REVIEWER_OPEN).is_some() {
        let roles = crate::admin::admin_roles(&state, subject).await;
        if matches!(roles, Ok(Some((_, r))) if r.contains(&crate::admin::Role::Reviewer)) {
            page = show_reviewer_item(&page);
        }
    }
    let out = Bytes::from(page);
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(out))
}

/// Mục "Quản lý ứng dụng" trên header (menu chính và menu màn hẹp) nằm trong chú thích HTML; bỏ dấu chú thích khi
/// người xem là Người duyệt. Đây chỉ là lối vào: trang tự kiểm quyền.
const REVIEWER_OPEN: &[u8] = b"<!--feco-reviewer ";
const REVIEWER_CLOSE: &[u8] = b" feco-reviewer-->";

fn show_reviewer_item(page: &[u8]) -> Vec<u8> {
    let mut page = page.to_vec();
    while find(&page, REVIEWER_OPEN).is_some() {
        page = replace_first(&page, REVIEWER_OPEN, b"");
        page = replace_first(&page, REVIEWER_CLOSE, b"");
    }
    page
}

/// Dấu trong `base.html` cho biết người xem chưa đăng nhập; đổi thành `MEMBER` khi đã đăng nhập.
const GUEST: &[u8] = b"data-feco-auth=\"guest\"";
const MEMBER: &[u8] = b"data-feco-auth=\"member\"";

/// Đánh dấu trang là của người đã đăng nhập và gắn số tin chưa đọc (nếu có).
fn mark_signed_in(page: &[u8], unread: i64) -> Vec<u8> {
    let page = replace_first(page, GUEST, MEMBER);
    if unread <= 0 {
        return page;
    }
    let badge = format!(" <span class=\"badge brand\" id=\"nav-unread\">{unread}</span>");
    replace_first(&page, MARKER, badge.as_bytes())
}

/// Chỗ trên chuông thông báo của `base.html`, thay bằng số thông báo chưa đọc.
const NOTIF_MARKER: &[u8] = b"<!--feco-notif-unread-->";

fn notif_badge(page: &[u8], unread: i64) -> Vec<u8> {
    if unread <= 0 {
        return page.to_vec();
    }
    let n = if unread > 9 {
        "9+".to_owned()
    } else {
        unread.to_string()
    };
    let badge = format!(" <span class=\"badge brand\" id=\"nav-notif-unread\">{n}</span>");
    replace_first(page, NOTIF_MARKER, badge.as_bytes())
}

/// Chỗ trong menu Tài khoản của `base.html`: chữ cái đầu, tên và email người dùng.
const ACCT_INITIAL: &[u8] = b"<!--feco-acct-initial-->";
const ACCT_NAME: &[u8] = b"<!--feco-acct-name-->";
const ACCT_EMAIL: &[u8] = b"<!--feco-acct-email-->";

/// Điền tên, email (đã thoát HTML) và chữ cái đầu vào menu Tài khoản. Chưa đặt tên thì dùng
/// email làm tên.
fn fill_account(page: &[u8], name: &str, email: &str) -> Vec<u8> {
    let shown = if name.is_empty() { email } else { name };
    let initial: String = shown
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;")
    };
    // Chữ cái đầu có ở hai chỗ: nút trên header và đầu menu.
    let page = replace_first(page, ACCT_INITIAL, esc(&initial).as_bytes());
    let page = replace_first(&page, ACCT_INITIAL, esc(&initial).as_bytes());
    let page = replace_first(&page, ACCT_NAME, esc(shown).as_bytes());
    replace_first(&page, ACCT_EMAIL, esc(email).as_bytes())
}

fn find(page: &[u8], what: &[u8]) -> Option<usize> {
    page.windows(what.len()).position(|w| w == what)
}

fn replace_first(page: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    match find(page, from) {
        Some(i) => [&page[..i], to, &page[i + from.len()..]].concat(),
        None => page.to_vec(),
    }
}

#[cfg(test)]
mod nav_tests {
    /// Chuông: số thông báo chưa đọc, tối đa hiện "9+"; không có thì không gắn số.
    #[test]
    fn bell_shows_unread_count() {
        let page = b"<summary>chuong<!--feco-notif-unread--></summary>";
        let out = |n| String::from_utf8(super::notif_badge(page, n)).unwrap();
        assert!(out(3).contains(r#"id="nav-notif-unread">3</span>"#));
        assert!(out(12).contains(">9+</span>"));
        assert!(!out(0).contains("nav-notif-unread"));
    }

    /// Mục "Quản lý ứng dụng": ở cả hai menu của header, mặc định nằm trong chú thích HTML.
    #[test]
    fn reviewer_item_is_shown_only_when_unwrapped() {
        let page = b"<nav><!--feco-reviewer <a>1</a> feco-reviewer--></nav><!--feco-reviewer <a>2</a> feco-reviewer-->";
        let out = String::from_utf8(super::show_reviewer_item(page)).unwrap();
        assert_eq!(out, "<nav><a>1</a></nav><a>2</a>");
        let base = include_str!("../templates/base.html");
        assert_eq!(base.matches("<!--feco-reviewer ").count(), 2);
        assert_eq!(base.matches(" feco-reviewer-->").count(), 2);
    }

    /// Menu Tài khoản: tên, email và chữ cái đầu được điền và thoát HTML; chưa có tên thì dùng email.
    #[test]
    fn account_menu_shows_escaped_name_and_email() {
        let page = b"<i><!--feco-acct-initial--></i><b><!--feco-acct-name--></b><s><!--feco-acct-email--></s>";
        // Cả hai chỗ chữ cái đầu (nút header và đầu menu) đều được điền.
        let two = String::from_utf8(super::fill_account(
            b"<i><!--feco-acct-initial--></i><u><!--feco-acct-initial--></u>",
            "Dat",
            "d@x.vn",
        ))
        .unwrap();
        assert_eq!(two, "<i>D</i><u>D</u>");
        let out =
            String::from_utf8(super::fill_account(page, "<Lan> & co", "lan@example.com")).unwrap();
        assert_eq!(
            out,
            "<i>&lt;</i><b>&lt;Lan&gt; &amp; co</b><s>lan@example.com</s>"
                .replace("&lt;</i>", "L</i>")
        );
        let out = String::from_utf8(super::fill_account(page, "", "an@example.com")).unwrap();
        assert_eq!(out, "<i>A</i><b>an@example.com</b><s>an@example.com</s>");
        let out = String::from_utf8(super::fill_account(page, "đức", "d@x.vn")).unwrap();
        assert!(out.starts_with("<i>Đ</i>"), "{out}");
    }

    use super::mark_signed_in;

    #[test]
    fn signed_in_page_shows_member_header_and_unread() {
        let page = b"<body data-feco-auth=\"guest\"><a>Tin<!--feco-unread--></a>";
        let out = String::from_utf8(mark_signed_in(page, 3)).unwrap();
        assert!(out.contains(r#"data-feco-auth="member""#));
        assert!(out.contains(r#"<span class="badge brand" id="nav-unread">3</span>"#));
        let none = String::from_utf8(mark_signed_in(page, 0)).unwrap();
        assert!(none.contains(r#"data-feco-auth="member""#) && !none.contains("nav-unread"));
    }
}

// ---------- Hiển thị tin ----------

pub struct AttView {
    pub name: String,
    pub size: String,
    pub status: String,
    /// Khóa i18n của trạng thái.
    pub label: &'static str,
    pub url: String,
    pub ready: bool,
}

pub struct RowView {
    pub id: i64,
    pub side: String,
    pub who: String,
    pub mine: bool,
    pub body: String,
    pub at: String,
    pub att: Option<AttView>,
}

#[derive(Template)]
#[template(path = "chat_rows.html")]
struct RowsFragment {
    i18n: Lang,
    rows: Vec<RowView>,
}

fn size_label(n: i64) -> String {
    if n >= 1024 * 1024 {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    } else if n >= 1024 {
        format!("{} KB", n / 1024)
    } else {
        format!("{n} B")
    }
}

fn row_view(lang: Lang, c: &Conversation, m: &chat::Message, viewer: Option<Uuid>) -> RowView {
    let mine = viewer.is_some() && m.sender == viewer;
    let who = if mine {
        lang.t("chat.you").to_owned()
    } else {
        match m.side.as_str() {
            "customer" => c.customer_name.clone(),
            "developer" => c.developer_name.clone(),
            "admin" => lang.t("chat.side.admin").to_owned(),
            _ => lang.t("chat.side.system").to_owned(),
        }
    };
    RowView {
        id: m.id,
        side: m.side.clone(),
        who,
        mine,
        body: m.body.clone(),
        at: format_time(m.at),
        att: m.att_id.map(|a| {
            let status = m.att_status.clone().unwrap_or_else(|| "pending".into());
            AttView {
                name: m.att_name.clone().unwrap_or_default(),
                size: size_label(m.att_size.unwrap_or(0)),
                label: match status.as_str() {
                    "clean" => "chat.att.clean",
                    "infected" => "chat.att.infected",
                    "error" => "chat.att.error",
                    _ => "chat.att.pending",
                },
                ready: status == "clean",
                status,
                url: format!("/messages/{}/files/{a}", c.id),
            }
        }),
    }
}

fn rows_html(lang: Lang, c: &Conversation, list: &[chat::Message], viewer: Option<Uuid>) -> String {
    RowsFragment {
        i18n: lang,
        rows: list.iter().map(|m| row_view(lang, c, m, viewer)).collect(),
    }
    .render()
    .unwrap_or_else(|e| {
        tracing::error!(error = %e, "lỗi dựng tin nhắn");
        String::new()
    })
}

/// Luồng tin của hội thoại (200 tin mới nhất) dạng HTML và id tin cuối.
pub async fn thread(
    state: &AppState,
    lang: Lang,
    c: &Conversation,
    viewer: Option<Uuid>,
) -> (String, i64) {
    let list = chat::messages(&state.db, c.id, 0, 200)
        .await
        .unwrap_or_default();
    let last = list.last().map(|m| m.id).unwrap_or(0);
    (rows_html(lang, c, &list, viewer), last)
}

// ---------- Danh sách ----------

pub struct ItemView {
    pub id: String,
    pub kind: String,
    pub peer: String,
    pub title: String,
    pub preview: String,
    pub at: String,
    pub unread: i64,
    pub blocked: bool,
}

#[derive(Template)]
#[template(path = "messages.html")]
struct ListPage {
    i18n: Lang,
    messages: Vec<Msg>,
    kind: String,
    items: Vec<ItemView>,
}

#[derive(Deserialize, Default)]
pub struct ListQuery {
    pub kind: Option<String>,
}

async fn render_list(
    state: &AppState,
    lang: Lang,
    subject: Uuid,
    kind: Option<&str>,
    messages: Vec<Msg>,
    status: StatusCode,
) -> Response {
    let kind = kind.filter(|k| matches!(*k, "direct" | "project"));
    let items = chat::list(&state.db, subject, kind)
        .await
        .unwrap_or_default()
        .iter()
        .map(|s| {
            let role = s.conversation.role_of(subject).unwrap_or(Role::Customer);
            ItemView {
                id: s.conversation.id.to_string(),
                kind: s.conversation.kind.clone(),
                peer: s.conversation.peer_name(role).to_owned(),
                title: s.title(role),
                preview: s.preview().unwrap_or_default(),
                at: format_time(s.conversation.last_message_at),
                unread: s.unread,
                blocked: s.conversation.blocked_at.is_some(),
            }
        })
        .collect();
    render(
        ListPage {
            i18n: lang,
            messages,
            kind: kind.unwrap_or_default().to_owned(),
            items,
        },
        lang,
        status,
        None,
    )
}

/// GET /messages
pub async fn list(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    Query(q): Query<ListQuery>,
) -> Response {
    let subject = match current_subject(&state, lang, &headers, "/messages").await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    render_list(
        &state,
        lang,
        subject,
        q.kind.as_deref(),
        Vec::new(),
        StatusCode::OK,
    )
    .await
}

/// POST /messages/start: `developer` (id danh tính) hoặc `app_id`.
pub async fn start(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(get(&f, csrf::FIELD))) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let back = match get(&f, "app_id") {
        "" => "/projects/providers".to_owned(),
        app => format!("/store/{app}"),
    };
    let subject = match current_subject(&state, lang, &headers, &back).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let target = match (get(&f, "developer").trim(), get(&f, "app_id").trim()) {
        ("", "") => Err(ChatError::NotDeveloper),
        (d, "") => d
            .parse()
            .map(chat::Target::Developer)
            .map_err(|_| ChatError::NotDeveloper),
        (_, app) => Ok(chat::Target::App(app.to_owned())),
    };
    match async { chat::start_direct(&state, subject, target?).await }.await {
        Ok((c, _)) => see_other(&format!("/messages/{}", c.id)),
        Err(e) => {
            let status = e.status();
            render_list(
                &state,
                lang,
                subject,
                None,
                vec![Msg::error(e.text(lang))],
                status,
            )
            .await
        }
    }
}

// ---------- Hội thoại ----------

#[derive(Template)]
#[template(path = "conversation.html")]
struct ConversationPage {
    i18n: Lang,
    messages: Vec<Msg>,
    csrf: String,
    id: String,
    title: String,
    peer: String,
    kind: String,
    project_link: String,
    app_link: String,
    app_name: String,
    blocked: bool,
    /// Khóa i18n của thông báo chặn (khác nhau cho khách hàng và nhà phát triển).
    blocked_key: &'static str,
    can_send: bool,
    can_block: bool,
    thread_html: String,
    last_id: i64,
}

async fn render_conversation(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    id: Uuid,
    subject: Uuid,
    messages: Vec<Msg>,
    status: StatusCode,
) -> Response {
    let (c, role) = match chat::for_participant(&state.db, id, subject).await {
        Ok(x) => x,
        Err(e) => return (e.status(), e.text(lang)).into_response(),
    };
    // Mở hội thoại thì đánh dấu đã đọc.
    if let Err(e) = chat::mark_read(&state.db, &c, role, None).await {
        tracing::error!(error = %e, "không đánh dấu được đã đọc");
    }
    let summary = chat::summary(&state.db, id, subject).await.ok().flatten();
    let title = summary
        .as_ref()
        .map(|s| s.title(role))
        .unwrap_or_else(|| c.peer_name(role).to_owned());
    let (thread_html, last_id) = thread(state, lang, &c, Some(subject)).await;
    let blocked = c.blocked_at.is_some();
    let app_name = match &c.app_id {
        Some(a) => sqlx::query_scalar("SELECT name FROM catalog_apps WHERE id = $1")
            .bind(a)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| a.clone()),
        None => String::new(),
    };
    let (token, set) = csrf::issue(headers, state.public_url.scheme() == "https");
    render(
        ConversationPage {
            i18n: lang,
            messages,
            csrf: token,
            id: c.id.to_string(),
            title,
            peer: c.peer_name(role).to_owned(),
            kind: c.kind.clone(),
            project_link: c
                .project_id
                .map(|p| format!("/projects/{p}"))
                .unwrap_or_default(),
            app_link: c
                .app_id
                .as_ref()
                .map(|a| format!("/store/{a}"))
                .unwrap_or_default(),
            app_name,
            blocked,
            blocked_key: if role == Role::Developer {
                "chat.blocked_by_me"
            } else {
                "chat.blocked_by_peer"
            },
            can_send: !(blocked && role == Role::Customer),
            can_block: c.is_direct() && role == Role::Developer,
            thread_html,
            last_id,
        },
        lang,
        status,
        set,
    )
}

/// GET /messages/{id}
pub async fn show(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Response {
    let subject = match current_subject(&state, lang, &headers, &format!("/messages/{id}")).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    render_conversation(
        &state,
        lang,
        &headers,
        id,
        subject,
        Vec::new(),
        StatusCode::OK,
    )
    .await
}

/// Đọc biểu mẫu gửi tin (multipart): các trường chữ và tối đa một tệp `file`.
async fn read_multipart(
    multipart: &mut Multipart,
) -> Result<(std::collections::BTreeMap<String, String>, Option<Upload>), ChatError> {
    let mut fields = std::collections::BTreeMap::new();
    let mut upload = None;
    loop {
        let field = match multipart.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            // Quá giới hạn thân yêu cầu (tệp lớn hơn 20 MB) hoặc biểu mẫu hỏng.
            Err(_) => return Err(ChatError::AttachmentTooLarge),
        };
        let name = field.name().unwrap_or_default().to_owned();
        let file_name = field.file_name().map(str::to_owned);
        match file_name {
            Some(file_name) if name == "file" => {
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|_| ChatError::AttachmentTooLarge)?;
                if !file_name.is_empty() || !bytes.is_empty() {
                    upload = Some(Upload {
                        name: file_name,
                        bytes: bytes.to_vec(),
                    });
                }
            }
            _ => {
                let text = field.text().await.map_err(|_| ChatError::Empty)?;
                fields.insert(name, text);
            }
        }
    }
    Ok((fields, upload))
}

/// POST /messages/{id} (multipart): `body`, `file` (tùy chọn), `back=project` để về trang dự án.
pub async fn send(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let subject = match current_subject(&state, lang, &headers, &format!("/messages/{id}")).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let (fields, upload) = match read_multipart(&mut multipart).await {
        Ok(x) => x,
        Err(e) => {
            let status = e.status();
            return render_conversation(
                &state,
                lang,
                &headers,
                id,
                subject,
                vec![Msg::error(e.text(lang))],
                status,
            )
            .await;
        }
    };
    if !csrf::verify(&headers, fields.get(csrf::FIELD).map(String::as_str)) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let body = fields.get("body").map(String::as_str).unwrap_or_default();
    match chat::send(&state, id, subject, body, upload).await {
        Ok((_, att)) => {
            if let Some((att, bytes)) = att {
                let s = state.clone();
                tokio::spawn(async move { chat::scan_upload(&s, att, bytes).await });
            }
            let project = if fields.get("back").map(String::as_str) == Some("project") {
                chat::get(&state.db, id)
                    .await
                    .ok()
                    .and_then(|c| c.project_id)
            } else {
                None
            };
            match project {
                Some(p) => see_other(&format!("/projects/{p}#chat")),
                None => see_other(&format!("/messages/{id}#chat-form")),
            }
        }
        Err(e) => {
            let status = e.status();
            if matches!(e, ChatError::Forbidden | ChatError::NotFound) {
                return (status, e.text(lang)).into_response();
            }
            render_conversation(
                &state,
                lang,
                &headers,
                id,
                subject,
                vec![Msg::error(e.text(lang))],
                status,
            )
            .await
        }
    }
}

/// GET /messages/{id}/after/{last}: HTML các tin sau `last` (đánh dấu đã đọc, vì người xem đang
/// mở hội thoại).
pub async fn after(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path((id, last)): Path<(Uuid, i64)>,
    headers: HeaderMap,
) -> Response {
    let subject = match current_subject(&state, lang, &headers, &format!("/messages/{id}")).await {
        Ok(s) => s,
        Err(_) => return StatusCode::UNAUTHORIZED.into_response(),
    };
    let (c, role) = match chat::for_participant(&state.db, id, subject).await {
        Ok(x) => x,
        Err(e) => return (e.status(), e.text(lang)).into_response(),
    };
    let list = match chat::messages(&state.db, id, last.max(0), 200).await {
        Ok(l) => l,
        Err(e) => return (ChatError::Db(e).status(), lang.t("error.unavailable")).into_response(),
    };
    if let Some(m) = list.last() {
        if let Err(e) = chat::mark_read(&state.db, &c, role, Some(m.id)).await {
            tracing::error!(error = %e, "không đánh dấu được đã đọc");
        }
    }
    // `last = 0` nghĩa là "từ đầu", không phải "200 tin mới nhất".
    let list = if last <= 0 {
        list
    } else {
        list.into_iter().filter(|m| m.id > last).collect()
    };
    let mut res = axum::response::Html(rows_html(lang, &c, &list, Some(subject))).into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

/// POST /messages/{id}/{action}: `block`, `unblock` (nhà phát triển), `report` (`reason`).
pub async fn action(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path((id, action)): Path<(Uuid, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(get(&f, csrf::FIELD))) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let subject = match current_subject(&state, lang, &headers, &format!("/messages/{id}")).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let result = match action.as_str() {
        "block" => chat::set_blocked(&state, id, subject, true)
            .await
            .map(|_| "chat.ok.blocked"),
        "unblock" => chat::set_blocked(&state, id, subject, false)
            .await
            .map(|_| "chat.ok.unblocked"),
        "report" => chat::report(&state, id, subject, get(&f, "reason"))
            .await
            .map(|_| "chat.ok.reported"),
        _ => return (StatusCode::NOT_FOUND, lang.t("error.not_found")).into_response(),
    };
    let (messages, status) = match result {
        Ok(key) => (vec![Msg::success(lang.t(key))], StatusCode::OK),
        Err(e) => {
            let status = e.status();
            if matches!(e, ChatError::NotFound) {
                return (status, e.text(lang)).into_response();
            }
            (vec![Msg::error(e.text(lang))], status)
        }
    };
    render_conversation(&state, lang, &headers, id, subject, messages, status).await
}

/// GET /messages/{id}/files/{att}: tệp đính kèm, chỉ người tham gia, chỉ khi đã quét sạch.
pub async fn download(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path((id, att)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Response {
    let subject = match current_subject(&state, lang, &headers, &format!("/messages/{id}")).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let result = async {
        chat::for_participant(&state.db, id, subject).await?;
        let a = chat::attachment(&state.db, id, att).await?;
        chat::downloadable(&a)?;
        let bytes = crate::storage::Stored::new(crate::storage::files_store(&state), &a.path)
            .read()
            .await?
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
        Ok::<_, ChatError>((a, bytes))
    }
    .await;
    let (a, bytes) = match result {
        Ok(x) => x,
        Err(e) => return e.api(),
    };
    let mut res = Body::from(bytes).into_response();
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    let ascii: String = a
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = form_urlencoded::byte_serialize(a.name.as_bytes()).collect();
    if let Ok(v) = HeaderValue::from_str(&format!(
        "attachment; filename=\"{ascii}\"; filename*=UTF-8''{}",
        encoded.replace('+', "%20")
    )) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

// ---------- Thời gian thực ----------

#[derive(Deserialize, Default)]
pub struct EventsQuery {
    /// Hội thoại đang mở (để không gửi thông báo trong lúc xem).
    pub viewing: Option<Uuid>,
}

struct Listen {
    rx: tokio::sync::broadcast::Receiver<Uuid>,
    state: Arc<AppState>,
    subject: Uuid,
    member: HashMap<Uuid, bool>,
    _view: Option<chat::ViewGuard>,
}

/// GET /messages/events?viewing=<id>: sự kiện `message` mang `{"conversation": "<id>"}` cho các
/// hội thoại người xem tham gia; nhịp giữ kết nối mỗi 20 giây.
pub async fn events(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    Query(q): Query<EventsQuery>,
) -> Response {
    let subject = match current_subject(&state, lang, &headers, "/messages").await {
        Ok(s) => s,
        Err(_) => return StatusCode::UNAUTHORIZED.into_response(),
    };
    chat::start_listener(&state);
    let view = match q.viewing {
        Some(c) if chat::for_participant(&state.db, c, subject).await.is_ok() => {
            Some(chat::ViewGuard::new(state.clone(), c, subject))
        }
        _ => None,
    };
    let listen = Listen {
        rx: state.chat.events.subscribe(),
        state: state.clone(),
        subject,
        member: HashMap::new(),
        _view: view,
    };
    let ready = futures_util::stream::once(async {
        Ok::<_, Infallible>(Event::default().event("ready").data("{}"))
    });
    let updates = futures_util::stream::unfold(listen, |mut l| async move {
        loop {
            match l.rx.recv().await {
                Ok(id) => {
                    let member = match l.member.get(&id) {
                        Some(m) => *m,
                        None => {
                            let m = chat::for_participant(&l.state.db, id, l.subject)
                                .await
                                .is_ok();
                            l.member.insert(id, m);
                            m
                        }
                    };
                    if member {
                        let ev = Event::default()
                            .event("message")
                            .data(json!({ "conversation": id }).to_string());
                        return Some((Ok::<_, Infallible>(ev), l));
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
            }
        }
    });
    let mut res = Sse::new(futures_util::StreamExt::chain(ready, updates))
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(20)))
        .into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

/// GET /messages/chat.js
pub async fn script() -> Response {
    (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/javascript; charset=utf-8"),
            ),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=300"),
            ),
        ],
        include_str!("chat.js"),
    )
        .into_response()
}

// ---------- Bảng quản trị: báo cáo hội thoại ----------

pub struct ReportView {
    pub id: i64,
    pub conversation: String,
    pub reason: String,
    /// Người báo cáo (thay đổi admin-list-tools).
    pub reporter: String,
    pub at: String,
    pub handled: bool,
    pub handled_note: String,
}

#[derive(Template)]
#[template(path = "admin_chat.html")]
struct AdminChatPage {
    i18n: Lang,
    messages: Vec<Msg>,
    csrf: String,
    me: String,
    roles: String,
    nav: Vec<admin::NavItem>,
    dev_no_passkey: bool,
    reports: Vec<ReportView>,
    detail: Option<ReportView>,
    detail_title: String,
    thread_html: String,
    /// Thanh lọc, sắp xếp, tìm kiếm (thay đổi admin-list-tools).
    toolbar: Toolbar,
}

fn report_view(r: chat::Report) -> ReportView {
    ReportView {
        id: r.id,
        conversation: r.conversation_id.to_string(),
        reason: r.reason,
        reporter: r.reporter_name,
        at: format_time(r.at),
        handled: r.handled_at.is_some(),
        handled_note: match (r.handled_at, r.handled_by) {
            (Some(t), Some(by)) => format!("{by} · {}", format_time(t)),
            (Some(t), None) => format_time(t),
            _ => String::new(),
        },
    }
}

async fn support_gate(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
) -> Result<admin::Admin, Box<Response>> {
    admin::gate(
        state,
        lang,
        headers,
        "/admin/chat-reports",
        Some(AdminRole::Support),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn render_admin(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    a: &admin::Admin,
    detail: Option<i64>,
    messages: Vec<Msg>,
    status: StatusCode,
    query: &AdminListQuery,
) -> Response {
    let all = chat::reports(&state.db).await.unwrap_or_default();
    let total = all.len();
    let reports = listing::apply(all, query, &[], |r| Item {
        at: Some(r.at),
        sender: r.reporter_name.clone(),
        text: format!("#{} {}", r.id, r.reason),
        status: if r.handled_at.is_some() {
            "handled"
        } else {
            "open"
        }
        .to_owned(),
    });
    let toolbar = Toolbar::new(
        lang,
        "/admin/chat-reports",
        query,
        lang.t("list.ph.reports"),
        lang.t("list.status.all"),
        &[
            ("open", lang.t("chat.report_open").to_owned()),
            ("handled", lang.t("chat.report_handled").to_owned()),
        ],
        reports.len(),
        total,
    );
    let mut detail_title = String::new();
    let mut thread_html = String::new();
    let detail = match detail {
        Some(id) => match chat::report_by_id(&state.db, id).await.ok().flatten() {
            Some(r) => {
                if let Ok(c) = chat::get(&state.db, r.conversation_id).await {
                    detail_title = format!("{} ↔ {}", c.customer_name, c.developer_name);
                    // Chế độ chỉ đọc: không đánh dấu đã đọc, không có "Bạn".
                    thread_html = thread(state, lang, &c, None).await.0;
                }
                Some(report_view(r))
            }
            None => return (StatusCode::NOT_FOUND, lang.t("error.not_found")).into_response(),
        },
        None => None,
    };
    let (token, set) = csrf::issue(headers, state.public_url.scheme() == "https");
    render(
        AdminChatPage {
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
            nav: admin::nav(lang, a, "chat-reports"),
            dev_no_passkey: state.admin_passkey_optional,
            reports: reports.into_iter().map(report_view).collect(),
            detail,
            detail_title,
            thread_html,
            toolbar,
        },
        lang,
        status,
        set,
    )
}

/// GET /admin/chat-reports
pub async fn admin_reports(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let a = match support_gate(&state, lang, &headers).await {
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
        &AdminListQuery::parse(&params),
    )
    .await
}

/// GET /admin/chat-reports/{id}: báo cáo và hội thoại bị báo cáo (chỉ đọc).
pub async fn admin_report(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Response {
    let a = match support_gate(&state, lang, &headers).await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    render_admin(
        &state,
        lang,
        &headers,
        &a,
        Some(id),
        Vec::new(),
        StatusCode::OK,
        &AdminListQuery::default(),
    )
    .await
}

/// POST /admin/chat-reports/{id}/handled
pub async fn admin_handled(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<i64>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(get(&f, csrf::FIELD))) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let a = match support_gate(&state, lang, &headers).await {
        Ok(a) => a,
        Err(r) => return *r,
    };
    let (messages, status) = match chat::mark_handled(&state.db, id, &a.email).await {
        Ok(_) => {
            crate::audit::record(
                &state.db,
                crate::audit::Actor::Admin(a.email.clone()),
                "chat.report_handled",
                Some(&id.to_string()),
                None,
                json!({}),
            )
            .await;
            (vec![Msg::success(lang.t("admin.saved"))], StatusCode::OK)
        }
        Err(e) => (
            vec![Msg::error(ChatError::Db(e).text(lang))],
            StatusCode::SERVICE_UNAVAILABLE,
        ),
    };
    render_admin(
        &state,
        lang,
        &headers,
        &a,
        Some(id),
        messages,
        status,
        &AdminListQuery::default(),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Danh sách hội thoại: tab lọc, mỗi hội thoại một dòng có avatar và số tin chưa đọc;
    /// `#chat-list` luôn có mặt (chat.js dựa vào nó), kể cả khi trống.
    #[test]
    fn list_page_layout() {
        let item = |id: &str, kind: &str, peer: &str, unread| ItemView {
            id: id.into(),
            kind: kind.into(),
            peer: peer.into(),
            title: "VietCalendar".into(),
            preview: "Bản 1.2 đã sửa lỗi đồng bộ lịch, bạn thử giúp mình nhé.".into(),
            at: "16/12 09:26".into(),
            unread,
            blocked: false,
        };
        let page = ListPage {
            i18n: Lang::Vi,
            messages: vec![],
            kind: String::new(),
            items: vec![
                item("1", "direct", "Minh Anh", 2),
                item("2", "project", "acme", 0),
            ],
        }
        .render()
        .unwrap();
        if let Ok(dir) = std::env::var("FECO_PREVIEW_DIR") {
            std::fs::write(format!("{dir}/messages.html"), &page).unwrap();
        }
        assert!(page.contains(r#"href="/messages" aria-current="page""#));
        assert!(page.contains(r#"class="conversation is-unread""#));
        let empty = ListPage {
            i18n: Lang::Vi,
            messages: vec![],
            kind: "direct".into(),
            items: vec![],
        }
        .render()
        .unwrap();
        if let Ok(dir) = std::env::var("FECO_PREVIEW_DIR") {
            std::fs::write(format!("{dir}/messages_empty.html"), &empty).unwrap();
        }
        assert!(empty.contains(r#"id="chat-list""#) && empty.contains(r#"id="no-conversations""#));
    }

    /// Mọi khóa i18n dùng trong mã và mẫu trang của chat có đủ bốn thứ tiếng.
    #[test]
    fn every_chat_key_is_translated() {
        let sources = [
            include_str!("chat.rs"),
            include_str!("chat_web.rs"),
            include_str!("../templates/messages.html"),
            include_str!("../templates/conversation.html"),
            include_str!("../templates/chat_rows.html"),
            include_str!("../templates/admin_chat.html"),
            include_str!("../templates/project.html"),
            include_str!("../templates/admin_projects.html"),
            include_str!("../templates/projects.html"),
            include_str!("../templates/store_app.html"),
            include_str!("../templates/base.html"),
        ];
        let re = regex::Regex::new(
            r#"(?:\.t\(|=> |key: |label: )"((?:chat|nav|notify|admin\.nav)\.[a-z_.0-9]+)""#,
        )
        .unwrap();
        let mut n = 0;
        for src in sources {
            for cap in re.captures_iter(src) {
                for lang in Lang::ALL {
                    assert!(!lang.t(&cap[1]).is_empty(), "thiếu {} ({lang:?})", &cap[1]);
                }
                n += 1;
            }
        }
        assert!(n > 30, "chỉ thấy {n} khóa");
    }

    #[test]
    fn sizes() {
        assert_eq!(size_label(10), "10 B");
        assert_eq!(size_label(2048), "2 KB");
        assert_eq!(size_label(3 * 1024 * 1024), "3.0 MB");
    }

    #[tokio::test]
    async fn viewer_is_recorded_only_inside_a_request() {
        remember_viewer(Uuid::from_u128(1));
        let seen = VIEWER
            .scope(Cell::new(None), async {
                remember_viewer(Uuid::from_u128(7));
                VIEWER.with(Cell::get)
            })
            .await;
        assert_eq!(seen, Some(Uuid::from_u128(7)));
    }
}
