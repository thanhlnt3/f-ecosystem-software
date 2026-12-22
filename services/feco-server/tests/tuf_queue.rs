//! Hàng đợi ký kho phân phối (thay đổi blob-storage-for-distribution, design B3, tasks 2.1–2.3).
//!
//! Cần PostgreSQL thật; chỉ chạy khi đặt `FECO_E2E=1` (như các test E2E khác). Mỗi test dùng
//! CSDL `feco_tuf_queue` cạnh `FECO_DATABASE_URL` và một kho TUF riêng trong thư mục tạm. Các test
//! chạy lần lượt vì dùng chung bảng `tuf_jobs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use feco_config::Config;
use feco_server::tuf_queue::{self, Payload, ReleaseHook, ReleasedPackage, Round};
use feco_server::{store, AppState};
use feco_tuf::{keys, Change, Client, Expiry, InitKeys, Repo, TargetMeta};

static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn ready() -> bool {
    if std::env::var("FECO_E2E").is_err() {
        eprintln!("bỏ qua: đặt FECO_E2E=1 và chạy PostgreSQL để kiểm hàng đợi ký");
        return false;
    }
    true
}

fn database_url() -> String {
    let base = std::env::var("FECO_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://feco:feco-dev-only@127.0.0.1:5432/feco".to_owned());
    let mut u = url::Url::parse(&base).expect("FECO_DATABASE_URL hợp lệ");
    u.set_path("/feco_tuf_queue");
    u.to_string()
}

async fn ensure_database(url: &str) {
    use sqlx::Connection;
    let parsed = url::Url::parse(url).unwrap();
    let name = parsed.path().trim_start_matches('/').to_owned();
    let mut admin = parsed.clone();
    admin.set_path("/postgres");
    let mut conn = sqlx::PgConnection::connect(admin.as_str())
        .await
        .expect("kết nối Postgres");
    let exists: Option<i32> = sqlx::query_scalar("SELECT 1 FROM pg_database WHERE datname = $1")
        .bind(&name)
        .fetch_optional(&mut conn)
        .await
        .unwrap();
    if exists.is_none() {
        sqlx::query(&format!("CREATE DATABASE \"{name}\""))
            .execute(&mut conn)
            .await
            .unwrap();
    }
}

struct Fixture {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    repo: Repo,
    vars: HashMap<String, String>,
    state: AppState,
}

impl Fixture {
    async fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let mut paths = Vec::new();
        let mut public = Vec::new();
        for name in [
            "root-1",
            "root-2",
            "root-3",
            "targets",
            "snapshot",
            "timestamp",
        ] {
            let path = dir.join("keys").join(format!("{name}.pk8"));
            keys::generate(&path).await.unwrap();
            public.push(
                keys::public_key(keys::source(&path).as_ref())
                    .await
                    .unwrap(),
            );
            paths.push(path);
        }
        let repo = Repo::open(dir.join("tuf"));
        let signers: Vec<_> = [0, 1, 3, 4, 5]
            .iter()
            .map(|i| keys::source(&paths[*i]))
            .collect();
        repo.init(
            &InitKeys {
                root: public[..3].to_vec(),
                root_threshold: 2,
                targets: vec![public[3].clone()],
                snapshot: vec![public[4].clone()],
                timestamp: vec![public[5].clone()],
            },
            &signers,
            Expiry::default(),
            jiff::Timestamp::now(),
        )
        .await
        .unwrap();
        let sign_keys = paths[3..]
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(",");
        let url = database_url();
        ensure_database(&url).await;
        let vars: HashMap<String, String> = [
            ("FECO_ENV", "dev".to_owned()),
            ("FECO_DATABASE_URL", url),
            ("FECO_TUF_REPO", repo.dir().to_string_lossy().into_owned()),
            ("FECO_TUF_SIGN_KEYS", sign_keys),
            (
                "FECO_PACKAGE_DIR",
                dir.join("packages").to_string_lossy().into_owned(),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        let state = AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap();
        store::MIGRATOR.run(&state.db).await.expect("migration");
        // Mỗi test bắt đầu với hàng đợi và cảnh báo trống.
        sqlx::query("DELETE FROM tuf_jobs")
            .execute(&state.db)
            .await
            .unwrap();
        sqlx::query("DELETE FROM admin_alerts WHERE kind = 'tuf_queue_failing'")
            .execute(&state.db)
            .await
            .unwrap();
        Fixture {
            _tmp: tmp,
            dir,
            repo,
            vars,
            state,
        }
    }

    /// Một AppState khác (bộ xử lý của một bản máy chủ khác) trên cùng CSDL và kho.
    fn other_state(&self) -> AppState {
        AppState::from_config(&Config::from_vars(&self.vars).unwrap()).unwrap()
    }

    async fn package(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.dir.join("packages").join(name);
        tokio::fs::create_dir_all(path.parent().unwrap())
            .await
            .unwrap();
        tokio::fs::write(&path, content).await.unwrap();
        path
    }

    async fn client(&self, name: &str) -> Client {
        Client::for_local_repo(
            &self.repo,
            &self.repo.root_path(1),
            self.dir.join("clients").join(name),
        )
        .await
        .unwrap()
    }

    async fn targets_version(&self) -> u64 {
        self.client(&format!("c-{}", uuid::Uuid::new_v4()))
            .await
            .sync()
            .await
            .unwrap()
            .targets_version
    }

    async fn enqueue(&self, kind: &str, payload: &Payload) -> i64 {
        tuf_queue::enqueue(&self.state.db, kind, payload, "test")
            .await
            .unwrap()
    }

    async fn status(&self, id: i64) -> (String, i32, Option<String>) {
        sqlx::query_as("SELECT status, attempts, last_error FROM tuf_jobs WHERE id = $1")
            .bind(id)
            .fetch_one(&self.state.db)
            .await
            .unwrap()
    }

    /// Cho mọi yêu cầu đến hạn ngay (bỏ thời gian chờ thử lại).
    async fn due_now(&self) {
        sqlx::query("UPDATE tuf_jobs SET next_attempt_at = now() WHERE status = 'queued'")
            .execute(&self.state.db)
            .await
            .unwrap();
    }

    async fn alerts(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM admin_alerts WHERE kind = 'tuf_queue_failing'")
            .fetch_one(&self.state.db)
            .await
            .unwrap()
    }
}

fn meta(app: &str, version: &str) -> TargetMeta {
    TargetMeta {
        app: app.into(),
        version: version.into(),
        platform: "windows-x64".into(),
        ..Default::default()
    }
}

fn publish(file: &Path, app: &str, version: &str) -> Payload {
    Payload {
        changes: vec![Change::Publish {
            file: file.to_path_buf(),
            name: format!("{app}-{version}-windows-x64.zip"),
            meta: meta(app, version),
            length: None,
            sha256: None,
            source: None,
        }],
        release: None,
        launch: None,
    }
}

/// Scenario "Nhiều yêu cầu ký cùng lúc": phát hành trong lúc có yêu cầu ký lại định kỳ đang
/// chờ; hai bộ xử lý (hai bản máy chủ) chạy cùng lúc. Cả hai yêu cầu được nhận, ký chung một lần,
/// không yêu cầu nào lỗi vì kho bận; khóa tư vấn chặn bộ xử lý thứ hai.
#[tokio::test]
async fn concurrent_requests_are_signed_once() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let f = Fixture::new().await;
    let before = f.targets_version().await;
    tuf_queue::enqueue_maintain(&f.state).await.unwrap();
    // Yêu cầu maintain thứ hai không được thêm khi đã có một yêu cầu đang chờ.
    tuf_queue::enqueue_maintain(&f.state).await.unwrap();
    let file = f.package("soundlab.zip", b"SoundLab 1.2.0").await;
    let a = f
        .enqueue(tuf_queue::PUBLISH, &publish(&file, "soundlab", "1.2.0"))
        .await;
    let other = f.package("notes.zip", b"Notes 1.0.0").await;
    let b = f
        .enqueue(tuf_queue::PUBLISH, &publish(&other, "notes", "1.0.0"))
        .await;
    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM tuf_jobs")
        .fetch_one(&f.state.db)
        .await
        .unwrap();
    assert_eq!(jobs, 3, "một maintain và hai phát hành");

