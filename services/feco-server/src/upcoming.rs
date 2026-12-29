//! Phần mềm sắp ra mắt (spec app-catalog, "Phần mềm sắp ra mắt"): lưới logo ở phần đầu trang chủ
//! và trang giới thiệu `/upcoming/{id}`. Dữ liệu là các dòng `catalog_apps` có
//! `status = 'upcoming'`, nạp bằng `veco-catalog add-upcoming` (QUESTIONS 200, 201).
//!
//! Tính năng nằm trong `description` theo quy ước một phần nhỏ của Markdown:
//! - dòng `## Tên nhóm` mở một nhóm tính năng;
//! - dòng `- Tính năng: mô tả` là một tính năng (phần sau dấu `:` đầu tiên là mô tả, có thể không có);
//! - dòng khác là đoạn giới thiệu.
//!
//! Không nhận HTML: mọi chữ đều được Askama escape khi dựng trang.
//!
//! Ảnh chụp màn hình (tối đa [`MAX_SHOTS`]) nằm trong container Blob `screenshots` (thay đổi
//! screenshots-on-blob, khóa theo nội dung [`shot_key`]); bảng `catalog_upcoming_shots` chỉ giữ khóa,
//! loại, kích thước và chú thích. Ảnh nạp trước thay đổi đó còn nội dung trong cột `bytes`. Máy chủ
//! phục vụ cả hai ở `/upcoming/{id}/shots/{n}`, không nhúng ảnh từ trang ngoài. Bảng này cũng giữ ảnh
//! của app đã lên kệ (`veco-catalog set-screenshots`).

use std::sync::Arc;

use askama::Template;
use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
};
use feco_storage::{PutOptions, Store, CACHE_IMMUTABLE};
use serde::Deserialize;

use crate::{catalog, i18n::Lang, store::Db, AppState};

/// Giới hạn độ dài mô tả khi nạp (ký tự).
pub const MAX_DESCRIPTION: usize = 8000;
/// Số ảnh chụp màn hình tối đa mỗi phần mềm.
pub const MAX_SHOTS: usize = 8;
/// Dung lượng tối đa mỗi ảnh (byte); khớp ràng buộc trong migration 0029.
pub const MAX_SHOT_BYTES: usize = 2 * 1024 * 1024;
/// Cạnh dài nhất của ảnh (pixel).
pub const MAX_SHOT_PX: u32 = 4096;
/// Độ dài tối đa của chú thích ảnh (ký tự).
pub const MAX_SHOT_ALT: usize = 200;

/// Ảnh chụp màn hình (không kèm dữ liệu ảnh), dùng khi dựng trang.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shot {
    pub position: i16,
    /// Đường dẫn ảnh trên máy chủ, kèm `?v=` khi ảnh nằm trên Blob ([`shot_url`]).
    pub src: String,
    pub width: i32,
    pub height: i32,
    pub alt: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feature {
    pub title: String,
    pub desc: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Rỗng: tính năng chưa chia nhóm.
    pub name: String,
    pub items: Vec<Feature>,
}

#[derive(Debug, Clone)]
pub struct Product {
    pub slug: String,
    pub name: String,
    pub developer: String,
    /// Màu nền logo (#RRGGBB, DB đã kiểm tra), dùng cho bóng đổ.
    pub tint: String,
    /// Logo PNG base64 trong danh mục (app quản trị thêm, thay đổi admin-app-releases).
    pub icon: Option<String>,
    pub tagline: String,
    pub intro: Vec<String>,
    pub groups: Vec<Group>,
    pub shots: Vec<Shot>,
}

impl Product {
    /// Logo SVG đã thiết kế (assets/logos/upcoming), rồi logo PNG trong danh mục; app chưa có logo
    /// thì dùng ô chữ cái đầu.
    pub fn logo(&self) -> String {
        if let Some(svg) = logo_svg(&self.slug) {
            return svg.to_owned();
        }
        if self.icon.is_some() {
            return format!(
                "<svg aria-hidden=\"true\" focusable=\"false\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\">\
                 <image href=\"/store/{}/icon.png\" width=\"64\" height=\"64\"/></svg>",
                escape(&self.slug),
            );
        }
        let initial: String = self
            .name
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_else(|| "?".into());
        format!(
            "<svg aria-hidden=\"true\" focusable=\"false\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\">\
             <rect width=\"64\" height=\"64\" rx=\"14\" fill=\"{}\"/>\
             <text x=\"32\" y=\"43\" text-anchor=\"middle\" font-size=\"30\" font-weight=\"700\" fill=\"#FFF\" font-family=\"system-ui,sans-serif\">{}</text></svg>",
            if valid_tint(&self.tint) { &self.tint } else { "#475569" },
            escape(&initial),
        )
    }

    pub fn feature_count(&self) -> usize {
        self.groups.iter().map(|g| g.items.len()).sum()
    }
}

/// Logo PNG 128 px vẽ lại từ [`logo_svg`] (assets/logos/README.md), cho VietLauncher: launcher chỉ
/// vẽ được PNG (thay đổi launcher-store-sync). Cũng là logo của app khi ra mắt mà `app.json` không
/// có `icon_file` (thay đổi store-detail-like-upcoming).
pub fn logo_png(slug: &str) -> Option<&'static [u8]> {
    Some(match slug {
        "vietword" => include_bytes!("../../../assets/logos/upcoming/vietword-128.png"),
        "vietcell" => include_bytes!("../../../assets/logos/upcoming/vietcell-128.png"),
        "vietslide" => include_bytes!("../../../assets/logos/upcoming/vietslide-128.png"),
        "vietpdf" => include_bytes!("../../../assets/logos/upcoming/vietpdf-128.png"),
        "vietmail" => include_bytes!("../../../assets/logos/upcoming/vietmail-128.png"),
        "vietcalendar" => include_bytes!("../../../assets/logos/upcoming/vietcalendar-128.png"),
        "vietnotion" => include_bytes!("../../../assets/logos/upcoming/vietnotion-128.png"),
        "vietbrowser" => include_bytes!("../../../assets/logos/upcoming/vietbrowser-128.png"),
        _ => return None,
    })
}

