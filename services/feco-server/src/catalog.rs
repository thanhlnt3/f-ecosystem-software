//! Dữ liệu danh mục Store (spec app-catalog).
//!
//! - Chỉ hiện app ở trạng thái `listed` có ít nhất một phiên bản `released` (đã qua kiểm duyệt).
//! - Tìm theo tên, mô tả, nhà phát triển, không phân biệt dấu tiếng Việt và hoa thường
//!   ([`normalize`]); lọc theo danh mục, hệ điều hành, miễn phí/trả phí, nhà phát triển đã
//!   xác minh.
//! - Kết quả tìm kiếm được giữ trong bộ nhớ tối đa [`CACHE_TTL`]; mọi thao tác ghi xóa bộ nhớ
//!   đệm ngay. Khi chạy nhiều bản veco-server, app bị gỡ biến khỏi danh mục chậm nhất sau
//!   `CACHE_TTL` (dưới mức 5 phút của spec).

use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::store::Db;

/// Thời gian giữ kết quả tìm kiếm trong bộ nhớ.
pub const CACHE_TTL: Duration = Duration::from_secs(60);

/// Lý do báo cáo vi phạm (spec app-catalog, "Báo cáo vi phạm").
pub const REPORT_REASONS: [&str; 5] = ["malware", "fraud", "copyright", "inappropriate", "other"];

