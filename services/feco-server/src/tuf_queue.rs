//! Hàng đợi ký kho phân phối (thay đổi blob-storage-for-distribution, design B3).
//!
//! Mọi lần ghi kho TUF là một dòng trong `tuf_jobs`. Một bộ xử lý duy nhất (giữ khóa tư vấn
//! PostgreSQL [`LOCK_KEY`]) lấy các yêu cầu đến hạn theo `id`, áp chung vào kho bằng
//! [`feco_tuf::Repo::apply`] và ký **một lần**. Không yêu cầu nào bị từ chối vì kho đang bận;
//! lỗi tạm thời thì thử lại có lùi dần và không bao giờ bỏ; lần lỗi thứ 3 liên tiếp gửi cảnh
//! báo quản trị một lần.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgExecutor;
use uuid::Uuid;

use crate::AppState;

/// Khóa tư vấn PostgreSQL của bộ xử lý (và của `veco-catalog tuf-offline`): "tuf_jobs".
pub const LOCK_KEY: i64 = 0x7475_665f_6a6f_6273;

/// Loại yêu cầu (cột `kind`).
pub const PUBLISH: &str = "publish";
pub const REVOKE: &str = "revoke";
pub const REMOVE_APP: &str = "remove_app";
pub const SET_ICON: &str = "set_icon";
pub const MAINTAIN: &str = "maintain";

/// Nội dung của một yêu cầu.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Payload {
    /// Các thay đổi kho, áp cùng nhau (một nhóm của [`feco_tuf::Repo::apply`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<feco_tuf::Change>,
    /// Việc trong CSDL khi phát hành xong (phát hành từ cổng nhà phát triển).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<ReleaseHook>,
    /// Ra mắt phần mềm sắp ra mắt cùng lần ký (`tuf-enqueue publish --launch`, thay đổi
    /// launch-upcoming-app). Yêu cầu cũ không có trường này.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<LaunchHook>,
}

/// Ghi danh mục khi gói ký xong: thông tin app từ `app.json`, phiên bản vừa ký, và chuyển phần
/// mềm sắp ra mắt sang đã phát hành ([`crate::catalog::launch_in`], design D1, D3).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LaunchHook {
    pub app: crate::catalog::AppInput,
    pub version: String,
    pub platform: String,
    pub size_bytes: u64,
    pub tuf_target: String,
    #[serde(default)]
    pub changelog: String,
}

impl LaunchHook {
    fn version_input(&self) -> crate::catalog::VersionInput {
        crate::catalog::VersionInput {
            version: self.version.clone(),
            platform: self.platform.clone(),
            size_bytes: self.size_bytes,
            tuf_target: self.tuf_target.clone(),
            changelog: self.changelog.clone(),
        }
    }
}

/// Phiên bản chuyển từ `releasing` sang `released` khi yêu cầu ký xong (B3.1).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ReleaseHook {
    pub version_id: Uuid,
    pub app_id: String,
    pub version: String,
    pub channel: String,
    pub percent: i32,
    pub changelog: String,
    pub packages: Vec<ReleasedPackage>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ReleasedPackage {
    pub platform: String,
    pub size_bytes: u64,
    pub tuf_target: String,
}

/// Trạng thái dùng chung của hàng đợi trong một tiến trình máy chủ.
#[derive(Default)]
pub struct Queue {
    wake: tokio::sync::Notify,
    health: Mutex<Health>,
    /// Số lượt ký kế tiếp phải lỗi (chỉ cho test: giả lập Blob không trả lời, task 2.3).
    fail_next: AtomicU32,
}

#[derive(Default)]
struct Health {
    /// Số lượt ký lỗi liên tiếp.
    failures: u32,
    /// Đã gửi cảnh báo cho đợt lỗi này.
    alerted: bool,
}