pub fn logo_svg(slug: &str) -> Option<&'static str> {
    Some(match slug {
        "vietword" => include_str!("../../../assets/logos/upcoming/vietword.svg"),
        "vietcell" => include_str!("../../../assets/logos/upcoming/vietcell.svg"),
        "vietslide" => include_str!("../../../assets/logos/upcoming/vietslide.svg"),
        "vietpdf" => include_str!("../../../assets/logos/upcoming/vietpdf.svg"),
        "vietmail" => include_str!("../../../assets/logos/upcoming/vietmail.svg"),
        "vietcalendar" => include_str!("../../../assets/logos/upcoming/vietcalendar.svg"),
        "vietnotion" => include_str!("../../../assets/logos/upcoming/vietnotion.svg"),
        "vietbrowser" => include_str!("../../../assets/logos/upcoming/vietbrowser.svg"),
        _ => return None,
    })
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn valid_tint(t: &str) -> bool {
    t.len() == 7 && t.starts_with('#') && t[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Tách mô tả thành đoạn giới thiệu và các nhóm tính năng (xem đầu tệp).
pub fn parse_description(text: &str) -> (Vec<String>, Vec<Group>) {
    let mut intro: Vec<String> = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    let mut paragraph = String::new();
    let flush = |paragraph: &mut String, intro: &mut Vec<String>| {
        if !paragraph.is_empty() {
            intro.push(std::mem::take(paragraph));
        }
    };
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix("## ") {
            flush(&mut paragraph, &mut intro);
            groups.push(Group {
                name: name.trim().to_owned(),
                items: Vec::new(),
            });
        } else if let Some(item) = line.strip_prefix("- ") {
            flush(&mut paragraph, &mut intro);
            let (title, desc) = match item.split_once(':') {
                Some((t, d)) if !t.trim().is_empty() => (t.trim(), d.trim()),
                _ => (item.trim(), ""),
            };
            if title.is_empty() {
                continue;
            }
            if groups.is_empty() {
                groups.push(Group {
                    name: String::new(),
                    items: Vec::new(),
                });
            }
            groups.last_mut().expect("vừa thêm").items.push(Feature {
                title: title.to_owned(),
                desc: desc.to_owned(),
            });
        } else if line.is_empty() {
            flush(&mut paragraph, &mut intro);
        } else if groups.is_empty() {
            if !paragraph.is_empty() {
                paragraph.push(' ');
            }
            paragraph.push_str(line);
        }
        // Chữ thường nằm sau nhóm đầu tiên bị bỏ qua: quy ước chỉ có đoạn giới thiệu ở đầu.
    }
    flush(&mut paragraph, &mut intro);
    groups.retain(|g| !g.items.is_empty());
    (intro, groups)
}

/// Dữ liệu nạp vào (một phần tử của tệp JSON cho `veco-catalog add-upcoming`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpcomingInput {
    pub id: String,
    pub name: String,
    pub developer: String,
    /// Câu giới thiệu ngắn (tagline).
    pub summary: String,
    pub description: String,
    pub tint: String,
    pub sort_order: i32,
    /// Ảnh chụp màn hình, đường dẫn tương đối với tệp JSON. Không có trường này thì giữ ảnh cũ;
    /// mảng rỗng thì xóa hết ảnh.
    #[serde(default)]
    pub screenshots: Option<Vec<ShotInput>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShotInput {
    pub file: String,
    #[serde(default)]
    pub alt: String,
}

/// Ảnh đã đọc từ tệp, chờ lưu.
#[derive(Debug, Clone)]
pub struct ShotData {
    pub bytes: Vec<u8>,
    pub alt: String,
}

/// Nhận dạng ảnh theo nội dung (không tin đuôi tệp): trả kiểu MIME và kích thước.
pub fn sniff_image(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    let be16 = |i: usize| Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32);
    let le16 = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32);
    let le24 = |i: usize| {
        let x = b.get(i..i + 3)?;
        Some(x[0] as u32 | (x[1] as u32) << 8 | (x[2] as u32) << 16)
    };
    if b.starts_with(b"\x89PNG\r\n\x1a\n") && b.get(12..16) == Some(b"IHDR") {
        let w = u32::from_be_bytes(b.get(16..20)?.try_into().ok()?);
        let h = u32::from_be_bytes(b.get(20..24)?.try_into().ok()?);
        return Some(("image/png", w, h));
    }
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        return match b.get(12..16)? {
            b"VP8 " if b.get(23..26) == Some(&[0x9d, 0x01, 0x2a]) => {
                Some(("image/webp", le16(26)? & 0x3fff, le16(28)? & 0x3fff))
            }
            b"VP8L" if b.get(20) == Some(&0x2f) => {
                let x = u32::from_le_bytes(b.get(21..25)?.try_into().ok()?);
                Some(("image/webp", (x & 0x3fff) + 1, ((x >> 14) & 0x3fff) + 1))
            }
            b"VP8X" => Some(("image/webp", le24(24)? + 1, le24(27)? + 1)),
            _ => None,
        };
    }
    if b.starts_with(&[0xff, 0xd8]) {
        let mut i = 2;
        while i + 4 <= b.len() {
            if b[i] != 0xff {
                return None;
            }
            let marker = b[i + 1];
            if marker == 0xff {
                i += 1;
                continue;
            }
            if (0xd0..=0xd9).contains(&marker) || marker == 0x01 {
                i += 2;
                continue;
            }
            let len = be16(i + 2)? as usize;
            let sof = (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker);
            if sof {
                return Some(("image/jpeg", be16(i + 7)?, be16(i + 5)?));
            }
            if len < 2 {
                return None;
            }
            i += 2 + len;
        }
    }
    None
}

/// Kiểm tra một ảnh chụp màn hình: định dạng, dung lượng, kích thước, chú thích.
pub fn check_shot(shot: &ShotData) -> Result<(&'static str, u32, u32), String> {
    if shot.bytes.len() > MAX_SHOT_BYTES {
        return Err(format!(
            "ảnh lớn {} byte, tối đa {MAX_SHOT_BYTES} byte",
            shot.bytes.len()
        ));
    }
    let Some((mime, w, h)) = sniff_image(&shot.bytes) else {
        return Err("ảnh phải là PNG, JPEG hoặc WebP".into());
    };
    if !(1..=MAX_SHOT_PX).contains(&w) || !(1..=MAX_SHOT_PX).contains(&h) {
        return Err(format!(
            "ảnh {w}×{h} pixel, tối đa {MAX_SHOT_PX}×{MAX_SHOT_PX}"
        ));
    }
    if shot.alt.chars().count() > MAX_SHOT_ALT || shot.alt.contains('<') {
        return Err(format!(
            "chú thích ảnh tối đa {MAX_SHOT_ALT} ký tự, không chứa HTML"
        ));
    }
    Ok((mime, w, h))
}

