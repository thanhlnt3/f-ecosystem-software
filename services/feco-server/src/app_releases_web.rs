//! Trang "Quản lý ứng dụng" (mục riêng trên header, chỉ hiện với Người duyệt; thay đổi admin-app-releases, xem [`crate::app_releases`]):
//! danh sách app, hộp thoại "Thêm app", và trang của một app với các phiên bản để phát hành. Dành
//! cho vai trò Người duyệt, như trang Hàng chờ duyệt.

use std::{collections::BTreeMap, sync::Arc};

use askama::Template;
use axum::{
    body::Bytes,
    extract::{Multipart, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use crate::{
    admin::{self, Role},
    app_releases::{self as releases, NewApp, Note, VersionView, PLATFORMS},
    connected::format_time,
    csrf,
    dev_web::small_text,
    developer::{DevError, DevResult},
    i18n::Lang,
    store_web::platform_label,
    views::Msg,
    wallet_web::{form, get, render, see_other},
    AppState,
};

const PATH: &str = "/manage-apps";
/// Số bản đã phát hành hiện trên trang app.
const MAX_HISTORY: usize = 10;

/// Một app trong danh sách.
pub struct AppRow {
    pub id: String,
    pub name: String,
    pub initial: String,
    pub logo: String,
    pub has_icon: bool,
    pub upcoming: bool,
    pub current: String,
    /// Phiên bản mới, chưa phát hành.
    pub new: Vec<String>,
    pub linked: bool,
    pub repository: String,
    pub checked: String,
    pub error: bool,
}

/// Giá trị hộp thoại "Thêm app", giữ lại khi báo lỗi hoặc điền sẵn khi nhập từ dev.
#[derive(Default)]
pub struct AddForm {
    pub open: bool,
    /// Đang nhập app từ Cửa hàng dev.
    pub import: bool,
    pub values: NewApp,
    pub field: String,
    pub error: String,
}

impl AddForm {
    pub fn error_for(&self, field: &str) -> &str {
        if self.field == field {
            &self.error
        } else {
            ""
        }
    }

    /// Lỗi không thuộc trường nào.
    pub fn general_error(&self) -> &str {
        const FIELDS: [&str; 11] = [
            "app_id",
            "name",
            "summary",
            "description",
            "developer",
            "license",
            "category",
            "price",
            "repo_url",
            "token",
            "icon",
        ];
        if FIELDS.contains(&self.field.as_str()) {
            ""
        } else {
            &self.error
        }
    }
}

pub struct ImportRow {
    pub id: String,
    pub name: String,
    pub initial: String,
    pub version: String,
}

/// Trang của một app.
pub struct AppPage {
    pub id: String,
    pub name: String,
    pub has_icon: bool,
    pub initial: String,
    pub logo: String,
    pub upcoming: bool,
    pub current: String,
    pub linked: bool,
    pub repository: String,
    pub checked: String,
    pub last_error: String,
    pub odd_tag: String,
    /// Bản chưa phát hành, còn thiếu nền tảng hoặc đang phát hành.
    pub open: Vec<VersionView>,
    pub history: Vec<VersionView>,
    pub link_error: String,
    pub link_url: String,
    /// Mở lại hộp thoại liên kết sau khi báo lỗi.
    pub link_open: bool,
}

#[derive(Template)]
#[template(path = "manage_apps.html")]
struct StoreAppsPage {
    i18n: Lang,
    messages: Vec<Msg>,
    csrf: String,
    /// Phiên chưa có passkey: chỉ hiện hướng dẫn.
    need_passkey: bool,
    dev_no_passkey: bool,
    from_dev: bool,
    /// Địa chỉ Cửa hàng này, hiện trong hộp thoại phát hành.
    host: String,
    /// Đang kiểm hoặc đang phát hành: trang tự tải lại.
    busy: bool,
    apps: Vec<AppRow>,
    imports: Vec<ImportRow>,
    source_checked: String,
    source_error: String,
    add: AddForm,
    app: Option<AppPage>,
}

impl StoreAppsPage {
    fn os(&self, platform: &str) -> String {
        platform_label(platform.split('-').next().unwrap_or(platform))
    }

    fn os_list(&self, platforms: Vec<&'static str>) -> String {
        platforms
            .iter()
            .map(|p| self.os(p))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn note<'a>(&self, n: &'a Note) -> &'a str {
        if self.i18n.is_vi() {
            &n.vi
        } else {
            &n.en
        }
    }

    fn time(&self, t: &Option<time::OffsetDateTime>) -> String {
        t.map(format_time).unwrap_or_default()
    }

    fn state_label(&self, state: &str) -> &'static str {
        self.i18n.t(&format!("apprel.state.{state}"))
    }

    fn state_tone(&self, state: &str) -> &'static str {
        match state {
            "published" => "ok",
            "ready" | "publishing" => "info",
            "failed" | "withdrawn" => "error",
            "missing" => "warn",
            _ => "",
        }
    }

    fn scan_key(&self, scan: &str) -> &'static str {
        match scan {
            "passed" => "apprel.scan.passed",
            "review" => "apprel.scan.review",
            "blocked" => "apprel.scan.blocked",
            "dev" => "apprel.scan.dev",
            _ => "apprel.scan.pending",
        }
    }

    fn categories(&self) -> &'static [&'static str] {
        &releases::CATEGORIES
    }

    fn category_label(&self, code: &str) -> &'static str {
        self.i18n.t(&format!("apprel.cat.{code}"))
    }

    fn scan_tone(&self, scan: &str) -> &'static str {
        match scan {
            "passed" | "dev" => "ok",
            "review" => "warn",
            "blocked" => "error",
            _ => "",
        }
    }
}

