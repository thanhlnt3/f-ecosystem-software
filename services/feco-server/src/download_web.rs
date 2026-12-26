//! Trang tải VietLauncher `/download` (openspec launcher-open-from-web, spec app-catalog "Trang tải
//! VietLauncher"). Web không phục vụ gói cài của app; người dùng cài app qua VietLauncher, nên đây là
//! tệp duy nhất tải từ web. Địa chỉ tệp là bản VietLauncher mới nhất trong kho TUF của máy chủ
//! (`/tuf/targets/{sha256}.{tên}`, QUESTIONS 222); không có cấu hình địa chỉ riêng.
//!
//! Bấm tải là tải ngay (QUESTIONS 222, 16/12/2026): nút tải trỏ tới `/download/{os}` (`auto` thì
//! nhận diện hệ điều hành ở máy chủ). Trang này bắt đầu tải bằng `<meta http-equiv="refresh">`,
//! không cần JavaScript, và hiện các bước cài cho hệ điều hành đó. Không nhận ra hệ điều hành hoặc
//! chưa có bản thì chuyển về trang chọn `/download`.

use std::sync::Arc;

use askama::Template;
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
};

use feco_tuf::Published;

use crate::{catalog, i18n::Lang, AppState};

/// Một bản VietLauncher trên trang tải.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Build {
    /// `windows`, `macos`, `linux`.
    pub os: &'static str,
    /// Nền tảng trong kho TUF (`windows-x64`, `macos-arm64`...); rỗng khi chưa có bản.
    pub platform: String,
    /// `Windows (x64)`, `macOS (Apple Silicon)`...; tên hệ điều hành khi chưa có bản.
    pub label: String,
    /// Địa chỉ tệp; rỗng khi chưa có bản.
    pub url: String,
    /// Tệp là DMG (macOS): hướng dẫn cài khác tệp zip.
    pub dmg: bool,
}

impl Build {
    /// Bản macOS cho chip Apple (cần ghi chú khi kho không có bản macOS nào khác).
    pub fn is_mac_arm(&self) -> bool {
        self.platform == "macos-arm64"
    }
}

#[derive(Template)]
#[template(path = "download.html")]
struct DownloadPage {
    i18n: Lang,
    /// Bản cho hệ điều hành của người xem (có thể chưa cấu hình); `None` khi không nhận ra
    /// (điện thoại, trình duyệt lạ).
    mine: Option<Build>,
    /// Mọi bản khác đang có trong kho (kể cả loại máy khác của cùng hệ điều hành).
    others: Vec<Build>,
    /// Kho chỉ có bản macOS cho chip Apple: ghi chú cạnh bản macOS.
    mac_arm_only: bool,
    /// App người dùng đang xem trước khi tải (`/download?app={id}`), để mở lại trong VietLauncher
    /// sau khi cài (QUESTIONS 224).
    open: Option<OpenApp>,
    /// `?app={id}` (mã đã kiểm) nối vào liên kết `/download/{os}`, hoặc rỗng.
    app_qs: String,
}

/// Trang "Đang tải" ở `/download/{os}`: tự tải tệp và hướng dẫn cài.
#[derive(Template)]
#[template(path = "download_started.html")]
struct StartedPage {
    i18n: Lang,
    build: Build,
    /// Các bản khác đang có trong kho.
    others: Vec<Build>,
    mac_arm_only: bool,
    open: Option<OpenApp>,
    app_qs: String,
}

/// App để mở trong VietLauncher sau khi cài.
pub struct OpenApp {
    pub id: String,
    pub name: String,
}

#[derive(serde::Deserialize)]
pub struct DownloadQuery {
    app: Option<String>,
}