#[derive(Debug, thiserror::Error)]
pub enum UpcomingError {
    #[error("{0}")]
    Invalid(String),
    #[error("app {0} đã có trong Store (không còn ở trạng thái sắp ra mắt), không ghi đè")]
    AlreadyReleased(String),
    #[error("không lưu được ảnh lên nơi lưu ảnh: {0}")]
    Storage(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

fn validate(a: &UpcomingInput) -> Result<(), UpcomingError> {
    let bad = |m: String| Err(UpcomingError::Invalid(m));
    let id_ok = !a.id.is_empty()
        && a.id.len() <= 63
        && a.id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
        && a.id
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric());
    if !id_ok {
        return bad(format!("id không hợp lệ: {:?}", a.id));
    }
    if a.name.trim().is_empty() || a.developer.trim().is_empty() || a.summary.trim().is_empty() {
        return bad(format!("{}: thiếu name, developer hoặc summary", a.id));
    }
    if !valid_tint(&a.tint) {
        return bad(format!("{}: tint phải dạng #RRGGBB", a.id));
    }
    if a.description.chars().count() > MAX_DESCRIPTION {
        return bad(format!(
            "{}: description dài quá {MAX_DESCRIPTION} ký tự",
            a.id
        ));
    }
    if a.description.contains('<') {
        return bad(format!("{}: description không được chứa HTML", a.id));
    }
    if parse_description(&a.description).1.is_empty() {
        return bad(format!(
            "{}: description chưa có tính năng nào (dòng \"- ...\")",
            a.id
        ));
    }
    Ok(())
}

/// Dữ liệu của khu ảnh chụp màn hình dùng chung (`shots_gallery.html`): trang sắp ra mắt và trang chi
/// tiết app (thay đổi store-detail-like-upcoming).
#[derive(Debug, Clone, Default)]
pub struct Gallery {
    /// Tên app, cho nhãn của khu ảnh.
    pub name: String,
    pub shots: Vec<Shot>,
}

/// Khu ảnh của một app đã lên kệ từ danh sách đường dẫn ảnh (`catalog_apps.screenshots`). Ảnh nằm
/// trong bảng ảnh của app (`/upcoming/<app>/shots/<n>`) lấy kích thước và chú thích từ bảng; ảnh ở
/// địa chỉ khác dùng kích thước mặc định, không có chú thích.
pub async fn gallery_for(db: &Db, app: &str, name: &str, urls: &[String]) -> sqlx::Result<Gallery> {
    let rows: Vec<(i16, i32, i32, String)> = sqlx::query_as(
        "SELECT position, width, height, alt FROM catalog_upcoming_shots WHERE app_id = $1",
    )
    .bind(app)
    .fetch_all(db)
    .await?;
    let prefix = format!("/upcoming/{app}/shots/");
    let shots = urls
        .iter()
        .enumerate()
        .map(|(i, url)| {
            let row = url
                .strip_prefix(&prefix)
                .and_then(|rest| rest.split('?').next())
                .and_then(|n| n.parse::<i16>().ok())
                .and_then(|n| rows.iter().find(|r| r.0 == n));
            Shot {
                position: i as i16,
                src: url.clone(),
                width: row.map_or(1600, |r| r.1),
                height: row.map_or(1000, |r| r.2),
                alt: row.map(|r| r.3.clone()).unwrap_or_default(),
            }
        })
        .collect();
    Ok(Gallery {
        name: name.to_owned(),
        shots,
    })
}

/// Đường dẫn một ảnh chụp màn hình trên máy chủ. `sha256` (ảnh trên Blob) thêm `?v=` 8 ký tự đầu để
/// trình duyệt giữ ảnh lâu: nội dung theo khóa băm nên không đổi (design D3).
pub fn shot_url(app: &str, position: i16, sha256: Option<&str>) -> String {
    match sha256.and_then(|s| s.get(..8)) {
        Some(v) => format!("/upcoming/{app}/shots/{position}?v={v}"),
        None => format!("/upcoming/{app}/shots/{position}"),
    }
}

/// Khóa blob của một ảnh: `<app>/<sha256>.<đuôi theo loại>` (design D2).
pub fn shot_key(app: &str, sha256: &str, mime: &str) -> String {
    let ext = match mime {
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        _ => "png",
    };
    format!("{app}/{sha256}.{ext}")
}

/// Ảnh đã kiểm và đã lưu lên nơi lưu ảnh, chờ ghi vào CSDL.
#[derive(Debug, Clone)]
pub struct SavedShot {
    pub mime: &'static str,
    pub width: i32,
    pub height: i32,
    pub alt: String,
    pub key: String,
    pub sha256: String,
}

/// Kiểm mọi ảnh trước (một ảnh lỗi thì không lưu ảnh nào), rồi lưu từng ảnh lên `store` theo khóa
/// [`shot_key`]. Ảnh đã có (cùng nội dung) thì không ghi lại.
pub async fn save_shots(
    store: &Arc<dyn Store>,
    app: &str,
    shots: &[ShotData],
) -> Result<Vec<SavedShot>, UpcomingError> {
    if shots.len() > MAX_SHOTS {
        return Err(UpcomingError::Invalid(format!(
            "{app}: tối đa {MAX_SHOTS} ảnh chụp màn hình"
        )));
    }
    let mut checked = Vec::with_capacity(shots.len());
    for (i, shot) in shots.iter().enumerate() {
        let (mime, w, h) = check_shot(shot)
            .map_err(|e| UpcomingError::Invalid(format!("{app}: ảnh {}: {e}", i + 1)))?;
        checked.push((mime, w, h, shot));
    }
    let mut saved = Vec::with_capacity(checked.len());
    for (mime, w, h, shot) in checked {
        let sha256 = feco_storage::sha256_hex(&shot.bytes);
        let key = shot_key(app, &sha256, mime);
        let opts = PutOptions {
            cache_control: Some(CACHE_IMMUTABLE.to_owned()),
            sha256: Some(sha256.clone()),
        };
        match store.put_new(&key, shot.bytes.clone().into(), &opts).await {
            Ok(_) | Err(feco_storage::Error::AlreadyExists(_)) => {}
            Err(e) => return Err(UpcomingError::Storage(format!("{key}: {e}"))),
        }
        saved.push(SavedShot {
            mime,
            width: w as i32,
            height: h as i32,
            alt: shot.alt.trim().to_owned(),
            key,
            sha256,
        });
    }
    Ok(saved)
}

/// Thay toàn bộ ảnh của `app` trong CSDL (trong giao dịch của người gọi); trả đường dẫn các ảnh.
async fn replace_shots(
    tx: &mut sqlx::PgConnection,
    app: &str,
    saved: &[SavedShot],
) -> sqlx::Result<Vec<String>> {
    sqlx::query("DELETE FROM catalog_upcoming_shots WHERE app_id = $1")
        .bind(app)
        .execute(&mut *tx)
        .await?;
    let mut urls = Vec::with_capacity(saved.len());
    for (position, s) in saved.iter().enumerate() {
        let position = position as i16;
        sqlx::query(
            "INSERT INTO catalog_upcoming_shots
                 (app_id, position, mime, width, height, alt, blob_key, sha256)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(app)
        .bind(position)
        .bind(s.mime)
        .bind(s.width)
        .bind(s.height)
        .bind(&s.alt)
        .bind(&s.key)
        .bind(&s.sha256)
        .execute(&mut *tx)
        .await?;
        urls.push(shot_url(app, position, Some(&s.sha256)));
    }
    Ok(urls)
}

/// Thay ảnh chụp màn hình của một app đã lên kệ hay sắp ra mắt (`veco-catalog set-screenshots`,
/// thay đổi screenshots-on-blob): chỉ đổi ảnh, không đổi thông tin khác. Danh sách rỗng là xóa ảnh.
/// Trả số ảnh.
pub async fn set_screenshots(
    db: &Db,
    cache: &catalog::Cache,
    store: &Arc<dyn Store>,
    app: &str,
    shots: &[ShotData],
) -> Result<usize, UpcomingError> {
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM catalog_apps WHERE id = $1")
            .bind(app)
            .fetch_optional(db)
            .await?;
    match status.as_deref() {
        None => {
            return Err(UpcomingError::Invalid(format!(
                "app {app} không có trong danh mục"
            )))
        }
        Some("removed") => {
            return Err(UpcomingError::Invalid(format!(
                "app {app} đã bị gỡ khỏi danh mục"
            )))
        }
        _ => {}
    }
    let saved = save_shots(store, app, shots).await?;
    let mut tx = db.begin().await?;
    let urls = replace_shots(&mut tx, app, &saved).await?;
    sqlx::query("UPDATE catalog_apps SET screenshots = $2, updated_at = now() WHERE id = $1")
        .bind(app)
        .bind(&urls)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    cache.clear();
    Ok(saved.len())
}

/// Thêm hoặc cập nhật một phần mềm sắp ra mắt. Không ghi đè app đã phát hành.
///
/// `shots`: `None` giữ ảnh cũ, `Some` thay toàn bộ ảnh (theo thứ tự), lưu lên `store`.
pub async fn upsert(
    db: &Db,
    cache: &catalog::Cache,
    store: &Arc<dyn Store>,
    a: &UpcomingInput,
    shots: Option<&[ShotData]>,
) -> Result<(), UpcomingError> {
    validate(a)?;
    let saved = match shots {
        Some(shots) => Some(save_shots(store, &a.id, shots).await?),
        None => None,
    };
    let mut tx = db.begin().await?;
    let search_text = catalog::normalize(&format!(
        "{} {} {} {}",
        a.name, a.summary, a.description, a.developer
    ));
    let n = sqlx::query(
        "INSERT INTO catalog_apps (id, client_id, name, developer, developer_verified, first_party,
             summary, description, license, search_text, status, tint, sort_order)
         VALUES ($1, '', $2, $3, true, true, $4, $5, '', $6, 'upcoming', $7, $8)
         ON CONFLICT (id) DO UPDATE SET name = $2, developer = $3, summary = $4, description = $5,
             search_text = $6, tint = $7, sort_order = $8, updated_at = now()
         WHERE catalog_apps.status = 'upcoming'",
    )
    .bind(&a.id)
    .bind(a.name.trim())
    .bind(a.developer.trim())
    .bind(a.summary.trim())
    .bind(&a.description)
    .bind(search_text)
    .bind(&a.tint)
    .bind(a.sort_order)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if n == 0 {
        return Err(UpcomingError::AlreadyReleased(a.id.clone()));
    }
    if let Some(saved) = &saved {
        replace_shots(&mut tx, &a.id, saved).await?;
    }
    tx.commit().await?;
    cache.clear();
    refresh_any(db).await;
    Ok(())
}

/// Còn phần mềm sắp ra mắt nào không, để header ẩn mục "Sắp ra mắt" khi trống (thay đổi
/// launch-upcoming-app). Mặc định `true`: chưa đọc được danh mục thì vẫn hiện mục này.
static ANY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Header có mục "Sắp ra mắt" không (đọc trong `base.html`).
pub fn any() -> bool {
    ANY.load(std::sync::atomic::Ordering::Relaxed)
}

/// Đặt cờ của [`any`] (máy chủ và test).
pub fn set_any(value: bool) {
    ANY.store(value, std::sync::atomic::Ordering::Relaxed);
}

/// Đọc lại cờ của [`any`] từ CSDL. Gọi khi khởi động, mỗi phút (thay đổi từ `veco-catalog` ở tiến
/// trình khác), sau khi nạp và sau khi ra mắt. Lỗi CSDL thì giữ giá trị cũ.
pub async fn refresh_any(db: &Db) {
    match sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM catalog_apps WHERE status = 'upcoming')",
    )
    .fetch_one(db)
    .await
    {
        Ok(value) => set_any(value),
        Err(e) => tracing::warn!(error = %e, "không đọc được phần mềm sắp ra mắt cho header"),
    }
}