    let second = f.other_state();
    let (r1, r2) = tokio::join!(tuf_queue::process(&f.state), tuf_queue::process(&second));
    let (r1, r2) = (r1.unwrap(), r2.unwrap());
    assert_eq!(r1.done + r2.done, 3, "{r1:?} {r2:?}");
    assert_eq!(r1.failed + r2.failed + r1.retried + r2.retried, 0);
    for id in [a, b] {
        assert_eq!(f.status(id).await.0, "done");
    }
    let client = f.client("launcher").await;
    let state = client.sync().await.expect("kho xác minh được");
    assert_eq!(state.targets_version, before + 1, "cả lô ký một lần");
    assert_eq!(
        client
            .download("soundlab-1.2.0-windows-x64.zip")
            .await
            .unwrap(),
        b"SoundLab 1.2.0"
    );

    // Khóa tư vấn đang bị giữ (bộ xử lý khác, hay `tuf-offline`): lượt này bỏ qua, yêu cầu chờ.
    use sqlx::Connection;
    let mut holder = sqlx::PgConnection::connect(&f.vars["FECO_DATABASE_URL"])
        .await
        .unwrap();
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(tuf_queue::LOCK_KEY)
        .execute(&mut holder)
        .await
        .unwrap();
    let c = f.enqueue(tuf_queue::MAINTAIN, &Payload::default()).await;
    let round = tuf_queue::process(&f.state).await.unwrap();
    assert!(round.busy);
    assert_eq!(f.status(c).await.0, "queued");
    holder.close().await.unwrap();
    let round = tuf_queue::process(&f.state).await.unwrap();
    assert_eq!(round.done, 1);
    assert!(
        !round.signed,
        "metadata còn hạn: ký lại định kỳ không làm gì"
    );
}

/// Yêu cầu không hợp lệ (target đã có với nội dung khác) thành `failed` ngay, không thử lại, và
/// không kéo các yêu cầu khác trong lô.
#[tokio::test]
async fn invalid_request_does_not_block_the_batch() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let f = Fixture::new().await;
    let first = f.package("v1.zip", b"Paint 2.0.0").await;
    let a = f
        .enqueue(tuf_queue::PUBLISH, &publish(&first, "paint", "2.0.0"))
        .await;
    tuf_queue::process(&f.state).await.unwrap();
    assert_eq!(f.status(a).await.0, "done");

    let changed = f.package("v1-changed.zip", b"Paint khac").await;
    let bad = f
        .enqueue(tuf_queue::PUBLISH, &publish(&changed, "paint", "2.0.0"))
        .await;
    let ok_file = f.package("notes.zip", b"Notes").await;
    let good = f
        .enqueue(tuf_queue::PUBLISH, &publish(&ok_file, "notes", "1.0.0"))
        .await;
    let round = tuf_queue::process(&f.state).await.unwrap();
    assert_eq!((round.done, round.failed), (1, 1), "{round:?}");
    let (status, attempts, error) = f.status(bad).await;
    assert_eq!((status.as_str(), attempts), ("failed", 0));
    assert!(error.unwrap().contains("đã tồn tại"));
    assert_eq!(f.status(good).await.0, "done");
}