/// Hệ điều hành máy tính của người xem: `windows`, `macos`, `linux`, hoặc `None` (điện thoại,
/// không rõ). Dựa trên `store_web::viewer_os`, tách thêm Linux khỏi nhóm "khác".
pub fn desktop_os(headers: &HeaderMap) -> Option<&'static str> {
    match crate::store_web::viewer_os(headers)? {
        "windows" => Some("windows"),
        "macos" => Some("macos"),
        _ => {
            let get = |h: &str| headers.get(h).and_then(|v| v.to_str().ok());
            let platform =
                get("sec-ch-ua-platform").map(|p| p.trim().trim_matches('"').to_ascii_lowercase());
            let ua = get(header::USER_AGENT.as_str()).unwrap_or_default();
            let mobile = ["Android", "iPhone", "iPad", "iPod", "Mobile"]
                .iter()
                .any(|m| ua.contains(m));
            let linux = matches!(platform.as_deref(), Some("linux" | "chrome os"))
                || (platform.is_none() && (ua.contains("X11") || ua.contains("Linux")));
            (linux && !mobile).then_some("linux")
        }
    }
}

/// Mã app của VietLauncher trong kho TUF (`feco_launcher::install::SELF_APP`).
const LAUNCHER_APP: &str = "feco-launcher";

/// Hệ điều hành trên trang tải (theo thứ tự hiện), tên hiển thị và nền tảng của nút chính (các nền
/// tảng pipeline dựng, `azure-pipelines-desktop.yml`).
const OSES: [(&str, &str, &str); 3] = [
    ("windows", "Windows", "windows-x64"),
    ("macos", "macOS", "macos-arm64"),
    ("linux", "Linux", "linux-x64"),
];

/// Hậu tố nền tảng của DMG trong kho TUF (`macos-arm64-dmg`, thay đổi launcher-macos-app-bundle).
/// VietLauncher chỉ giải nén được zip khi tự cập nhật, nên DMG phải là nền tảng riêng: bản đã cài
/// lọc theo nền tảng của máy và không thấy target này.
const DMG_SUFFIX: &str = "-dmg";

/// Tên loại máy của một nền tảng, như nhãn nền tảng trong VietLauncher (`library::platform_label`).
fn platform_label(platform: &str) -> String {
    let (os, arch) = platform.split_once('-').unwrap_or((platform, ""));
    let os = OSES
        .iter()
        .find(|(o, ..)| *o == os)
        .map_or(os, |(_, label, _)| label);
    match (os, arch) {
        ("macOS", "arm64") => "macOS (Apple Silicon)".into(),
        ("macOS", "x64") => "macOS (Intel)".into(),
        (os, "") => os.to_owned(),
        (os, arch) => format!("{os} ({arch})"),
    }
}

/// So phiên bản theo semver (như `self_update` của VietLauncher), không hợp lệ thì so chuỗi.
fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    match (semver::Version::parse(a), semver::Version::parse(b)) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        _ => a.cmp(b),
    }
}

/// Danh sách target đang phát hành của kho TUF, giữ theo ETag của `timestamp.json` để mỗi lần mở
/// trang tải không phải đọc và xác minh lại cả kho.
#[derive(Default)]
pub struct LatestCache(std::sync::Mutex<Option<(String, Arc<Vec<Published>>)>>);

/// Target đang phát hành của kho TUF trên máy chủ (đã xác minh chữ ký bằng `tough`). Không có kho
/// hoặc lỗi đọc thì danh sách rỗng: trang tải báo chưa có bản, không báo lỗi.
async fn published(state: &AppState) -> Arc<Vec<Published>> {
    let Some(store) = crate::storage::tuf_store(state) else {
        return Arc::default();
    };
    let etag = match store.head("metadata/timestamp.json").await {
        Ok(Some(meta)) => meta.etag,
        Ok(None) => return Arc::default(),
        Err(e) => {
            tracing::warn!(error = %e, "không đọc được timestamp.json cho trang tải");
            return Arc::default();
        }
    };
    let cache = &state.launcher_latest.0;
    if let Some((cached, list)) = cache.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if *cached == etag {
            return list.clone();
        }
    }
    match feco_tuf::Repo::on_store(store).published().await {
        Ok(list) => {
            let list = Arc::new(list);
            *cache.lock().unwrap_or_else(|e| e.into_inner()) = Some((etag, list.clone()));
            list
        }
        Err(e) => {
            tracing::warn!(error = %e, "không đọc được kho TUF cho trang tải");
            Arc::default()
        }
    }
}