/// Các phần mềm sắp ra mắt, theo thứ tự ưu tiên.
pub async fn list(db: &Db) -> sqlx::Result<Vec<Product>> {
    type Row = (
        String,
        String,
        String,
        Option<String>,
        String,
        String,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, name, developer, tint, summary, description, icon FROM catalog_apps
         WHERE status = 'upcoming' ORDER BY sort_order NULLS LAST, name, id",
    )
    .fetch_all(db)
    .await?;
    let shot_rows: Vec<(String, i16, i32, i32, String, Option<String>)> = sqlx::query_as(
        "SELECT s.app_id, s.position, s.width, s.height, s.alt, s.sha256 FROM catalog_upcoming_shots s
         JOIN catalog_apps a ON a.id = s.app_id
         WHERE a.status = 'upcoming' ORDER BY s.app_id, s.position",
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(slug, name, developer, tint, tagline, description, icon)| {
                let (intro, groups) = parse_description(&description);
                let shots = shot_rows
                    .iter()
                    .filter(|r| r.0 == slug)
                    .map(|(_, position, width, height, alt, sha256)| Shot {
                        position: *position,
                        src: shot_url(&slug, *position, sha256.as_deref()),
                        width: *width,
                        height: *height,
                        alt: alt.clone(),
                    })
                    .collect();
                Product {
                    slug,
                    name,
                    developer,
                    tint: tint.unwrap_or_else(|| "#475569".into()),
                    icon,
                    tagline,
                    intro,
                    groups,
                    shots,
                }
            },
        )
        .collect())
}

