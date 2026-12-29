//! Store trên web và API danh mục (spec app-catalog).
//!
//! - `GET /store`, `GET /store/{id}`: danh mục, tìm kiếm, bộ lọc, trang chi tiết (scope dữ liệu
//!   kèm mục đích trước nút cài, license, chính sách quyền riêng tư, lịch sử thay đổi).
//! - `POST /store/{id}/reviews`, `/reviews/{rid}/reply`, `/report`: đánh giá (chỉ người đã cài),
//!   nhà phát triển trả lời, báo cáo vi phạm.
//! - `GET /v1/catalog`, `GET /v1/catalog/{id}`: cùng dữ liệu dạng JSON cho launcher và SDK.
//! - `POST /v1/catalog/installs`: launcher báo đã cài (điều kiện để đánh giá).

use std::sync::Arc;

use askama::Template;
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    api::api_error,
    apps::AppInfo,
    catalog::{self, Detail, Filters, Listing, Price, ReplyOutcome, Review, ReviewOutcome},
    connected::{current_subject, format_time},
    csrf,
    i18n::Lang,
    kratos::Whoami,
    mailer::MailError,
    views::Msg,
    AppState,
};

#[derive(Debug, Default, Deserialize)]
pub struct CatalogQuery {
    pub q: Option<String>,
    pub category: Option<String>,
    pub os: Option<String>,
    pub price: Option<String>,
    pub verified: Option<String>,
    /// Thông báo sau khi gửi biểu mẫu (khóa cố định, không phản chiếu nội dung người dùng).
    pub ok: Option<String>,
    /// Kết quả mua bằng V-Coin (`ok` hoặc mã lỗi), xem [`crate::wallet_web::buy`].
    pub buy: Option<String>,
}

impl CatalogQuery {
    pub fn filters(&self) -> Filters {
        let some = |v: &Option<String>| {
            v.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        Filters {
            q: some(&self.q),
            category: some(&self.category),
            os: some(&self.os),
            price: match self.price.as_deref() {
                Some("free") => Some(Price::Free),
                Some("paid") => Some(Price::Paid),
                _ => None,
            },
            verified_only: matches!(self.verified.as_deref(), Some("1" | "true" | "on")),
        }
    }
}

pub struct Card {
    pub id: String,
    /// Có logo riêng; không có thì hiện chữ cái đầu.
    pub has_icon: bool,
    pub monogram: String,
    pub tint: String,
    pub name: String,
    pub developer: String,
    pub verified: bool,
    pub first_party: bool,
    pub summary: String,
    pub price: String,
    /// App có giá (V-Coin): khi V-Coin ẩn thì hiện "Chưa mở bán" thay cho giá.
    pub paid: bool,
    pub rating: String,
    pub platforms: String,
    /// Tên hệ điều hành (không kèm kiến trúc, không trùng) để hiện thành nhãn trên thẻ.
    pub platform_tags: Vec<String>,
    /// Địa chỉ app web (rỗng với app desktop).
    pub web_url: String,
    /// Phần mềm sắp ra mắt: chưa cài, chưa mua được; thẻ dẫn tới trang giới thiệu.
    pub upcoming: bool,
    /// Đích của thẻ: `/store/{id}` hoặc `/upcoming/{id}`.
    pub href: String,
    /// Logo SVG đã thiết kế (chỉ phần mềm sắp ra mắt); rỗng thì dùng logo PNG hoặc chữ cái đầu.
    pub logo_svg: String,
    /// Ảnh chụp màn hình đầu tiên: nền slide ở trang chào và nền phần đầu thẻ app. Rỗng thì dùng
    /// nền chung có hoa văn trống đồng.
    pub shot: String,
}

/// Một dòng "Dữ liệu app yêu cầu" trên trang chi tiết: tên dữ liệu, nhãn bắt buộc hay không (bằng
/// chữ, không chỉ bằng màu) và mục đích app ghi trong manifest.
pub struct ScopeLine {
    pub name: String,
    pub purpose: String,
    pub required: bool,
    /// Biểu tượng trong sprite của `base.html` (`h-user`, `h-msg`...).
    pub icon: &'static str,
}

pub struct VersionLine {
    pub version: String,
    pub platform: String,
    pub date: String,
    pub size: String,
    pub changelog: String,
}

/// Hệ điều hành của người xem, đoán từ `Sec-CH-UA-Platform` (Chrome, Edge) hoặc `User-Agent`:
/// `windows`, `macos`, `other` (điện thoại, Linux…) hoặc `None` khi không rõ. Trình duyệt không
/// cho biết chip của máy Mac; trang chọn lại bằng script khi trình duyệt cho biết.
pub fn viewer_os(headers: &HeaderMap) -> Option<&'static str> {
    let get = |h: &str| headers.get(h).and_then(|v| v.to_str().ok());
    if let Some(p) = get("sec-ch-ua-platform") {
        match p.trim().trim_matches('"').to_ascii_lowercase().as_str() {
            "windows" => return Some("windows"),
            "macos" => return Some("macos"),
            "" | "unknown" => {}
            _ => return Some("other"),
        }
    }
    let ua = get(header::USER_AGENT.as_str())?;
    // iPhone, iPad cũng ghi "like Mac OS X"; Android ghi "Linux".
    if ["iPhone", "iPad", "iPod", "Android"]
        .iter()
        .any(|m| ua.contains(m))
    {
        Some("other")
    } else if ua.contains("Windows") {
        Some("windows")
    } else if ua.contains("Macintosh") || ua.contains("Mac OS X") {
        Some("macos")
    } else if ua.contains("Linux") || ua.contains("CrOS") || ua.contains("X11") {
        Some("other")
    } else {
        None
    }
}

pub struct ReviewLine {
    pub id: String,
    pub stars: String,
    pub author: String,
    pub date: String,
    pub body: String,
    pub reply: Option<String>,
}

#[derive(Template)]
#[template(path = "store_list.html")]
struct ListPage {
    i18n: Lang,
    cards: Vec<Card>,
    q: String,
    category: String,
    categories: Vec<String>,
    os: String,
    price: String,
    verified: bool,
}