impl Queue {
    /// Đánh thức bộ xử lý (gọi sau khi giao dịch thêm yêu cầu đã commit).
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    /// Chờ tới khi có yêu cầu mới hoặc hết `timeout`.
    pub async fn wait(&self, timeout: Duration) {
        let _ = tokio::time::timeout(timeout, self.wake.notified()).await;
    }

    /// Làm `n` lượt ký kế tiếp lỗi như khi không kết nối được kho (chỉ dùng trong test).
    pub fn fail_next_rounds(&self, n: u32) {
        self.fail_next.store(n, Ordering::SeqCst);
    }

    fn take_fault(&self) -> bool {
        // Giảm 1 nếu còn lượt lỗi. Không dùng `fetch_update` (đã ngừng dùng) hay `try_update`
        // (cần Rust 1.95, MSRV của workspace là 1.88).
        let mut n = self.fail_next.load(Ordering::SeqCst);
        while n > 0 {
            match self
                .fail_next
                .compare_exchange_weak(n, n - 1, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return true,
                Err(actual) => n = actual,
            }
        }
        false
    }
}

/// Thêm một yêu cầu; trả mã yêu cầu. Gọi trong cùng giao dịch với thay đổi trạng thái đi kèm,
/// rồi gọi [`Queue::wake`] sau khi commit.
pub async fn enqueue<'e>(
    db: impl PgExecutor<'e>,
    kind: &str,
    payload: &Payload,
    requested_by: &str,
) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "INSERT INTO tuf_jobs (kind, payload, requested_by) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(kind)
    .bind(sqlx::types::Json(payload))
    .bind(requested_by)
    .fetch_one(db)
    .await
}

/// Thêm yêu cầu `maintain` nếu chưa có yêu cầu `maintain` nào đang chờ (vòng 5 phút).
pub async fn enqueue_maintain(state: &AppState) -> sqlx::Result<()> {
    let inserted = sqlx::query(
        "INSERT INTO tuf_jobs (kind, requested_by)
         SELECT 'maintain', 'system:maintain'
         WHERE NOT EXISTS (SELECT 1 FROM tuf_jobs WHERE kind = 'maintain' AND status = 'queued')",
    )
    .execute(&state.db)
    .await?
    .rows_affected();
    if inserted > 0 {
        state.tuf_queue.wake();
    }
    Ok(())
}

/// Kết quả một lượt của bộ xử lý.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Round {
    /// Bộ xử lý khác (hay lệnh `tuf-offline`) đang giữ khóa: lượt này bỏ qua.
    pub busy: bool,
    pub done: usize,
    pub failed: usize,
    /// Số yêu cầu để thử lại sau vì lỗi tạm thời.
    pub retried: usize,
    /// Đã ký một phiên bản metadata mới.
    pub signed: bool,
}

/// Thời gian chờ trước lần thử thứ `attempts + 1`: 10 giây, 30 giây, 1 phút, rồi mỗi 5 phút.
pub fn backoff(attempts: i32) -> Duration {
    match attempts {
        ..=1 => Duration::from_secs(10),
        2 => Duration::from_secs(30),
        3 => Duration::from_secs(60),
        _ => Duration::from_secs(300),
    }
}

struct Job {
    id: i64,
    kind: String,
    payload: Payload,
}

/// Một lượt của bộ xử lý: giữ khóa tư vấn, đặt lại yêu cầu của lượt trước đã chết, ký mọi yêu cầu
/// đến hạn, nhả khóa.
pub async fn process(state: &AppState) -> Result<Round, sqlx::Error> {
    let mut lock = state.db.acquire().await?;
    let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(LOCK_KEY)
        .fetch_one(&mut *lock)
        .await?;
    if !locked {
        return Ok(Round {
            busy: true,
            ..Round::default()
        });
    }
    let result = run(state).await;
    let unlocked = sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(LOCK_KEY)
        .execute(&mut *lock)
        .await;
    if let Err(e) = unlocked {
        // Khóa tư vấn gắn với kết nối: đóng kết nối thì khóa được nhả.
        tracing::warn!(error = %e, "không nhả được khóa hàng đợi ký; đóng kết nối");
        let _ = lock.detach();
    }
    result
}