/// Phần mềm sắp ra mắt khớp bộ lọc của Store. Chúng chưa có nền tảng, giá hay nhóm, nên khi lọc
/// theo nhóm, nền tảng hoặc giá thì không có phần mềm nào; tìm theo chữ không phân biệt dấu trên
/// tên, nhà phát triển, câu giới thiệu và tính năng.
pub fn matching(all: Vec<Product>, f: &catalog::Filters) -> Vec<Product> {
    let set = |o: &Option<String>| o.as_deref().is_some_and(|v| !v.is_empty());
    if set(&f.category) || set(&f.os) || f.price.is_some() {
        return Vec::new();
    }
    let words: Vec<String> =
        f.q.as_deref()
            .map(catalog::normalize)
            .unwrap_or_default()
            .split(' ')
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect();
    all.into_iter()
        .filter(|p| {
            if words.is_empty() {
                return true;
            }
            let mut text = format!(
                "{} {} {} {}",
                p.name,
                p.developer,
                p.tagline,
                p.intro.join(" ")
            );
            for g in &p.groups {
                text.push(' ');
                text.push_str(&g.name);
                for f in &g.items {
                    text.push(' ');
                    text.push_str(&f.title);
                    text.push(' ');
                    text.push_str(&f.desc);
                }
            }
            let text = catalog::normalize(&text);
            words.iter().all(|w| text.contains(w.as_str()))
        })
        .collect()
}

/// Như [`list`], nhưng lỗi DB chỉ ghi log và trả danh sách rỗng (trang chủ vẫn hiện).
pub async fn list_or_empty(db: &Db) -> Vec<Product> {
    list(db).await.unwrap_or_else(|e| {
        tracing::error!(error = %e, "không đọc được danh sách phần mềm sắp ra mắt");
        Vec::new()
    })
}

/// Như [`list_or_empty`], bỏ các phần mềm bị ẩn trên máy chủ này ([`AppState::app_hidden`]).
pub async fn visible(state: &AppState) -> Vec<Product> {
    let mut all = list_or_empty(&state.db).await;
    all.retain(|p| !state.app_hidden(&p.slug));
    all
}

/// GET /upcoming/{slug}/shots/{n} (công khai): một ảnh chụp màn hình. Phục vụ cả app đã ra mắt:
/// trang Store của nó dùng các địa chỉ này khi `app.json` không khai báo ảnh
/// (`catalog::launch_in`, thay đổi launch-upcoming-app), nên không bỏ route khi còn app dùng.
///
/// Ảnh trên Blob (có `blob_key`) được đọc theo luồng từ container `screenshots`; ảnh cũ đọc từ cột
/// `bytes`. `?v=` khớp SHA-256 của ảnh thì trình duyệt giữ ảnh một năm (design D3).
pub async fn shot(
    State(state): State<Arc<AppState>>,
    Path((slug, n)): Path<(String, String)>,
    Query(q): Query<ShotQuery>,
) -> Response {
    let Ok(position) = n.parse::<i16>() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    type Row = (String, Option<Vec<u8>>, Option<String>, Option<String>);
    let row: Result<Option<Row>, _> = sqlx::query_as(
        "SELECT s.mime, s.bytes, s.blob_key, s.sha256 FROM catalog_upcoming_shots s
         JOIN catalog_apps a ON a.id = s.app_id
         WHERE s.app_id = $1 AND s.position = $2 AND a.status IN ('upcoming', 'listed')",
    )
    .bind(&slug)
    .bind(position)
    .fetch_optional(&state.db)
    .await;
    let (mime, bytes, key, sha256) = match row {
        Ok(Some(row)) => row,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::error!(error = %e, "không đọc được ảnh chụp màn hình");
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
    };
    let versioned = match (&q.v, &sha256) {
        (Some(v), Some(sha)) => v.len() == 8 && sha.starts_with(v.as_str()),
        _ => false,
    };
    let cache = if versioned {
        CACHE_IMMUTABLE
    } else {
        "public, max-age=300"
    };
    let headers = [
        (header::CONTENT_TYPE, mime),
        (header::CACHE_CONTROL, cache.to_owned()),
    ];
    if let Some(bytes) = bytes {
        return (headers, bytes).into_response();
    }
    let Some(key) = key else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match crate::storage::screenshots_store(&state)
        .get_stream(&key)
        .await
    {
        Ok(Some(stream)) => (headers, Body::from_stream(stream)).into_response(),
        Ok(None) => {
            tracing::error!(%key, "thiếu ảnh chụp màn hình trên nơi lưu ảnh");
            StatusCode::NOT_FOUND.into_response()
        }
        Err(e) => {
            tracing::error!(error = %e, %key, "không đọc được ảnh chụp màn hình từ nơi lưu ảnh");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

/// Tham số của [`shot`]: `v` là 8 ký tự đầu SHA-256 của ảnh ([`shot_url`]).
#[derive(Debug, Default, Deserialize)]
pub struct ShotQuery {
    v: Option<String>,
}

/// Một phần mềm sắp ra mắt cho VietLauncher (`GET /v1/upcoming`): cùng danh sách và thứ tự với
/// trang chủ và `/upcoming` trên web (thay đổi launcher-store-sync).
pub fn api_entry(base: &url::Url, p: &Product) -> serde_json::Value {
    use base64::Engine;
    serde_json::json!({
        "slug": p.slug,
        "name": p.name,
        "developer": p.developer,
        "tagline": p.tagline,
        "tint": if valid_tint(&p.tint) { p.tint.as_str() } else { "#475569" },
        "url": base.join(&format!("upcoming/{}", p.slug)).map(|u| u.to_string()).ok(),
        "icon": logo_png(&p.slug)
            .map(|b| base64::engine::general_purpose::STANDARD.encode(b))
            .or_else(|| p.icon.clone()),
        // Trang giới thiệu trong VietLauncher: đoạn giới thiệu, tính năng và ảnh chụp màn hình
        // (ảnh phục vụ từ chính máy chủ, như trang web).
        "intro": p.intro,
        "features": p
            .groups
            .iter()
            .flat_map(|g| {
                g.items.iter().map(|f| {
                    serde_json::json!({ "group": g.name, "title": f.title, "desc": f.desc })
                })
            })
            .collect::<Vec<_>>(),
        "shots": p
            .shots
            .iter()
            .filter_map(|s| {
                base.join(s.src.trim_start_matches('/'))
                    .map(|u| u.to_string())
                    .ok()
            })
            .collect::<Vec<_>>(),
    })
}

/// GET /v1/upcoming (công khai): phần mềm sắp ra mắt cho VietLauncher.
pub async fn api_list(State(state): State<Arc<AppState>>) -> Response {
    match list(&state.db).await {
        Ok(products) => axum::Json(serde_json::json!({
            "apps": products
                .iter()
                .map(|p| api_entry(&state.public_url, p))
                .collect::<Vec<_>>(),
        }))
        .into_response(),
        Err(e) => {
            tracing::error!(error = %e, "không đọc được phần mềm sắp ra mắt");
            crate::api::api_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "temporarily_unavailable",
                "The service is temporarily unavailable.",
                "Dịch vụ đang tạm gián đoạn.",
            )
        }
    }
}

#[derive(Template)]
#[template(path = "upcoming.html")]
struct UpcomingPage {
    i18n: Lang,
    p: Product,
    others: Vec<Product>,
    gallery: Gallery,
}

#[derive(Template)]
#[template(path = "upcoming_index.html")]
struct UpcomingIndex {
    i18n: Lang,
    /// App đầu tiên (theo thứ tự ưu tiên) có ảnh chụp màn hình: khung nổi bật ở đầu trang.
    spotlight: Option<Product>,
    /// Các app còn lại, giữ thứ tự ưu tiên.
    products: Vec<Product>,
    total: usize,
    features: usize,
}

/// GET /upcoming (công khai): mọi phần mềm sắp ra mắt, theo thứ tự ưu tiên.
pub async fn index(State(state): State<Arc<AppState>>, lang: Lang) -> Response {
    match list(&state.db).await {
        Ok(products) => render_index(lang, products),
        Err(e) => {
            tracing::error!(error = %e, "không đọc được phần mềm sắp ra mắt");
            (StatusCode::SERVICE_UNAVAILABLE, lang.t("error.unavailable")).into_response()
        }
    }
}

fn render_index(lang: Lang, mut products: Vec<Product>) -> Response {
    let total = products.len();
    let features = products.iter().map(Product::feature_count).sum();
    let spotlight = products
        .iter()
        .position(|p| !p.shots.is_empty())
        .map(|i| products.remove(i));
    match (UpcomingIndex {
        i18n: lang,
        spotlight,
        products,
        total,
        features,
    })
    .render()
    {
        Ok(h) => Html(h).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "lỗi dựng trang");
            (StatusCode::INTERNAL_SERVER_ERROR, lang.t("error.render")).into_response()
        }
    }
}

