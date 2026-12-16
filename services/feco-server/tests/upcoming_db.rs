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