async fn run(state: &AppState) -> Result<Round, sqlx::Error> {
    // Bước 2 (B3): chỉ người giữ khóa mới chạy yêu cầu, nên dòng `running` còn lại là của một
    // lượt đã chết giữa chừng.
    let reset = sqlx::query("UPDATE tuf_jobs SET status = 'queued' WHERE status = 'running'")
        .execute(&state.db)
        .await?
        .rows_affected();
    if reset > 0 {
        tracing::warn!(
            jobs = reset,
            "chạy lại yêu cầu ký của lượt trước bị dừng giữa chừng"
        );
    }
    let rows: Vec<(i64, String, sqlx::types::Json<Payload>)> = sqlx::query_as(
        "UPDATE tuf_jobs SET status = 'running'
         WHERE id IN (SELECT id FROM tuf_jobs WHERE status = 'queued' AND next_attempt_at <= now())
         RETURNING id, kind, payload",
    )
    .fetch_all(&state.db)
    .await?;
    let mut jobs: Vec<Job> = rows
        .into_iter()
        .map(|(id, kind, payload)| Job {
            id,
            kind,
            payload: payload.0,
        })
        .collect();
    jobs.sort_by_key(|j| j.id);
    let mut round = Round::default();
    if jobs.is_empty() {
        return Ok(round);
    }
    let (writes, maintains): (Vec<Job>, Vec<Job>) =
        jobs.into_iter().partition(|j| j.kind != MAINTAIN);

    let signed = match sign(state, &writes, !maintains.is_empty()).await {
        Ok(signed) => signed,
        Err(error) => {
            let all: Vec<&Job> = writes.iter().chain(&maintains).collect();
            retry_later(state, &all, &error).await?;
            round.retried = all.len();
            return Ok(round);
        }
    };
    round.signed = signed.signed;
    for (job, outcome) in writes.iter().zip(&signed.outcomes) {
        match outcome {
            feco_tuf::Outcome::Applied | feco_tuf::Outcome::AlreadyDone => {
                finish_done(state, job).await?;
                round.done += 1;
            }
            feco_tuf::Outcome::Invalid(msg) => {
                finish_failed(state, job, msg).await?;
                round.failed += 1;
            }
        }
    }
    for job in &maintains {
        finish_done(state, job).await?;
        round.done += 1;
    }
    recovered(state);
    Ok(round)
}

struct Signed {
    outcomes: Vec<feco_tuf::Outcome>,
    signed: bool,
}

/// Áp các yêu cầu ghi vào kho rồi, nếu có yêu cầu `maintain` mà lô chưa ký gì, ký lại định kỳ.
async fn sign(state: &AppState, writes: &[Job], maintain: bool) -> Result<Signed, String> {
    if state.tuf_queue.take_fault() {
        return Err("lỗi giả lập: không kết nối được kho phân phối".into());
    }
    let Some(tuf) = &state.tuf else {
        // Máy chủ không có kho phân phối (`FECO_TUF_REPO`): chỉ làm phần CSDL.
        return Ok(Signed {
            outcomes: vec![feco_tuf::Outcome::AlreadyDone; writes.len()],
            signed: false,
        });
    };
    let signers: Vec<_> = tuf.sign_keys.iter().map(feco_tuf::keys::source).collect();
    let repo = crate::storage::tuf_repo(state, tuf);
    let groups: Vec<Vec<feco_tuf::Change>> =
        writes.iter().map(|j| j.payload.changes.clone()).collect();
    let outcomes = if groups.is_empty() {
        Vec::new()
    } else {
        repo.apply(
            &groups,
            &signers,
            feco_tuf::Expiry::default(),
            jiff::Timestamp::now(),
        )
        .await
        .map_err(|e| e.to_string())?
    };
    let mut signed = outcomes.contains(&feco_tuf::Outcome::Applied);
    if maintain && !signed {
        let done = repo
            .maintain(
                &signers,
                feco_tuf::Expiry::default(),
                jiff::Timestamp::now(),
            )
            .await
            .map_err(|e| e.to_string())?;
        if done != feco_tuf::Maintenance::Nothing {
            tracing::info!(?done, "đã ký lại metadata phân phối");
            signed = true;
        }
    }
    Ok(Signed { outcomes, signed })
}