/// Máy chủ chết sau khi đã ghi `timestamp.json` nhưng trước khi đánh dấu `done`: lượt sau đặt
/// lại dòng `running`, thấy kho đã có thay đổi, không ký phiên bản metadata mới, và phiên bản
/// thành `released`.
#[tokio::test]
async fn crash_after_signing_is_harmless() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let f = Fixture::new().await;
    let db = &f.state.db;
    // Phiên bản `releasing` của một app trong cổng nhà phát triển.
    let account = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO developer_accounts (id, kind, display_name, domain_token)
         VALUES ($1, 'individual', 'Ví Dụ', 'tok')",
    )
    .bind(account)
    .execute(db)
    .await
    .unwrap();
    let app = format!("crash-{}", &account.simple().to_string()[..8]);
    sqlx::query(
        "INSERT INTO developer_apps (app_id, account_id, client_id, name, kind)
         VALUES ($1, $2, $3, 'Crash', 'desktop')",
    )
    .bind(&app)
    .bind(account)
    .bind(format!("client-{app}"))
    .execute(db)
    .await
    .unwrap();
    feco_server::catalog::upsert_app(
        db,
        &f.state.catalog,
        &feco_server::catalog::AppInput {
            id: app.clone(),
            client_id: format!("client-{app}"),
            name: "Crash".into(),
            developer: "Ví Dụ".into(),
            license: "MIT".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let version_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO app_versions (id, app_id, version, manifest, manifest_toml, status, created_by)
         VALUES (gen_random_uuid(), $1, '1.0.0', '{}', '', 'releasing', $2) RETURNING id",
    )
    .bind(&app)
    .bind(account)
    .fetch_one(db)
    .await
    .unwrap();
    let file = f.package("crash.zip", b"Crash 1.0.0").await;
    let target = format!("{app}-1.0.0-windows-x64.zip");
    let mut payload = publish(&file, &app, "1.0.0");
    payload.release = Some(ReleaseHook {
        version_id,
        app_id: app.clone(),
        version: "1.0.0".into(),
        channel: "stable".into(),
        percent: 100,
        changelog: "Bản đầu".into(),
        packages: vec![ReleasedPackage {
            platform: "windows-x64".into(),
            size_bytes: 11,
            tuf_target: target.clone(),
        }],
    });
    let id = f.enqueue(tuf_queue::PUBLISH, &payload).await;

    // Lượt bị chết: đã đánh dấu `running` và đã ký xong kho, chưa kịp ghi `done`.
    sqlx::query("UPDATE tuf_jobs SET status = 'running' WHERE id = $1")
        .bind(id)
        .execute(db)
        .await
        .unwrap();
    let keys: Vec<_> = f
        .state
        .tuf
        .as_ref()
        .unwrap()
        .sign_keys
        .iter()
        .map(keys::source)
        .collect();
    f.repo
        .apply(
            &[payload.changes.clone()],
            &keys,
            Expiry::default(),
            jiff::Timestamp::now(),
        )
        .await
        .unwrap();
    let signed_version = f.targets_version().await;

    let round = tuf_queue::process(&f.state).await.unwrap();
    assert_eq!(
        round,
        Round {
            done: 1,
            ..Round::default()
        }
    );
    assert_eq!(f.status(id).await.0, "done");
    assert_eq!(
        f.targets_version().await,
        signed_version,
        "không ký phiên bản mới"
    );
    let (status, percent): (String, i32) =
        sqlx::query_as("SELECT status, rollout_percent FROM app_versions WHERE id = $1")
            .bind(version_id)
            .fetch_one(db)
            .await
            .unwrap();
    assert_eq!(status, "released");
    let listed: (String, String, i32) = sqlx::query_as(
        "SELECT status, channel, rollout_percent FROM catalog_versions WHERE app_id = $1",
    )
    .bind(&app)
    .fetch_one(db)
    .await
    .unwrap();
    assert_eq!(listed, ("released".into(), "stable".into(), 100));
    assert_eq!(
        percent, 0,
        "phần trăm của app_versions do cổng đặt khi bấm Phát hành"
    );
}