async fn gate(state: &AppState, lang: Lang, headers: &HeaderMap) -> Result<admin::Admin, Response> {
    let (a, key) = admin::member(state, lang, headers, PATH)
        .await
        .map_err(|r| *r)?;
    admin::require_role(state, lang, &a, PATH, Role::Reviewer)
        .await
        .map_err(|r| *r)?;
    if key {
        return Ok(a);
    }
    let mut p = page(state, lang, Vec::new());
    p.need_passkey = true;
    Err(finish(state, lang, headers, p, StatusCode::FORBIDDEN))
}

fn page(state: &AppState, lang: Lang, messages: Vec<Msg>) -> StoreAppsPage {
    StoreAppsPage {
        i18n: lang,
        messages,
        csrf: String::new(),
        need_passkey: false,
        dev_no_passkey: state.admin_passkey_optional,
        from_dev: releases::from_dev(state),
        host: state.public_url.host_str().unwrap_or_default().to_owned(),
        busy: false,
        apps: Vec::new(),
        imports: Vec::new(),
        source_checked: String::new(),
        source_error: String::new(),
        add: AddForm::default(),
        app: None,
    }
}

fn finish(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    mut page: StoreAppsPage,
    status: StatusCode,
) -> Response {
    let (token, set) = csrf::issue(headers, state.public_url.scheme() == "https");
    page.csrf = token;
    render(page, lang, status, set)
}

fn unavailable(lang: Lang, e: impl std::fmt::Display) -> Response {
    tracing::error!(error = %e, "không dựng được trang ứng dụng trên Cửa hàng");
    (StatusCode::SERVICE_UNAVAILABLE, lang.t("error.unavailable")).into_response()
}

fn explain(lang: Lang, e: DevError) -> (StatusCode, &'static str, String) {
    match e {
        DevError::Problem(p) => (p.status, p.code, if lang.is_vi() { p.vi } else { p.en }),
        e => {
            tracing::error!(error = %e, "thao tác với ứng dụng trên Cửa hàng thất bại");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "",
                lang.t("error.unavailable").to_owned(),
            )
        }
    }
}

fn initial(name: &str) -> String {
    name.chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default()
}

/// Logo SVG đã thiết kế của phần mềm VietSoft; app khác dùng logo PNG.
fn logo(id: &str) -> String {
    crate::upcoming::logo_svg(id)
        .unwrap_or_default()
        .to_string()
}

fn current(versions: &[VersionView]) -> String {
    versions
        .iter()
        .find(|v| v.has("published") && !v.has("withdrawn"))
        .map(|v| v.version.clone())
        .unwrap_or_default()
}

/// App do quản trị quản lý: không gồm app của nhà phát triển trên cổng, app web và VietLauncher.
type StoreApp = (
    String,
    String,
    String,
    bool,
    Option<String>,
    Option<time::OffsetDateTime>,
    Option<String>,
    bool,
);