/// Viết thường, bỏ dấu tiếng Việt (cả dạng dựng sẵn lẫn dạng tổ hợp), `đ` → `d`, gom ký tự
/// không phải chữ/số thành một khoảng trắng.
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = true;
    for c in s.chars().flat_map(char::to_lowercase) {
        // Dấu tổ hợp (NFD): bỏ.
        if ('\u{0300}'..='\u{036f}').contains(&c) {
            continue;
        }
        let base = fold(c);
        if base.is_alphanumeric() {
            out.push(base);
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    out.trim_end().to_owned()
}

fn fold(c: char) -> char {
    const GROUPS: [(&str, char); 7] = [
        ("àáảãạăằắẳẵặâầấẩẫậ", 'a'),
        ("èéẻẽẹêềếểễệ", 'e'),
        ("ìíỉĩị", 'i'),
        ("òóỏõọôồốổỗộơờớởỡợ", 'o'),
        ("ùúủũụưừứửữự", 'u'),
        ("ỳýỷỹỵ", 'y'),
        ("đ", 'd'),
    ];
    GROUPS
        .iter()
        .find(|(set, _)| set.contains(c))
        .map(|(_, base)| *base)
        .unwrap_or(c)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Price {
    Free,
    Paid,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Filters {
    pub q: Option<String>,
    pub category: Option<String>,
    /// Tiền tố nền tảng: `windows`, `macos`.
    pub os: Option<String>,
    pub price: Option<Price>,
    pub verified_only: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Listing {
    pub id: String,
    pub client_id: String,
    pub name: String,
    pub developer: String,
    pub developer_verified: bool,
    pub first_party: bool,
    pub summary: String,
    pub category: String,
    pub price_vnd: u64,
    /// Giá bằng V-Coin (0: miễn phí).
    pub price_coin: u64,
    /// Có logo (lấy ở `/store/{id}/icon.png`).
    pub has_icon: bool,
    /// Địa chỉ của app web (launcher-sidebar-and-web-apps); `None` với app desktop.
    pub web_url: Option<String>,
    /// Ảnh chụp màn hình đầu tiên, làm nền phần đầu thẻ app trên web. Không đưa vào API.
    #[serde(skip)]
    pub cover: Option<String>,
    /// Màu đã thiết kế (`#RRGGBB`) của phần mềm từng sắp ra mắt; trang Store dùng cho phần đầu.
    #[serde(skip)]
    pub tint: Option<String>,
    pub platforms: Vec<String>,
    pub latest_version: String,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    pub rating_avg: Option<f64>,
    pub rating_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Version {
    pub version: String,
    pub platform: String,
    pub size_bytes: i64,
    pub changelog: String,
    #[serde(with = "time::serde::rfc3339")]
    pub released_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub listing: Listing,
    pub description: String,
    pub license: String,
    pub screenshots: Vec<String>,
    /// Mọi phiên bản đã phát hành, mới nhất trước (lịch sử thay đổi).
    pub versions: Vec<Version>,
    #[serde(skip)]
    pub owner_subject: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Review {
    pub id: Uuid,
    pub author_name: String,
    pub rating: i16,
    pub body: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub reply_body: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub reply_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub id: Uuid,
    pub reporter: Uuid,
    pub app_id: String,
    pub review_id: Option<Uuid>,
    pub reason: String,
    pub details: String,
    pub status: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// App mới hoặc cập nhật thông tin app (cổng nhà phát triển và kiểm duyệt sẽ gọi ở nhóm 8, 9).
/// `Serialize` để nằm trong yêu cầu ký TUF có ra mắt (thay đổi launch-upcoming-app).
#[derive(Debug, Clone, Default, PartialEq, Deserialize, serde::Serialize)]
#[serde(default)]
pub struct AppInput {
    pub id: String,
    pub client_id: String,
    pub name: String,
    pub developer: String,
    pub developer_verified: bool,
    pub owner_subject: Option<Uuid>,
    pub first_party: bool,
    pub summary: String,
    pub description: String,
    pub category: String,
    pub price_vnd: u64,
    pub license: String,
    pub screenshots: Vec<String>,
    /// Logo PNG mã hóa base64 (không có thì giữ logo cũ).
    pub icon: Option<String>,
    /// Địa chỉ của app web (không có thì giữ địa chỉ cũ). Địa chỉ không hợp lệ bị bỏ qua; xem
    /// [`feco_tuf::repo::valid_web_url`].
    pub web_url: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct VersionInput {
    pub version: String,
    pub platform: String,
    pub size_bytes: u64,
    pub tuf_target: String,
    pub changelog: String,
}

/// Bộ nhớ đệm kết quả tìm kiếm.
#[derive(Default)]
pub struct Cache {
    entries: Mutex<HashMap<Filters, (Instant, Vec<Listing>)>>,
}

impl Cache {
    pub fn get(&self, f: &Filters, now: Instant, ttl: Duration) -> Option<Vec<Listing>> {
        let entries = self.entries.lock().expect("khóa bộ nhớ đệm");
        entries
            .get(f)
            .filter(|(at, _)| now.duration_since(*at) < ttl)
            .map(|(_, v)| v.clone())
    }

    pub fn put(&self, f: Filters, now: Instant, v: Vec<Listing>) {
        let mut entries = self.entries.lock().expect("khóa bộ nhớ đệm");
        if entries.len() > 1000 {
            entries.clear();
        }
        entries.insert(f, (now, v));
    }

    pub fn clear(&self) {
        self.entries.lock().expect("khóa bộ nhớ đệm").clear();
    }
}

type AppRow = (
    String,
    String,
    String,
    String,
    bool,
    bool,
    String,
    String,
    i64,
    OffsetDateTime,
    i64,
    bool,
    Option<String>,
    Option<String>,
    Option<String>,
);

type ReviewRow = (
    Uuid,
    String,
    i16,
    String,
    OffsetDateTime,
    Option<String>,
    Option<OffsetDateTime>,
);

type ReportRow = (
    Uuid,
    Uuid,
    String,
    Option<Uuid>,
    String,
    String,
    String,
    OffsetDateTime,
);

const APP_COLUMNS: &str = "a.id, a.client_id, a.name, a.developer, a.developer_verified, \
     a.first_party, a.summary, a.category, a.price_vnd, a.updated_at, a.price_coin, a.icon IS NOT NULL, a.web_url, \
     a.screenshots[1], a.tint";

/// Điều kiện "đang hiện trong danh mục". App riêng tư (bản build bàn giao của đơn xây app, spec
/// custom-build-orders) không hiện công khai: chỉ khách hàng của đơn thấy qua [`private_for`].
const VISIBLE: &str =
    "a.status = 'listed' AND a.private_to IS NULL AND EXISTS (SELECT 1 FROM catalog_versions v \
     WHERE v.app_id = a.id AND v.status = 'released')";

async fn decorate(db: &Db, rows: Vec<AppRow>) -> sqlx::Result<Vec<Listing>> {
    let ids: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
    let versions: Vec<(String, String, String, OffsetDateTime)> = sqlx::query_as(
        "SELECT app_id, version, platform, released_at FROM catalog_versions
         WHERE app_id = ANY($1) AND status = 'released' ORDER BY released_at DESC",
    )
    .bind(&ids)
    .fetch_all(db)
    .await?;
    let ratings: Vec<(String, Option<f64>, i64)> = sqlx::query_as(
        "SELECT app_id, avg(rating)::float8, count(*) FROM catalog_reviews
         WHERE app_id = ANY($1) AND NOT hidden GROUP BY app_id",
    )
    .bind(&ids)
    .fetch_all(db)
    .await?;
    let mut by_app: BTreeMap<String, Vec<(String, String, OffsetDateTime)>> = BTreeMap::new();
    for (app, version, platform, at) in versions {
        by_app.entry(app).or_default().push((version, platform, at));
    }
    Ok(rows
        .into_iter()
        .map(|r| {
            let vs = by_app.remove(&r.0).unwrap_or_default();
            let mut platforms: Vec<String> = vs.iter().map(|v| v.1.clone()).collect();
            platforms.sort();
            platforms.dedup();
            let (rating_avg, rating_count) = ratings
                .iter()
                .find(|x| x.0 == r.0)
                .map(|x| (x.1, x.2))
                .unwrap_or((None, 0));
            Listing {
                latest_version: vs.first().map(|v| v.0.clone()).unwrap_or_default(),
                updated_at: vs.first().map(|v| v.2).unwrap_or(r.9).max(r.9),
                id: r.0,
                client_id: r.1,
                name: r.2,
                developer: r.3,
                developer_verified: r.4,
                first_party: r.5,
                summary: r.6,
                category: r.7,
                price_vnd: r.8.max(0) as u64,
                price_coin: r.10.max(0) as u64,
                has_icon: r.11,
                web_url: r.12,
                cover: r.13,
                tint: r.14,
                platforms,
                rating_avg,
                rating_count,
            }
        })
        .collect())
}

/// Tìm và lọc trong danh mục (không qua bộ nhớ đệm).
pub async fn search(db: &Db, f: &Filters) -> sqlx::Result<Vec<Listing>> {
    let patterns: Vec<String> =
        f.q.as_deref()
            .map(normalize)
            .unwrap_or_default()
            .split(' ')
            .filter(|w| !w.is_empty())
            .map(|w| format!("%{w}%"))
            .collect();
    let sql = format!(
        "SELECT {APP_COLUMNS} FROM catalog_apps a WHERE {VISIBLE}
           AND (cardinality($1::text[]) = 0 OR a.search_text LIKE ALL ($1))
           AND ($2::text IS NULL OR a.category = $2)
           AND ($3::text IS NULL OR EXISTS (SELECT 1 FROM catalog_versions v
                WHERE v.app_id = a.id AND v.status = 'released'
                  AND (v.platform LIKE $3 || '%' OR v.platform = 'web')))
           AND ($4::bool IS NULL OR (a.price_vnd = 0) = $4)
           AND (NOT $5 OR a.developer_verified)
         ORDER BY a.first_party DESC, a.name"
    );
    let rows: Vec<AppRow> = sqlx::query_as(&sql)
        .bind(&patterns)
        .bind(f.category.as_deref().filter(|c| !c.is_empty()))
        .bind(f.os.as_deref().filter(|c| !c.is_empty()))
        .bind(f.price.map(|p| p == Price::Free))
        .bind(f.verified_only)
        .fetch_all(db)
        .await?;
    decorate(db, rows).await
}

/// Tìm qua bộ nhớ đệm.
pub async fn search_cached(db: &Db, cache: &Cache, f: &Filters) -> sqlx::Result<Vec<Listing>> {
    let now = Instant::now();
    if let Some(hit) = cache.get(f, now, CACHE_TTL) {
        return Ok(hit);
    }
    let result = search(db, f).await?;
    cache.put(f.clone(), now, result.clone());
    Ok(result)
}

/// Các danh mục đang có app hiện.
pub async fn categories(db: &Db) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(&format!(
        "SELECT DISTINCT a.category FROM catalog_apps a WHERE {VISIBLE} ORDER BY 1"
    ))
    .fetch_all(db)
    .await
}

/// Trang chi tiết; `None` nếu app không có hoặc không hiện trong danh mục.
pub async fn detail(db: &Db, id: &str) -> sqlx::Result<Option<Detail>> {
    let row: Option<AppRow> = sqlx::query_as(&format!(
        "SELECT {APP_COLUMNS} FROM catalog_apps a WHERE a.id = $1 AND {VISIBLE}"
    ))
    .bind(id)
    .fetch_optional(db)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let (description, license, screenshots, owner_subject): (
        String,
        String,
        Vec<String>,
        Option<Uuid>,
    ) = sqlx::query_as(
        "SELECT description, license, screenshots, owner_subject FROM catalog_apps WHERE id = $1",
    )
    .bind(id)
    .fetch_one(db)
    .await?;
    let versions: Vec<(String, String, i64, String, OffsetDateTime)> = sqlx::query_as(
        "SELECT version, platform, size_bytes, changelog, released_at FROM catalog_versions
         WHERE app_id = $1 AND status = 'released' ORDER BY released_at DESC, platform",
    )
    .bind(id)
    .fetch_all(db)
    .await?;
    let listing = decorate(db, vec![row]).await?.remove(0);
    Ok(Some(Detail {
        listing,
        description,
        license,
        screenshots,
        versions: versions
            .into_iter()
            .map(|v| Version {
                version: v.0,
                platform: v.1,
                size_bytes: v.2,
                changelog: v.3,
                released_at: v.4,
            })
            .collect(),
        owner_subject,
    }))
}

/// Logo PNG của một app đang niêm yết hoặc sắp ra mắt (byte).
pub async fn icon(db: &Db, id: &str) -> sqlx::Result<Option<Vec<u8>>> {
    use base64::Engine;
    let b64: Option<Option<String>> =
        sqlx::query_scalar("SELECT icon FROM catalog_apps WHERE id = $1 AND status <> 'removed'")
            .bind(id)
            .fetch_optional(db)
            .await?;
    Ok(b64
        .flatten()
        .and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok()))
}

/// Thêm hoặc cập nhật app (trạng thái giữ nguyên nếu đã có).
pub async fn upsert_app(db: &Db, cache: &Cache, a: &AppInput) -> sqlx::Result<()> {
    write_app(db, a).await?;
    cache.clear();
    Ok(())
}

/// Câu ghi của [`upsert_app`], chạy được trên pool hay trong một giao dịch.
///
/// `screenshots` rỗng thì giữ ảnh đang có (thay đổi screenshots-on-blob, design D6): phát hành phiên
/// bản mới hay `add-app` không khai báo ảnh không xóa ảnh. Đổi hay xóa ảnh bằng
/// [`crate::upcoming::set_screenshots`].
async fn write_app<'e>(ex: impl sqlx::PgExecutor<'e>, a: &AppInput) -> sqlx::Result<()> {
    let search_text = normalize(&format!(
        "{} {} {} {}",
        a.name, a.summary, a.description, a.developer
    ));
    sqlx::query(
        "INSERT INTO catalog_apps (id, client_id, name, developer, developer_verified, owner_subject,
             first_party, summary, description, category, price_vnd, license, screenshots, search_text, icon, price_coin, web_url)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10,
             coalesce((SELECT price_vnd FROM developer_apps WHERE app_id = $1 AND price_vnd > 0), $11),
             $12, $13, $14, $15,
             coalesce((SELECT price_coin FROM developer_apps WHERE app_id = $1 AND price_coin > 0),
                 (coalesce((SELECT price_vnd FROM developer_apps WHERE app_id = $1 AND price_vnd > 0), $11) + 999) / 1000), $16)
         ON CONFLICT (id) DO UPDATE SET client_id = $2, name = $3, developer = $4,
             developer_verified = $5, owner_subject = $6, first_party = $7, summary = $8,
             description = $9, category = $10, price_vnd = EXCLUDED.price_vnd, license = $12,
             screenshots = CASE WHEN cardinality($13::text[]) = 0 THEN catalog_apps.screenshots ELSE $13 END,
             search_text = $14, updated_at = now(), icon = coalesce($15, catalog_apps.icon),
             web_url = coalesce($16, catalog_apps.web_url),
             price_coin = EXCLUDED.price_coin",
    )
    .bind(&a.id)
    .bind(&a.client_id)
    .bind(&a.name)
    .bind(&a.developer)
    .bind(a.developer_verified)
    .bind(a.owner_subject)
    .bind(a.first_party)
    .bind(&a.summary)
    .bind(&a.description)
    .bind(&a.category)
    .bind(a.price_vnd as i64)
    .bind(&a.license)
    .bind(&a.screenshots)
    .bind(search_text)
    .bind(&a.icon)
    .bind(
        a.web_url
            .as_deref()
            .map(str::trim)
            .filter(|u| feco_tuf::repo::valid_web_url(u)),
    )
    .execute(ex)
    .await?;
    Ok(())
}

/// Thêm app mới ở trạng thái sắp ra mắt, đủ thông tin để ra mắt khi ký gói đầu tiên (thay đổi
/// admin-app-releases). Mã app đã có thì lỗi trùng khóa.
pub async fn insert_upcoming_in(conn: &mut sqlx::PgConnection, a: &AppInput) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO catalog_apps (id, client_id, name, developer, license, search_text, status)
         VALUES ($1, '', '', '', '', '', 'upcoming')",
    )
    .bind(&a.id)
    .execute(&mut *conn)
    .await?;
    write_app(&mut *conn, a).await
}

/// Logo ký vào target TUF khi ra mắt (`tuf-enqueue publish --launch` không có `--icon`):
/// `icon_file` của `app.json`, rồi logo đang có trong danh mục, rồi logo PNG đã thiết kế. Cùng
/// thứ tự với [`launch_in`], để VietLauncher (chỉ đọc logo từ metadata TUF) thấy cùng logo với web.
pub async fn launch_icon(db: &Db, app: &AppInput) -> sqlx::Result<Option<String>> {
    if app.icon.is_some() {
        return Ok(app.icon.clone());
    }
    let current: Option<Option<String>> =
        sqlx::query_scalar("SELECT icon FROM catalog_apps WHERE id = $1")
            .bind(&app.id)
            .fetch_optional(db)
            .await?;
    Ok(current.flatten().or_else(|| {
        crate::upcoming::logo_png(&app.id).and_then(|png| feco_tuf::repo::icon_from_png(png).ok())
    }))
}

/// Đọc `app.json` của `veco-catalog add-app` và `tuf-enqueue publish --launch`: `icon_file`
/// (logo PNG, tương đối với `app.json`) đổi thành base64; `web_url` phải hợp lệ.
pub fn read_app_json(path: &std::path::Path) -> Result<AppInput, String> {
    app_from_value(read_app_value(path)?)
}

/// Nội dung `app.json` dạng JSON (`icon_file` đã đổi thành `icon`), chưa kiểm.
pub fn read_app_value(path: &std::path::Path) -> Result<serde_json::Value, String> {
    let json = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut value: serde_json::Value =
        serde_json::from_str(&json).map_err(|e| format!("app.json không hợp lệ: {e}"))?;
    if let Some(file) = value["icon_file"].as_str().map(str::to_owned) {
        let file = path
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .join(file);
        let bytes = std::fs::read(&file)
            .map_err(|e| format!("không đọc được logo {}: {e}", file.display()))?;
        value["icon"] = feco_tuf::repo::icon_from_png(&bytes)
            .map_err(|e| e.to_string())?
            .into();
    }
    Ok(value)
}

/// [`AppInput`] từ JSON của `app.json`; `web_url` phải hợp lệ.
pub fn app_from_value(value: serde_json::Value) -> Result<AppInput, String> {
    let input: AppInput =
        serde_json::from_value(value).map_err(|e| format!("app.json không hợp lệ: {e}"))?;
    if let Some(url) = &input.web_url {
        if !feco_tuf::repo::valid_web_url(url) {
            return Err(format!(
                "web_url không hợp lệ: {url} (cần https://, hoặc http://localhost, http://127.0.0.1)"
            ));
        }
    }
    Ok(input)
}

/// Sửa thông tin từng phần (`veco-catalog add-app`, thay đổi store-detail-like-upcoming): app đã có
/// thì trường không có trong `value` hoặc là chuỗi rỗng, `null` giữ giá trị đang có; app chưa có
/// thì trả nguyên `value`. Ảnh và logo không có trong tệp thì [`upsert_app`] đã giữ.
pub async fn merge_with_current(
    db: &Db,
    mut value: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let Some(id) = value["id"].as_str().map(str::to_owned) else {
        return Err("app.json thiếu id".into());
    };
    let current: Option<serde_json::Value> = sqlx::query_scalar(
        "SELECT json_build_object('client_id', client_id, 'name', name, 'developer', developer,
             'developer_verified', developer_verified, 'owner_subject', owner_subject,
             'first_party', first_party, 'summary', summary, 'description', description,
             'category', category, 'price_vnd', price_vnd, 'license', license)
         FROM catalog_apps WHERE id = $1",
    )
    .bind(&id)
    .fetch_optional(db)
    .await
    .map_err(|e| e.to_string())?;
    let (Some(serde_json::Value::Object(mut merged)), Some(given)) =
        (current, value.as_object_mut())
    else {
        return Ok(value);
    };
    for (key, v) in std::mem::take(given) {
        let empty = v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty());
        if !empty {
            merged.insert(key, v);
        }
    }
    merged.insert("id".into(), id.into());
    Ok(serde_json::Value::Object(merged))
}