/// Scenario "Không kết nối được Blob": lỗi ở lớp ghi thì yêu cầu ở lại hàng đợi, được thử lại có
/// lùi dần; lần lỗi thứ 3 liên tiếp gửi đúng một cảnh báo; khi kho trả lời lại, yêu cầu xong mà
/// không ai phải bấm lại. Yêu cầu đang chờ hủy được ở bảng quản trị.
#[tokio::test]
async fn transient_errors_are_retried_and_alerted_once() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let f = Fixture::new().await;
    let before = f.targets_version().await;
    let file = f.package("retry.zip", b"Retry 1.0.0").await;
    let id = f
        .enqueue(tuf_queue::PUBLISH, &publish(&file, "retry", "1.0.0"))
        .await;
    f.state.tuf_queue.fail_next_rounds(4);
    for attempt in 1..=4 {
        let round = tuf_queue::process(&f.state).await.unwrap();
        assert_eq!(round.retried, 1, "lượt {attempt}");
        let (status, attempts, error) = f.status(id).await;
        assert_eq!((status.as_str(), attempts), ("queued", attempt));
        assert!(error.unwrap().contains("không kết nối được"));
        // Chưa tới hạn thử lại thì lượt kế tiếp không lấy yêu cầu.
        assert_eq!(
            tuf_queue::process(&f.state).await.unwrap(),
            Round::default()
        );
        f.due_now().await;
        assert_eq!(f.alerts().await, i64::from(attempt >= 3), "lượt {attempt}");
    }
    assert_eq!(f.targets_version().await, before, "kho giữ nguyên khi lỗi");
    let round = tuf_queue::process(&f.state).await.unwrap();
    assert_eq!((round.done, round.signed), (1, true));
    assert_eq!(f.status(id).await.0, "done");
    assert_eq!(f.targets_version().await, before + 1);
    assert_eq!(f.alerts().await, 1, "một cảnh báo cho cả đợt lỗi");
    assert_eq!(
        tuf_queue::backoff(1).as_secs() + tuf_queue::backoff(2).as_secs(),
        40,
        "10 giây rồi 30 giây"
    );
    assert_eq!(tuf_queue::backoff(9).as_secs(), 300);

    // Hủy: chỉ yêu cầu đang chờ; yêu cầu đã hủy không chạy.
    let other = f.package("cancel.zip", b"Cancel").await;
    let c = f
        .enqueue(tuf_queue::PUBLISH, &publish(&other, "cancel", "1.0.0"))
        .await;
    assert!(tuf_queue::cancel(
        &f.state,
        c,
        feco_server::audit::Actor::Admin("qa@f-eco.test".into())
    )
    .await
    .unwrap());
    assert!(
        !tuf_queue::cancel(&f.state, c, feco_server::audit::Actor::System)
            .await
            .unwrap()
    );
    assert_eq!(
        tuf_queue::process(&f.state).await.unwrap(),
        Round::default()
    );
    assert_eq!(f.status(c).await.0, "cancelled");
    assert_eq!(f.targets_version().await, before + 1);
}

/// Một lượt của bộ xử lý sau một lúc (trong khi lệnh đang chờ).
async fn round_later(state: &AppState) -> Round {
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    tuf_queue::process(state).await.unwrap()
}

/// Scenario "Phát hành bản VietLauncher qua hàng đợi" (phần trong máy chủ của `veco-catalog
/// tuf-enqueue`): yêu cầu được thêm, lệnh chờ tới khi bộ xử lý ký xong và thấy `done`; gói khác
/// nội dung cho cùng tên thì thấy `failed` kèm lỗi; hết giờ chờ thì yêu cầu vẫn trong hàng đợi.
#[tokio::test]
async fn enqueue_command_waits_for_the_result() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let f = Fixture::new().await;
    let poll = std::time::Duration::from_millis(50);
    let wait = std::time::Duration::from_secs(20);

    let file = f
        .package("f-launcher-1.23.0-windows-x64.zip", b"VietLauncher 1.23.0")
        .await;
    let id = f
        .enqueue(
            tuf_queue::PUBLISH,
            &publish(&file, "feco-launcher", "1.23.0"),
        )
        .await;
    let (job, round) = tokio::join!(
        tuf_queue::wait_finished(&f.state, id, wait, poll),
        round_later(&f.state)
    );
    assert_eq!(round.done, 1);
    let job = job.unwrap().unwrap();
    assert_eq!(job.status, "done");
    assert_eq!(
        f.client("launcher")
            .await
            .download("feco-launcher-1.23.0-windows-x64.zip")
            .await
            .unwrap(),
        b"VietLauncher 1.23.0"
    );

    // Chạy lại script với cùng gói: yêu cầu đã có trong kho, xong mà không ký gì.
    let again = f
        .enqueue(
            tuf_queue::PUBLISH,
            &publish(&file, "feco-launcher", "1.23.0"),
        )
        .await;
    let (job, round) = tokio::join!(
        tuf_queue::wait_finished(&f.state, again, wait, poll),
        round_later(&f.state)
    );
    assert_eq!(job.unwrap().unwrap().status, "done");
    assert!(!round.signed);

    // Cùng tên, khác nội dung: lỗi của yêu cầu được trả về cho script.
    let other = f.package("other.zip", b"not the same").await;
    let bad = f
        .enqueue(
            tuf_queue::PUBLISH,
            &publish(&other, "feco-launcher", "1.23.0"),
        )
        .await;
    let (job, _) = tokio::join!(
        tuf_queue::wait_finished(&f.state, bad, wait, poll),
        round_later(&f.state)
    );
    let job = job.unwrap().unwrap();
    assert_eq!(job.status, "failed");
    assert!(job.last_error.is_some_and(|e| !e.is_empty()));

    // Không có bộ xử lý: hết giờ chờ, yêu cầu vẫn chờ ký.
    let late = f.enqueue(tuf_queue::MAINTAIN, &Payload::default()).await;
    let job = tuf_queue::wait_finished(&f.state, late, std::time::Duration::from_millis(200), poll)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(job.status, "queued");
}