#[derive(Template)]
#[template(path = "store_app.html")]
struct AppPage {
    i18n: Lang,
    card: Card,
    description: String,
    license: String,
    policy_uri: String,
    /// Khu ảnh dùng chung với trang sắp ra mắt (thay đổi store-detail-like-upcoming).
    gallery: crate::upcoming::Gallery,
    /// Mô tả theo quy ước tính năng: đoạn giới thiệu và nhóm tính năng; `groups` rỗng thì hiện
    /// `description` như đoạn văn.
    intro: Vec<String>,
    groups: Vec<crate::upcoming::Group>,
    scopes: Vec<ScopeLine>,
    latest: String,
    updated: String,
    size: String,
    versions: Vec<VersionLine>,
    reviews: Vec<ReviewLine>,
    messages: Vec<Msg>,
    signed_in: bool,
    is_owner: bool,
    /// Giá V-Coin, số tiền quy đổi, đã mua chưa (thay đổi fcoin-wallet-and-marketplace).
    price_coin: u64,
    price_note: String,
    /// Có cổng thanh toán để mua bằng ₫ (vnd-prices-and-device-licenses).
    pay_ready: bool,
    owned: bool,
    csrf: String,
    reasons: Vec<(String, String)>,
    /// Nút "Nhắn nhà phát triển": app có chủ tài khoản nhà phát triển, người xem không phải chủ
    /// (thay đổi chat-and-source-scan).
    can_message: bool,
    /// Số V-Coin còn thiếu để mua (đã định dạng), trống khi đủ (fcoin-payments-hardening).
    shortfall: String,
}

fn html(t: impl Template, lang: Lang, status: StatusCode) -> Response {
    match t.render() {
        Ok(h) => (status, Html(h)).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "lỗi dựng trang");
            (StatusCode::INTERNAL_SERVER_ERROR, lang.t("error.render")).into_response()
        }
    }
}

fn unavailable(lang: Lang, e: impl std::fmt::Display) -> Response {
    tracing::error!(error = %e, "lỗi khi đọc danh mục");
    (StatusCode::SERVICE_UNAVAILABLE, lang.t("error.unavailable")).into_response()
}

fn api_unavailable(e: impl std::fmt::Display) -> Response {
    tracing::error!(error = %e, "lỗi khi đọc danh mục");
    api_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "temporarily_unavailable",
        "The service is temporarily unavailable.",
        "Dịch vụ đang tạm gián đoạn.",
    )
}

fn see_other(to: &str) -> Response {
    let mut res = StatusCode::SEE_OTHER.into_response();
    if let Ok(v) = HeaderValue::from_str(to) {
        res.headers_mut().insert(header::LOCATION, v);
    }
    res
}

pub fn platform_label(p: &str) -> String {
    let (os, arch) = p.split_once('-').unwrap_or((p, ""));
    let os = match os {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        "web" => "Web",
        other => other,
    };
    if arch.is_empty() {
        os.to_owned()
    } else {
        format!("{os} ({arch})")
    }
}

fn size_label(bytes: i64) -> String {
    format!("{:.1} MB", bytes.max(0) as f64 / 1_048_576.0)
}

/// Giá bằng ₫ (vnd-prices-and-device-licenses, design D1).
fn price_label(lang: Lang, price_vnd: u64) -> String {
    if price_vnd == 0 {
        lang.t("store.price_free").to_owned()
    } else {
        crate::orders::vnd(price_vnd as i64)
    }
}

/// Số app nổi bật hiện ở trang chủ.
const FEATURED: usize = 8;

/// App nổi bật cho trang chủ: những app đầu danh mục (cùng thứ tự với `/store`), rồi tới các
/// phần mềm sắp ra mắt (có nhãn "Sắp ra mắt"). App bị ẩn ([`AppState::app_hidden`]: BinhAI
/// Office, Mentor, Local AI và các mô hình của nó khi tắt) không có ở đây, như ở `/store`. Danh
/// mục lỗi thì trang chủ vẫn hiện, chỉ không có phần này.
pub async fn featured(state: &AppState, lang: Lang) -> Vec<Card> {
    let mut cards: Vec<Card> =
        match catalog::search_cached(&state.db, &state.catalog, &Filters::default()).await {
            Ok(apps) => featured_apps(&apps, |id| state.app_hidden(id))
                .into_iter()
                .map(|a| card(lang, a))
                .collect(),
            Err(e) => {
                tracing::error!(error = %e, "không đọc được danh mục cho trang chủ");
                Vec::new()
            }
        };
    cards.extend(
        crate::upcoming::visible(state)
            .await
            .iter()
            .map(|p| upcoming_card(lang, p)),
    );
    cards
}

/// [`FEATURED`] app đầu tiên của `apps` không bị ẩn: app ẩn không chiếm chỗ trong phần nổi bật.
fn featured_apps(
    apps: &[catalog::Listing],
    hidden: impl Fn(&str) -> bool,
) -> Vec<&catalog::Listing> {
    apps.iter()
        .filter(|a| !hidden(&a.id))
        .take(FEATURED)
        .collect()
}

/// Màu nền logo quá sáng (VietSlide nền trắng) làm ảnh bìa và số thứ tự trên thẻ chìm vào nền:
/// dùng màu xám trung tính thay thế.
fn card_tint(hex: &str) -> String {
    let c =
        |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f32;
    let luma = 0.2126 * c(1) + 0.7152 * c(3) + 0.0722 * c(5);
    if luma > 220.0 {
        "#64748B".into()
    } else {
        hex.to_owned()
    }
}

/// Thẻ của một phần mềm sắp ra mắt: không giá, không nền tảng, không điểm đánh giá.
pub fn upcoming_card(lang: Lang, p: &crate::upcoming::Product) -> Card {
    Card {
        id: p.slug.clone(),
        has_icon: false,
        monogram: String::new(),
        tint: card_tint(&p.tint),
        name: p.name.clone(),
        developer: p.developer.clone(),
        verified: false,
        first_party: false,
        summary: p.tagline.clone(),
        price: lang.t("upcoming.badge").to_owned(),
        paid: false,
        rating: String::new(),
        platforms: String::new(),
        platform_tags: Vec::new(),
        web_url: String::new(),
        upcoming: true,
        href: format!("/upcoming/{}", p.slug),
        logo_svg: p.logo(),
        shot: p
            .shots
            .iter()
            .find(|s| s.position == 0)
            .map(|s| s.src.clone())
            .unwrap_or_default(),
    }
}

fn card(lang: Lang, l: &Listing) -> Card {
    Card {
        has_icon: l.has_icon,
        monogram: l
            .name
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase(),
        // Màu đã thiết kế (phần mềm từng sắp ra mắt), không thì màu suy từ mã app.
        tint: match &l.tint {
            Some(t) if crate::upcoming::valid_tint(t) => t.clone(),
            _ => format!(
                "hsl({} 55% 42%)",
                l.id.bytes()
                    .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32))
                    % 360
            ),
        },
        id: l.id.clone(),
        name: l.name.clone(),
        developer: l.developer.clone(),
        verified: l.developer_verified,
        first_party: l.first_party,
        summary: l.summary.clone(),
        price: price_label(lang, l.price_vnd),
        paid: l.price_vnd > 0,
        rating: match l.rating_avg {
            Some(avg) => format!("★ {avg:.1} ({})", l.rating_count),
            None => lang.t("store.no_ratings").to_owned(),
        },
        platforms: l
            .platforms
            .iter()
            .map(|p| platform_label(p))
            .collect::<Vec<_>>()
            .join(", "),
        platform_tags: l.platforms.iter().fold(Vec::new(), |mut tags, p| {
            let os = platform_label(p.split('-').next().unwrap_or(p));
            if !tags.contains(&os) {
                tags.push(os);
            }
            tags
        }),
        web_url: l.web_url.clone().unwrap_or_default(),
        upcoming: false,
        href: format!("/store/{}", l.id),
        // Logo đã thiết kế (phần mềm của VietSoft) đứng trước logo PNG (store-detail-like-upcoming).
        logo_svg: crate::upcoming::logo_svg(&l.id)
            .unwrap_or_default()
            .to_owned(),
        // Chỉ ảnh của chính máy chủ hay địa chỉ HTTPS.
        shot: l
            .cover
            .clone()
            .filter(|s| s.starts_with('/') || s.starts_with("https://"))
            .unwrap_or_default(),
    }
}