/// Điều kiện ra mắt kiểm lúc xếp yêu cầu ký (`tuf-enqueue publish --launch`, thay đổi
/// launch-upcoming-app, design D2): mã trong `app.json` trùng `--app`, có `client_id` và
/// `license`, app có trong danh mục và chưa bị gỡ. Lỗi là câu báo cho người chạy lệnh.
pub async fn check_launch(db: &Db, app: &str, a: &AppInput) -> Result<(), String> {
    if a.id != app {
        return Err(format!("mã trong app.json ({}) khác --app ({app})", a.id));
    }
    for (field, value) in [("client_id", &a.client_id), ("license", &a.license)] {
        if value.trim().is_empty() {
            return Err(format!("app.json thiếu {field}: chưa ra mắt được {app}"));
        }
    }
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM catalog_apps WHERE id = $1")
            .bind(app)
            .fetch_optional(db)
            .await
            .map_err(|e| e.to_string())?;
    match status.as_deref() {
        None => Err(format!(
            "app {app} không có trong danh mục (nạp bằng add-upcoming hoặc add-app trước)"
        )),
        Some("removed") => Err(format!("app {app} đã bị gỡ khỏi danh mục")),
        Some(_) => Ok(()),
    }
}

/// Kết quả của [`launch_in`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchOutcome {
    /// Phần mềm sắp ra mắt đã chuyển sang đã phát hành.
    Launched,
    /// App đã phát hành: chỉ ghi thông tin và phiên bản.
    Updated,
    /// App đã gỡ hoặc không có: không đổi gì.
    Skipped,
}