/// Scenario "Xoay khóa khi hàng đợi đang chạy": `veco-catalog tuf-offline` chờ bộ xử lý ký xong
/// rồi mới chạy, và bộ xử lý không ký gì trong lúc lệnh chạy.
#[tokio::test]
async fn offline_command_waits_for_the_signing_round() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let f = Fixture::new().await;
    use sqlx::Connection;
    use std::sync::atomic::{AtomicBool, Ordering};
    // Bộ xử lý đang ký: giữ khóa tư vấn.
    let mut signing = sqlx::PgConnection::connect(&f.vars["FECO_DATABASE_URL"])
        .await
        .unwrap();
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(tuf_queue::LOCK_KEY)
        .execute(&mut signing)
        .await
        .unwrap();
    let ran = AtomicBool::new(false);
    let (started_tx, started_rx) = tokio::sync::oneshot::channel::<()>();
    let (finish_tx, finish_rx) = tokio::sync::oneshot::channel::<()>();
    let offline = tuf_queue::with_offline_lock(&f.state, async {
        ran.store(true, Ordering::SeqCst);
        started_tx.send(()).unwrap();
        finish_rx.await.unwrap();
    });
    let checks = async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        assert!(
            !ran.load(Ordering::SeqCst),
            "lệnh ngoại tuyến phải chờ lượt ký xong"
        );
        signing.close().await.unwrap();
        started_rx.await.unwrap();
        // Lệnh đang chạy: bộ xử lý bỏ lượt.
        let id = f.enqueue(tuf_queue::MAINTAIN, &Payload::default()).await;
        let round = tuf_queue::process(&f.state).await.unwrap();
        assert!(round.busy);
        assert_eq!(f.status(id).await.0, "queued");
        finish_tx.send(()).unwrap();
        id
    };
    let (offline, id) = tokio::join!(offline, checks);
    offline.unwrap();
    assert!(ran.load(Ordering::SeqCst));
    // Lệnh xong: lượt sau ký bình thường.
    let round = tuf_queue::process(&f.state).await.unwrap();
    assert_eq!(round.done, 1);
    assert_eq!(f.status(id).await.0, "done");
}

/// Azurite đã chạy (`scripts/azurite.sh up`): địa chỉ tài khoản và thư mục SAS của test.
fn azurite() -> Option<(String, PathBuf)> {
    if std::env::var("FECO_TEST_AZURITE").ok().as_deref() != Some("1") {
        eprintln!("bỏ qua: đặt FECO_TEST_AZURITE=1 (xem scripts/azurite.sh) để chạy với Blob");
        return None;
    }
    Some((
        std::env::var("FECO_TEST_BLOB_BASE_URL").expect("FECO_TEST_BLOB_BASE_URL"),
        PathBuf::from(std::env::var("FECO_TEST_BLOB_SAS_DIR").expect("FECO_TEST_BLOB_SAS_DIR")),
    ))
}

