//! Thay đổi repo-linked-submission, task 6.4: migration `0031` bỏ phát hành dần. Bản đang phát
//! hành dưới 100% (hoặc kênh beta) lên 100% kênh `stable`; bản đang tạm dừng giữ nguyên.
//!
//! Chỉ chạy khi đặt `FECO_DB_TEST=1`; dùng `FECO_DATABASE_URL` (mặc định Postgres của
//! infra/docker-compose.yml) để tạo một CSDL tạm, chạy các migration trước `0031`, ghi dữ liệu
//! kiểu cũ, rồi chạy `0031`.
//!
//!     FECO_DB_TEST=1 FECO_DATABASE_URL=postgres://feco:feco-dev-only@127.0.0.1:5433/feco \
//!         cargo test -p feco-server --test rollout_migration

use feco_server::store;
use sqlx::{postgres::PgPoolOptions, Executor, PgPool};

const DEFAULT_URL: &str = "postgres://feco:feco-dev-only@127.0.0.1:5433/feco";

/// CSDL trống tên `name` trên cùng máy chủ với `FECO_DATABASE_URL`.
async fn fresh_database(name: &str) -> Option<(PgPool, PgPool)> {
    if std::env::var("FECO_DB_TEST").is_err() {
        eprintln!("bỏ qua: đặt FECO_DB_TEST=1 và chạy Postgres để kiểm thử migration");
        return None;
    }
    let url = std::env::var("FECO_DATABASE_URL").unwrap_or_else(|_| DEFAULT_URL.into());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    admin
        .execute(format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)").as_str())
        .await
        .unwrap();
    admin
        .execute(format!("CREATE DATABASE {name}").as_str())
        .await
        .unwrap();
    let (base, _) = url.rsplit_once('/').unwrap();
    let db = PgPoolOptions::new()
        .max_connections(1)
        .connect(&format!("{base}/{name}"))
        .await
        .unwrap();
    Some((admin, db))
}

/// Chạy nguyên văn các migration có số thứ tự trong `range`.
async fn apply(db: &PgPool, range: std::ops::RangeInclusive<i64>) {
    for m in store::MIGRATOR
        .iter()
        .filter(|m| range.contains(&m.version))
    {
        let mut tx = db.begin().await.unwrap();
        tx.execute(&*m.sql)
            .await
            .unwrap_or_else(|e| panic!("migration {}: {e}", m.version));
        tx.commit().await.unwrap();
    }
}

#[tokio::test]
async fn gradual_rollouts_become_full_stable_releases() {
    let name = format!("feco_rollout_mig_{}", std::process::id());
    let Some((admin, db)) = fresh_database(&name).await else {
        return;
    };
    apply(&db, 1..=30).await;

    // Dữ liệu kiểu cũ: SoundLab 1.2.0 phát hành 10% stable, 1.3.0 đang tạm dừng ở 30%,
    // 1.1.0 đã phát hành 100% (beta), 1.0.0 phát hành đủ.
    db.execute(
        "INSERT INTO developer_accounts (id, kind, display_name, domain_token)
         VALUES ('00000000-0000-0000-0000-0000000000a1', 'individual', 'SoundLab', 't');
         INSERT INTO developer_apps (app_id, account_id, client_id, name, kind)
         VALUES ('soundlab', '00000000-0000-0000-0000-0000000000a1', 'c', 'SoundLab', 'desktop');
         INSERT INTO catalog_apps (id, client_id, name, developer, license, search_text)
         VALUES ('soundlab', 'c', 'SoundLab', 'SoundLab', 'MIT', 'soundlab');",
    )
    .await
    .unwrap();
    for (n, version, status, channel, percent) in [
        (1, "1.0.0", "released", "stable", 100),
        (2, "1.1.0", "released", "beta", 100),
        (3, "1.2.0", "released", "stable", 10),
        (4, "1.3.0", "paused", "stable", 30),
    ] {
        sqlx::query(
            "INSERT INTO app_versions (id, app_id, version, manifest, manifest_toml, status, channel,
                                       rollout_percent, created_by)
             VALUES ($1, 'soundlab', $2, '{}', '', $3, $4, $5, '00000000-0000-0000-0000-0000000000a1')",
        )
        .bind(uuid::Uuid::from_u128(n))
        .bind(version)
        .bind(status)
        .bind(channel)
        .bind(percent)
        .execute(&db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO catalog_versions (app_id, version, platform, size_bytes, tuf_target, channel,
                                           rollout_percent)
             VALUES ('soundlab', $1, 'windows-x64', 1, $2, $3, $4)",
        )
        .bind(version)
        .bind(format!("soundlab/{version}/windows-x64.zip"))
        .bind(channel)
        .bind(percent)
        .execute(&db)
        .await
        .unwrap();
    }

    apply(&db, 31..=31).await;

    let versions: Vec<(String, String, Option<String>, i32)> = sqlx::query_as(
        "SELECT version, status, channel, rollout_percent FROM app_versions ORDER BY version",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    let catalog: Vec<(String, String, i32)> = sqlx::query_as(
        "SELECT version, channel, rollout_percent FROM catalog_versions ORDER BY version",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    db.close().await;
    admin
        .execute(format!("DROP DATABASE {name} WITH (FORCE)").as_str())
        .await
        .unwrap();

    let s = |v: &str| v.to_owned();
    assert_eq!(
        versions,
        [
            (s("1.0.0"), s("released"), Some(s("stable")), 100),
            (s("1.1.0"), s("released"), Some(s("stable")), 100),
            (s("1.2.0"), s("released"), Some(s("stable")), 100),
            (s("1.3.0"), s("paused"), Some(s("stable")), 30),
        ],
        "bản 10% thành 100%, bản tạm dừng giữ nguyên"
    );
    assert_eq!(
        catalog,
        [
            (s("1.0.0"), s("stable"), 100),
            (s("1.1.0"), s("stable"), 100),
            (s("1.2.0"), s("stable"), 100),
            (s("1.3.0"), s("stable"), 30),
        ]
    );
}