/// Ra mắt cùng lần ký TUF (thay đổi launch-upcoming-app, design D3), trong giao dịch đánh dấu yêu
/// cầu ký xong. Khóa dòng app; `upcoming` thì ghi thông tin, chuyển sang `listed` và ghi phiên bản;
/// `listed` thì ghi thông tin và phiên bản; `removed` hay không có thì bỏ qua. Người gọi xóa bộ
/// nhớ đệm sau khi commit.
///
/// `screenshots` rỗng mà app có ảnh đã nạp lúc sắp ra mắt thì dùng các ảnh đó
/// (`/upcoming/{id}/shots/{n}`, design D4): route đó phải phục vụ cả app đã `listed`.
///
/// Tên, nhà phát triển, mô tả ngắn, mô tả và danh mục để trống trong `app.json` thì giữ giá trị
/// đang có, tức thông tin đã nạp lúc sắp ra mắt (thay đổi screenshots-on-blob, design D5). Không có
/// logo thì dùng logo đã thiết kế (thay đổi store-detail-like-upcoming).
pub async fn launch_in(
    conn: &mut sqlx::PgConnection,
    a: &AppInput,
    v: &VersionInput,
) -> sqlx::Result<LaunchOutcome> {
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM catalog_apps WHERE id = $1 FOR UPDATE")
            .bind(&a.id)
            .fetch_optional(&mut *conn)
            .await?;
    let outcome = match status.as_deref() {
        Some("upcoming") => LaunchOutcome::Launched,
        Some("listed") => LaunchOutcome::Updated,
        _ => return Ok(LaunchOutcome::Skipped),
    };
    let mut a = a.clone();
    let (name, developer, summary, description, category, has_icon): (
        String,
        String,
        String,
        String,
        String,
        bool,
    ) = sqlx::query_as(
        "SELECT name, developer, summary, description, category, icon IS NOT NULL
         FROM catalog_apps WHERE id = $1",
    )
    .bind(&a.id)
    .fetch_one(&mut *conn)
    .await?;
    for (field, current) in [
        (&mut a.name, name),
        (&mut a.developer, developer),
        (&mut a.summary, summary),
        (&mut a.description, description),
        (&mut a.category, category),
    ] {
        if field.trim().is_empty() {
            *field = current;
        }
    }
    // Chưa có logo và `app.json` không có `icon_file`: dùng logo PNG đã thiết kế
    // (thay đổi store-detail-like-upcoming).
    if a.icon.is_none() && !has_icon {
        a.icon = crate::upcoming::logo_png(&a.id)
            .and_then(|png| feco_tuf::repo::icon_from_png(png).ok());
    }
    if a.screenshots.is_empty() {
        let shots: Vec<(i16, Option<String>)> = sqlx::query_as(
            "SELECT position, sha256 FROM catalog_upcoming_shots WHERE app_id = $1 ORDER BY position",
        )
        .bind(&a.id)
        .fetch_all(&mut *conn)
        .await?;
        a.screenshots = shots
            .iter()
            .map(|(n, sha)| crate::upcoming::shot_url(&a.id, *n, sha.as_deref()))
            .collect();
    }
    write_app(&mut *conn, &a).await?;
    if outcome == LaunchOutcome::Launched {
        sqlx::query(
            "UPDATE catalog_apps SET status = 'listed', updated_at = now()
             WHERE id = $1 AND status = 'upcoming'",
        )
        .bind(&a.id)
        .execute(&mut *conn)
        .await?;
    }
    release_version_in(conn, &a.id, v).await?;
    Ok(outcome)
}