/// Scenario "Production thiếu thông tin kết nối", phần SAS: thư mục SAS chưa có tệp (container
/// `blob-sas` chưa chạy) hay SAS đã hết hạn thì máy chủ không khởi động; thông báo nêu tệp, không
/// chứa SAS.
#[tokio::test]
async fn startup_needs_a_valid_sas() {
    let tmp = tempfile::tempdir().unwrap();
    let vars: HashMap<String, String> = [
        ("FECO_ENV", "dev"),
        ("FECO_STORAGE", "blob"),
        (
            "FECO_DOWNLOADS_BASE_URL",
            "https://acct.blob.core.windows.net/downloads",
        ),
        ("FECO_BLOB_SAS_DIR", tmp.path().to_str().unwrap()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect();
    let config = Config::from_vars(&vars).unwrap();
    let blob = feco_server::storage::BlobStores::from_config(&config.developer.storage)
        .unwrap()
        .expect("Blob");
    let wait = std::time::Duration::ZERO;
    let err = feco_server::storage::wait_for_sas(&blob, wait)
        .await
        .unwrap_err();
    assert!(err.contains("tuf.sas"), "{err}");

    for c in ["downloads", "tuf", "files"] {
        std::fs::write(
            tmp.path().join(format!("{c}.sas")),
            "sv=2022-11-02&se=2020-01-01T00%3A00Z&sp=r&sig=bimat",
        )
        .unwrap();
    }
    let err = feco_server::storage::wait_for_sas(&blob, wait)
        .await
        .unwrap_err();
    assert!(err.contains("hết hạn"), "{err}");
    assert!(!err.contains("bimat"), "{err}");
}

/// Scenario "SAS không được làm mới": SAS còn dưới 1 giờ thì quản trị viên nhận đúng một cảnh
/// báo cho mỗi container; SAS hết hạn thì yêu cầu ký nằm lại hàng đợi (lỗi không lộ SAS) và chạy
/// tiếp khi có SAS mới. Kho TUF ở gốc container `files` của Azurite (container xóa được, nên test
/// dọn được trước và sau).
#[tokio::test]
async fn expired_sas_keeps_jobs_queued_until_renewed() {
    use feco_server::storage::{self, SAS_ALERT};
    use feco_tuf::feco_storage::Store;
    use std::sync::Arc;

    if !ready() {
        return;
    }
    let Some((base, sas_src)) = azurite() else {
        return;
    };
    let _serial = SERIAL.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    // Bản sao SAS riêng để test làm hỏng được mà không ảnh hưởng test khác.
    let sas_dir = dir.join("sas");
    std::fs::create_dir_all(&sas_dir).unwrap();
    for c in ["downloads", "tuf", "files"] {
        std::fs::copy(
            sas_src.join(format!("{c}.sas")),
            sas_dir.join(format!("{c}.sas")),
        )
        .unwrap();
    }
    let mut paths = Vec::new();
    let mut public = Vec::new();
    for name in ["root-1", "targets", "snapshot", "timestamp"] {
        let path = dir.join("keys").join(format!("{name}.pk8"));
        keys::generate(&path).await.unwrap();
        public.push(
            keys::public_key(keys::source(&path).as_ref())
                .await
                .unwrap(),
        );
        paths.push(path);
    }
    let url = database_url();
    ensure_database(&url).await;
    let sign_keys = paths[1..]
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(",");
    let vars: HashMap<String, String> = [
        ("FECO_ENV", "dev".to_owned()),
        ("FECO_DATABASE_URL", url),
        ("FECO_STORAGE", "blob".to_owned()),
        ("FECO_DOWNLOADS_BASE_URL", format!("{base}/downloads")),
        // Kho ở container `files` (xóa được); vai trò `files` dùng container `tuf`.
        ("FECO_BLOB_TUF_CONTAINER", "files".to_owned()),
        ("FECO_BLOB_FILES_CONTAINER", "tuf".to_owned()),
        ("FECO_BLOB_SCREENSHOTS_CONTAINER", "tuf".to_owned()),
        ("FECO_BLOB_SAS_DIR", sas_dir.to_string_lossy().into_owned()),
        ("FECO_TUF_SIGN_KEYS", sign_keys),
        (
            "FECO_PACKAGE_DIR",
            dir.join("packages").to_string_lossy().into_owned(),
        ),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    let state = AppState::from_config(&Config::from_vars(&vars).unwrap()).unwrap();
    store::MIGRATOR.run(&state.db).await.expect("migration");
    for q in [
        "DELETE FROM tuf_jobs",
        "DELETE FROM admin_alerts WHERE kind = 'blob_sas_expiring'",
    ] {
        sqlx::query(q).execute(&state.db).await.unwrap();
    }
    let blob = state.blob.as_ref().expect("Blob");
    let store: Arc<dyn Store> = blob.tuf.clone();
    let clean = || async {
        for prefix in ["metadata/", "targets/"] {
            for path in store.list(prefix).await.unwrap() {
                store.delete(&path).await.unwrap();
            }
        }
    };
    clean().await;
    let repo = Repo::on_store(store.clone());
    let signers: Vec<_> = paths.iter().map(keys::source).collect();
    repo.init(
        &InitKeys {
            root: vec![public[0].clone()],
            root_threshold: 1,
            targets: vec![public[1].clone()],
            snapshot: vec![public[2].clone()],
            timestamp: vec![public[3].clone()],
        },
        &signers,
        Expiry::default(),
        jiff::Timestamp::now(),
    )
    .await
    .unwrap();
    let alerts = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM admin_alerts WHERE kind = $1")
            .bind(SAS_ALERT)
            .fetch_one(&state.db)
            .await
            .unwrap()
    };

    // Bộ làm mới dừng: đồng hồ tiến tới lúc SAS còn dưới 1 giờ.
    let expires = blob.tuf.sas_expires_at().unwrap().expect("SAS có se=");
    let fresh = expires - jiff::SignedDuration::from_hours(2);
    let stale = expires - jiff::SignedDuration::from_mins(30);
    assert_eq!(storage::check_sas(&state, fresh).await, 0);
    assert_eq!(
        storage::check_sas(&state, stale).await,
        3,
        "mỗi container một cảnh báo"
    );
    assert_eq!(
        storage::check_sas(&state, stale).await,
        0,
        "không cảnh báo lặp"
    );
    assert_eq!(alerts().await, 3);
    // SAS mới (đủ hạn) kết thúc đợt; lần sắp hết hạn sau lại được cảnh báo.
    assert_eq!(storage::check_sas(&state, fresh).await, 0);
    assert_eq!(storage::check_sas(&state, stale).await, 3);
    assert_eq!(storage::check_sas(&state, fresh).await, 0);

    // SAS của kho đã hết hạn: yêu cầu phát hành nằm lại hàng đợi.
    let tuf_sas = sas_dir.join("files.sas");
    let good = std::fs::read_to_string(&tuf_sas).unwrap();
    let sig = good
        .trim()
        .split('&')
        .find_map(|p| p.strip_prefix("sig="))
        .expect("sig=")
        .to_owned();
    let expired = good
        .trim()
        .split('&')
        .map(|p| {
            if p.starts_with("se=") {
                "se=2020-01-01T00%3A00Z"
            } else {
                p
            }
        })
        .collect::<Vec<_>>()
        .join("&");
    std::fs::write(&tuf_sas, expired).unwrap();
    let file = dir.join("packages").join("sas.zip");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"SAS 1.0.0").unwrap();
    let id = tuf_queue::enqueue(
        &state.db,
        tuf_queue::PUBLISH,
        &publish(&file, "sas", "1.0.0"),
        "test",
    )
    .await
    .unwrap();
    let round = tuf_queue::process(&state).await.unwrap();
    assert_eq!(round.retried, 1);
    let (status, error): (String, Option<String>) =
        sqlx::query_as("SELECT status, last_error FROM tuf_jobs WHERE id = $1")
            .bind(id)
            .fetch_one(&state.db)
            .await
            .unwrap();
    let error = error.unwrap();
    assert_eq!(status, "queued");
    assert!(error.contains("hết hạn"), "{error}");
    assert!(!error.contains(&sig), "lỗi không chứa SAS: {error}");
    assert_eq!(
        storage::check_sas(&state, jiff::Timestamp::now()).await,
        1,
        "SAS hết hạn của kho cũng được báo"
    );

    // Bộ làm mới chạy lại: lượt kế tiếp ký xong, client thấy bản phát hành.
    std::fs::write(&tuf_sas, &good).unwrap();
    sqlx::query("UPDATE tuf_jobs SET next_attempt_at = now() WHERE status = 'queued'")
        .execute(&state.db)
        .await
        .unwrap();
    let round = tuf_queue::process(&state).await.unwrap();
    assert_eq!((round.done, round.signed), (1, true));
    let root = store.get("metadata/1.root.json").await.unwrap().unwrap();
    let client = Client::for_repo(&repo, root.to_vec(), dir.join("client"));
    let synced = client.sync().await.unwrap();
    assert!(
        synced.targets.contains_key("sas-1.0.0-windows-x64.zip"),
        "client thấy gói vừa phát hành"
    );
    clean().await;
}

/// Phần mềm sắp ra mắt mới trong CSDL của test (mã riêng mỗi lần chạy).
async fn upcoming_app(f: &Fixture, prefix: &str) -> String {
    let id = format!("{prefix}-{}", uuid::Uuid::new_v4().simple());
    feco_server::upcoming::upsert(
        &f.state.db,
        &f.state.catalog,
        &feco_server::storage::screenshots_store(&f.state),
        &feco_server::upcoming::UpcomingInput {
            id: id.clone(),
            name: "VietWord".into(),
            developer: "VietSoft".into(),
            summary: "Soạn thảo văn bản".into(),
            description: "Soạn thảo văn bản tiếng Việt.\n\n- Kiểm tra chính tả\n".into(),
            tint: "#2865F6".into(),
            sort_order: 1,
            screenshots: None,
        },
        None,
    )
    .await
    .unwrap();
    id
}

/// Yêu cầu ký có `--launch` cho `app` (như `veco-catalog tuf-enqueue publish --launch`).
fn publish_and_launch(
    file: &Path,
    app: &str,
    version: &str,
    platform: &str,
    sha256: Option<String>,
) -> Payload {
    let name = format!("{app}-{version}-{platform}.zip");
    let length = std::fs::metadata(file).unwrap().len();
    Payload {
        changes: vec![Change::Publish {
            file: file.to_path_buf(),
            name: name.clone(),
            meta: TargetMeta {
                app: app.into(),
                version: version.into(),
                platform: platform.into(),
                ..Default::default()
            },
            length: sha256.as_ref().map(|_| length),
            sha256,
            source: None,
        }],
        release: None,
        launch: Some(tuf_queue::LaunchHook {
            app: feco_server::catalog::AppInput {
                id: app.into(),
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
            },
            version: version.into(),
            platform: platform.into(),
            size_bytes: length,
            tuf_target: name,
            changelog: "Bản đầu tiên".into(),
        }),
    }
}

async fn app_status(f: &Fixture, id: &str) -> (String, Vec<String>) {
    let status: String = sqlx::query_scalar("SELECT status FROM catalog_apps WHERE id = $1")
        .bind(id)
        .fetch_one(&f.state.db)
        .await
        .unwrap();
    let platforms: Vec<String> = sqlx::query_scalar(
        "SELECT platform FROM catalog_versions WHERE app_id = $1 AND status = 'released'
         ORDER BY platform",
    )
    .bind(id)
    .fetch_all(&f.state.db)
    .await
    .unwrap();
    (status, platforms)
}

/// launch-upcoming-app, scenario "Ra mắt cùng lúc ký gói" và "Ký thêm nền tảng sau khi ra mắt":
/// một vòng xử lý ký gói vào TUF và, trong cùng giao dịch, chuyển phần mềm sắp ra mắt sang đã
/// phát hành cùng phiên bản vừa ký; ký thêm nền tảng chỉ thêm phiên bản.
#[tokio::test]
async fn publishing_with_launch_lists_the_app_when_signed() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let f = Fixture::new().await;
    let id = upcoming_app(&f, "vietword").await;

    let file = f.package("vw-win.zip", b"VietWord 1.0.0 Windows").await;
    let job = f
        .enqueue(
            tuf_queue::PUBLISH,
            &publish_and_launch(&file, &id, "1.0.0", "windows-x64", None),
        )
        .await;
    // Chưa ký: vẫn sắp ra mắt.
    assert_eq!(app_status(&f, &id).await, ("upcoming".into(), vec![]));
    tuf_queue::process(&f.state).await.unwrap();
    assert_eq!(f.status(job).await.0, "done");
    assert_eq!(
        app_status(&f, &id).await,
        ("listed".into(), vec!["windows-x64".into()])
    );
    let name = format!("{id}-1.0.0-windows-x64.zip");
    assert_eq!(
        f.client("launcher").await.download(&name).await.unwrap(),
        b"VietWord 1.0.0 Windows"
    );
    let d = feco_server::catalog::detail(&f.state.db, &id)
        .await
        .unwrap()
        .expect("có trong Store");
    assert_eq!(d.listing.client_id, "client-vietword");
    assert!(feco_server::upcoming::list(&f.state.db)
        .await
        .unwrap()
        .iter()
        .all(|p| p.slug != id));

    // Ký thêm bản macOS với --launch: thêm phiên bản, vẫn đã phát hành.
    let mac = f.package("vw-mac.zip", b"VietWord 1.0.0 macOS").await;
    let job = f
        .enqueue(
            tuf_queue::PUBLISH,
            &publish_and_launch(&mac, &id, "1.0.0", "macos-arm64", None),
        )
        .await;
    tuf_queue::process(&f.state).await.unwrap();
    assert_eq!(f.status(job).await.0, "done");
    assert_eq!(
        app_status(&f, &id).await,
        (
            "listed".into(),
            vec!["macos-arm64".into(), "windows-x64".into()]
        )
    );
}