fn scope_lines(lang: Lang, app: &AppInfo) -> Vec<ScopeLine> {
    app.scopes
        .iter()
        .map(|d| {
            let (desc, purpose) = match lang {
                Lang::Vi => (d.scope.description_vi(), d.purpose_vi.as_str()),
                Lang::En | Lang::Ja | Lang::Fr => (d.scope.description_en(), d.purpose_en.as_str()),
            };
            let icon = match d.scope {
                feco_core::Scope::Profile => "h-user",
                feco_core::Scope::Email => "h-msg",
                feco_core::Scope::Locale => "h-globe",
                feco_core::Scope::Phone => "h-device",
                feco_core::Scope::Billing => "h-wallet",
                feco_core::Scope::Purchases => "h-badge",
                feco_core::Scope::Ai => "h-pulse",
            };
            ScopeLine {
                name: desc.to_owned(),
                purpose: purpose.to_owned(),
                required: d.required,
                icon,
            }
        })
        .collect()
}

fn review_lines(reviews: &[Review]) -> Vec<ReviewLine> {
    reviews
        .iter()
        .map(|r| ReviewLine {
            id: r.id.to_string(),
            stars: format!(
                "{}{}",
                "★".repeat(r.rating.clamp(0, 5) as usize),
                "☆".repeat(5 - r.rating.clamp(0, 5) as usize)
            ),
            author: r.author_name.clone(),
            date: format_time(r.created_at),
            body: r.body.clone(),
            reply: r.reply_body.clone(),
        })
        .collect()
}

/// Người đang xem (không chuyển hướng nếu chưa đăng nhập).
async fn viewer(state: &AppState, headers: &HeaderMap) -> Option<(Uuid, Value)> {
    let cookie = headers.get(header::COOKIE).and_then(|v| v.to_str().ok());
    match state.kratos.whoami(cookie).await {
        Ok(Whoami::Session(s)) => {
            let id = s["identity"]["id"].as_str()?.parse().ok()?;
            Some((id, s["identity"].clone()))
        }
        _ => None,
    }
}

/// GET /store
pub async fn list(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(q): Query<CatalogQuery>,
) -> Response {
    let filters = q.filters();
    let (apps, categories) = match tokio::try_join!(
        catalog::search_cached(&state.db, &state.catalog, &filters),
        catalog::categories(&state.db)
    ) {
        Ok(r) => r,
        Err(e) => return unavailable(lang, e),
    };
    // Phần mềm sắp ra mắt đứng sau app đã phát hành, cùng bộ lọc (spec app-catalog).
    let soon = crate::upcoming::matching(crate::upcoming::list_or_empty(&state.db).await, &filters);
    html(
        ListPage {
            i18n: lang,
            cards: apps
                .iter()
                .filter(|a| !state.app_hidden(&a.id))
                .map(|a| card(lang, a))
                .chain(
                    soon.iter()
                        .filter(|p| !state.app_hidden(&p.slug))
                        .map(|p| upcoming_card(lang, p)),
                )
                .collect(),
            q: q.q.clone().unwrap_or_default(),
            category: q.category.clone().unwrap_or_default(),
            categories,
            os: q.os.clone().unwrap_or_default(),
            price: q.price.clone().unwrap_or_default(),
            verified: filters.verified_only,
        },
        lang,
        StatusCode::OK,
    )
}

async fn app_page(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    id: &str,
    messages: Vec<Msg>,
    status: StatusCode,
) -> Response {
    let detail = match catalog::detail(&state.db, id).await {
        Ok(Some(d)) => d,
        Ok(None) => {
            return (StatusCode::NOT_FOUND, lang.t("store.not_found")).into_response();
        }
        Err(e) => return unavailable(lang, e),
    };
    let client = match state.hydra.get_client(&detail.listing.client_id).await {
        Ok(c) => c.unwrap_or(Value::Null),
        Err(e) => return unavailable(lang, e),
    };
    let reviews = match catalog::reviews(&state.db, id).await {
        Ok(r) => r,
        Err(e) => return unavailable(lang, e),
    };
    let viewer = viewer(state, headers).await;
    let app = AppInfo::from_client(&client);
    let (token, set_cookie) = csrf::issue(headers, state.public_url.scheme() == "https");
    let mut page = page_from(
        lang,
        &detail,
        &app,
        &reviews,
        viewer.as_ref().map(|v| v.0),
        token,
        messages,
    );
    match crate::upcoming::gallery_for(&state.db, id, &detail.listing.name, &detail.screenshots)
        .await
    {
        Ok(g) => page.gallery = g,
        Err(e) => tracing::warn!(error = %e, "không đọc được kích thước, chú thích ảnh"),
    }
    page.pay_ready = crate::gateways::any(state);
    if page.card.paid {
        // Giá bằng ₫ (card.price); giá V-Coin chỉ hiện khi V-Coin bật.
        if page.price_coin > 0 {
            page.price_note = crate::wallet::coin(page.price_coin as i64, lang);
        }
        if let Some((subject, _)) = &viewer {
            page.owned = crate::apps_buy::owns(state, *subject, id)
                .await
                .unwrap_or(false);
            if !page.owned && !page.is_owner && page.price_coin > 0 {
                if let Ok(s) = crate::wallet::summary(&state.db, *subject).await {
                    let short = page.price_coin as i64 - s.balance;
                    if short > 0 {
                        page.shortfall = crate::wallet::coin(short, lang);
                    }
                }
            }
        }
    }
    page.can_message = match crate::chat::app_owner(&state.db, id).await {
        Ok(Some(owner)) => viewer.as_ref().is_none_or(|v| v.0 != owner),
        _ => false,
    };
    let mut res = html(page, lang, status);
    if let Some(c) = set_cookie {
        res.headers_mut().append(header::SET_COOKIE, c);
    }
    res
}