/// Ghi một phiên bản đã qua kiểm duyệt.
pub async fn release_version(
    db: &Db,
    cache: &Cache,
    app: &str,
    v: &VersionInput,
) -> sqlx::Result<()> {
    let mut conn = db.acquire().await?;
    release_version_in(&mut conn, app, v).await?;
    cache.clear();
    Ok(())
}

/// Như [`release_version`] nhưng trong một giao dịch có sẵn (hàng đợi ký, thay đổi
/// blob-storage-for-distribution); người gọi xóa bộ nhớ đệm sau khi commit.
pub async fn release_version_in(
    conn: &mut sqlx::PgConnection,
    app: &str,
    v: &VersionInput,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO catalog_versions (app_id, version, platform, size_bytes, tuf_target, changelog)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (app_id, version, platform) DO UPDATE SET status = 'released',
             size_bytes = $4, tuf_target = $5, changelog = $6",
    )
    .bind(app)
    .bind(&v.version)
    .bind(&v.platform)
    .bind(v.size_bytes as i64)
    .bind(&v.tuf_target)
    .bind(&v.changelog)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Thu hồi một phiên bản (nhóm 9/14 làm cùng lúc với thu hồi trong TUF).
pub async fn revoke_version(db: &Db, cache: &Cache, app: &str, version: &str) -> sqlx::Result<u64> {
    let n = sqlx::query(
        "UPDATE catalog_versions SET status = 'revoked' WHERE app_id = $1 AND version = $2",
    )
    .bind(app)
    .bind(version)
    .execute(db)
    .await?
    .rows_affected();
    cache.clear();
    Ok(n)
}