/// launch-upcoming-app, scenario "Ký lỗi thì không ra mắt": gói khác SHA-256 đã khai thì không
/// ký được, phần mềm vẫn sắp ra mắt và không có phiên bản.
#[tokio::test]
async fn failed_signing_does_not_launch() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let f = Fixture::new().await;
    let id = upcoming_app(&f, "vietcell").await;
    let file = f.package("vc.zip", b"VietCell 1.0.0").await;
    let wrong = "0".repeat(64);
    let job = f
        .enqueue(
            tuf_queue::PUBLISH,
            &publish_and_launch(&file, &id, "1.0.0", "windows-x64", Some(wrong)),
        )
        .await;
    tuf_queue::process(&f.state).await.unwrap();
    assert_ne!(f.status(job).await.0, "done");
    assert_eq!(app_status(&f, &id).await, ("upcoming".into(), vec![]));
    assert!(feco_server::catalog::detail(&f.state.db, &id)
        .await
        .unwrap()
        .is_none());
}

/// Yêu cầu lưu trước thay đổi launch-upcoming-app (không có trường `launch`) vẫn đọc được.
#[test]
fn old_payloads_without_launch_still_parse() {
    let old = serde_json::json!({
        "changes": [],
        "release": null
    });
    let p: Payload = serde_json::from_value(old).unwrap();
    assert_eq!(p.launch, None);
    // Không có `launch` thì không ghi trường đó.
    assert!(!serde_json::to_string(&p).unwrap().contains("launch"));
}

