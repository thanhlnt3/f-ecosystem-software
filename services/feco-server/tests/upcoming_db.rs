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
    let state = AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap();
    store::MIGRATOR.run(&state.db).await.unwrap();
    Some(state)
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
    upcoming::upsert(&st.db, &st.catalog, &input(&id, 1), Some(&shots))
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
    upcoming::upsert(&st.db, &st.catalog, &input(&id, 1), None)
        .await
        .unwrap();
    assert_eq!(find(upcoming::list(&st.db).await.unwrap()).shots.len(), 2);

    // Ảnh sai định dạng: từ chối cả lần nạp, ảnh cũ còn nguyên.
    let bad = [upcoming::ShotData {
        bytes: b"<svg onload=alert(1)>".to_vec(),
        alt: String::new(),
    }];
    let err = upcoming::upsert(&st.db, &st.catalog, &input(&id, 1), Some(&bad))
        .await
        .unwrap_err();
    assert!(matches!(err, upcoming::UpcomingError::Invalid(_)), "{err}");
    assert_eq!(find(upcoming::list(&st.db).await.unwrap()).shots.len(), 2);

    // Mảng rỗng: xóa hết ảnh.
    upcoming::upsert(&st.db, &st.catalog, &input(&id, 1), Some(&[]))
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

    upcoming::upsert(&st.db, &st.catalog, &input(&second, -999_998), None)
        .await
        .unwrap();
    upcoming::upsert(&st.db, &st.catalog, &input(&first, -999_999), None)
        .await
        .unwrap();
    // Nạp lại thì cập nhật, không thêm dòng mới.
    let mut again = input(&first, -999_999);
    again.summary = "Trình duyệt web an toàn".into();
    upcoming::upsert(&st.db, &st.catalog, &again, None)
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
    let err = upcoming::upsert(&st.db, &st.catalog, &input(&released, 1), None)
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
    upcoming::upsert(&st.db, &st.catalog, &input(&id, 5), Some(&shots))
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
            .map(|n| format!("/upcoming/{id}/shots/{n}"))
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
    upcoming::upsert(&st.db, &st.catalog, &input(&id, 9), None)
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