fn is_dmg(p: &Published) -> bool {
    p.meta.platform.ends_with(DMG_SUFFIX)
}

/// Loại máy của target: nền tảng, bỏ hậu tố DMG.
fn machine(p: &Published) -> &str {
    let platform = p.meta.platform.as_str();
    platform.strip_suffix(DMG_SUFFIX).unwrap_or(platform)
}

/// Mọi bản VietLauncher trong kho TUF: bản mới nhất (semver) của từng nền tảng Windows, macOS,
/// Linux, bỏ target riêng tư; xếp theo hệ điều hành rồi nền tảng. Tải qua
/// `/tuf/targets/{sha256}.{tên}` (QUESTIONS 222). Cùng phiên bản có cả DMG và zip thì lấy DMG.
fn builds(published: &[Published]) -> Vec<Build> {
    let mut newest: std::collections::BTreeMap<&str, &Published> = Default::default();
    for p in published
        .iter()
        .filter(|p| p.meta.app == LAUNCHER_APP && !p.meta.private)
    {
        let slot = newest.entry(machine(p)).or_insert(p);
        let newer = compare_versions(&p.meta.version, &slot.meta.version);
        if newer.is_gt() || (newer.is_eq() && is_dmg(p)) {
            *slot = p;
        }
    }
    OSES.iter()
        .flat_map(|&(os, ..)| {
            let prefix = format!("{os}-");
            newest
                .iter()
                .filter(move |(platform, _)| platform.starts_with(&prefix))
                .map(move |(platform, p)| Build {
                    os,
                    platform: (*platform).to_owned(),
                    label: platform_label(platform),
                    url: format!("/tuf/{}", p.key()),
                    dmg: is_dmg(p),
                })
        })
        .collect()
}

async fn current_builds(state: &AppState) -> Vec<Build> {
    builds(&published(state).await)
}

/// Bản của nút chính cho `os`: nền tảng mặc định (`OSES`), không có thì bản đầu tiên của `os`.
fn default_for<'a>(all: &'a [Build], os: &str) -> Option<&'a Build> {
    let main = OSES.iter().find(|(o, ..)| *o == os)?.2;
    all.iter()
        .find(|b| b.platform == main)
        .or_else(|| all.iter().find(|b| b.os == os))
}

/// Bản cho `key` của `/download/{key}`: `auto` (hệ điều hành của người xem), `windows`, `macos`,
/// `linux` (nút chính), hoặc một nền tảng đang có (`macos-x64`).
fn pick<'a>(all: &'a [Build], key: &str, viewer: Option<&str>) -> Option<&'a Build> {
    match key {
        "auto" => default_for(all, viewer?),
        "windows" | "macos" | "linux" => default_for(all, key),
        platform => all.iter().find(|b| b.platform == platform),
    }
}

/// Có bản macOS và mọi bản macOS đều cho chip Apple.
fn mac_arm_only(all: &[Build]) -> bool {
    let mut mac = all.iter().filter(|b| b.os == "macos").peekable();
    mac.peek().is_some() && mac.all(Build::is_mac_arm)
}

fn app_qs(open: &Option<OpenApp>) -> String {
    open.as_ref()
        .map(|a| format!("?app={}", a.id))
        .unwrap_or_default()
}

fn page(lang: Lang, all: Vec<Build>, os: Option<&str>, open: Option<OpenApp>) -> DownloadPage {
    let mine = os.map(|os| {
        default_for(&all, os).cloned().unwrap_or_else(|| Build {
            os: OSES.iter().find(|(o, ..)| *o == os).map_or("", |(o, ..)| o),
            platform: String::new(),
            label: platform_label(os),
            url: String::new(),
            dmg: false,
        })
    });
    let shown = mine.as_ref().map(|b| b.platform.clone());
    DownloadPage {
        i18n: lang,
        mac_arm_only: mac_arm_only(&all),
        others: all
            .into_iter()
            .filter(|b| Some(&b.platform) != shown.as_ref())
            .collect(),
        mine,
        app_qs: app_qs(&open),
        open,
    }
}