/// launch-upcoming-app, scenario "Thiếu OAuth client hoặc giấy phép" và "App đã bị gỡ": chạy
/// chính lệnh `veco-catalog tuf-enqueue publish --launch`; điều kiện sai thì lệnh báo lỗi nêu rõ
/// điều kiện và không xếp yêu cầu nào.
#[tokio::test]
async fn launch_command_rejects_bad_requests_without_queueing() {
    if !ready() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let f = Fixture::new().await;
    let id = upcoming_app(&f, "vietnote").await;
    let removed = format!("vietgone-{}", uuid::Uuid::new_v4().simple());
    let gone = feco_server::catalog::AppInput {
        id: removed.clone(),
        client_id: "c".into(),
        name: "Gone".into(),
        license: "MIT".into(),
        ..Default::default()
    };
    feco_server::catalog::upsert_app(&f.state.db, &f.state.catalog, &gone)
        .await
        .unwrap();
    assert!(
        feco_server::catalog::remove_app(&f.state.db, &f.state.catalog, &removed, "thử")
            .await
            .unwrap()
    );
    let file = f.package("vn.zip", b"VietNote 1.0.0").await;

    let run = |app: &str, json: serde_json::Value| {
        let path = f
            .dir
            .join(format!("app-{}.json", uuid::Uuid::new_v4().simple()));
        std::fs::write(&path, json.to_string()).unwrap();
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_veco-catalog"))
            .envs(&f.vars)
            .args(["tuf-enqueue", "publish", "--file"])
            .arg(&file)
            .args(["--name", &format!("{app}-1.0.0-windows-x64.zip")])
            .args([
                "--app",
                app,
                "--version",
                "1.0.0",
                "--platform",
                "windows-x64",
            ])
            .arg("--launch")
            .arg(&path)
            .args(["--wait", "1"])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{app}: lệnh phải lỗi");
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let app_json = |id: &str, client_id: &str, license: &str| {
        serde_json::json!({
            "id": id, "client_id": client_id, "name": "VietNote", "developer": "VietSoft",
            "summary": "Ghi chú", "description": "Ghi chú nhanh.", "category": "Văn phòng",
            "license": license
        })
    };

    let err = run(&id, app_json(&id, "", "MIT"));
    assert!(err.contains("thiếu client_id"), "{err}");
    let err = run(&id, app_json(&id, "client-note", " "));
    assert!(err.contains("thiếu license"), "{err}");
    let err = run(&id, app_json("khac", "client-note", "MIT"));
    assert!(err.contains("khác --app"), "{err}");
    let err = run(&removed, app_json(&removed, "c", "MIT"));
    assert!(err.contains("đã bị gỡ"), "{err}");
    let missing = format!("vietnone-{}", uuid::Uuid::new_v4().simple());
    let err = run(&missing, app_json(&missing, "c", "MIT"));
    assert!(err.contains("không có trong danh mục"), "{err}");

    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM tuf_jobs")
        .fetch_one(&f.state.db)
        .await
        .unwrap();
    assert_eq!(jobs, 0, "không xếp yêu cầu nào");
    assert_eq!(app_status(&f, &id).await, ("upcoming".into(), vec![]));
}