async fn retry_later(state: &AppState, jobs: &[&Job], error: &str) -> Result<(), sqlx::Error> {
    tracing::error!(error = %error, jobs = jobs.len(), "không ký được kho phân phối; sẽ thử lại");
    for job in jobs {
        let attempts: i32 = sqlx::query_scalar(
            "UPDATE tuf_jobs SET attempts = attempts + 1, last_error = $2, status = 'queued'
             WHERE id = $1 RETURNING attempts",
        )
        .bind(job.id)
        .bind(error)
        .fetch_one(&state.db)
        .await?;
        sqlx::query(
            "UPDATE tuf_jobs SET next_attempt_at = now() + make_interval(secs => $2) WHERE id = $1",
        )
        .bind(job.id)
        .bind(backoff(attempts).as_secs_f64())
        .execute(&state.db)
        .await?;
    }
    let alert = {
        let mut h = state
            .tuf_queue
            .health
            .lock()
            .expect("khóa trạng thái hàng đợi");
        h.failures += 1;
        let alert = h.failures >= 3 && !h.alerted;
        h.alerted |= alert;
        alert
    };
    if alert {
        crate::review::admin_alert(
            state,
            "tuf_queue_failing",
            "Hàng đợi ký kho phân phối lỗi 3 lần liên tiếp",
            json!({ "error": error, "jobs": jobs.iter().map(|j| j.id).collect::<Vec<_>>() }),
        )
        .await;
    }
    Ok(())
}

fn recovered(state: &AppState) {
    let mut h = state
        .tuf_queue
        .health
        .lock()
        .expect("khóa trạng thái hàng đợi");
    if h.alerted {
        tracing::info!("hàng đợi ký kho phân phối đã chạy lại");
    }
    *h = Health::default();
}