async fn store_apps(state: &AppState) -> sqlx::Result<Vec<StoreApp>> {
    sqlx::query_as(
        "SELECT a.id, a.name, a.status, a.icon IS NOT NULL, l.repository, l.last_checked_at,
                l.last_error, coalesce(l.checking_at IS NOT NULL OR (l.repository <> '' AND l.next_check_at <= now()), false)
         FROM catalog_apps a LEFT JOIN app_release_links l ON l.app_id = a.id
         WHERE a.status <> 'removed' AND a.web_url IS NULL AND a.private_to IS NULL
           AND (l.app_id IS NOT NULL OR NOT EXISTS (
               SELECT 1 FROM developer_apps d WHERE d.app_id = a.id AND d.deleted_at IS NULL))
         ORDER BY lower(a.name)",
    )
    .fetch_all(&state.db)
    .await
}

async fn render_list(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    messages: Vec<Msg>,
    add: AddForm,
    status: StatusCode,
) -> Response {
    let mut p = page(state, lang, messages);
    let loaded: sqlx::Result<()> = async {
        for (id, name, st, has_icon, repository, checked, error, busy) in store_apps(state).await? {
            let versions = releases::versions(state, &id).await?;
            // Trên máy prod chỉ có một lần kiểm chung cho mọi app.
            p.busy |= busy && !p.from_dev;
            p.apps.push(AppRow {
                initial: initial(&name),
                logo: logo(&id),
                has_icon,
                upcoming: st == "upcoming",
                current: current(&versions),
                new: versions
                    .iter()
                    .filter(|v| v.is_new())
                    .map(|v| v.version.clone())
                    .collect(),
                linked: repository.is_some(),
                repository: repository
                    .unwrap_or_default()
                    .trim_start_matches("https://")
                    .to_owned(),
                checked: checked.map(format_time).unwrap_or_default(),
                error: error.is_some() || versions.iter().any(|v| v.has("failed")),
                id,
                name,
            });
        }
        if p.from_dev {
            let (busy, checked, error) = releases::source_status(state).await?;
            p.busy |= busy;
            p.source_checked = checked.map(format_time).unwrap_or_default();
            p.source_error = error.unwrap_or_default();
            p.imports = releases::imports(state)
                .await?
                .into_iter()
                .map(|m| {
                    let name = m.title.unwrap_or_else(|| m.app.clone());
                    ImportRow {
                        initial: initial(&name),
                        name,
                        id: m.app,
                        version: m.version,
                    }
                })
                .collect();
        }
        Ok(())
    }
    .await;
    if let Err(e) = loaded {
        return unavailable(lang, e);
    }
    p.add = add;
    finish(state, lang, headers, p, status)
}

#[derive(Debug, Default, Deserialize)]
pub struct ListQuery {
    /// App ở Cửa hàng dev cần nhập: mở hộp thoại đã điền sẵn.
    import: Option<String>,
}

/// Thông tin đã ký ở dev của app cần nhập.
async fn import_values(state: &AppState, app: &str) -> sqlx::Result<Option<NewApp>> {
    use base64::Engine;
    let Some(m) = releases::imports(state)
        .await?
        .into_iter()
        .find(|m| m.app == app)
    else {
        return Ok(None);
    };
    let mut description = m.description.unwrap_or_default();
    for f in &m.features {
        description.push_str(&format!("\n- {f}"));
    }
    Ok(Some(NewApp {
        id: m.app,
        name: m.title.unwrap_or_default(),
        summary: m.summary.unwrap_or_default(),
        description: description.trim().to_owned(),
        developer: m.developer.unwrap_or_default(),
        license: m.license.unwrap_or_default(),
        category: m.category.unwrap_or_else(|| "other".into()),
        icon: m
            .icon
            .and_then(|i| base64::engine::general_purpose::STANDARD.decode(i).ok())
            .unwrap_or_default(),
        ..NewApp::default()
    }))
}

/// GET /manage-apps
pub async fn list(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Query(q): Query<ListQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(r) = gate(&state, lang, &headers).await {
        return r;
    }
    let mut add = AddForm {
        values: NewApp {
            developer: "VietSoft".into(),
            category: "other".into(),
            ..NewApp::default()
        },
        ..AddForm::default()
    };
    if let Some(app) = &q.import {
        match import_values(&state, app).await {
            Ok(Some(values)) => {
                add = AddForm {
                    open: true,
                    import: true,
                    values,
                    ..AddForm::default()
                }
            }
            Ok(None) => {}
            Err(e) => return unavailable(lang, e),
        }
    }
    render_list(&state, lang, &headers, Vec::new(), add, StatusCode::OK).await
}