fn page_from(
    lang: Lang,
    d: &Detail,
    app: &AppInfo,
    reviews: &[Review],
    viewer: Option<Uuid>,
    csrf: String,
    messages: Vec<Msg>,
) -> AppPage {
    let latest = d.versions.first();
    let (intro, groups) = crate::upcoming::parse_description(&d.description);
    AppPage {
        i18n: lang,
        card: card(lang, &d.listing),
        description: d.description.clone(),
        license: d.license.clone(),
        policy_uri: app.policy_uri.clone(),
        // Chưa có kích thước, chú thích: `app_page` đọc thêm từ bảng ảnh.
        gallery: crate::upcoming::Gallery {
            name: d.listing.name.clone(),
            shots: d
                .screenshots
                .iter()
                .enumerate()
                .map(|(i, src)| crate::upcoming::Shot {
                    position: i as i16,
                    src: src.clone(),
                    width: 1600,
                    height: 1000,
                    alt: String::new(),
                })
                .collect(),
        },
        intro: if groups.is_empty() { Vec::new() } else { intro },
        groups,
        scopes: scope_lines(lang, app),
        latest: d.listing.latest_version.clone(),
        updated: format_time(d.listing.updated_at),
        size: latest.map(|v| size_label(v.size_bytes)).unwrap_or_default(),
        versions: d
            .versions
            .iter()
            .map(|v| VersionLine {
                version: v.version.clone(),
                platform: platform_label(&v.platform),
                date: format_time(v.released_at),
                size: size_label(v.size_bytes),
                changelog: v.changelog.clone(),
            })
            .collect(),
        reviews: review_lines(reviews),
        messages,
        signed_in: viewer.is_some(),
        is_owner: viewer.is_some() && viewer == d.owner_subject,
        price_coin: d.listing.price_coin,
        price_note: String::new(),
        pay_ready: false,
        owned: false,
        csrf,
        reasons: catalog::REPORT_REASONS
            .iter()
            .map(|r| ((*r).to_owned(), lang.t(&format!("reason.{r}")).to_owned()))
            .collect(),
        can_message: false,
        shortfall: String::new(),
    }
}

/// GET /store/{id}
pub async fn show(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<String>,
    Query(q): Query<CatalogQuery>,
    headers: HeaderMap,
) -> Response {
    let messages = match q.ok.as_deref() {
        Some("review") => vec![Msg::success(lang.t("store.ok_review"))],
        Some("reply") => vec![Msg::success(lang.t("store.ok_reply"))],
        Some("report") => vec![Msg::success(lang.t("store.ok_report"))],
        _ => vec![],
    };
    let messages = match q.buy.as_deref() {
        None => messages,
        Some("ok") => vec![Msg::success(lang.t("wallet.buy.ok"))],
        Some(code) => vec![Msg::error(lang.t(match code {
            "insufficient_funds" => "wallet.buy.insufficient_funds",
            "already_owned" => "wallet.buy.already_owned",
            "price_changed" => "wallet.buy.price_changed",
            "wallet_frozen" => "wallet.buy.wallet_frozen",
            "payments_unavailable" => "pay.unavailable",
            _ => "wallet.buy.failed",
        }))],
    };
    app_page(&state, lang, &headers, &id, messages, StatusCode::OK).await
}

fn form(body: &Bytes) -> Vec<(String, String)> {
    form_urlencoded::parse(body).into_owned().collect()
}

fn field<'a>(form: &'a [(String, String)], k: &str) -> Option<&'a str> {
    form.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

fn display_name(identity: &Value) -> String {
    let t = &identity["traits"];
    t["name"]
        .as_str()
        .filter(|n| !n.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| {
            t["email"]
                .as_str()
                .and_then(|e| e.split('@').next())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "V-Eco".into())
}

/// POST /store/{id}/reviews
pub async fn submit_review(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, field(&f, csrf::FIELD)) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let back = format!("/store/{id}");
    let subject = match current_subject(&state, lang, &headers, &back).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let name = match state.kratos.get_identity(&subject.to_string()).await {
        Ok(Some(identity)) => display_name(&identity),
        Ok(None) => "V-Eco".into(),
        Err(e) => return unavailable(lang, e),
    };
    let rating = field(&f, "rating")
        .and_then(|r| r.parse().ok())
        .unwrap_or(0);
    let text = field(&f, "body").unwrap_or_default();
    match catalog::upsert_review(&state.db, &state.catalog, &id, subject, &name, rating, text).await
    {
        Ok(ReviewOutcome::Saved(_)) => see_other(&format!("/store/{id}?ok=review#reviews")),
        Ok(ReviewOutcome::NotInstalled) => {
            let msg = vec![Msg::error(lang.t("store.need_install"))];
            app_page(&state, lang, &headers, &id, msg, StatusCode::FORBIDDEN).await
        }
        Ok(ReviewOutcome::Invalid) => {
            let msg = vec![Msg::error(lang.t("store.invalid"))];
            app_page(&state, lang, &headers, &id, msg, StatusCode::BAD_REQUEST).await
        }
        Err(e) => unavailable(lang, e),
    }
}

/// POST /store/{id}/reviews/{rid}/reply
pub async fn submit_reply(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path((id, rid)): Path<(String, Uuid)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, field(&f, csrf::FIELD)) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let subject = match current_subject(&state, lang, &headers, &format!("/store/{id}")).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let text = field(&f, "body").unwrap_or_default();
    if text.trim().is_empty() || text.chars().count() > 4000 {
        let msg = vec![Msg::error(lang.t("store.invalid"))];
        return app_page(&state, lang, &headers, &id, msg, StatusCode::BAD_REQUEST).await;
    }
    match catalog::reply(&state.db, &id, rid, subject, text).await {
        Ok(ReplyOutcome::Saved) => see_other(&format!("/store/{id}?ok=reply#review-{rid}")),
        Ok(ReplyOutcome::NotOwner) => {
            let msg = vec![Msg::error(lang.t("store.not_owner"))];
            app_page(&state, lang, &headers, &id, msg, StatusCode::FORBIDDEN).await
        }
        Ok(ReplyOutcome::NotFound) => {
            (StatusCode::NOT_FOUND, lang.t("store.not_found")).into_response()
        }
        Err(e) => unavailable(lang, e),
    }
}

/// POST /store/{id}/report
pub async fn submit_report(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, field(&f, csrf::FIELD)) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let subject = match current_subject(&state, lang, &headers, &format!("/store/{id}")).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let review = field(&f, "review_id").and_then(|r| r.parse::<Uuid>().ok());
    let reason = field(&f, "reason").unwrap_or_default();
    let details = field(&f, "details").unwrap_or_default();
    match catalog::report(&state.db, subject, &id, review, reason, details).await {
        Ok(Some(_)) => see_other(&format!("/store/{id}?ok=report")),
        Ok(None) => {
            let msg = vec![Msg::error(lang.t("store.invalid"))];
            app_page(&state, lang, &headers, &id, msg, StatusCode::BAD_REQUEST).await
        }
        Err(e) => unavailable(lang, e),
    }
}