/// Yêu cầu xong: làm phần CSDL đi kèm và đánh dấu `done` trong cùng một giao dịch.
async fn finish_done(state: &AppState, job: &Job) -> Result<(), sqlx::Error> {
    let mut tx = state.db.begin().await?;
    let mut released: Option<(String, String)> = None;
    if let Some(hook) = &job.payload.release {
        // Khóa dòng phiên bản: thu hồi đồng thời chờ giao dịch này. Phiên bản không còn
        // `releasing` (đã xong ở lần chạy trước, bị thu hồi hay hủy) thì không đụng tới danh mục.
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM app_versions WHERE id = $1 FOR UPDATE")
                .bind(hook.version_id)
                .fetch_optional(&mut *tx)
                .await?;
        if status.as_deref() == Some("releasing") {
            for p in &hook.packages {
                crate::catalog::release_version_in(
                    &mut tx,
                    &hook.app_id,
                    &crate::catalog::VersionInput {
                        version: hook.version.clone(),
                        platform: p.platform.clone(),
                        size_bytes: p.size_bytes,
                        tuf_target: p.tuf_target.clone(),
                        changelog: hook.changelog.clone(),
                    },
                )
                .await?;
            }
            sqlx::query(
                "UPDATE catalog_versions SET channel = $3, rollout_percent = $4
                 WHERE app_id = $1 AND version = $2",
            )
            .bind(&hook.app_id)
            .bind(&hook.version)
            .bind(&hook.channel)
            .bind(hook.percent)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "UPDATE app_versions SET status = 'released', release_error = NULL,
                     released_at = COALESCE(released_at, now()) WHERE id = $1",
            )
            .bind(hook.version_id)
            .execute(&mut *tx)
            .await?;
            released = Some((hook.app_id.clone(), hook.version.clone()));
        }
    }
    let mut launched: Option<String> = None;
    if let Some(hook) = &job.payload.launch {
        let app = &hook.app.id;
        match crate::catalog::launch_in(&mut tx, &hook.app, &hook.version_input()).await? {
            crate::catalog::LaunchOutcome::Skipped => tracing::warn!(
                job = job.id,
                app = %app,
                "gói đã ký nhưng app đã gỡ hoặc không có: không đổi danh mục"
            ),
            outcome => {
                tracing::info!(job = job.id, app = %app, ?outcome, "đã ghi danh mục khi ký xong");
                launched = Some(app.clone());
            }
        }
    }
    sqlx::query(
        "UPDATE tuf_jobs SET status = 'done', last_error = NULL, finished_at = now() WHERE id = $1",
    )
    .bind(job.id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if let Some(app) = launched {
        state.catalog.clear();
        crate::upcoming::refresh_any(&state.db).await;
        if let Err(e) = crate::notifications::announce_updates(state, Some(&app)).await {
            tracing::error!(error = %e, app = %app, "không gửi được thông báo cập nhật");
        }
    }
    if let Some((app, version)) = released {
        state.catalog.clear();
        // Báo người đang cài bản cũ (thay đổi app-update-notices, design U1).
        if let Err(e) = crate::notifications::announce_updates(state, Some(&app)).await {
            tracing::error!(error = %e, app = %app, "không gửi được thông báo cập nhật");
        }
        // Báo nhà phát triển (thay đổi repo-linked-submission).
        crate::developer::notify_released(state, &app, &version).await;
    }
    Ok(())
}