/// POST /manage-apps (multipart): thêm app từ hộp thoại. Lỗi thì mở lại hộp thoại, giữ giá trị
/// đã nhập (trừ token và logo) và báo lỗi cạnh trường sai.
pub async fn add(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let a = match gate(&state, lang, &headers).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let mut values = NewApp::default();
    let mut import = false;
    let mut csrf_ok = false;
    let read: DevResult<()> = async {
        let bad = |e: axum::extract::multipart::MultipartError| DevError::Upstream(e.to_string());
        while let Some(mut field) = multipart.next_field().await.map_err(bad)? {
            let name = field.name().unwrap_or_default().to_owned();
            if name == csrf::FIELD {
                csrf_ok = csrf::verify(&headers, Some(&small_text(&mut field, 256).await?));
                continue;
            }
            // Biểu mẫu đặt token CSRF trước mọi trường khác.
            if !csrf_ok {
                return Ok(());
            }
            let slot = match name.as_str() {
                "app_id" => &mut values.id,
                "name" => &mut values.name,
                "summary" => &mut values.summary,
                "description" => &mut values.description,
                "developer" => &mut values.developer,
                "license" => &mut values.license,
                "category" => &mut values.category,
                "price" => &mut values.price_vnd,
                "repo_url" => &mut values.repo_url,
                "token" => &mut values.token,
                "import" => {
                    import = true;
                    continue;
                }
                "icon" => {
                    while let Some(chunk) = field.chunk().await.map_err(bad)? {
                        // Quá giới hạn thì chỉ cần đủ để báo lỗi.
                        if values.icon.len() <= feco_tuf::repo::MAX_ICON_BYTES {
                            values.icon.extend_from_slice(&chunk);
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            *slot = small_text(&mut field, 64 * 1024).await?;
        }
        Ok(())
    }
    .await;
    if read.is_ok() && !csrf_ok {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    if import && values.icon.is_empty() {
        match import_values(&state, values.id.trim()).await {
            Ok(Some(v)) => values.icon = v.icon,
            Ok(None) => {}
            Err(e) => return unavailable(lang, e),
        }
    }
    let result = match read {
        Ok(()) => releases::add_app(&state, &a.email, &values).await,
        Err(e) => Err(e),
    };
    match result {
        Ok(id) => see_other(&format!("{PATH}/{id}?added=1")),
        Err(e) => {
            let (status, field, error) = explain(lang, e);
            values.token.clear();
            let add = AddForm {
                open: true,
                import,
                values,
                field: field.to_owned(),
                error,
            };
            render_list(&state, lang, &headers, Vec::new(), add, status).await
        }
    }
}

/// POST /manage-apps/check: kiểm mọi app ngay.
pub async fn check_all(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !csrf::verify(&headers, Some(get(&form(&body), csrf::FIELD))) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    if let Err(r) = gate(&state, lang, &headers).await {
        return r;
    }
    match releases::check_now(&state, None).await {
        Ok(()) => see_other(PATH),
        Err(e) => unavailable(lang, e),
    }
}

/// Lỗi của hộp thoại liên kết: (địa chỉ đã nhập, lỗi).
type LinkError = Option<(String, String)>;

#[allow(clippy::too_many_arguments)]
async fn render_app(
    state: &AppState,
    lang: Lang,
    headers: &HeaderMap,
    id: &str,
    messages: Vec<Msg>,
    link_error: LinkError,
    status: StatusCode,
) -> Response {
    let loaded = async {
        let app = store_apps(state).await?.into_iter().find(|x| x.0 == id);
        let versions = releases::versions(state, id).await?;
        let link = releases::link(state, id).await?;
        let source = releases::source_status(state).await?;
        Ok::<_, sqlx::Error>((app, versions, link, source))
    }
    .await;
    let (app, versions, link, source) = match loaded {
        Ok(x) => x,
        Err(e) => return unavailable(lang, e),
    };
    let Some((id, name, st, has_icon, repository, checked, error, busy)) = app else {
        return (StatusCode::NOT_FOUND, lang.t("error.not_found")).into_response();
    };
    let mut p = page(state, lang, messages);
    p.busy =
        if p.from_dev { source.0 } else { busy } || versions.iter().any(|v| v.has("publishing"));
    let now = current(&versions);
    let (open, mut history): (Vec<_>, Vec<_>) = versions.into_iter().partition(|v| {
        !v.old
            && !v.has("withdrawn")
            && ["ready", "pending", "failed", "publishing"]
                .iter()
                .any(|s| v.has(s))
            || v.is_new()
    });
    history.truncate(MAX_HISTORY);
    let repository = repository.unwrap_or_default();
    p.app = Some(AppPage {
        initial: initial(&name),
        logo: logo(&id),
        has_icon,
        upcoming: st == "upcoming",
        current: now,
        linked: link.is_some(),
        checked: checked.map(format_time).unwrap_or_default(),
        last_error: error
            .or(source.2.filter(|_| releases::from_dev(state)))
            .unwrap_or_default(),
        odd_tag: link.and_then(|l| l.odd_tag).unwrap_or_default(),
        open,
        history,
        link_open: link_error.is_some(),
        link_url: link_error
            .as_ref()
            .map(|e| e.0.clone())
            .unwrap_or_else(|| repository.clone()),
        link_error: link_error.map(|e| e.1).unwrap_or_default(),
        repository,
        id,
        name,
    });
    finish(state, lang, headers, p, status)
}

#[derive(Debug, Default, Deserialize)]
pub struct AppQuery {
    added: Option<String>,
    linked: Option<String>,
    /// Phiên bản vừa xếp vào hàng đợi ký.
    published: Option<String>,
}

/// GET /manage-apps/{app}
pub async fn show(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path(app): Path<String>,
    Query(q): Query<AppQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(r) = gate(&state, lang, &headers).await {
        return r;
    }
    let mut messages = Vec::new();
    if q.added.is_some() {
        messages.push(Msg::success(lang.t("apprel.added")));
    }
    if q.linked.is_some() {
        messages.push(Msg::success(lang.t("apprel.linked")));
    }
    if let Some(v) = q.published.filter(|v| semver::Version::parse(v).is_ok()) {
        messages.push(Msg::success(
            lang.t("apprel.queued").replace("{version}", &v),
        ));
    }
    render_app(&state, lang, &headers, &app, messages, None, StatusCode::OK).await
}

/// POST /manage-apps/{app}/{check|link|publish}
pub async fn action(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    Path((app, action)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let f = form(&body);
    if !csrf::verify(&headers, Some(get(&f, csrf::FIELD))) {
        return (StatusCode::FORBIDDEN, lang.t("error.csrf")).into_response();
    }
    let a = match gate(&state, lang, &headers).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    // Chỉ các app của trang này: app của nhà phát triển đi qua Hàng chờ duyệt.
    match store_apps(&state).await {
        Ok(apps) if apps.iter().any(|x| x.0 == app) => {}
        Ok(_) => return (StatusCode::NOT_FOUND, lang.t("error.not_found")).into_response(),
        Err(e) => return unavailable(lang, e),
    }
    let to = |query: &str| see_other(&format!("{PATH}/{app}{query}"));
    match action.as_str() {
        "check" => match releases::check_now(&state, Some(&app)).await {
            Ok(()) => to(""),
            Err(e) => unavailable(lang, e),
        },
        "link" => {
            let url = get(&f, "repo_url");
            match releases::link_app(&state, &a.email, &app, url, get(&f, "token")).await {
                Ok(()) => to("?linked=1"),
                Err(e) => {
                    let (status, _, error) = explain(lang, e);
                    let error = Some((url.to_owned(), error));
                    render_app(&state, lang, &headers, &app, Vec::new(), error, status).await
                }
            }
        }
        "publish" => {
            let version = get(&f, "version");
            let chosen: BTreeMap<String, String> = PLATFORMS
                .into_iter()
                .filter_map(|p| Some((p.to_owned(), f.get(&format!("entry_{p}"))?.clone())))
                .collect();
            match releases::publish(&state, &a.email, &app, version, &chosen).await {
                Ok(_) => to(&format!("?published={version}")),
                Err(e) => {
                    let (status, _, error) = explain(lang, e);
                    let messages = vec![Msg::error(error)];
                    render_app(&state, lang, &headers, &app, messages, None, status).await
                }
            }
        }
        _ => (StatusCode::NOT_FOUND, lang.t("error.not_found")).into_response(),
    }
}