/// Gỡ app khỏi danh mục (scenario "App bị gỡ").
pub async fn remove_app(db: &Db, cache: &Cache, app: &str, reason: &str) -> sqlx::Result<bool> {
    let n = sqlx::query(
        "UPDATE catalog_apps SET status = 'removed', removed_reason = $2, removed_at = now(),
             updated_at = now()
         WHERE id = $1 AND status = 'listed'",
    )
    .bind(app)
    .bind(reason)
    .execute(db)
    .await?
    .rows_affected();
    cache.clear();
    Ok(n > 0)
}

/// App riêng tư của một người dùng (đã phát hành ít nhất một phiên bản).
pub async fn private_for(db: &Db, subject: Uuid) -> sqlx::Result<Vec<Listing>> {
    let rows: Vec<AppRow> = sqlx::query_as(&format!(
        "SELECT {APP_COLUMNS} FROM catalog_apps a WHERE a.private_to = $1 AND a.status = 'listed'
           AND EXISTS (SELECT 1 FROM catalog_versions v WHERE v.app_id = a.id AND v.status = 'released')
         ORDER BY a.name"
    ))
    .bind(subject)
    .fetch_all(db)
    .await?;
    decorate(db, rows).await
}

/// Đặt (hoặc bỏ, với `None`) người dùng duy nhất thấy một app trong danh mục.
pub async fn set_private(
    db: &Db,
    cache: &Cache,
    app: &str,
    owner: Option<Uuid>,
) -> sqlx::Result<bool> {
    let n = sqlx::query("UPDATE catalog_apps SET private_to = $2 WHERE id = $1")
        .bind(app)
        .bind(owner)
        .execute(db)
        .await?
        .rows_affected();
    cache.clear();
    Ok(n > 0)
}

/// Người dùng đã gỡ app trong VietLauncher (thay đổi app-update-notices design U3).
pub async fn remove_install(db: &Db, subject: Uuid, app: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM catalog_installs WHERE subject = $1 AND app_id = $2")
        .bind(subject)
        .bind(app)
        .execute(db)
        .await?;
    Ok(())
}

/// Ghi nhận người dùng đã cài app (launcher báo sau khi cài, cập nhật hay quay lại bản trước).
pub async fn record_install(
    db: &Db,
    subject: Uuid,
    app: &str,
    version: Option<&str>,
) -> sqlx::Result<bool> {
    let n = sqlx::query(
        "INSERT INTO catalog_installs (subject, app_id, version)
         SELECT $1, id, $3 FROM catalog_apps WHERE id = $2 AND status <> 'upcoming'
         ON CONFLICT (subject, app_id) DO UPDATE SET version = COALESCE($3, catalog_installs.version)",
    )
    .bind(subject)
    .bind(app)
    .bind(version.filter(|v| v.len() <= 64))
    .execute(db)
    .await?
    .rows_affected();
    Ok(n > 0 || has_installed(db, subject, app).await?)
}