/// Yêu cầu không hợp lệ: `failed` ngay, không thử lại; phiên bản quay về `approved` kèm lỗi.
async fn finish_failed(state: &AppState, job: &Job, error: &str) -> Result<(), sqlx::Error> {
    tracing::warn!(job = job.id, kind = %job.kind, error = %error, "yêu cầu ký không hợp lệ");
    let mut tx = state.db.begin().await?;
    back_to_approved(&mut tx, &job.payload, error).await?;
    sqlx::query(
        "UPDATE tuf_jobs SET status = 'failed', last_error = $2, finished_at = now() WHERE id = $1",
    )
    .bind(job.id)
    .bind(error)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

async fn back_to_approved(
    tx: &mut sqlx::PgConnection,
    payload: &Payload,
    error: &str,
) -> Result<(), sqlx::Error> {
    if let Some(hook) = &payload.release {
        sqlx::query(
            "UPDATE app_versions SET status = 'approved', release_error = $2
             WHERE id = $1 AND status = 'releasing'",
        )
        .bind(hook.version_id)
        .bind(error)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// Hủy một yêu cầu còn chờ (bảng quản trị). Trả `false` nếu yêu cầu không còn ở hàng đợi.
pub async fn cancel(
    state: &AppState,
    id: i64,
    by: crate::audit::Actor,
) -> Result<bool, sqlx::Error> {
    let mut tx = state.db.begin().await?;
    let payload: Option<sqlx::types::Json<Payload>> = sqlx::query_scalar(
        "UPDATE tuf_jobs SET status = 'cancelled', finished_at = now(),
             last_error = COALESCE(last_error, '') || CASE WHEN last_error IS NULL THEN '' ELSE ' · ' END
                 || 'Đã hủy bởi quản trị viên'
         WHERE id = $1 AND status = 'queued' RETURNING payload",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(payload) = payload else {
        return Ok(false);
    };
    back_to_approved(
        &mut tx,
        &payload.0,
        "Yêu cầu phát hành đã bị quản trị viên hủy",
    )
    .await?;
    tx.commit().await?;
    crate::audit::record(
        &state.db,
        by,
        "admin.tuf_job_cancel",
        Some(&id.to_string()),
        None,
        json!({}),
    )
    .await;
    Ok(true)
}

/// Một yêu cầu, cho bảng quản trị và `veco-catalog tuf-enqueue`.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct JobInfo {
    pub id: i64,
    pub kind: String,
    pub requested_by: String,
    pub status: String,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub created_at: time::OffsetDateTime,
    pub next_attempt_at: time::OffsetDateTime,
    pub finished_at: Option<time::OffsetDateTime>,
}

const JOB_COLUMNS: &str = "id, kind, requested_by, status, attempts, last_error, created_at,
    next_attempt_at, finished_at";

pub async fn job(state: &AppState, id: i64) -> Result<Option<JobInfo>, sqlx::Error> {
    sqlx::query_as(&format!("SELECT {JOB_COLUMNS} FROM tuf_jobs WHERE id = $1"))
        .bind(id)
        .fetch_optional(&state.db)
        .await
}

/// Yêu cầu chưa xong cùng 20 yêu cầu gần nhất đã kết thúc.
pub async fn recent(state: &AppState) -> Result<Vec<JobInfo>, sqlx::Error> {
    sqlx::query_as(&format!(
        "(SELECT {JOB_COLUMNS} FROM tuf_jobs WHERE status IN ('queued', 'running') ORDER BY id)
         UNION ALL
         (SELECT {JOB_COLUMNS} FROM tuf_jobs WHERE status NOT IN ('queued', 'running')
          ORDER BY id DESC LIMIT 20)"
    ))
    .fetch_all(&state.db)
    .await
}

/// Trạng thái kết thúc của một yêu cầu.
pub fn finished(status: &str) -> bool {
    matches!(status, "done" | "failed" | "cancelled")
}

/// Chờ yêu cầu `id` kết thúc, tối đa `timeout` (`veco-catalog tuf-enqueue`). Trả dòng cuối cùng
/// đọc được: hết giờ thì yêu cầu vẫn `queued` hoặc `running` và vẫn sẽ được ký sau.
pub async fn wait_finished(
    state: &AppState,
    id: i64,
    timeout: Duration,
    poll: Duration,
) -> Result<Option<JobInfo>, sqlx::Error> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let info = job(state, id).await?;
        match &info {
            Some(j) if !finished(&j.status) && tokio::time::Instant::now() < deadline => {
                tokio::time::sleep(poll).await;
            }
            _ => return Ok(info),
        }
    }
}

/// Chạy `work` khi giữ khóa tư vấn của bộ xử lý (`veco-catalog tuf-offline`: dựng kho, xoay
/// khóa). Lệnh **chờ** lượt ký đang chạy xong; trong lúc `work` chạy, bộ xử lý bỏ lượt (B3.2).
pub async fn with_offline_lock<T>(
    state: &AppState,
    work: impl std::future::Future<Output = T>,
) -> Result<T, sqlx::Error> {
    let mut lock = state.db.acquire().await?;
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(LOCK_KEY)
        .execute(&mut *lock)
        .await?;
    let out = work.await;
    if sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(LOCK_KEY)
        .execute(&mut *lock)
        .await
        .is_err()
    {
        let _ = lock.detach();
    }
    Ok(out)
}

/// Chạy bộ xử lý mãi: mỗi 2 giây và ngay khi có yêu cầu mới.
pub async fn run_forever(state: std::sync::Arc<AppState>) {
    loop {
        if let Err(e) = process(&state).await {
            tracing::error!(error = %e, "hàng đợi ký kho phân phối lỗi CSDL");
        }
        state.tuf_queue.wait(Duration::from_secs(2)).await;
    }
}

/// Mô tả ngắn để ghi nhật ký kiểm toán.
pub fn describe(payload: &Payload) -> Value {
    json!({
        "changes": payload.changes.len(),
        "version": payload.release.as_ref().map(|r| r.version_id),
    })
}