/// Trang "Đang tải" cho bản `build`, cùng danh sách các bản khác.
fn started(lang: Lang, all: Vec<Build>, build: Build, open: Option<OpenApp>) -> StartedPage {
    StartedPage {
        i18n: lang,
        mac_arm_only: mac_arm_only(&all),
        others: all
            .into_iter()
            .filter(|b| b.platform != build.platform)
            .collect(),
        build,
        app_qs: app_qs(&open),
        open,
    }
}

/// Mã app trong `?app=` có đúng dạng mã danh mục không (cùng quy tắc với VietLauncher).
fn valid_app(id: &str) -> bool {
    feco_manifest::valid_app_id(id) && !id.contains("..")
}

/// App đang hiện trong Store và cài qua VietLauncher (không phải app web). Mã sai dạng, không có
/// hoặc lỗi cơ sở dữ liệu thì `None`: trang tải vẫn hiện bình thường.
async fn open_app(state: &AppState, id: Option<&str>) -> Option<OpenApp> {
    let id = id.filter(|id| valid_app(id))?;
    match catalog::detail(&state.db, id).await {
        Ok(Some(d)) if d.listing.web_url.is_none() => Some(OpenApp {
            id: d.listing.id,
            name: d.listing.name,
        }),
        Ok(_) => None,
        Err(e) => {
            tracing::warn!(error = %e, "không đọc được app cho trang tải");
            None
        }
    }
}

/// GET /download (công khai): tải VietLauncher, chọn sẵn hệ điều hành của người xem. Có `?app={id}`
/// thì thêm nút mở app đó trong VietLauncher sau khi cài.
pub async fn show(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    Query(q): Query<DownloadQuery>,
) -> Response {
    let open = open_app(&state, q.app.as_deref()).await;
    let p = page(
        lang,
        current_builds(&state).await,
        desktop_os(&headers),
        open,
    );
    match p.render() {
        Ok(h) => Html(h).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "lỗi dựng trang");
            (StatusCode::INTERNAL_SERVER_ERROR, lang.t("error.render")).into_response()
        }
    }
}