/// Một app trong "Ứng dụng của tôi" trên web: đã cài qua VietLauncher hoặc đã mua bằng V-Coin.
#[derive(Debug, Clone, Serialize)]
pub struct LibraryItem {
    pub id: String,
    pub name: String,
    pub has_icon: bool,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub purchased: bool,
    pub latest: Option<String>,
    /// Địa chỉ của app web.
    pub web_url: Option<String>,
}

impl LibraryItem {
    /// Bản đã cài cũ hơn bản mới nhất đang phát hành.
    pub fn update_available(&self) -> bool {
        match (&self.installed_version, &self.latest) {
            (Some(i), Some(l)) => newer(l, i),
            _ => false,
        }
    }
}

/// `a` mới hơn `b` theo từng phần số của phiên bản (1.10.0 > 1.9.2; 1.0.0 > 1.0.0-beta).
pub fn newer(a: &str, b: &str) -> bool {
    fn parts(v: &str) -> (Vec<u64>, bool) {
        let (core, pre) = match v.split_once('-') {
            Some((c, _)) => (c, true),
            None => (v, false),
        };
        (
            core.split('.').map(|p| p.parse().unwrap_or(0)).collect(),
            pre,
        )
    }
    let ((mut x, xp), (mut y, yp)) = (parts(a), parts(b));
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    match x.cmp(&y) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => !xp && yp,
    }
}

/// App đã cài hoặc đã mua của một người dùng, kèm phiên bản mới nhất đang phát hành cho mọi người
/// (kênh `stable`, 100%; thay đổi app-update-notices design U2).
pub async fn library(db: &Db, subject: Uuid) -> sqlx::Result<Vec<LibraryItem>> {
    type Row = (
        String,
        String,
        bool,
        bool,
        Option<String>,
        bool,
        Option<String>,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT a.id, a.name, a.icon IS NOT NULL, i.subject IS NOT NULL, i.version, p.buyer IS NOT NULL,
                (SELECT v.version FROM catalog_versions v WHERE v.app_id = a.id AND v.status = 'released'
                   AND v.channel = 'stable' AND v.rollout_percent = 100
                 ORDER BY v.released_at DESC LIMIT 1), a.web_url
         FROM catalog_apps a
         LEFT JOIN catalog_installs i ON i.app_id = a.id AND i.subject = $1
         LEFT JOIN app_purchases p ON p.app_id = a.id AND p.buyer = $1
         WHERE a.status = 'listed' AND (i.subject IS NOT NULL OR p.buyer IS NOT NULL)
         ORDER BY lower(a.name)",
    )
    .bind(subject)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| LibraryItem {
            id: r.0,
            name: r.1,
            has_icon: r.2,
            installed: r.3,
            installed_version: r.4,
            purchased: r.5,
            latest: r.6,
            web_url: r.7,
        })
        .collect())
}

pub async fn has_installed(db: &Db, subject: Uuid, app: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM catalog_installs WHERE subject = $1 AND app_id = $2)",
    )
    .bind(subject)
    .bind(app)
    .fetch_one(db)
    .await
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReviewOutcome {
    Saved(Uuid),
    NotInstalled,
    Invalid,
}

/// Chấm điểm và nhận xét; chỉ người đã cài app (spec: "Bạn cần cài app trước khi đánh giá").
pub async fn upsert_review(
    db: &Db,
    cache: &Cache,
    app: &str,
    subject: Uuid,
    author_name: &str,
    rating: i16,
    body: &str,
) -> sqlx::Result<ReviewOutcome> {
    let body = body.trim();
    if !(1..=5).contains(&rating) || body.chars().count() > 4000 {
        return Ok(ReviewOutcome::Invalid);
    }
    if !has_installed(db, subject, app).await? {
        return Ok(ReviewOutcome::NotInstalled);
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO catalog_reviews (id, app_id, subject, author_name, rating, body)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (app_id, subject) DO UPDATE SET author_name = $4, rating = $5, body = $6,
             updated_at = now()
         RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(app)
    .bind(subject)
    .bind(author_name)
    .bind(rating)
    .bind(body)
    .fetch_one(db)
    .await?;
    cache.clear();
    Ok(ReviewOutcome::Saved(id))
}

/// Nhận xét đang hiện của một app, mới nhất trước.
pub async fn reviews(db: &Db, app: &str) -> sqlx::Result<Vec<Review>> {
    let rows: Vec<ReviewRow> = sqlx::query_as(
        "SELECT id, author_name, rating, body, created_at, reply_body, reply_at
             FROM catalog_reviews WHERE app_id = $1 AND NOT hidden ORDER BY created_at DESC",
    )
    .bind(app)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Review {
            id: r.0,
            author_name: r.1,
            rating: r.2,
            body: r.3,
            created_at: r.4,
            reply_body: r.5,
            reply_at: r.6,
        })
        .collect())
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReplyOutcome {
    Saved,
    NotOwner,
    NotFound,
}