/// GET /upcoming/{slug} (công khai). Phần mềm đã ra mắt thì chuyển hướng `308` tới trang Store của
/// nó, để liên kết đã chia sẻ vẫn dùng được (thay đổi launch-upcoming-app, design D5).
pub async fn show(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
    lang: Lang,
) -> Response {
    let all = match list(&state.db).await {
        Ok(all) => all,
        Err(e) => {
            tracing::error!(error = %e, "không đọc được phần mềm sắp ra mắt");
            return (StatusCode::SERVICE_UNAVAILABLE, lang.t("error.unavailable")).into_response();
        }
    };
    if !all.iter().any(|p| p.slug == slug) {
        if let Some(to) = launched(&state.db, &slug).await {
            return axum::response::Redirect::permanent(&to).into_response();
        }
    }
    render(lang, &slug, all)
}

/// Trang Store của `slug` nếu app đó đang hiện trong Store. Mã sai dạng thì không truy vấn.
async fn launched(db: &Db, slug: &str) -> Option<String> {
    if !feco_manifest::valid_app_id(slug) || slug.contains("..") {
        return None;
    }
    match catalog::detail(db, slug).await {
        Ok(Some(_)) => Some(format!("/store/{slug}")),
        Ok(None) => None,
        Err(e) => {
            tracing::warn!(error = %e, "không đọc được app cho chuyển hướng /upcoming");
            None
        }
    }
}