/// Quản trị viên xử lý một báo cáo và gửi email kết quả cho người báo cáo. Giao diện quản trị
/// ở nhóm 14; tạm gọi qua công cụ `veco-catalog`.
pub async fn resolve_and_notify(
    state: &AppState,
    report: Uuid,
    upheld: bool,
    resolution: &str,
) -> Result<bool, String> {
    let Some(r) = catalog::resolve_report(&state.db, &state.catalog, report, upheld, resolution)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(false);
    };
    let email = state
        .kratos
        .get_identity(&r.reporter.to_string())
        .await
        .map_err(|e| e.to_string())?
        .and_then(|i| i["traits"]["email"].as_str().map(str::to_owned));
    if let Some(email) = email {
        let (vi, en) = if upheld {
            ("đã được xác nhận và xử lý", "was upheld and acted on")
        } else {
            (
                "đã được xem xét nhưng không vi phạm chính sách",
                "was reviewed and found not to break our policies",
            )
        };
        let target = if r.review_id.is_some() {
            "nhận xét / review"
        } else {
            "app"
        };
        let body = format!(
            "Báo cáo của bạn về {target} \"{app}\" {vi}.\nGhi chú: {resolution}\n\n\
             Your report about the {target} \"{app}\" {en}.\nNote: {resolution}\n",
            app = r.app_id
        );
        state
            .mailer
            .send(
                &email,
                "Kết quả xử lý báo cáo / Your report was reviewed",
                &body,
            )
            .await
            .map_err(|e: MailError| e.to_string())?;
    }
    Ok(true)
}

/// GET /v1/catalog
pub async fn api_list(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CatalogQuery>,
) -> Response {
    match catalog::search_cached(&state.db, &state.catalog, &q.filters()).await {
        Ok(mut apps) => {
            // Thay đổi hide-local-ai-and-binhai: client ẩn theo `local_ai` và `hidden_apps`.
            apps.retain(|a| !state.app_hidden(&a.id));
            Json(json!({
                "apps": apps,
                "fcoin": state.fcoin_enabled,
                "local_ai": state.local_ai_enabled,
                "hidden_apps": state.hidden_patterns(),
            }))
            .into_response()
        }
        Err(e) => api_unavailable(e),
    }
}

pub struct DeviceRow {
    pub device: String,
    pub name: String,
    pub apps: i64,
    pub seen: String,
}

pub struct LibraryRow {
    pub id: String,
    pub name: String,
    pub has_icon: bool,
    pub monogram: String,
    pub installed: String,
    pub latest: String,
    pub purchased: bool,
    pub update: bool,
    pub web_url: String,
}

#[derive(Template)]
#[template(path = "library.html")]
struct LibraryPage {
    i18n: Lang,
    rows: Vec<LibraryRow>,
    updates: usize,
    /// Máy đã cài app (vnd-prices-and-device-licenses, design D5).
    devices: Vec<DeviceRow>,
    csrf: String,
    messages: Vec<Msg>,
}

/// GET /library: "Ứng dụng của tôi" trên web, cùng nội dung với Thư viện của VietLauncher (app đã
/// cài, app đã mua, bản mới).
pub async fn library(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(q): Query<LibraryQuery>,
    headers: HeaderMap,
) -> Response {
    let subject = match current_subject(&state, lang, &headers, "/library").await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let items = match catalog::library(&state.db, subject).await {
        Ok(i) => i,
        Err(e) => return unavailable(lang, e),
    };
    let rows: Vec<LibraryRow> = items
        .iter()
        .filter(|i| !state.app_hidden(&i.id))
        .map(|i| LibraryRow {
            update: i.update_available(),
            id: i.id.clone(),
            monogram: i
                .name
                .split_whitespace()
                .filter_map(|w| w.chars().next())
                .take(2)
                .collect::<String>()
                .to_uppercase(),
            name: i.name.clone(),
            has_icon: i.has_icon,
            installed: match (&i.installed_version, i.installed) {
                (Some(v), _) => v.clone(),
                (None, true) => "?".into(),
                (None, false) => String::new(),
            },
            latest: i.latest.clone().unwrap_or_default(),
            purchased: i.purchased,
            web_url: i.web_url.clone().unwrap_or_default(),
        })
        .collect();
    let devices = match crate::licenses::devices(&state.db, subject).await {
        Ok(d) => d,
        Err(e) => return unavailable(lang, e),
    };
    let unnamed = lang.t("lib.devices_unnamed");
    let devices = devices
        .into_iter()
        .map(|d| DeviceRow {
            name: if d.name.is_empty() {
                format!("{unnamed} {}", &d.device[..8])
            } else {
                d.name
            },
            device: d.device,
            apps: d.apps,
            seen: format_time(d.last_seen),
        })
        .collect();
    let (token, set_cookie) = csrf::issue(&headers, state.public_url.scheme() == "https");
    let messages = match q.revoked.as_deref() {
        Some(_) => vec![Msg::success(lang.t("lib.devices_revoked"))],
        None => vec![],
    };
    let mut res = html(
        LibraryPage {
            i18n: lang,
            updates: rows.iter().filter(|r| r.update).count(),
            rows,
            devices,
            csrf: token,
            messages,
        },
        lang,
        StatusCode::OK,
    );
    if let Some(c) = set_cookie {
        res.headers_mut().append(header::SET_COOKIE, c);
    }
    res
}

#[derive(Debug, Deserialize)]
pub struct LibraryQuery {
    pub revoked: Option<String>,
}

/// POST /library/devices/{device}/revoke: gỡ một máy, giấy phép cài của máy đó hết hiệu lực.
pub async fn revoke_device(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(device): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, field(&f, csrf::FIELD)) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let subject = match current_subject(&state, lang, &headers, "/library").await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    if !crate::licenses::valid_device(&device) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match crate::licenses::revoke_device(&state, subject, &device).await {
        Ok(_) => (
            StatusCode::SEE_OTHER,
            [(header::LOCATION, "/library?revoked=1")],
        )
            .into_response(),
        Err(e) => unavailable(lang, e),
    }
}

/// POST /store/{id}/pay: tạo đơn mua app trả bằng ₫ rồi sang trang chọn cổng thanh toán.
pub async fn pay_app(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, field(&f, csrf::FIELD)) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let back = format!("/store/{id}");
    let subject = match current_subject(&state, lang, &headers, &back).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    let email = crate::wallet_web::identity_email(&state, subject).await;
    let to = match crate::apps_buy::create(&state, subject, &email, &id).await {
        Ok(s) => format!("/payments/{}/pay", s.request),
        Err(crate::orders::OrderError::Problem { code, .. }) => format!("{back}?buy={code}"),
        Err(crate::orders::OrderError::Db(e)) => return unavailable(lang, e),
    };
    (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response()
}