/// GET /download/{os} (công khai): bắt đầu tải VietLauncher cho `os` (`windows`, `macos`,
/// `linux`; `auto` là hệ điều hành của người xem; hoặc một nền tảng đang có như `macos-x64`) và hiện
/// các bước cài. Không nhận ra hệ điều hành, giá trị lạ hoặc chưa có bản thì chuyển về `/download`
/// (giữ `?app=` nếu mã hợp lệ).
pub async fn start(
    State(state): State<Arc<AppState>>,
    lang: Lang,
    headers: HeaderMap,
    Path(os): Path<String>,
    Query(q): Query<DownloadQuery>,
) -> Response {
    let open = open_app(&state, q.app.as_deref()).await;
    let qs = app_qs(&open);
    let all = current_builds(&state).await;
    let Some(build) = pick(&all, &os, desktop_os(&headers)).cloned() else {
        return Redirect::to(&format!("/download{qs}")).into_response();
    };
    let p = started(lang, all, build, open);
    match p.render() {
        Ok(h) => Html(h).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "lỗi dựng trang");
            (StatusCode::INTERNAL_SERVER_ERROR, lang.t("error.render")).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, HeaderValue::from_str(v).unwrap());
        }
        h
    }

    fn target(name: &str, app: &str, version: &str, platform: &str) -> Published {
        Published {
            name: name.into(),
            length: 1,
            sha256: format!("{:0>64}", name.len()),
            meta: feco_tuf::TargetMeta {
                app: app.into(),
                version: version.into(),
                platform: platform.into(),
                ..Default::default()
            },
        }
    }

    /// Kho như trên máy chủ dev: Windows x64 và macOS chip Apple, chưa có Linux.
    fn all() -> Vec<Build> {
        builds(&[
            target("w.zip", LAUNCHER_APP, "0.0.5", "windows-x64"),
            target("m.zip", LAUNCHER_APP, "0.0.5", "macos-arm64"),
        ])
    }

    fn get(all: &[Build], key: &str) -> Build {
        pick(all, key, None).cloned().expect(key)
    }

    /// Scenario "Tải bản mới nhất mang tên VietLauncher" (thay đổi vietlauncher-file-name): kho còn
    /// gói cũ tên `feco-launcher-…`, `/download/auto` vẫn trỏ tới bản mới nhất, tên `VietLauncher-…`.
    #[test]
    fn auto_download_is_newest_vietlauncher_file() {
        let all = builds(&[
            target(
                "feco-launcher-1.17.0-windows-x64.zip",
                LAUNCHER_APP,
                "1.17.0",
                "windows-x64",
            ),
            target(
                "VietLauncher-1.26.0-windows-x64.zip",
                LAUNCHER_APP,
                "1.26.0",
                "windows-x64",
            ),
        ]);
        let b = pick(&all, "auto", Some("windows")).expect("windows");
        assert!(
            b.url.ends_with(".VietLauncher-1.26.0-windows-x64.zip"),
            "{}",
            b.url
        );
    }

    #[test]
    fn detects_desktop_os() {
        let ua = |s: &str| headers(&[("user-agent", s)]);
        assert_eq!(
            desktop_os(&ua("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")),
            Some("windows")
        );
        assert_eq!(
            desktop_os(&ua("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)")),
            Some("macos")
        );
        assert_eq!(
            desktop_os(&ua("Mozilla/5.0 (X11; Ubuntu; Linux x86_64; rv:133.0)")),
            Some("linux")
        );
        assert_eq!(
            desktop_os(&ua("Mozilla/5.0 (Linux; Android 15; Pixel 9) Mobile")),
            None
        );
        assert_eq!(
            desktop_os(&ua(
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X)"
            )),
            None
        );
        assert_eq!(
            desktop_os(&headers(&[("sec-ch-ua-platform", "\"Linux\"")])),
            Some("linux")
        );
    }

    /// Scenario "Chọn sẵn Windows".
    #[test]
    fn suggests_the_viewer_os() {
        let html = page(Lang::Vi, all(), Some("windows"), None)
            .render()
            .unwrap();
        // Nút tải trỏ tới trang "Đang tải" của máy chủ, không trỏ thẳng tới tệp (QUESTIONS 222).
        assert!(
            html.contains(r#"id="dl-main" href="/download/windows""#),
            "{html}"
        );
        assert!(html.contains("Tải về · Windows (x64)"));
        assert!(html.contains(r#"href="/download/macos-arm64""#));
        assert!(!html.contains(r#"href="/download/linux"#));
        assert!(!html.contains(r#"id="dl-missing""#));
    }

    /// Scenario "Chưa cấu hình".
    #[test]
    fn says_when_there_is_no_build_for_the_os() {
        let html = page(Lang::Vi, all(), Some("linux"), None).render().unwrap();
        assert!(html.contains(r#"id="dl-missing""#), "{html}");
        assert!(html.contains("Chưa có bản cho hệ điều hành này"));
        assert!(html.contains("VietLauncher cho Linux"));
        assert!(html.contains(r#"href="/download/windows-x64""#));
        assert!(html.contains(r#"href="/download/macos-arm64""#));
        // Không nhận ra hệ điều hành: không có nút chính, vẫn liệt kê mọi bản đang có.
        let html = page(Lang::Vi, all(), None, None).render().unwrap();
        assert!(!html.contains(r#"id="dl-main""#) && !html.contains(r#"id="dl-missing""#));
        assert!(html.contains(r#"href="/download/windows-x64""#));
    }

    /// Scenario "Chọn bản cho loại máy khác": mọi bản trong kho nằm dưới nút chính, ghi rõ loại
    /// máy, và mỗi bản tải đúng nền tảng đó.
    #[test]
    fn lists_every_build_with_its_machine_type() {
        let all = builds(&repo());
        let html = page(Lang::Vi, all.clone(), Some("windows"), None)
            .render()
            .unwrap();
        assert!(html.contains(r#"href="/download/macos-arm64""#), "{html}");
        assert!(html.contains("macOS (Apple Silicon)"));
        assert!(html.contains(r#"href="/download/macos-x64""#));
        assert!(html.contains("macOS (Intel)"));
        // Bản của nút chính không lặp lại trong danh sách.
        assert!(!html.contains(r#"href="/download/windows-x64""#));
        // Có bản Intel thì không ghi chú chip Apple.
        assert!(!html.contains(r#"id="dl-mac-arm""#));

        let intel = get(&all, "macos-x64");
        assert!(
            intel.url.ends_with(".l-0.0.11-macos-x64.zip"),
            "{}",
            intel.url
        );
        let html = started(Lang::Vi, all.clone(), intel, None)
            .render()
            .unwrap();
        assert!(html.contains("VietLauncher cho macOS (Intel)"), "{html}");
        assert!(html.contains("xattr"));
        assert!(html.contains(r#"href="/download/macos-arm64""#));
        // `/download/macos` vẫn là bản chip Apple (nút chính của macOS).
        assert_eq!(get(&all, "macos").platform, "macos-arm64");
    }

    /// Scenario "Bản macOS chỉ cho chip Apple".
    #[test]
    fn notes_that_the_mac_build_needs_apple_silicon() {
        let note = "Bản macOS hiện chỉ chạy trên máy Mac dùng chip Apple (M1 trở lên).";
        for os in [Some("windows"), Some("macos"), None] {
            let html = page(Lang::Vi, all(), os, None).render().unwrap();
            assert!(html.contains(r#"id="dl-mac-arm""#), "{os:?}: {html}");
            assert!(html.contains(note));
        }
        let html = started(Lang::Vi, all(), get(&all(), "macos"), None)
            .render()
            .unwrap();
        assert!(html.contains(note), "{html}");
        let html = started(Lang::Vi, all(), get(&all(), "windows"), None)
            .render()
            .unwrap();
        assert!(!html.contains(r#"id="dl-mac-arm""#));
        // Chưa có bản macOS: không ghi chú.
        let only_windows = builds(&[target("w.zip", LAUNCHER_APP, "1.0.0", "windows-x64")]);
        let html = page(Lang::Vi, only_windows, Some("windows"), None)
            .render()
            .unwrap();
        assert!(!html.contains(r#"id="dl-mac-arm""#));
    }

    /// Scenario "Mở lại app sau khi tải VietLauncher".
    #[test]
    fn offers_to_open_the_app_after_installing() {
        let open = Some(OpenApp {
            id: "so-tay".into(),
            name: "Sổ tay".into(),
        });
        let html = page(Lang::Vi, all(), Some("windows"), open)
            .render()
            .unwrap();
        assert!(
            html.contains(r#"id="dl-open-btn" href="vn.feco.launcher://store/so-tay""#),
            "{html}"
        );
        assert!(html.contains("Sổ tay"));
        assert!(html.contains("Đã cài và mở VietLauncher?"));
        // Mã app đi theo nút tải để trang "Đang tải" cũng có nút mở app.
        assert!(html.contains(r#"href="/download/windows?app=so-tay""#));
        // Không có app: không có khối mở app.
        let html = page(Lang::Vi, all(), Some("windows"), None)
            .render()
            .unwrap();
        assert!(!html.contains(r#"id="dl-open""#));
    }

    /// Scenario "Bấm tải là tải ngay".
    #[test]
    fn started_page_downloads_and_explains_install() {
        let all = all();
        let w = get(&all, "windows");
        let html = started(Lang::Vi, all.clone(), w.clone(), None)
            .render()
            .unwrap();
        // Tự tải tệp, không cần JavaScript, và có liên kết tải lại.
        assert!(
            html.contains(&format!(
                r#"<meta http-equiv="refresh" content="1;url={}">"#,
                w.url
            )),
            "{html}"
        );
        assert!(html.contains(&format!(r#"id="dl-retry" href="{}""#, w.url)));
        assert!(html.contains("Đang tải VietLauncher"));
        assert!(html.contains("Run anyway"), "bước cài riêng cho Windows");
        assert!(!html.contains("xattr"));
        // Các bản khác vẫn chọn được, dạng nút chip như trang /download (thiếu `chip` thì liên kết
        // hiện thô, biểu tượng lệch dòng).
        assert!(
            html.contains(r#"<a class="chip dl-chip" href="/download/macos-arm64""#),
            "{html}"
        );
        assert!(!html.contains(r#"id="dl-open""#));

        let html = started(Lang::Vi, all.clone(), get(&all, "macos"), None)
            .render()
            .unwrap();
        assert!(html.contains("xattr -dr com.apple.quarantine ."), "{html}");
        assert!(!html.contains("Run anyway"));
    }

    /// Thay đổi launcher-macos-app-bundle, scenario "Người dùng Mac tải DMG": cùng phiên bản có zip
    /// (tự cập nhật) và DMG thì trang tải đưa DMG, không hiện thêm một loại máy, hướng dẫn kéo vào
    /// Applications thay vì gõ lệnh.
    #[test]
    fn mac_downloads_the_dmg() {
        let zip = |v| target("l-macos-arm64.zip", LAUNCHER_APP, v, "macos-arm64");
        let dmg = |v| target("l-macos-arm64.dmg", LAUNCHER_APP, v, "macos-arm64-dmg");
        for repo in [
            [zip("1.26.6"), dmg("1.26.6")],
            [dmg("1.26.6"), zip("1.26.6")],
        ] {
            let all = builds(&repo);
            assert_eq!(all.len(), 1, "{all:?}");
            let mac = get(&all, "macos");
            assert_eq!(
                (mac.platform.as_str(), mac.dmg),
                ("macos-arm64", true),
                "{mac:?}"
            );
            assert!(mac.url.ends_with(".l-macos-arm64.dmg"), "{}", mac.url);
            assert!(mac_arm_only(&all));
            assert!(pick(&all, "macos-arm64-dmg", None).is_none());
            let html = page(Lang::Vi, all.clone(), Some("macos"), None)
                .render()
                .unwrap();
            assert!(html.contains("tệp .dmg") && !html.contains("tệp .zip"));
            let html = started(Lang::Vi, all, mac, None).render().unwrap();
            assert!(html.contains("VietLauncher cho macOS (Apple Silicon)"));
            assert!(html.contains("Applications"), "{html}");
            assert!(html.contains("Open Anyway"), "{html}");
            assert!(!html.contains("xattr") && !html.contains("./vietlauncher"));
        }
        // Scenario "Bản mới hơn chỉ có zip": không đưa DMG cũ.
        let mac = get(&builds(&[dmg("1.26.6"), zip("1.26.7")]), "macos");
        assert!(!mac.dmg && mac.url.ends_with(".zip"), "{mac:?}");
    }

    /// Thay đổi hide-preferences-link, scenario "Không có lối vào trang Giao diện": menu tài khoản và
    /// chân trang của mọi trang không có liên kết tới `/preferences`.
    #[test]
    fn layout_has_no_preferences_link() {
        let all = all();
        let html = started(Lang::Vi, all.clone(), get(&all, "windows"), None)
            .render()
            .unwrap();
        assert!(html.contains(r#"href="/status""#), "{html}");
        assert!(!html.contains("/preferences"), "{html}");
    }

    /// Scenario "Bấm tải nhưng chưa có bản": không nhận ra hệ điều hành, giá trị lạ hoặc chưa có
    /// bản thì không có bản để tải (handler chuyển về `/download`).
    #[test]
    fn no_build_to_start_without_a_match() {
        let all = all();
        assert!(pick(&all, "linux", None).is_none());
        assert!(pick(&all, "auto", None).is_none());
        assert!(pick(&all, "linux-x64", None).is_none());
        assert!(pick(&all, "../x", None).is_none());
        assert_eq!(
            pick(&all, "auto", Some("macos")).unwrap().platform,
            "macos-arm64"
        );
        assert_eq!(pick(&all, "windows-x64", None).unwrap().os, "windows");
    }

    /// Scenario "Mở lại app sau khi tải VietLauncher" trên trang "Đang tải".
    #[test]
    fn started_page_offers_to_open_the_app() {
        let open = Some(OpenApp {
            id: "so-tay".into(),
            name: "Sổ tay".into(),
        });
        let html = started(Lang::Vi, all(), get(&all(), "windows"), open)
            .render()
            .unwrap();
        assert!(
            html.contains(r#"id="dl-open-btn" href="vn.feco.launcher://store/so-tay""#),
            "{html}"
        );
        assert!(html.contains(r#"href="/download/macos-arm64?app=so-tay""#));
    }

    fn repo() -> Vec<Published> {
        let mut private = target(
            "l-9.0.0-windows-x64.zip",
            LAUNCHER_APP,
            "9.0.0",
            "windows-x64",
        );
        private.meta.private = true;
        vec![
            target(
                "l-0.0.9-windows-x64.zip",
                LAUNCHER_APP,
                "0.0.9",
                "windows-x64",
            ),
            target(
                "l-0.0.10-windows-x64.zip",
                LAUNCHER_APP,
                "0.0.10",
                "windows-x64",
            ),
            target(
                "l-0.0.5-macos-arm64.zip",
                LAUNCHER_APP,
                "0.0.5",
                "macos-arm64",
            ),
            target(
                "l-0.0.11-macos-x64.zip",
                LAUNCHER_APP,
                "0.0.11",
                "macos-x64",
            ),
            target(
                "soundlab-9.0.0-linux-x64.zip",
                "soundlab",
                "9.0.0",
                "linux-x64",
            ),
            private,
        ]
    }

    /// Scenario "Bản mới nhất trong kho phân phối": mỗi nền tảng lấy bản VietLauncher mới nhất (so
    /// theo semver: 0.0.10 mới hơn 0.0.9), trỏ tới tệp trong kho TUF; bỏ app khác và bản riêng tư.
    #[test]
    fn builds_point_to_the_latest_launcher_in_tuf() {
        let repo = repo();
        let b = builds(&repo);
        let platforms: Vec<_> = b.iter().map(|b| b.platform.as_str()).collect();
        assert_eq!(platforms, ["windows-x64", "macos-arm64", "macos-x64"]);
        let w = &repo[1];
        assert_eq!(b[0].url, format!("/tuf/targets/{}.{}", w.sha256, w.name));
        assert_eq!(b[0].label, "Windows (x64)");
        assert!(
            b[1].url.ends_with(".l-0.0.5-macos-arm64.zip"),
            "{}",
            b[1].url
        );
        assert_eq!(platform_label("linux-arm64"), "Linux (arm64)");
        // Kho rỗng hoặc chưa có kho: chưa có bản nào.
        assert!(builds(&[]).is_empty());
    }

    /// launch-upcoming-app, scenario "Không còn phần mềm sắp ra mắt" và "Còn phần mềm sắp ra mắt":
    /// header (menu chính và menu thu gọn, dùng chung `base.html`) theo cờ `upcoming::any()`.
    #[test]
    fn header_hides_upcoming_when_there_is_none() {
        let render = || {
            page(Lang::Vi, all(), Some("windows"), None)
                .render()
                .unwrap()
        };
        crate::upcoming::set_any(false);
        let html = render();
        crate::upcoming::set_any(true);
        assert!(!html.contains(r#"href="/upcoming""#), "{html}");
        assert!(html.contains(r#"href="/store""#));
        let html = render();
        assert_eq!(html.matches(r#"href="/upcoming""#).count(), 2, "{html}");
    }

    /// Scenario "Mã app sai dạng trên trang tải".
    #[test]
    fn rejects_bad_app_ids() {
        for ok in ["so-tay", "soundlab", "vn.feco.notes", "a_1"] {
            assert!(valid_app(ok), "{ok}");
        }
        for bad in [
            "",
            "../x",
            "a..b",
            "So-Tay",
            "-x",
            "x/y",
            "x%2Fy",
            "x?y",
            "x y",
            "javascript:alert(1)",
            &"a".repeat(64),
        ] {
            assert!(!valid_app(bad), "{bad}");
        }
    }
}
