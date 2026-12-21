//! Spec app-catalog, "Phần mềm sắp ra mắt": kiểm tra với Postgres thật.
//!
//! Chỉ chạy khi đặt `FECO_DB_TEST=1`; dùng `FECO_DATABASE_URL` (mặc định Postgres của
//! infra/docker-compose.yml). Không cần Kratos hay Hydra.
//!
//!     FECO_DB_TEST=1 FECO_DATABASE_URL=postgres://feco:feco-dev-only@127.0.0.1:5433/feco \
//!         cargo test -p feco-server --test upcoming_db

use std::collections::HashMap;

use feco_config::Config;
use feco_server::{catalog, store, upcoming, AppState};
use http_body_util::BodyExt;
use tower::ServiceExt;

async fn state() -> Option<AppState> {
    if std::env::var("FECO_DB_TEST").is_err() {
        eprintln!("bỏ qua: đặt FECO_DB_TEST=1 và chạy Postgres để kiểm thử với DB");
        return None;
    }
    let mut vars: HashMap<String, String> = HashMap::from([("FECO_ENV".into(), "dev".into())]);
    if let Ok(url) = std::env::var("FECO_DATABASE_URL") {
        vars.insert("FECO_DATABASE_URL".into(), url);
    }
    // Ảnh chụp màn hình (FsStore) ghi vào thư mục tạm, không vào thư mục mã nguồn.
    vars.insert(
        "FECO_PACKAGE_DIR".into(),
        std::env::temp_dir()
            .join("feco-upcoming-db-test")
            .to_string_lossy()
            .into_owned(),
    );
    let state = AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap();
    store::MIGRATOR.run(&state.db).await.unwrap();
    Some(state)
}

/// Nơi lưu ảnh của máy chủ test (thư mục cục bộ khi `FECO_STORAGE=fs`).
fn shots_store(st: &AppState) -> std::sync::Arc<dyn feco_storage::Store> {
    feco_server::storage::screenshots_store(st)
}

fn input(id: &str, sort_order: i32) -> upcoming::UpcomingInput {
    upcoming::UpcomingInput {
        id: id.into(),
        name: format!("Viet {id}"),
        developer: "VietSoft".into(),
        summary: "Trình duyệt web".into(),
        description: "Duyệt web nhanh.\n\n## Riêng tư và bảo mật\n- Cửa sổ ẩn danh\n\
                      - Quản lý quyền từng trang: Camera, micro, vị trí\n"
            .into(),
        tint: "#64E5BE".into(),
        sort_order,
        screenshots: None,
    }
}

/// PNG nhỏ nhất hợp lệ về phần đầu tệp (chữ ký + IHDR) với kích thước cho trước.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    b
}

/// Ảnh chụp màn hình: lưu theo thứ tự, nạp lại không có trường thì giữ, mảng rỗng thì xóa,
/// ảnh không phải PNG/JPEG/WebP bị từ chối và không làm mất dữ liệu cũ.
#[tokio::test]
async fn screenshots_are_stored_replaced_and_validated() {
    let Some(st) = state().await else { return };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let id = format!("up-s-{stamp}");
    let shots = [
        upcoming::ShotData {
            bytes: png(1280, 800),
            alt: "Màn hình chính".into(),
        },
        upcoming::ShotData {
            bytes: png(800, 1280),
            alt: String::new(),
        },
    ];
    upcoming::upsert(
        &st.db,
        &st.catalog,
        &shots_store(&st),
        &input(&id, 1),
        Some(&shots),
    )
    .await
    .unwrap();
    let find = |list: Vec<upcoming::Product>| list.into_iter().find(|p| p.slug == id).unwrap();
    let p = find(upcoming::list(&st.db).await.unwrap());
    assert_eq!(p.shots.len(), 2);
    assert_eq!(
        (p.shots[0].position, p.shots[0].width, p.shots[0].height),
        (0, 1280, 800)
    );
    assert_eq!(p.shots[0].alt, "Màn hình chính");
    assert_eq!((p.shots[1].width, p.shots[1].height), (800, 1280));

    // Không có trường screenshots: giữ ảnh cũ.
    upcoming::upsert(&st.db, &st.catalog, &shots_store(&st), &input(&id, 1), None)
        .await
        .unwrap();
    assert_eq!(find(upcoming::list(&st.db).await.unwrap()).shots.len(), 2);

    // Ảnh sai định dạng: từ chối cả lần nạp, ảnh cũ còn nguyên.
    let bad = [upcoming::ShotData {
        bytes: b"<svg onload=alert(1)>".to_vec(),
        alt: String::new(),
    }];
    let err = upcoming::upsert(
        &st.db,
        &st.catalog,
        &shots_store(&st),
        &input(&id, 1),
        Some(&bad),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, upcoming::UpcomingError::Invalid(_)), "{err}");
    assert_eq!(find(upcoming::list(&st.db).await.unwrap()).shots.len(), 2);

    // Mảng rỗng: xóa hết ảnh.
    upcoming::upsert(
        &st.db,
        &st.catalog,
        &shots_store(&st),
        &input(&id, 1),
        Some(&[]),
    )
    .await
    .unwrap();
    assert!(find(upcoming::list(&st.db).await.unwrap()).shots.is_empty());

    sqlx::query("DELETE FROM catalog_apps WHERE id = $1")
        .bind(&id)
        .execute(&st.db)
        .await
        .unwrap();
}