/// GET /v1/library: "Ứng dụng của tôi" dạng JSON cho VietLauncher desktop và di động (thay đổi
/// mobile-launcher).
pub async fn api_library(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let subject = match crate::launch::launcher_subject(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    match catalog::library(&state.db, subject).await {
        Ok(items) => {
            let apps: Vec<serde_json::Value> = items
                .iter()
                .filter(|i| !state.app_hidden(&i.id))
                .map(|i| {
                    json!({
                        "id": i.id,
                        "name": i.name,
                        "has_icon": i.has_icon,
                        "installed": i.installed,
                        "installed_version": i.installed_version,
                        "purchased": i.purchased,
                        "latest": i.latest,
                        "web_url": i.web_url,
                        "update_available": i.update_available(),
                    })
                })
                .collect();
            Json(json!({ "apps": apps })).into_response()
        }
        Err(e) => api_unavailable(e),
    }
}

/// GET /store/{id}/icon.png: logo của app (PNG đã kiểm khi lưu).
pub async fn icon(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match catalog::icon(&state.db, &id).await {
        Ok(Some(bytes)) => (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "public, max-age=3600"),
            ],
            bytes,
        )
            .into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => api_unavailable(e),
    }
}

/// GET /v1/catalog/{id}
pub async fn api_detail(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let detail = match catalog::detail(&state.db, &id).await {
        Ok(Some(d)) => d,
        Ok(None) => {
            return api_error(
                StatusCode::NOT_FOUND,
                "not_found",
                "No app with this id is listed.",
                "Không có app này trong danh mục.",
            )
        }
        Err(e) => return api_unavailable(e),
    };
    let client = match state.hydra.get_client(&detail.listing.client_id).await {
        Ok(c) => c.unwrap_or(Value::Null),
        Err(e) => return api_unavailable(e),
    };
    let reviews = match catalog::reviews(&state.db, &id).await {
        Ok(r) => r,
        Err(e) => return api_unavailable(e),
    };
    let app = AppInfo::from_client(&client);
    let scopes: Vec<Value> = app
        .scopes
        .iter()
        .map(|d| {
            json!({
                "scope": d.scope.as_str(),
                "description_vi": d.scope.description_vi(),
                "description_en": d.scope.description_en(),
                "required": d.required,
                "purpose_vi": d.purpose_vi,
                "purpose_en": d.purpose_en,
            })
        })
        .collect();
    let mut body = serde_json::to_value(&detail).unwrap_or(Value::Null);
    body["scopes"] = Value::Array(scopes);
    body["policy_uri"] = json!(app.policy_uri);
    body["reviews"] = serde_json::to_value(&reviews).unwrap_or(Value::Null);
    Json(body).into_response()
}

#[derive(Debug, Deserialize)]
pub struct InstallRequest {
    pub app_id: String,
    /// Phiên bản vừa cài (để nhà phát triển thấy phân bố phiên bản, dạng tổng hợp).
    #[serde(default)]
    pub version: Option<String>,
}

/// GET /v1/catalog/private (access token của VietLauncher): app riêng tư của người dùng, ví dụ
/// bản build bàn giao của đơn xây app (spec custom-build-orders, "Bàn giao mốc và nghiệm thu").
pub async fn api_private(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let subject = match crate::launch::launcher_subject(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    match catalog::private_for(&state.db, subject).await {
        Ok(mut apps) => {
            apps.retain(|a| !state.app_hidden(&a.id));
            Json(json!({ "apps": apps })).into_response()
        }
        Err(e) => api_unavailable(e),
    }
}

/// POST /v1/catalog/installs (chỉ token của VietLauncher): đã cài, cập nhật hay quay lại một bản.
pub async fn api_install(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<InstallRequest>,
) -> Response {
    let subject = match crate::launch::launcher_subject(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    match catalog::record_install(&state.db, subject, &req.app_id, req.version.as_deref()).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            "No app with this id is listed.",
            "Không có app này trong danh mục.",
        ),
        Err(e) => api_unavailable(e),
    }
}