/// Nhà phát triển (chủ app) trả lời một nhận xét.
pub async fn reply(
    db: &Db,
    app: &str,
    review: Uuid,
    developer: Uuid,
    body: &str,
) -> sqlx::Result<ReplyOutcome> {
    let owner: Option<Option<Uuid>> =
        sqlx::query_scalar("SELECT owner_subject FROM catalog_apps WHERE id = $1")
            .bind(app)
            .fetch_optional(db)
            .await?;
    match owner {
        None => return Ok(ReplyOutcome::NotFound),
        Some(o) if o != Some(developer) => return Ok(ReplyOutcome::NotOwner),
        Some(_) => {}
    }
    let n = sqlx::query(
        "UPDATE catalog_reviews SET reply_body = $3, reply_at = now()
         WHERE id = $1 AND app_id = $2 AND NOT hidden",
    )
    .bind(review)
    .bind(app)
    .bind(body.trim())
    .execute(db)
    .await?
    .rows_affected();
    Ok(if n > 0 {
        ReplyOutcome::Saved
    } else {
        ReplyOutcome::NotFound
    })
}

/// Báo cáo một app hoặc một nhận xét; vào hàng chờ của quản trị viên.
pub async fn report(
    db: &Db,
    reporter: Uuid,
    app: &str,
    review: Option<Uuid>,
    reason: &str,
    details: &str,
) -> sqlx::Result<Option<Uuid>> {
    if !REPORT_REASONS.contains(&reason) || details.chars().count() > 4000 {
        return Ok(None);
    }
    let id = Uuid::new_v4();
    let n = sqlx::query(
        "INSERT INTO catalog_reports (id, reporter, app_id, review_id, reason, details)
         SELECT $1, $2, a.id, $4, $5, $6 FROM catalog_apps a WHERE a.id = $3
           AND ($4::uuid IS NULL OR EXISTS (SELECT 1 FROM catalog_reviews r
                WHERE r.id = $4 AND r.app_id = a.id))",
    )
    .bind(id)
    .bind(reporter)
    .bind(app)
    .bind(review)
    .bind(reason)
    .bind(details.trim())
    .execute(db)
    .await?
    .rows_affected();
    Ok((n > 0).then_some(id))
}

/// Hàng chờ báo cáo chưa xử lý, cũ nhất trước.
pub async fn open_reports(db: &Db) -> sqlx::Result<Vec<Report>> {
    let rows: Vec<ReportRow> = sqlx::query_as(
        "SELECT id, reporter, app_id, review_id, reason, details, status, created_at
             FROM catalog_reports WHERE status = 'open' ORDER BY created_at",
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Report {
            id: r.0,
            reporter: r.1,
            app_id: r.2,
            review_id: r.3,
            reason: r.4,
            details: r.5,
            status: r.6,
            created_at: r.7,
        })
        .collect())
}

/// Xử lý báo cáo. Báo cáo nhận xét được xác nhận thì nhận xét bị ẩn. Trả báo cáo đã xử lý để
/// gửi email cho người báo cáo; `None` nếu không có báo cáo đang mở với id đó.
pub async fn resolve_report(
    db: &Db,
    cache: &Cache,
    id: Uuid,
    upheld: bool,
    resolution: &str,
) -> sqlx::Result<Option<Report>> {
    let mut tx = db.begin().await?;
    let row: Option<ReportRow> = sqlx::query_as(
        "UPDATE catalog_reports SET status = $2, resolution = $3, resolved_at = now()
             WHERE id = $1 AND status = 'open'
             RETURNING id, reporter, app_id, review_id, reason, details, status, created_at",
    )
    .bind(id)
    .bind(if upheld { "upheld" } else { "rejected" })
    .bind(resolution)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((_, _, _, Some(review), ..)) = &row {
        if upheld {
            sqlx::query("UPDATE catalog_reviews SET hidden = true WHERE id = $1")
                .bind(review)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    cache.clear();
    Ok(row.map(|r| Report {
        id: r.0,
        reporter: r.1,
        app_id: r.2,
        review_id: r.3,
        reason: r.4,
        details: r.5,
        status: r.6,
        created_at: r.7,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_ignores_vietnamese_accents_and_case() {
        assert_eq!(normalize("Sổ tay Học tập"), "so tay hoc tap");
        assert_eq!(normalize("SO TAY hoc tap"), "so tay hoc tap");
        assert_eq!(normalize("Đàn ĐIỆN TỬ — Âm nhạc!"), "dan dien tu am nhac");
        // Dạng tổ hợp (NFD): "ố" = "o" + U+0302 + U+0301.
        assert_eq!(normalize("So\u{0302}\u{0301} tay"), "so tay");
        assert_eq!(normalize("  Ứng   dụng   "), "ung dung");
        assert_eq!(normalize("Ỷ Ỵ ỹ ữ ợ"), "y y y u o");
    }

    #[test]
    fn cache_expires_and_clears() {
        let cache = Cache::default();
        let f = Filters::default();
        let t0 = Instant::now();
        cache.put(f.clone(), t0, vec![]);
        assert!(cache.get(&f, t0, CACHE_TTL).is_some());
        assert!(cache.get(&f, t0 + CACHE_TTL, CACHE_TTL).is_none());
        cache.clear();
        assert!(cache.get(&f, t0, CACHE_TTL).is_none());
        assert!(CACHE_TTL < Duration::from_secs(5 * 60));
    }
}