/// Scenario "Phần mềm sắp ra mắt không vào Store" và "Nạp lại không ghi đè app đã phát hành".
#[tokio::test]
async fn upcoming_apps_are_listed_in_order_and_kept_out_of_the_store() {
    let Some(st) = state().await else { return };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let (first, second, released) = (
        format!("up-a-{stamp}"),
        format!("up-b-{stamp}"),
        format!("up-r-{stamp}"),
    );

    upcoming::upsert(
        &st.db,
        &st.catalog,
        &shots_store(&st),
        &input(&second, -999_998),
        None,
    )
    .await
    .unwrap();
    upcoming::upsert(
        &st.db,
        &st.catalog,
        &shots_store(&st),
        &input(&first, -999_999),
        None,
    )
    .await
    .unwrap();
    // Nạp lại thì cập nhật, không thêm dòng mới.
    let mut again = input(&first, -999_999);
    again.summary = "Trình duyệt web an toàn".into();
    upcoming::upsert(&st.db, &st.catalog, &shots_store(&st), &again, None)
        .await
        .unwrap();

    let list = upcoming::list(&st.db).await.unwrap();
    let ids: Vec<&str> = list.iter().map(|p| p.slug.as_str()).collect();
    assert_eq!(
        &ids[..2],
        [first.as_str(), second.as_str()],
        "theo sort_order"
    );
    assert_eq!(list[0].tagline, "Trình duyệt web an toàn");
    assert_eq!(list[0].feature_count(), 2);
    assert_eq!(list[0].groups[0].name, "Riêng tư và bảo mật");

    // launcher-store-sync, scenario "Launcher đọc danh sách sắp ra mắt": `GET /v1/upcoming`
    // giữ thứ tự, và bộ đọc của launcher nhận đủ trường cùng liên kết tới trang giới thiệu.
    let public_url = st.public_url.clone();
    let st = std::sync::Arc::new(st);
    let res = feco_server::router(st.clone())
        .oneshot(
            axum::http::Request::builder()
                .uri("/v1/upcoming")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), axum::http::StatusCode::OK);
    let body: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let apps = feco_launcher::auth::parse_upcoming(&body, &public_url);
    let ours: Vec<_> = apps
        .iter()
        .filter(|a| a.slug == first || a.slug == second)
        .collect();
    assert_eq!(ours.len(), 2);
    assert_eq!(ours[0].slug, first, "theo sort_order");
    assert_eq!(ours[0].tagline, "Trình duyệt web an toàn");
    assert_eq!(ours[0].tint_rgb(), [0x64, 0xE5, 0xBE]);
    assert_eq!(
        ours[0].url.as_deref(),
        Some(
            public_url
                .join(&format!("upcoming/{first}"))
                .unwrap()
                .as_str()
        )
    );
    // Không có logo dựng sẵn cho mã thử nghiệm.
    assert_eq!(ours[0].icon, None);

    // Không có trong tìm kiếm, trang chi tiết của Store, cũng không ghi nhận cài đặt.
    let found = catalog::search(
        &st.db,
        &catalog::Filters {
            q: Some(first.clone()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(found.iter().all(|a| a.id != first), "không vào Store");
    assert!(catalog::detail(&st.db, &first).await.unwrap().is_none());
    assert!(
        !catalog::record_install(&st.db, uuid::Uuid::new_v4(), &first, None)
            .await
            .unwrap()
    );

    // App đã có trong Store thì add-upcoming không ghi đè.
    catalog::upsert_app(
        &st.db,
        &st.catalog,
        &catalog::AppInput {
            id: released.clone(),
            client_id: "client-x".into(),
            name: "Đã phát hành".into(),
            developer: "VietSoft".into(),
            license: "MIT".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let err = upcoming::upsert(
        &st.db,
        &st.catalog,
        &shots_store(&st),
        &input(&released, 1),
        None,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err, upcoming::UpcomingError::AlreadyReleased(_)),
        "{err}"
    );
    let status: String = sqlx::query_scalar("SELECT status FROM catalog_apps WHERE id = $1")
        .bind(&released)
        .fetch_one(&st.db)
        .await
        .unwrap();
    assert_eq!(status, "listed");

    sqlx::query("DELETE FROM catalog_apps WHERE id = ANY($1)")
        .bind(vec![first, second, released])
        .execute(&st.db)
        .await
        .unwrap();
}

fn launch_input(id: &str) -> catalog::AppInput {
    catalog::AppInput {
        id: id.into(),
        client_id: "client-vietword".into(),
        name: "VietWord".into(),
        developer: "VietSoft".into(),
        developer_verified: true,
        first_party: true,
        summary: "Soạn thảo văn bản".into(),
        description: "Soạn thảo văn bản tiếng Việt.".into(),
        category: "Văn phòng".into(),
        license: "Phần mềm độc quyền".into(),
        ..Default::default()
    }
}

fn version(v: &str, platform: &str) -> catalog::VersionInput {
    catalog::VersionInput {
        version: v.into(),
        platform: platform.into(),
        size_bytes: 1234,
        tuf_target: format!("vietword-{v}-{platform}.zip"),
        changelog: "Bản đầu tiên".into(),
    }
}

async fn launch(
    st: &AppState,
    a: &catalog::AppInput,
    v: &catalog::VersionInput,
) -> catalog::LaunchOutcome {
    let mut tx = st.db.begin().await.unwrap();
    let out = catalog::launch_in(&mut tx, a, v).await.unwrap();
    tx.commit().await.unwrap();
    st.catalog.clear();
    out
}

async fn status(st: &AppState, id: &str) -> Option<String> {
    sqlx::query_scalar("SELECT status FROM catalog_apps WHERE id = $1")
        .bind(id)
        .fetch_optional(&st.db)
        .await
        .unwrap()
}

/// launch-upcoming-app, scenario "Ra mắt cùng lúc ký gói" (phần danh mục) và "Ký thêm nền tảng sau
/// khi ra mắt": phần mềm sắp ra mắt thành app đã phát hành, giữ 3 ảnh đã nạp, rời danh sách sắp
/// ra mắt; ký thêm nền tảng chỉ thêm phiên bản.
#[tokio::test]
async fn launching_an_upcoming_app_lists_it_with_its_screenshots() {
    let Some(st) = state().await else { return };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let id = format!("up-l-{stamp}");
    let shots: Vec<_> = (0..3)
        .map(|i| upcoming::ShotData {
            bytes: png(1280, 800 + i),
            alt: format!("Ảnh {i}"),
        })
        .collect();
    upcoming::upsert(
        &st.db,
        &st.catalog,
        &shots_store(&st),
        &input(&id, 5),
        Some(&shots),
    )
    .await
    .unwrap();
    assert!(catalog::detail(&st.db, &id).await.unwrap().is_none());

    let out = launch(&st, &launch_input(&id), &version("1.0.0", "windows-x64")).await;
    assert_eq!(out, catalog::LaunchOutcome::Launched);
    assert_eq!(status(&st, &id).await.as_deref(), Some("listed"));
    let d = catalog::detail(&st.db, &id)
        .await
        .unwrap()
        .expect("có trong Store");
    assert_eq!(d.listing.name, "VietWord");
    assert_eq!(d.license, "Phần mềm độc quyền");
    assert_eq!(d.listing.platforms, ["windows-x64"]);
    assert_eq!(
        d.screenshots,
        (0..3)
            .map(|n| upcoming::shot_url(
                &id,
                n,
                Some(&feco_storage::sha256_hex(&shots[n as usize].bytes))
            ))
            .collect::<Vec<_>>()
    );
    assert!(upcoming::list(&st.db)
        .await
        .unwrap()
        .iter()
        .all(|p| p.slug != id));

    // Ảnh vẫn phục vụ từ chính máy chủ sau khi ra mắt.
    let st = std::sync::Arc::new(st);
    let res = feco_server::router(st.clone())
        .oneshot(
            axum::http::Request::builder()
                .uri(format!("/upcoming/{id}/shots/1"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), axum::http::StatusCode::OK);

    // Scenario "Liên kết cũ tới trang giới thiệu": 308 tới Store; mã không có, sai dạng thì 404.
    let get = |uri: String| {
        let st = st.clone();
        async move {
            feco_server::router(st)
                .oneshot(
                    axum::http::Request::builder()
                        .uri(uri)
                        .body(axum::body::Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap()
        }
    };
    let res = get(format!("/upcoming/{id}")).await;
    assert_eq!(res.status(), axum::http::StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        res.headers()[axum::http::header::LOCATION],
        format!("/store/{id}").as_str()
    );
    for missing in ["/upcoming/khong-co-app-nay", "/upcoming/Sai..Dang"] {
        assert_eq!(
            get(missing.to_owned()).await.status(),
            axum::http::StatusCode::NOT_FOUND,
            "{missing}"
        );
    }

    // Ký thêm nền tảng: thêm phiên bản, vẫn đã phát hành, vẫn giữ ảnh.
    let out = launch(&st, &launch_input(&id), &version("1.0.0", "macos-arm64")).await;
    assert_eq!(out, catalog::LaunchOutcome::Updated);
    assert_eq!(status(&st, &id).await.as_deref(), Some("listed"));
    let d = catalog::detail(&st.db, &id).await.unwrap().unwrap();
    let mut platforms = d.listing.platforms.clone();
    platforms.sort();
    assert_eq!(platforms, ["macos-arm64", "windows-x64"]);
    assert_eq!(d.screenshots.len(), 3);

    // Dọn dữ liệu thử: test dùng chung CSDL dev, dòng còn lại sẽ hiện trên web.
    sqlx::query("DELETE FROM catalog_apps WHERE id = $1")
        .bind(&id)
        .execute(&st.db)
        .await
        .unwrap();
}

/// launch-upcoming-app: app đã gỡ hoặc không có thì `launch_in` không đổi gì (design D3).
#[tokio::test]
async fn launching_a_removed_or_missing_app_changes_nothing() {
    let Some(st) = state().await else { return };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let id = format!("up-x-{stamp}");
    catalog::upsert_app(&st.db, &st.catalog, &launch_input(&id))
        .await
        .unwrap();
    catalog::release_version(&st.db, &st.catalog, &id, &version("1.0.0", "windows-x64"))
        .await
        .unwrap();
    assert!(catalog::remove_app(&st.db, &st.catalog, &id, "thử nghiệm")
        .await
        .unwrap());
    let mut renamed = launch_input(&id);
    renamed.name = "Tên mới".into();
    let out = launch(&st, &renamed, &version("2.0.0", "windows-x64")).await;
    assert_eq!(out, catalog::LaunchOutcome::Skipped);
    assert_eq!(status(&st, &id).await.as_deref(), Some("removed"));
    let (name, versions): (String, i64) = sqlx::query_as(
        "SELECT a.name, (SELECT count(*) FROM catalog_versions v WHERE v.app_id = a.id)
         FROM catalog_apps a WHERE a.id = $1",
    )
    .bind(&id)
    .fetch_one(&st.db)
    .await
    .unwrap();
    assert_eq!((name.as_str(), versions), ("VietWord", 1));

    let missing = format!("up-none-{stamp}");
    let out = launch(
        &st,
        &launch_input(&missing),
        &version("1.0.0", "windows-x64"),
    )
    .await;
    assert_eq!(out, catalog::LaunchOutcome::Skipped);
    assert_eq!(status(&st, &missing).await, None);

    // Dọn dữ liệu thử: test dùng chung CSDL dev, dòng còn lại sẽ hiện trên web.
    sqlx::query("DELETE FROM catalog_apps WHERE id = $1")
        .bind(&id)
        .execute(&st.db)
        .await
        .unwrap();
}

/// launch-upcoming-app, "Ẩn mục Sắp ra mắt trên header": `refresh_any` đọc trạng thái thật
/// (còn ít nhất một phần mềm sắp ra mắt thì bật lại cờ đang tắt).
#[tokio::test]
async fn header_flag_follows_the_catalog() {
    let Some(st) = state().await else { return };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let id = format!("up-h-{stamp}");
    upcoming::upsert(&st.db, &st.catalog, &shots_store(&st), &input(&id, 9), None)
        .await
        .unwrap();
    upcoming::set_any(false);
    upcoming::refresh_any(&st.db).await;
    assert!(upcoming::any());

    // Dọn dữ liệu thử: test dùng chung CSDL dev, dòng còn lại sẽ hiện trên web.
    sqlx::query("DELETE FROM catalog_apps WHERE id = $1")
        .bind(&id)
        .execute(&st.db)
        .await
        .unwrap();
}

/// GET qua router của máy chủ: (mã, Cache-Control, nội dung).
async fn fetch(st: &std::sync::Arc<AppState>, uri: &str) -> (u16, String, Vec<u8>) {
    let res = feco_server::router(st.clone())
        .oneshot(
            axum::http::Request::builder()
                .uri(uri)
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = res.status().as_u16();
    let cache = res
        .headers()
        .get(axum::http::header::CACHE_CONTROL)
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    (
        status,
        cache,
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
}

fn stamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}

/// screenshots-on-blob, scenario "Ảnh nằm trên Blob" và "Ảnh cũ trong cơ sở dữ liệu": ảnh mới nằm
/// ở nơi lưu ảnh theo khóa băm, CSDL không có nội dung ảnh; ảnh cũ (nội dung trong CSDL) vẫn hiện.
#[tokio::test]
async fn screenshots_live_in_the_store_not_the_database() {
    let Some(st) = state().await else { return };
    let id = format!("up-blob-{}", stamp());
    let shots: Vec<_> = (0..3)
        .map(|i| upcoming::ShotData {
            bytes: png(1280, 700 + i),
            alt: format!("Ảnh {i}"),
        })
        .collect();
    upcoming::upsert(
        &st.db,
        &st.catalog,
        &shots_store(&st),
        &input(&id, 1),
        Some(&shots),
    )
    .await
    .unwrap();
    type Row = (i16, Option<Vec<u8>>, Option<String>, Option<String>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT position, bytes, blob_key, sha256 FROM catalog_upcoming_shots
         WHERE app_id = $1 ORDER BY position",
    )
    .bind(&id)
    .fetch_all(&st.db)
    .await
    .unwrap();
    assert_eq!(rows.len(), 3);
    let store = shots_store(&st);
    for (i, (_, bytes, key, sha)) in rows.iter().enumerate() {
        let sha_expected = feco_storage::sha256_hex(&shots[i].bytes);
        assert!(bytes.is_none(), "CSDL không giữ nội dung ảnh");
        assert_eq!(sha.as_deref(), Some(sha_expected.as_str()));
        assert_eq!(
            key.as_deref(),
            Some(format!("{id}/{sha_expected}.png").as_str())
        );
        assert!(store.exists(key.as_deref().unwrap()).await.unwrap());
    }
    // Trang dùng đường dẫn có ?v= của từng ảnh.
    let p = upcoming::list(&st.db)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.slug == id)
        .unwrap();
    let sha0 = feco_storage::sha256_hex(&shots[0].bytes);
    assert_eq!(
        p.shots[0].src,
        format!("/upcoming/{id}/shots/0?v={}", &sha0[..8])
    );

    let st = std::sync::Arc::new(st);
    let (code, cache, body) = fetch(&st, &p.shots[0].src).await;
    assert_eq!((code, body), (200, shots[0].bytes.clone()));
    assert_eq!(cache, feco_storage::CACHE_IMMUTABLE, "có ?v= đúng: giữ lâu");
    let (code, cache, _) = fetch(&st, &format!("/upcoming/{id}/shots/0")).await;
    assert_eq!((code, cache.as_str()), (200, "public, max-age=300"));
    let (code, cache, _) = fetch(&st, &format!("/upcoming/{id}/shots/0?v=deadbeef")).await;
    assert_eq!(
        (code, cache.as_str()),
        (200, "public, max-age=300"),
        "?v= sai"
    );
    assert_eq!(fetch(&st, &format!("/upcoming/{id}/shots/7")).await.0, 404);

    // Ảnh cũ: nội dung trong CSDL, không có khóa blob.
    let old = png(640, 400);
    sqlx::query(
        "INSERT INTO catalog_upcoming_shots (app_id, position, mime, width, height, alt, bytes)
         VALUES ($1, 3, 'image/png', 640, 400, 'cũ', $2)",
    )
    .bind(&id)
    .bind(&old)
    .execute(&st.db)
    .await
    .unwrap();
    let p = upcoming::list(&st.db)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.slug == id)
        .unwrap();
    assert_eq!(p.shots.len(), 4);
    assert_eq!(p.shots[3].src, format!("/upcoming/{id}/shots/3"));
    let (code, _, body) = fetch(&st, &p.shots[3].src).await;
    assert_eq!((code, body), (200, old));

    sqlx::query("DELETE FROM catalog_apps WHERE id = $1")
        .bind(&id)
        .execute(&st.db)
        .await
        .unwrap();
}

/// screenshots-on-blob, scenario "Thay ảnh VietMail đã lên kệ" và "Ảnh lỗi thì không đổi gì".
#[tokio::test]
async fn set_screenshots_only_replaces_the_images_of_a_listed_app() {
    let Some(st) = state().await else { return };
    let id = format!("up-set-{}", stamp());
    let mut app = launch_input(&id);
    app.description = "Thư điện tử tiếng Việt.".into();
    app.price_vnd = 49_000;
    catalog::upsert_app(&st.db, &st.catalog, &app)
        .await
        .unwrap();
    // App chỉ hiện trong Store khi đã có phiên bản.
    assert!(catalog::detail(&st.db, &id).await.unwrap().is_none());
    catalog::release_version(&st.db, &st.catalog, &id, &version("0.1.0", "windows-x64"))
        .await
        .unwrap();

    let shots: Vec<_> = (0..4)
        .map(|i| upcoming::ShotData {
            bytes: png(1920, 1000 + i),
            alt: format!("Ảnh {i}"),
        })
        .collect();
    let n = upcoming::set_screenshots(&st.db, &st.catalog, &shots_store(&st), &id, &shots)
        .await
        .unwrap();
    assert_eq!(n, 4);
    let d = catalog::detail(&st.db, &id).await.unwrap().unwrap();
    assert_eq!(d.screenshots.len(), 4);
    assert!(d.screenshots[0].starts_with(&format!("/upcoming/{id}/shots/0?v=")));
    assert_eq!(d.description, "Thư điện tử tiếng Việt.", "chỉ đổi ảnh");
    assert_eq!(d.listing.name, "VietWord");

    // Một ảnh quá 2 MB: báo lỗi, ảnh đang có giữ nguyên.
    let mut big = png(100, 100);
    big.resize(upcoming::MAX_SHOT_BYTES + 1, 0);
    let bad = [
        shots[0].clone(),
        upcoming::ShotData {
            bytes: big,
            alt: String::new(),
        },
    ];
    let err = upcoming::set_screenshots(&st.db, &st.catalog, &shots_store(&st), &id, &bad)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("ảnh 2"), "{err}");
    let after = catalog::detail(&st.db, &id).await.unwrap().unwrap();
    assert_eq!(after.screenshots, d.screenshots);

    // App không có trong danh mục: báo lỗi.
    assert!(upcoming::set_screenshots(
        &st.db,
        &st.catalog,
        &shots_store(&st),
        "khong-co-app-nay",
        &shots
    )
    .await
    .is_err());

    sqlx::query("DELETE FROM catalog_apps WHERE id = $1")
        .bind(&id)
        .execute(&st.db)
        .await
        .unwrap();
}

/// screenshots-on-blob, scenario "app.json chỉ có thông tin còn thiếu" và "Nhà phát triển phát
/// hành bản mới": ra mắt lấy thông tin đã nạp lúc sắp ra mắt; ghi app với `screenshots` rỗng (như
/// khi người duyệt phát hành phiên bản mới, `developer::release`) giữ ảnh đang có.
#[tokio::test]
async fn launch_carries_upcoming_info_and_releases_keep_screenshots() {
    let Some(st) = state().await else { return };
    let id = format!("up-carry-{}", stamp());
    let shots: Vec<_> = (0..2)
        .map(|i| upcoming::ShotData {
            bytes: png(1360, 820 + i),
            alt: String::new(),
        })
        .collect();
    let mut up = input(&id, 2);
    up.name = "VietCell".into();
    up.summary = "Bảng tính tiếng Việt".into();
    upcoming::upsert(&st.db, &st.catalog, &shots_store(&st), &up, Some(&shots))
        .await
        .unwrap();

    let minimal = catalog::AppInput {
        id: id.clone(),
        client_id: "client-vietcell".into(),
        license: "Phần mềm độc quyền".into(),
        category: "Văn phòng".into(),
        ..Default::default()
    };
    let out = launch(&st, &minimal, &version("1.0.0", "windows-x64")).await;
    assert_eq!(out, catalog::LaunchOutcome::Launched);
    let d = catalog::detail(&st.db, &id).await.unwrap().unwrap();
    assert_eq!(d.listing.name, "VietCell");
    assert_eq!(d.listing.developer, "VietSoft");
    assert_eq!(d.listing.summary, "Bảng tính tiếng Việt");
    assert_eq!(d.description, up.description);
    assert_eq!(d.listing.category, "Văn phòng");
    assert_eq!(d.screenshots.len(), 2);

    // Phát hành phiên bản mới ghi app với screenshots rỗng: ảnh giữ nguyên.
    let mut release = minimal.clone();
    release.name = "VietCell".into();
    release.description = "Bảng tính, bản 1.1.".into();
    catalog::upsert_app(&st.db, &st.catalog, &release)
        .await
        .unwrap();
    let after = catalog::detail(&st.db, &id).await.unwrap().unwrap();
    assert_eq!(after.screenshots, d.screenshots);
    assert_eq!(after.description, "Bảng tính, bản 1.1.");

    sqlx::query("DELETE FROM catalog_apps WHERE id = $1")
        .bind(&id)
        .execute(&st.db)
        .await
        .unwrap();
}

/// store-detail-like-upcoming, scenario "Ra mắt không kèm logo": `app.json` không có `icon_file` thì
/// app nhận logo PNG đã thiết kế; danh mục để trống giữ giá trị đang có.
#[tokio::test]
async fn launch_without_icon_uses_the_designed_logo() {
    let Some(st) = state().await else { return };
    // Mã có logo đã thiết kế: dùng "vietword" nếu CSDL test chưa có, không thì bỏ qua.
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM catalog_apps WHERE id = 'vietword')")
            .fetch_one(&st.db)
            .await
            .unwrap();
    if exists {
        eprintln!("bỏ qua: CSDL test đã có vietword");
        return;
    }
    upcoming::upsert(
        &st.db,
        &st.catalog,
        &shots_store(&st),
        &input("vietword", 1),
        None,
    )
    .await
    .unwrap();
    sqlx::query("UPDATE catalog_apps SET category = 'Văn phòng' WHERE id = 'vietword'")
        .execute(&st.db)
        .await
        .unwrap();
    let minimal = catalog::AppInput {
        id: "vietword".into(),
        client_id: "client-vietword".into(),
        license: "Phần mềm độc quyền".into(),
        ..Default::default()
    };
    let out = launch(&st, &minimal, &version("1.0.0", "windows-x64")).await;
    assert_eq!(out, catalog::LaunchOutcome::Launched);
    let d = catalog::detail(&st.db, "vietword").await.unwrap().unwrap();
    assert!(d.listing.has_icon, "có logo đã thiết kế");
    assert_eq!(d.listing.category, "Văn phòng");
    sqlx::query("DELETE FROM catalog_apps WHERE id = 'vietword'")
        .execute(&st.db)
        .await
        .unwrap();
}

/// Ra mắt không kèm `--icon`: target TUF vẫn được ký kèm logo (VietLauncher chỉ đọc logo từ
/// metadata TUF), theo thứ tự `icon_file`, logo trong danh mục, logo đã thiết kế.
#[tokio::test]
async fn launch_icon_for_the_signed_target() {
    let Some(st) = state().await else { return };
    let mut app = catalog::AppInput {
        id: "vietmail".into(),
        ..Default::default()
    };
    assert!(
        catalog::launch_icon(&st.db, &app).await.unwrap().is_some(),
        "app có logo đã thiết kế"
    );
    app.icon = Some("iVBORw0KGgo=".into());
    assert_eq!(
        catalog::launch_icon(&st.db, &app).await.unwrap().as_deref(),
        Some("iVBORw0KGgo="),
        "icon_file của app.json đứng trước"
    );
    let other = catalog::AppInput {
        id: format!("up-noicon-{}", stamp()),
        ..Default::default()
    };
    assert_eq!(catalog::launch_icon(&st.db, &other).await.unwrap(), None);
}

/// store-detail-like-upcoming, scenario "Chỉ đổi mô tả": `add-app` với app đã có chỉ đổi các trường
/// có trong tệp và không rỗng.
#[tokio::test]
async fn add_app_updates_only_the_given_fields() {
    let Some(st) = state().await else { return };
    let id = format!("up-merge-{}", stamp());
    let mut app = launch_input(&id);
    app.price_vnd = 49_000;
    app.summary = "Thư điện tử".into();
    catalog::upsert_app(&st.db, &st.catalog, &app)
        .await
        .unwrap();
    catalog::release_version(&st.db, &st.catalog, &id, &version("0.1.0", "windows-x64"))
        .await
        .unwrap();

    let value = serde_json::json!({ "id": id, "description": "Mô tả mới.", "name": "" });
    let merged = catalog::merge_with_current(&st.db, value).await.unwrap();
    let input = catalog::app_from_value(merged).unwrap();
    catalog::upsert_app(&st.db, &st.catalog, &input)
        .await
        .unwrap();
    let d = catalog::detail(&st.db, &id).await.unwrap().unwrap();
    assert_eq!(d.description, "Mô tả mới.");
    assert_eq!(d.listing.name, "VietWord", "chuỗi rỗng giữ giá trị cũ");
    assert_eq!(d.listing.summary, "Thư điện tử");
    assert_eq!(d.listing.category, "Văn phòng");
    assert_eq!(d.listing.price_vnd, 49_000);
    assert_eq!(d.license, "Phần mềm độc quyền");
    assert_eq!(d.listing.client_id, "client-vietword");

    // App chưa có: ghi nguyên như trước.
    let fresh = serde_json::json!({ "id": format!("{id}-new"), "name": "Mới" });
    let merged = catalog::merge_with_current(&st.db, fresh.clone())
        .await
        .unwrap();
    assert_eq!(merged, fresh);

    sqlx::query("DELETE FROM catalog_apps WHERE id = $1")
        .bind(&id)
        .execute(&st.db)
        .await
        .unwrap();
}