fn render(lang: Lang, slug: &str, all: Vec<Product>) -> Response {
    let (mine, others): (Vec<Product>, Vec<Product>) =
        all.into_iter().partition(|p| p.slug == slug);
    let Some(p) = mine.into_iter().next() else {
        return (StatusCode::NOT_FOUND, lang.t("error.not_found")).into_response();
    };
    let gallery = Gallery {
        name: p.name.clone(),
        shots: p.shots.clone(),
    };
    match (UpcomingPage {
        i18n: lang,
        p,
        others,
        gallery,
    })
    .render()
    {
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

    const BROWSER: &str = "Duyệt web nhanh, chặn quảng cáo.\n\n## Riêng tư và bảo mật\n\
        - Cửa sổ ẩn danh\n- Quản lý quyền từng trang: Camera, micro, vị trí\n\n\
        ## Tích hợp Store\n- Tự cập nhật: Qua VietLauncher: không hỏi lại\n";

    fn product(slug: &str, name: &str, description: &str) -> Product {
        let (intro, groups) = parse_description(description);
        Product {
            slug: slug.into(),
            name: name.into(),
            developer: "VietSoft".into(),
            tint: "#2865F6".into(),
            icon: None,
            tagline: "Trình duyệt web".into(),
            intro,
            groups,
            shots: Vec::new(),
        }
    }

    /// launcher-store-sync: VietLauncher nhận cùng phần mềm sắp ra mắt với web, kèm logo PNG.
    #[test]
    fn api_entry_for_the_launcher() {
        use base64::Engine;
        let base = url::Url::parse("https://store.example/").unwrap();
        let v = api_entry(&base, &product("vietbrowser", "VietBrowser", BROWSER));
        assert_eq!(v["slug"], "vietbrowser");
        assert_eq!(v["name"], "VietBrowser");
        assert_eq!(v["developer"], "VietSoft");
        assert_eq!(v["tagline"], "Trình duyệt web");
        assert_eq!(v["tint"], "#2865F6");
        assert_eq!(v["url"], "https://store.example/upcoming/vietbrowser");
        let png = base64::engine::general_purpose::STANDARD
            .decode(v["icon"].as_str().unwrap())
            .unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        assert_eq!(sniff_image(&png).map(|(_, w, h)| (w, h)), Some((128, 128)));
        // Chưa có logo thiết kế: không có icon (launcher vẽ ô chữ cái), màu sai thì dùng màu mặc định.
        // Trang giới thiệu trong launcher: giới thiệu, tính năng, địa chỉ ảnh trên chính máy chủ.
        assert_eq!(v["intro"][0], "Duyệt web nhanh, chặn quảng cáo.");
        assert!(v["features"].as_array().is_some_and(|f| !f.is_empty()));
        assert!(v["features"][0]["title"]
            .as_str()
            .is_some_and(|t| !t.is_empty()));
        assert!(v["features"][0]["group"].is_string());
        assert!(v["features"][0]["desc"].is_string());
        assert_eq!(v["shots"], serde_json::json!([]));
        let mut shot = product("vietbrowser", "VietBrowser", BROWSER);
        shot.shots = vec![Shot {
            position: 0,
            src: shot_url("vietbrowser", 0, None),
            width: 1280,
            height: 800,
            alt: String::new(),
        }];
        assert_eq!(
            api_entry(&base, &shot)["shots"],
            serde_json::json!(["https://store.example/upcoming/vietbrowser/shots/0"])
        );
        let mut other = product("vietchat", "VietChat", BROWSER);
        other.tint = "red".into();
        let v = api_entry(&base, &other);
        assert!(v["icon"].is_null());
        assert_eq!(v["tint"], "#475569");
    }

    #[test]
    fn description_splits_into_intro_groups_and_features() {
        let (intro, groups) = parse_description(BROWSER);
        assert_eq!(intro, ["Duyệt web nhanh, chặn quảng cáo."]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].name, "Riêng tư và bảo mật");
        assert_eq!(
            groups[0].items,
            [
                Feature {
                    title: "Cửa sổ ẩn danh".into(),
                    desc: String::new()
                },
                Feature {
                    title: "Quản lý quyền từng trang".into(),
                    desc: "Camera, micro, vị trí".into()
                },
            ]
        );
        // Chỉ dấu ":" đầu tiên tách tên và mô tả.
        assert_eq!(groups[1].items[0].desc, "Qua VietLauncher: không hỏi lại");
    }

    #[test]
    fn features_without_groups_go_into_one_unnamed_group() {
        let (intro, groups) =
            parse_description("Giới thiệu\ndòng hai\n\n- Bảng: Chèn bảng\n- Ảnh\n");
        assert_eq!(intro, ["Giới thiệu dòng hai"]);
        assert_eq!(groups.len(), 1);
        assert!(groups[0].name.is_empty());
        assert_eq!(groups[0].items.len(), 2);
    }

    fn input() -> UpcomingInput {
        UpcomingInput {
            id: "vietbrowser".into(),
            name: "VietBrowser".into(),
            developer: "VietSoft".into(),
            summary: "Trình duyệt web".into(),
            description: BROWSER.into(),
            tint: "#64E5BE".into(),
            sort_order: 8,
            screenshots: None,
        }
    }

    #[test]
    fn input_is_validated() {
        assert!(validate(&input()).is_ok());
        for broken in [
            UpcomingInput {
                id: "Viet Browser".into(),
                ..input()
            },
            UpcomingInput {
                tint: "red".into(),
                ..input()
            },
            UpcomingInput {
                summary: " ".into(),
                ..input()
            },
            UpcomingInput {
                description: "Chỉ có giới thiệu".into(),
                ..input()
            },
            UpcomingInput {
                description: format!("{BROWSER}- <script>x</script>"),
                ..input()
            },
            UpcomingInput {
                description: format!("{BROWSER}{}", "a".repeat(MAX_DESCRIPTION)),
                ..input()
            },
        ] {
            assert!(validate(&broken).is_err(), "{broken:?}");
        }
    }

    #[test]
    fn designed_logos_are_used_and_others_get_an_escaped_initial() {
        assert!(product("vietpdf", "VietPDF", BROWSER)
            .logo()
            .starts_with("<svg"));
        let logo = product("khac", "<b>x", BROWSER).logo();
        assert!(logo.contains(">B</text>"), "{logo}");
        assert!(!logo.contains("<b>"));
        // Logo quản trị đã tải lên (thay đổi admin-app-releases).
        let mut with_icon = product("khac", "Khác", BROWSER);
        with_icon.icon = Some("iVBO".into());
        assert!(with_icon.logo().contains("/store/khac/icon.png"));
        let base = url::Url::parse("https://store.example/").unwrap();
        assert_eq!(api_entry(&base, &with_icon)["icon"], "iVBO");
    }

    #[tokio::test]
    async fn page_shows_grouped_features_and_links_to_the_others() {
        let all = vec![
            product("vietpdf", "VietPDF", "Đọc PDF.\n- Xem, ghi chú PDF\n"),
            product("vietbrowser", "VietBrowser", BROWSER),
        ];
        let res = render(Lang::Vi, "vietbrowser", all.clone());
        assert_eq!(res.status(), StatusCode::OK);
        let html = body(res).await;
        assert!(html.contains("<h1 id=\"up-title\">VietBrowser</h1>"));
        assert!(html.contains("Sắp ra mắt"));
        assert!(html.contains("<h3>Riêng tư và bảo mật</h3>"));
        assert!(html.contains("<b>Quản lý quyền từng trang</b><span>Camera, micro, vị trí</span>"));
        assert!(html.contains("<b>Cửa sổ ẩn danh</b></div>"));
        assert!(html.contains("href=\"/upcoming/vietpdf\""));
        assert!(!html.contains("href=\"/upcoming/vietbrowser\""));
        assert_eq!(
            render(Lang::Vi, "khong-co", all).status(),
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn index_lists_every_upcoming_app_in_order() {
        let all = vec![
            product("vietpdf", "VietPDF", "Đọc PDF.\n- Xem, ghi chú PDF\n"),
            product("vietbrowser", "VietBrowser", BROWSER),
        ];
        let html = body(render_index(Lang::Vi, all)).await;
        let pdf = html.find("href=\"/upcoming/vietpdf\"").expect("có VietPDF");
        let browser = html
            .find("href=\"/upcoming/vietbrowser\"")
            .expect("có VietBrowser");
        assert!(pdf < browser, "giữ thứ tự ưu tiên");
        assert!(html.contains("<b>3</b> tính năng dự kiến"));
        assert!(html.contains("<b>3</b> tính năng dự kiến"));
        // Không app nào có ảnh: không có khung nổi bật, lưới có đủ app.
        assert!(!html.contains(r#"<article class="upx-spot""#));
        assert!(html.contains("Duyệt web nhanh, chặn quảng cáo."));

        let empty = body(render_index(Lang::Vi, Vec::new())).await;
        assert!(empty.contains("Chưa có phần mềm nào sắp ra mắt."));
    }

    /// App đầu tiên có ảnh chụp màn hình lên khung nổi bật (ảnh vị trí 0) và không lặp lại trong
    /// lưới; các app khác giữ thứ tự ưu tiên.
    #[tokio::test]
    async fn index_spotlights_the_first_app_with_screenshots() {
        let mut browser = product("vietbrowser", "VietBrowser", BROWSER);
        browser.shots = vec![Shot {
            position: 0,
            src: shot_url("vietbrowser", 0, None),
            width: 1280,
            height: 800,
            alt: String::new(),
        }];
        let all = vec![
            product("vietpdf", "VietPDF", "Đọc PDF.\n- Xem, ghi chú PDF\n"),
            browser,
            product("vietmail", "VietMail", "Thư.\n- Hộp thư\n"),
        ];
        let html = body(render_index(Lang::Vi, all)).await;
        assert!(
            html.contains(r#"<img src="/upcoming/vietbrowser/shots/0" width="1280" height="800""#)
        );
        assert_eq!(
            html.matches("href=\"/upcoming/vietbrowser\"").count(),
            2,
            "nút và ảnh, không có thẻ trong lưới"
        );
        let pdf = html.find("href=\"/upcoming/vietpdf\"").unwrap();
        let mail = html.find("href=\"/upcoming/vietmail\"").unwrap();
        assert!(pdf < mail);
        assert!(html.contains("Các phần mềm sắp ra mắt khác"));
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend_from_slice(&w.to_be_bytes());
        b.extend_from_slice(&h.to_be_bytes());
        b.extend_from_slice(&[8, 6, 0, 0, 0]);
        b
    }

    #[test]
    fn images_are_recognised_by_content_not_name() {
        assert_eq!(sniff_image(&png(1280, 800)), Some(("image/png", 1280, 800)));
        // JPEG: SOI, APP0 (độ dài 16), SOF0 khai 600×400.
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10];
        jpeg.extend_from_slice(&[0; 14]);
        jpeg.extend_from_slice(&[0xff, 0xc0, 0x00, 0x11, 0x08, 0x01, 0x90, 0x02, 0x58, 0x03]);
        assert_eq!(sniff_image(&jpeg), Some(("image/jpeg", 600, 400)));
        // WebP mở rộng (VP8X): kích thước lưu trừ 1.
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
        webp.extend_from_slice(&[0xff, 0x04, 0x00, 0x1f, 0x03, 0x00]);
        assert_eq!(sniff_image(&webp), Some(("image/webp", 1280, 800)));
        // WebP không nén mất dữ liệu (VP8L).
        let x: u32 = (1280 - 1) | ((800 - 1) << 14);
        let mut lossless = b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2f".to_vec();
        lossless.extend_from_slice(&x.to_le_bytes());
        assert_eq!(sniff_image(&lossless), Some(("image/webp", 1280, 800)));
        for bad in [
            &b"<svg onload=alert(1)>"[..],
            b"GIF89a",
            b"\x89PNG",
            b"",
            &[0xff, 0xd8, 0x00],
        ] {
            assert_eq!(sniff_image(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn screenshots_are_limited() {
        let ok = ShotData {
            bytes: png(1280, 800),
            alt: "Màn hình chính".into(),
        };
        assert_eq!(check_shot(&ok), Ok(("image/png", 1280, 800)));
        for (bad, why) in [
            (
                ShotData {
                    bytes: png(5000, 800),
                    ..ok.clone()
                },
                "quá rộng",
            ),
            (
                ShotData {
                    bytes: png(0, 800),
                    ..ok.clone()
                },
                "rộng 0",
            ),
            (
                ShotData {
                    bytes: b"GIF89a".to_vec(),
                    ..ok.clone()
                },
                "GIF",
            ),
            (
                ShotData {
                    alt: "<b>x</b>".into(),
                    ..ok.clone()
                },
                "HTML",
            ),
            (
                ShotData {
                    alt: "a".repeat(MAX_SHOT_ALT + 1),
                    ..ok.clone()
                },
                "chú thích dài",
            ),
            (
                ShotData {
                    bytes: [png(10, 10), vec![0; MAX_SHOT_BYTES]].concat(),
                    ..ok.clone()
                },
                "quá nặng",
            ),
        ] {
            assert!(check_shot(&bad).is_err(), "{why}");
        }
    }

    #[tokio::test]
    async fn page_shows_screenshots_or_a_placeholder() {
        let mut p = product("vietbrowser", "VietBrowser", BROWSER);
        let html = body(render(Lang::Vi, "vietbrowser", vec![p.clone()])).await;
        assert!(!html.contains("sẽ được cập nhật trước khi ra mắt"));
        assert!(
            html.contains("class=\"up-shot-ph\""),
            "chưa có ảnh thì hiện slide giữ chỗ"
        );
        assert!(html.contains("data-dot=\"2\""));
        assert!(!html.contains("<dialog"));
        // Chưa cài được: nút tải luôn tắt, không có liên kết tải.
        assert!(html.contains(r#"class="up-download" disabled"#));
        assert!(html.contains("Tải xuống<span class=\"up-download__soon\">Sắp có</span>"));
        assert!(!html.contains("download_hint"), "khóa dịch nào cũng có chữ");

        p.shots = vec![
            Shot {
                position: 0,
                src: shot_url("vietbrowser", 0, None),
                width: 1280,
                height: 800,
                alt: "Trang chủ <mới>".into(),
            },
            Shot {
                position: 1,
                src: shot_url("vietbrowser", 1, None),
                width: 800,
                height: 1280,
                alt: String::new(),
            },
        ];
        let html = body(render(Lang::Vi, "vietbrowser", vec![p])).await;
        assert!(
            html.contains(r#"<img src="/upcoming/vietbrowser/shots/0" width="1280" height="800""#)
        );
        assert!(
            html.contains(r#"<img src="/upcoming/vietbrowser/shots/1" width="800" height="1280""#)
        );
        assert!(
            html.contains("aria-label=\"Phóng to ảnh 1/2: Trang chủ &#60;mới&#62;\""),
            "chú thích được escape"
        );
        assert!(html.contains("aria-label=\"Phóng to ảnh 2/2\""));
        assert!(html.contains("<dialog class=\"up-lightbox\""));
        assert!(html.contains("data-lb-next"));
        assert!(html.contains("data-shots-next"));
        assert!(html.contains("data-dot=\"1\""));
        assert!(!html.contains("class=\"up-shot-ph\""));
    }

    #[test]
    fn store_filters_apply_to_upcoming_apps() {
        let all = || {
            vec![
                product("vietpdf", "VietPDF", "Đọc PDF.\n- Xem, ghi chú PDF\n"),
                product("vietbrowser", "VietBrowser", BROWSER),
            ]
        };
        let ids = |f: catalog::Filters| -> Vec<String> {
            matching(all(), &f).into_iter().map(|p| p.slug).collect()
        };
        assert_eq!(ids(catalog::Filters::default()), ["vietpdf", "vietbrowser"]);
        // Không dấu, theo tính năng.
        let q = |s: &str| catalog::Filters {
            q: Some(s.into()),
            ..Default::default()
        };
        assert_eq!(ids(q("quan ly quyen")), ["vietbrowser"]);
        assert_eq!(ids(q("GHI CHÚ pdf")), ["vietpdf"]);
        assert!(ids(q("khong co gi")).is_empty());
        // Lọc theo nền tảng, nhóm hoặc giá: chưa có dữ liệu nên không hiện.
        assert!(ids(catalog::Filters {
            os: Some("windows".into()),
            ..Default::default()
        })
        .is_empty());
        assert!(ids(catalog::Filters {
            category: Some("other".into()),
            ..Default::default()
        })
        .is_empty());
        assert!(ids(catalog::Filters {
            price: Some(catalog::Price::Free),
            ..Default::default()
        })
        .is_empty());
        assert_eq!(
            ids(catalog::Filters {
                verified_only: true,
                ..Default::default()
            })
            .len(),
            2
        );
    }

    async fn body(res: Response) -> String {
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }
}