/// DELETE /v1/catalog/installs/{app} (chỉ token của VietLauncher): người dùng đã gỡ app (thay đổi
/// app-update-notices design U3). Không có bản ghi nào cũng trả 204.
pub async fn api_uninstall(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(app): Path<String>,
) -> Response {
    let subject = match crate::launch::launcher_subject(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return *r,
    };
    match catalog::remove_install(&state.db, subject, &app).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => api_unavailable(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Thay đổi hide-local-ai-and-binhai, "Tạm ẩn app khỏi Cửa hàng": "Ứng dụng nổi bật" trên
    /// trang chủ bỏ BinhAI Office, Mentor, Local AI và các mô hình Local AI (mẫu ẩn mặc định khi
    /// tắt Local AI), và app ẩn không chiếm chỗ của app khác.
    #[test]
    fn featured_skips_hidden_apps() {
        let listing = |id: &str| catalog::Listing {
            id: id.into(),
            client_id: format!("client-{id}"),
            name: id.into(),
            developer: "VietSoft".into(),
            developer_verified: true,
            first_party: true,
            summary: String::new(),
            category: "productivity".into(),
            price_vnd: 0,
            price_coin: 0,
            has_icon: false,
            web_url: None,
            cover: None,
            tint: None,
            platforms: vec!["windows-x64".into()],
            latest_version: "1.0.0".into(),
            updated_at: time::OffsetDateTime::UNIX_EPOCH,
            rating_avg: None,
            rating_count: 0,
        };
        let ids = [
            "binhai-office",
            "mentor",
            "veco-local-ai",
            "veco-local-ai-ministral-3-8b",
            "veco-local-ai-qwen3.5-4b",
            "vietcalendar",
            "vietcell",
            "vietmail",
            "vietmeet",
            "vietnotion",
            "vietpdf",
            "vietslide",
            "vietword",
        ];
        let apps: Vec<_> = ids.iter().map(|id| listing(id)).collect();
        let patterns: Vec<&str> = feco_config::DEFAULT_HIDDEN_APPS
            .iter()
            .chain(crate::hidden::LOCAL_AI_APPS)
            .copied()
            .collect();
        let hidden = |id: &str| patterns.iter().any(|p| crate::hidden::matches(p, id));
        let shown: Vec<&str> = featured_apps(&apps, hidden)
            .iter()
            .map(|a| a.id.as_str())
            .collect();
        assert_eq!(shown, ids[5..13]);
        // Không ẩn gì: lấy đúng FEATURED app đầu.
        assert_eq!(featured_apps(&apps, |_| false).len(), FEATURED);
    }

    /// "Ứng dụng của tôi": khung trang không có thẻ bao ngoài, trạng thái trống có lời dẫn
    /// sang Cửa hàng, mục "Máy đã cài" là thẻ riêng; giữ id mà test e2e dùng.
    #[test]
    fn library_page_layout() {
        let page = LibraryPage {
            i18n: Lang::Vi,
            rows: vec![],
            updates: 0,
            devices: vec![],
            csrf: "tok".into(),
            messages: vec![],
        }
        .render()
        .unwrap();
        if let Ok(dir) = std::env::var("FECO_PREVIEW_DIR") {
            std::fs::write(format!("{dir}/library.html"), &page).unwrap();
        }
        assert!(page.contains(r#"<main class="page">"#));
        assert!(page.contains(r#"id="library-empty""#) && page.contains(r#"id="devices-empty""#));

        let page = LibraryPage {
            i18n: Lang::Vi,
            rows: vec![],
            updates: 0,
            devices: vec![DeviceRow {
                device: "d1".into(),
                name: "Laptop văn phòng".into(),
                apps: 2,
                seen: "2026-12-16".into(),
            }],
            csrf: "tok".into(),
            messages: vec![],
        }
        .render()
        .unwrap();
        assert!(page.contains(r#"action="/library/devices/d1/revoke""#));
    }

    /// Spec app-catalog: phần mềm sắp ra mắt hiện trong Store với nhãn "Sắp ra mắt", dẫn tới trang
    /// giới thiệu, không có giá, nền tảng hay điểm đánh giá.
    #[test]
    fn upcoming_apps_show_in_the_store_with_a_tag() {
        let p = crate::upcoming::Product {
            slug: "vietpdf".into(),
            name: "VietPDF".into(),
            developer: "VietSoft".into(),
            tint: "#E63450".into(),
            icon: None,
            tagline: "Đọc, ký và chỉnh PDF".into(),
            intro: Vec::new(),
            groups: Vec::new(),
            shots: Vec::new(),
        };
        let page = ListPage {
            i18n: Lang::Vi,
            cards: vec![upcoming_card(Lang::Vi, &p)],
            q: String::new(),
            category: String::new(),
            categories: Vec::new(),
            os: String::new(),
            price: String::new(),
            verified: false,
        };
        let html = page.render().unwrap();
        assert!(
            html.contains(r#"class="acard acard--soon" href="/upcoming/vietpdf""#),
            "{html}"
        );
        assert!(html.contains(r#"<li class="tag tag--soon">Sắp ra mắt</li>"#));
        assert!(html.contains("Xem chi tiết"));
        assert!(!html.contains("/store/vietpdf"));
        assert!(!html.contains(r#"class="acard__rating""#));
        assert!(html.contains("<svg"), "dùng logo đã thiết kế");
        // Không có ảnh: nền chung có hoa văn trống đồng.
        assert!(html.contains(r#"class="lp-drum acard__drum""#), "{html}");
        assert!(!html.contains(r#"<img class="acard__shot""#));

        // Có ảnh: ảnh đầu tiên làm nền phần đầu thẻ, không còn nền chung.
        let mut with_shot = p.clone();
        with_shot.shots = vec![crate::upcoming::Shot {
            position: 0,
            src: crate::upcoming::shot_url("vietpdf", 0, Some(&"ab".repeat(32))),
            width: 1440,
            height: 900,
            alt: String::new(),
        }];
        let page = ListPage {
            i18n: Lang::Vi,
            cards: vec![upcoming_card(Lang::Vi, &with_shot)],
            q: String::new(),
            category: String::new(),
            categories: Vec::new(),
            os: String::new(),
            price: String::new(),
            verified: false,
        };
        let html = page.render().unwrap();
        assert!(html.contains("acard__cover acard__cover--shot"), "{html}");
        assert!(html.contains(
            r#"<img class="acard__shot" src="/upcoming/vietpdf/shots/0?v=abababab" alt="""#
        ));
        assert!(!html.contains(r#"class="lp-drum acard__drum""#));
    }

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, HeaderValue::from_str(v).unwrap());
        }
        h
    }

    const UA_WIN: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
    const UA_MAC: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15";
    const UA_IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1";
    const UA_ANDROID: &str = "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Mobile Safari/537.36";
    const UA_LINUX: &str =
        "Mozilla/5.0 (X11; Ubuntu; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";

    #[test]
    fn viewer_os_from_user_agent_and_client_hints() {
        assert_eq!(
            viewer_os(&headers(&[("user-agent", UA_WIN)])),
            Some("windows")
        );
        assert_eq!(
            viewer_os(&headers(&[("user-agent", UA_MAC)])),
            Some("macos")
        );
        assert_eq!(
            viewer_os(&headers(&[("user-agent", UA_IPHONE)])),
            Some("other")
        );
        assert_eq!(
            viewer_os(&headers(&[("user-agent", UA_ANDROID)])),
            Some("other")
        );
        assert_eq!(
            viewer_os(&headers(&[("user-agent", UA_LINUX)])),
            Some("other")
        );
        assert_eq!(viewer_os(&headers(&[("user-agent", "curl/8.10")])), None);
        assert_eq!(viewer_os(&HeaderMap::new()), None);
        // Sec-CH-UA-Platform đứng trên User-Agent.
        assert_eq!(
            viewer_os(&headers(&[
                ("sec-ch-ua-platform", "\"macOS\""),
                ("user-agent", UA_WIN)
            ])),
            Some("macos")
        );
        assert_eq!(
            viewer_os(&headers(&[
                ("sec-ch-ua-platform", "\"Android\""),
                ("user-agent", UA_ANDROID)
            ])),
            Some("other")
        );
        assert_eq!(
            viewer_os(&headers(&[
                ("sec-ch-ua-platform", "\"\""),
                ("user-agent", UA_WIN)
            ])),
            Some("windows")
        );
    }

    /// Thay đổi store-detail-like-upcoming, scenario "VietWord sau khi ra mắt" và "Ra mắt không kèm
    /// logo": trang chi tiết dùng khu ảnh chung (phóng to được), mô tả theo quy ước hiện thành tính
    /// năng, logo đã thiết kế thay cho chữ cái đầu.
    #[test]
    fn detail_page_matches_the_upcoming_page() {
        let mut page = detail_page(0, false);
        page.card.logo_svg = "<svg id=\"vw-logo\"></svg>".into();
        page.description =
            "Viết văn bản tiếng Việt.\n\n## Soạn thảo\n- Kiểu chữ: Tiêu đề nhiều cấp\n- Bảng\n"
                .into();
        let (intro, groups) = crate::upcoming::parse_description(&page.description);
        page.intro = intro;
        page.groups = groups;
        page.gallery = crate::upcoming::Gallery {
            name: "Sổ tay".into(),
            shots: (0..3)
                .map(|i| crate::upcoming::Shot {
                    position: i,
                    src: format!("/upcoming/so-tay/shots/{i}"),
                    width: 1280,
                    height: 800,
                    alt: format!("Ảnh {i}"),
                })
                .collect(),
        };
        let html = page.render().unwrap();
        assert!(
            html.contains(r#"<section class="up-hero pd-hero""#),
            "{html}"
        );
        assert!(html.contains(r#"<span class="app-logo app-logo--svg" id="app-logo" aria-hidden="true"><svg id="vw-logo"></svg>"#));
        // Một nút cài duy nhất (khung bên phải), không lặp ở phần đầu.
        assert_eq!(html.matches(r#"id="open-launcher-btn""#).count(), 1);
        assert!(!html.contains(r##"href="#buy""##));
        assert!(html.contains(r#"<dd id="license">"#));
        assert!(
            html.contains("<dt>Chính sách quyền riêng tư</dt><dd>—</dd>"),
            "{html}"
        );
        assert!(html.contains(r#"<aside class="buy" id="buy">"#));
        assert!(html.contains(r#"id="up-shots-rail""#), "khu ảnh dùng chung");
        assert!(
            html.contains(r#"<dialog class="up-lightbox""#),
            "phóng to được"
        );
        assert!(html.contains(r#"data-alt="Ảnh 1""#));
        // Đoạn giới thiệu nằm ở phần đầu, như trang sắp ra mắt.
        assert!(html.contains(r#"<p class="up-hero__desc">Viết văn bản tiếng Việt.</p>"#));
        assert!(html.contains("<h3>Soạn thảo</h3>"));
        assert!(html.contains("<b>Kiểu chữ</b><span>Tiêu đề nhiều cấp</span>"));
        assert!(
            !html.contains("## Soạn thảo") && !html.contains("- Bảng"),
            "không còn ký hiệu"
        );

        // Mô tả thường: hiện như đoạn văn; không có ảnh thì không có khu ảnh.
        let mut plain = detail_page(0, false);
        plain.description = "Ghi chép bài học.".into();
        let html = plain.render().unwrap();
        assert!(html.contains(r#"<p style="white-space:pre-line">Ghi chép bài học.</p>"#));
        assert!(!html.contains(r#"id="up-shots-rail""#));
        assert!(html.contains(r#"<span class="app-logo mono""#), "{html}");
    }

    fn detail_page(price_coin: u64, owned: bool) -> AppPage {
        let listing = Listing {
            id: "so-tay".into(),
            client_id: "so-tay".into(),
            name: "Sổ tay".into(),
            developer: "VietSoft".into(),
            developer_verified: true,
            first_party: false,
            summary: String::new(),
            category: "productivity".into(),
            price_vnd: 0,
            price_coin,
            has_icon: false,
            web_url: None,
            cover: None,
            tint: None,
            platforms: vec!["windows-x64".into()],
            latest_version: "1.2.0".into(),
            updated_at: time::OffsetDateTime::UNIX_EPOCH,
            rating_avg: None,
            rating_count: 0,
        };
        AppPage {
            i18n: Lang::Vi,
            card: card(Lang::Vi, &listing),
            description: String::new(),
            license: "MIT".into(),
            policy_uri: String::new(),
            gallery: crate::upcoming::Gallery::default(),
            intro: Vec::new(),
            groups: Vec::new(),
            scopes: Vec::new(),
            latest: "1.2.0".into(),
            updated: String::new(),
            size: String::new(),
            versions: Vec::new(),
            reviews: Vec::new(),
            messages: Vec::new(),
            signed_in: owned,
            is_owner: false,
            price_coin,
            price_note: String::new(),
            owned,
            csrf: String::new(),
            reasons: Vec::new(),
            can_message: false,
            pay_ready: false,
            shortfall: String::new(),
        }
    }

    /// Thay đổi hide-developer-nav, scenario "Không có lối dẫn tới Cổng nhà phát triển": menu và chân
    /// trang không có liên kết tới `/developer` hay `/developer/docs`; Chính sách nội dung vẫn ở chân trang.
    #[test]
    fn layout_has_no_developer_links() {
        let html = detail_page(0, false).render().unwrap();
        assert!(html.contains(r#"<header class="topbar">"#));
        assert!(html.contains(r#"href="/store""#), "{html}");
        assert!(!html.contains("/developer"), "{html}");
        assert!(!html.contains("Nhà phát triển"), "{html}");
        let footer = &html[html.find("<footer").expect("có chân trang")..];
        assert!(footer.contains(r#"href="/policy/content""#), "{footer}");
    }

    /// Spec app-catalog "Cài app từ web qua VietLauncher", scenario "Nút mở VietLauncher": trang app có
    /// liên kết mở VietLauncher và liên kết tải VietLauncher, không có nút tải gói app.
    #[test]
    fn store_page_opens_v_launcher_instead_of_downloading() {
        for (price, owned) in [(0, false), (500, false), (500, true)] {
            let html = detail_page(price, owned).render().unwrap();
            assert!(
                html.contains(r#"id="open-launcher-btn" href="vn.feco.launcher://store/so-tay""#),
                "{html}"
            );
            assert!(html.contains("Mở trong VietLauncher"));
            assert!(html.contains(r#"href="/download/auto?app=so-tay""#));
            assert!(html.contains(r#"id="launcher-missing" hidden"#));
            assert!(!html.contains("/store/so-tay/download"));
            assert!(!html.contains(r#"id="download""#));
            assert!(html.contains(r#"id="install""#));
        }
    }

    #[test]
    fn very_light_tints_fall_back_to_grey_on_cards() {
        assert_eq!(card_tint("#FFFFFF"), "#64748B");
        assert_eq!(card_tint("#64E5BE"), "#64E5BE");
        assert_eq!(card_tint("#2865F6"), "#2865F6");
    }

    #[test]
    fn filters_from_query() {
        let q = CatalogQuery {
            q: Some("  so tay ".into()),
            os: Some("windows".into()),
            price: Some("free".into()),
            verified: Some("on".into()),
            category: Some("".into()),
            ok: None,
            buy: None,
        };
        let f = q.filters();
        assert_eq!(f.q.as_deref(), Some("so tay"));
        assert_eq!(f.category, None);
        assert_eq!(f.price, Some(Price::Free));
        assert!(f.verified_only);
        assert_eq!(platform_label("windows-x64"), "Windows (x64)");
        assert_eq!(platform_label("macos-arm64"), "macOS (arm64)");
        assert_eq!(platform_label("linux-x64"), "Linux (x64)");
        assert_eq!(platform_label("linux-arm64"), "Linux (arm64)");
        assert_eq!(price_label(Lang::Vi, 0), "Miễn phí");
        assert_eq!(price_label(Lang::Vi, 49_000), crate::orders::vnd(49_000));
        assert!(catalog::newer("1.10.0", "1.9.2"));
        assert!(catalog::newer("0.3.3", "0.3.2"));
        assert!(catalog::newer("1.0.0", "1.0.0-beta.1"));
        assert!(!catalog::newer("1.0.0", "1.0.0"));
        assert!(!catalog::newer("1.6.0-dev.2026", "1.6.0"));
    }
}
