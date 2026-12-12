//! Lớp điều phối thanh toán (spec payments, nhóm task 13).
//!
//! - Mỗi lần khách bấm thanh toán một yêu cầu thanh toán của đơn hàng (`payment_requests`) tạo một
//!   giao dịch với cổng (`payment_transactions`), khóa idempotency (yêu cầu, lần thử); liên kết hết
//!   hạn sau 15 phút.
//! - Giao dịch chỉ chuyển sang Thành công khi có xác nhận đã kiểm chữ ký: callback của cổng hoặc
//!   truy vấn chủ động. Trang chuyển hướng phía trình duyệt chỉ kích hoạt một lần truy vấn.
//! - Một yêu cầu chỉ được thu thành công một lần: giao dịch thành công thứ hai được tự hoàn và
//!   quản trị viên được báo.
//! - Hoàn tiền: không vượt số đã thu; từ 10.000.000 ₫ cần hai quản trị viên phê duyệt.
//! - Hóa đơn sau mỗi giao dịch thành công, hóa đơn điều chỉnh khi hoàn tiền (nhà cung cấp hóa đơn
//!   điện tử thật: tasks.md 13.4; hiện là bản nháp nội bộ).
//! - Đối soát hằng ngày với cổng.

use axum::http::StatusCode;
use serde::Serialize;
use serde_json::{json, Value};
use time::{Duration, OffsetDateTime, UtcOffset};
use uuid::Uuid;

use crate::{
    audit,
    gateways::{self, PayStatus, RefundStatus},
    mailer::Attachment,
    orders::{self, problem, vnd, OrderError, OrderResult},
    AppState,
};

/// Liên kết thanh toán hết hạn sau 15 phút.
pub const LINK_MINUTES: i64 = 15;
/// Hoàn từ mức này trở lên cần hai quản trị viên.
pub const TWO_APPROVALS_FROM: i64 = 10_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TxStatus {
    Pending,
    Succeeded,
    Failed,
    Expired,
}

impl TxStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TxStatus::Pending => "pending",
            TxStatus::Succeeded => "succeeded",
            TxStatus::Failed => "failed",
            TxStatus::Expired => "expired",
        }
    }

    pub fn parse(s: &str) -> TxStatus {
        match s {
            "succeeded" => TxStatus::Succeeded,
            "failed" => TxStatus::Failed,
            "expired" => TxStatus::Expired,
            _ => TxStatus::Pending,
        }
    }

    /// Bước chuyển của giao dịch: Chờ thanh toán → Thành công, Thất bại hoặc Hết hạn. Cổng vẫn có
    /// thể xác nhận đã thu tiền sau khi liên kết hết hạn hay bị báo thất bại: tiền đã thu thì ghi
    /// nhận (rồi hoàn nếu thừa), không bỏ qua.
    pub fn can_move(self, to: TxStatus) -> bool {
        use TxStatus::*;
        matches!(
            (self, to),
            (Pending, Succeeded | Failed | Expired) | (Failed | Expired, Succeeded)
        )
    }
}

pub fn method_label(method: &str, vi: bool) -> &'static str {
    match (method, vi) {
        ("momo_wallet", true) => "Ví điện tử MoMo",
        ("momo_wallet", false) => "MoMo e-wallet",
        ("vietqr", true) => "QR chuyển khoản (VietQR)",
        ("vietqr", false) => "Bank transfer QR (VietQR)",
        ("domestic_card", true) => "Thẻ ATM nội địa",
        ("domestic_card", false) => "Domestic ATM card",
        ("zalopay_wallet", true) => "Ví điện tử ZaloPay",
        ("zalopay_wallet", false) => "ZaloPay e-wallet",
        ("international_card", true) => "Thẻ quốc tế (Visa, Mastercard, JCB)",
        ("international_card", false) => "International card (Visa, Mastercard, JCB)",
        (_, true) => "Ghi nhận thủ công",
        (_, false) => "Recorded manually",
    }
}

fn need_gateways(state: &AppState) -> OrderResult<()> {
    if gateways::any(state) {
        Ok(())
    } else {
        Err(problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "payments_unavailable",
            "Chưa cấu hình cổng thanh toán.",
            "No payment gateway is configured.",
        ))
    }
}

fn upstream(e: gateways::GatewayError) -> OrderError {
    tracing::warn!(error = %e, "lỗi khi gọi cổng thanh toán");
    problem(
        StatusCode::BAD_GATEWAY,
        "gateway_error",
        "Cổng thanh toán đang gặp sự cố, hãy thử lại sau ít phút.",
        "The payment gateway is having trouble; try again in a few minutes.",
    )
}

/// Bỏ mọi khóa trông giống dữ liệu thẻ trước khi lưu tin của cổng (spec "Không lưu dữ liệu thẻ").
pub fn scrub(v: &Value) -> Value {
    const CARD: [&str; 7] = [
        "card",
        "cvv",
        "cvc",
        "pan",
        "expiry",
        "exp_month",
        "exp_year",
    ];
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .filter(|(k, _)| {
                    let k = k.to_ascii_lowercase();
                    !CARD.iter().any(|c| k.contains(c)) || k == "card_last4"
                })
                .map(|(k, v)| (k.clone(), scrub(v)))
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(scrub).collect()),
        other => other.clone(),
    }
}

async fn event(
    state: &AppState,
    gateway_ref: &str,
    source: &str,
    verified: bool,
    outcome: &str,
    payload: &Value,
) {
    let res = sqlx::query("INSERT INTO payment_events (gateway_ref, source, verified, outcome, payload) VALUES ($1, $2, $3, $4, $5)")
        .bind(gateway_ref)
        .bind(source)
        .bind(verified)
        .bind(outcome)
        .bind(scrub(payload))
        .execute(&state.db)
        .await;
    if let Err(e) = res {
        tracing::error!(error = %e, "không ghi được sự kiện thanh toán");
    }
}

/// Thông báo về thanh toán (loại bắt buộc): email theo ngôn ngữ người dùng và mục trong trung tâm
/// thông báo, liên kết tới Lịch sử thanh toán (task 14.3).
async fn mail(state: &AppState, customer: Uuid, to: &str, vi: (&str, &str), en: (&str, &str)) {
    let note = crate::notifications::Note::vi(vi.0, vi.1, "/payments").en(en.0, en.1);
    crate::notifications::notify(
        state,
        customer,
        Some(to),
        crate::notifications::Category::Payment,
        &note,
    )
    .await;
}

// ---------- Yêu cầu thanh toán và giao dịch ----------

/// Một khoản phải thu của đơn hàng, kèm thông tin để hiện trang thanh toán.
#[derive(Debug, Clone, Serialize)]
pub struct Charge {
    pub request_id: Uuid,
    pub order_id: Uuid,
    pub order_code: String,
    pub order_title: String,
    pub customer: Uuid,
    pub email: String,
    pub milestone: Option<i32>,
    pub milestone_title: String,
    pub amount_vnd: i64,
    pub status: String,
    pub reason: String,
    /// Khoản phải thu của một lệnh nạp V-Coin (khi đó `order_id`, `order_code` là của lệnh nạp).
    pub topup: bool,
    /// App của một đơn mua app (khi đó `order_id`, `order_code` là của đơn mua app).
    pub app: Option<String>,
}

impl Charge {
    /// Trang quay về sau khi thanh toán.
    pub fn back(&self) -> String {
        if let Some(app) = &self.app {
            format!("/store/{app}")
        } else if self.topup {
            "/wallet".to_owned()
        } else {
            format!("/orders/{}", self.order_id)
        }
    }
}

type ChargeRow = (
    Uuid,
    Uuid,
    String,
    String,
    Uuid,
    String,
    Option<i32>,
    Option<String>,
    i64,
    String,
    String,
    bool,
    Option<String>,
);

pub async fn charge(state: &AppState, request: Uuid) -> OrderResult<Charge> {
    let row: Option<ChargeRow> = sqlx::query_as(
        "SELECT r.id, coalesce(o.id, w.id, a.id), coalesce(o.code, w.code, a.code), coalesce(o.title, r.reason),
                coalesce(o.customer, w.subject, a.buyer), coalesce(o.customer_email, w.email, a.email), m.position, m.title,
                r.amount_vnd, r.status, r.reason, r.topup_id IS NOT NULL, a.app_id
         FROM payment_requests r LEFT JOIN orders o ON o.id = r.order_id
         LEFT JOIN wallet_topups w ON w.id = r.topup_id LEFT JOIN app_orders a ON a.id = r.app_order_id
         LEFT JOIN order_milestones m ON m.id = r.milestone_id
         WHERE r.id = $1 AND r.kind = 'charge'",
    )
    .bind(request)
    .fetch_optional(&state.db)
    .await?;
    let r = row.ok_or_else(|| {
        problem(
            StatusCode::NOT_FOUND,
            "not_found",
            "Không có yêu cầu thanh toán này.",
            "No such payment request.",
        )
    })?;
    Ok(Charge {
        request_id: r.0,
        order_id: r.1,
        order_code: r.2,
        order_title: r.3,
        customer: r.4,
        email: r.5,
        milestone: r.6,
        milestone_title: r.7.unwrap_or_default(),
        amount_vnd: r.8,
        status: r.9,
        reason: r.10,
        topup: r.11,
        app: r.12,
    })
}

/// Khoản phải thu của chính khách hàng này (của người khác là "không có").
pub async fn charge_of(state: &AppState, customer: Uuid, request: Uuid) -> OrderResult<Charge> {
    let c = charge(state, request).await?;
    if c.customer != customer {
        return Err(problem(
            StatusCode::NOT_FOUND,
            "not_found",
            "Không có yêu cầu thanh toán này.",
            "No such payment request.",
        ));
    }
    Ok(c)
}

#[derive(Debug, Clone, Serialize)]
pub struct Transaction {
    pub id: Uuid,
    pub request_id: Uuid,
    pub attempt: i32,
    pub provider: String,
    pub method: String,
    pub gateway_ref: String,
    pub amount_vnd: i64,
    pub status: TxStatus,
    pub order_url: Option<String>,
    pub gateway_trans_id: Option<String>,
    pub card_last4: Option<String>,
    pub refunded_vnd: i64,
    pub created_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
    pub settled_at: Option<OffsetDateTime>,
    /// Dữ liệu riêng của cổng cần cho truy vấn và hoàn tiền (ví dụ `vnp_CreateDate` của VNPAY).
    pub gateway_meta: Value,
}

impl Transaction {
    /// Nhãn trạng thái cho người dùng, kể cả "Đã hoàn một phần" và "Đã hoàn tiền".
    pub fn label(&self, vi: bool) -> &'static str {
        match (self.status, vi) {
            (TxStatus::Succeeded, true) if self.refunded_vnd >= self.amount_vnd => "Đã hoàn tiền",
            (TxStatus::Succeeded, false) if self.refunded_vnd >= self.amount_vnd => "Refunded",
            (TxStatus::Succeeded, true) if self.refunded_vnd > 0 => "Đã hoàn một phần",
            (TxStatus::Succeeded, false) if self.refunded_vnd > 0 => "Partially refunded",
            (TxStatus::Succeeded, true) => "Thành công",
            (TxStatus::Succeeded, false) => "Succeeded",
            (TxStatus::Pending, true) => "Chờ thanh toán",
            (TxStatus::Pending, false) => "Awaiting payment",
            (TxStatus::Failed, true) => "Thất bại",
            (TxStatus::Failed, false) => "Failed",
            (TxStatus::Expired, true) => "Hết hạn",
            (TxStatus::Expired, false) => "Expired",
        }
    }
}

type TxRow = (
    Uuid,
    Uuid,
    i32,
    String,
    String,
    String,
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    OffsetDateTime,
    OffsetDateTime,
    Option<OffsetDateTime>,
    Value,
);

const TX_COLUMNS: &str = "t.id, t.request_id, t.attempt, t.provider, t.method, t.gateway_ref, t.amount_vnd, t.status, t.order_url, t.gateway_trans_id, t.card_last4, t.refunded_vnd, t.created_at, t.expires_at, t.settled_at, t.gateway_meta";

fn tx_from(r: TxRow) -> Transaction {
    Transaction {
        id: r.0,
        request_id: r.1,
        attempt: r.2,
        provider: r.3,
        method: r.4,
        gateway_ref: r.5,
        amount_vnd: r.6,
        status: TxStatus::parse(&r.7),
        order_url: r.8,
        gateway_trans_id: r.9,
        card_last4: r.10,
        refunded_vnd: r.11,
        created_at: r.12,
        expires_at: r.13,
        settled_at: r.14,
        gateway_meta: r.15,
    }
}

pub async fn transaction(state: &AppState, id: Uuid) -> OrderResult<Transaction> {
    let r: Option<TxRow> = sqlx::query_as(&format!(
        "SELECT {TX_COLUMNS} FROM payment_transactions t WHERE t.id = $1"
    ))
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    r.map(tx_from).ok_or_else(|| {
        problem(
            StatusCode::NOT_FOUND,
            "not_found",
            "Không có giao dịch này.",
            "No such transaction.",
        )
    })
}

pub async fn by_ref(state: &AppState, gateway_ref: &str) -> OrderResult<Transaction> {
    let r: Option<TxRow> = sqlx::query_as(&format!(
        "SELECT {TX_COLUMNS} FROM payment_transactions t WHERE t.gateway_ref = $1"
    ))
    .bind(gateway_ref)
    .fetch_optional(&state.db)
    .await?;
    r.map(tx_from).ok_or_else(|| {
        problem(
            StatusCode::NOT_FOUND,
            "not_found",
            "Không có giao dịch này.",
            "No such transaction.",
        )
    })
}

pub async fn transactions_of_request(
    state: &AppState,
    request: Uuid,
) -> OrderResult<Vec<Transaction>> {
    let rows: Vec<TxRow> =
        sqlx::query_as(&format!("SELECT {TX_COLUMNS} FROM payment_transactions t WHERE t.request_id = $1 ORDER BY t.attempt")).bind(request).fetch_all(&state.db).await?;
    Ok(rows.into_iter().map(tx_from).collect())
}

/// Khách hàng của một giao dịch: (id, email, mã đơn).
async fn owner(state: &AppState, tx: Uuid) -> OrderResult<(Uuid, String, String)> {
    Ok(sqlx::query_as(
        "SELECT coalesce(o.customer, w.subject, a.buyer), coalesce(o.customer_email, w.email, a.email), coalesce(o.code, w.code, a.code)
         FROM payment_transactions t JOIN payment_requests r ON r.id = t.request_id
         LEFT JOIN orders o ON o.id = r.order_id LEFT JOIN wallet_topups w ON w.id = r.topup_id
         LEFT JOIN app_orders a ON a.id = r.app_order_id WHERE t.id = $1",
    )
    .bind(tx)
    .fetch_one(&state.db)
    .await?)
}

#[derive(Debug, Clone)]
pub struct PayLink {
    pub transaction: Uuid,
    pub gateway_ref: String,
    pub order_url: String,
}

/// Bắt đầu (hoặc tiếp tục) thanh toán một khoản bằng phương thức khách chọn. Liên kết còn hạn của
/// cùng phương thức được dùng lại (idempotent); hết hạn hoặc đổi phương thức thì tạo lần thử mới.
/// Lệnh nạp V-Coin quá 30 phút, hoặc tạo theo tỷ giá khác tỷ giá hiện hành.
pub fn topup_expired(
    created_at: OffsetDateTime,
    vnd_per_coin: i64,
    current_rate: i64,
    now: OffsetDateTime,
) -> bool {
    now - created_at > time::Duration::minutes(30) || vnd_per_coin != current_rate
}

pub async fn start(
    state: &AppState,
    customer: Uuid,
    request: Uuid,
    choice: &str,
    client_ip: &str,
    now: OffsetDateTime,
) -> OrderResult<PayLink> {
    need_gateways(state)?;
    let Some((provider, method)) = gateways::parse_choice(state, choice) else {
        return Err(problem(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "Hãy chọn một phương thức thanh toán.",
            "Choose a payment method.",
        ));
    };
    let c = charge_of(state, customer, request).await?;
    let mut db = state.db.begin().await?;
    let status: String =
        sqlx::query_scalar("SELECT status FROM payment_requests WHERE id = $1 FOR UPDATE")
            .bind(request)
            .fetch_one(&mut *db)
            .await?;
    match status.as_str() {
        "pending" => {}
        "succeeded" => {
            return Err(problem(
                StatusCode::CONFLICT,
                "already_paid",
                "Khoản này đã được thanh toán.",
                "This has already been paid.",
            ))
        }
        _ => {
            return Err(problem(
                StatusCode::CONFLICT,
                "not_payable",
                "Khoản này không còn cần thanh toán.",
                "This no longer needs paying.",
            ))
        }
    }
    // Lệnh nạp V-Coin chỉ thanh toán được trong 30 phút và khi tỷ giá chưa đổi (rà soát trước
    // production): không giữ lệnh nạp theo tỷ giá cũ để trả sau khi tỷ giá tăng.
    let topup: Option<(Uuid, i64, OffsetDateTime)> = sqlx::query_as(
        "SELECT w.id, w.vnd_per_coin, w.created_at FROM payment_requests r
         JOIN wallet_topups w ON w.id = r.topup_id WHERE r.id = $1",
    )
    .bind(request)
    .fetch_optional(&mut *db)
    .await?;
    if let Some((topup_id, per_coin, created_at)) = topup {
        let current = crate::wallet::rate(&mut *db).await?;
        if topup_expired(created_at, per_coin, current, now) {
            sqlx::query("UPDATE wallet_topups SET status = 'cancelled' WHERE id = $1 AND status = 'pending'")
                .bind(topup_id)
                .execute(&mut *db)
                .await?;
            sqlx::query("UPDATE payment_requests SET status = 'cancelled' WHERE id = $1 AND status = 'pending'")
                .bind(request)
                .execute(&mut *db)
                .await?;
            db.commit().await?;
            return Err(problem(
                StatusCode::GONE,
                "topup_expired",
                "Lệnh nạp đã hết hạn hoặc tỷ giá đã thay đổi. Hãy tạo lệnh nạp mới.",
                "This top-up has expired or the rate has changed. Create a new top-up.",
            ));
        }
    }
    // Đơn mua app chỉ trả được theo giá hiện tại của app còn bày bán: không giữ đơn theo giá cũ để
    // trả sau khi nhà phát triển tăng giá hoặc gỡ app (rà soát bảo mật thanh toán 12/12/2026).
    let app_order: Option<(Uuid, String, i64, Uuid)> = sqlx::query_as(
        "SELECT a.id, a.app_id, a.price_vnd, a.buyer FROM payment_requests r
         JOIN app_orders a ON a.id = r.app_order_id WHERE r.id = $1",
    )
    .bind(request)
    .fetch_optional(&mut *db)
    .await?;
    if let Some((order, app_id, price, buyer)) = app_order {
        let current: Option<i64> = sqlx::query_scalar(
            "SELECT price_vnd FROM catalog_apps
             WHERE id = $1 AND status = 'listed' AND (private_to IS NULL OR private_to = $2)",
        )
        .bind(&app_id)
        .bind(buyer)
        .fetch_optional(&mut *db)
        .await?;
        if current != Some(price) {
            sqlx::query(
                "UPDATE app_orders SET status = 'cancelled' WHERE id = $1 AND status = 'pending'",
            )
            .bind(order)
            .execute(&mut *db)
            .await?;
            sqlx::query("UPDATE payment_requests SET status = 'cancelled' WHERE id = $1 AND status = 'pending'")
                .bind(request)
                .execute(&mut *db)
                .await?;
            db.commit().await?;
            return Err(problem(
                StatusCode::GONE,
                "app_order_stale",
                "Giá hoặc trạng thái của app đã thay đổi. Hãy bấm Mua lại trên trang app.",
                "The app's price or availability has changed. Press Buy again on the app's page.",
            ));
        }
    }
    let reusable: Option<(Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT id, gateway_ref, order_url FROM payment_transactions
         WHERE request_id = $1 AND status = 'pending' AND method = $2 AND expires_at > $3 AND order_url IS NOT NULL
           AND provider = $4
         ORDER BY attempt DESC LIMIT 1",
    )
    .bind(request)
    .bind(method)
    .bind(now)
    .bind(provider)
    .fetch_optional(&mut *db)
    .await?;
    if let Some((id, gateway_ref, Some(order_url))) = reusable {
        db.commit().await?;
        return Ok(PayLink {
            transaction: id,
            gateway_ref,
            order_url,
        });
    }
    let attempt: i32 = sqlx::query_scalar(
        "SELECT coalesce(max(attempt), 0) + 1 FROM payment_transactions WHERE request_id = $1",
    )
    .bind(request)
    .fetch_one(&mut *db)
    .await?;
    let id = Uuid::new_v4();
    let gateway_ref = gateways::new_ref(provider, now, id);
    sqlx::query(
        "INSERT INTO payment_transactions (id, request_id, attempt, provider, method, gateway_ref, amount_vnd, created_at, expires_at)
         VALUES ($1, $2, $3, $9, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(request)
    .bind(attempt)
    .bind(method)
    .bind(&gateway_ref)
    .bind(c.amount_vnd)
    .bind(now)
    .bind(now + Duration::minutes(LINK_MINUTES))
    .bind(provider)
    .execute(&mut *db)
    .await?;
    db.commit().await?;
    let description = match c.milestone {
        _ if c.topup || c.app.is_some() => format!("V-Eco - {} - {}", c.order_code, c.reason),
        Some(p) => format!(
            "V-Eco - Đơn {} - mốc {p}: {}",
            c.order_code, c.milestone_title
        ),
        None => format!("V-Eco - Đơn {} - {}", c.order_code, c.reason),
    };
    let description: String = description.chars().take(200).collect();
    // Không gửi email hay tên khách cho cổng: chỉ một mã băm cố định theo người dùng.
    let app_user = format!("feco-{}", audit::hash_identifier(&customer.to_string()));
    let created = gateways::create(
        state,
        &gateways::Create {
            provider,
            method,
            gateway_ref: &gateway_ref,
            amount: c.amount_vnd,
            description: &description,
            app_user: &app_user,
            client_ip,
            expire_minutes: LINK_MINUTES,
            now,
        },
    )
    .await;
    tracing::info!(
        gateway_ref,
        provider,
        method,
        amount = c.amount_vnd,
        "tạo giao dịch với cổng thanh toán"
    );
    match created {
        Ok((order_url, meta)) => {
            sqlx::query(
                "UPDATE payment_transactions SET order_url = $2, gateway_meta = $3 WHERE id = $1",
            )
            .bind(id)
            .bind(&order_url)
            .bind(&meta)
            .execute(&state.db)
            .await?;
            Ok(PayLink {
                transaction: id,
                gateway_ref,
                order_url,
            })
        }
        Err(e) => {
            sqlx::query(
                "UPDATE payment_transactions SET status = 'failed', settled_at = $2 WHERE id = $1",
            )
            .bind(id)
            .bind(now)
            .execute(&state.db)
            .await?;
            Err(upstream(e))
        }
    }
}

/// Kết quả ghi nhận một xác nhận "đã thu tiền".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settled {
    /// Lần đầu: đơn hàng được cập nhật.
    Recorded,
    /// Đã ghi nhận trước đó (webhook lặp lại).
    Duplicate,
    /// Khoản này đã được thu bằng giao dịch khác (hoặc đơn đã hủy): đã tạo lệnh hoàn tự động.
    Refunded(Uuid),
    /// Số tiền cổng báo khác số tiền giao dịch: không ghi nhận, quản trị viên được báo.
    AmountMismatch,
}

/// Ghi nhận giao dịch thành công từ một nguồn đã xác minh (callback có chữ ký, truy vấn chủ động,
/// đối soát). Idempotent: gọi lại bao nhiêu lần cũng chỉ ghi nhận một lần.
pub async fn settle(
    state: &AppState,
    gateway_ref: &str,
    gateway_trans_id: &str,
    amount: i64,
    channel: Option<i64>,
    source: &str,
    now: OffsetDateTime,
) -> OrderResult<Settled> {
    let t = by_ref(state, gateway_ref).await?;
    tracing::info!(gateway_ref, source, amount, "cổng xác nhận đã thu tiền");
    if amount != t.amount_vnd {
        crate::review::admin_alert(
            state,
            "payment_amount_mismatch",
            &format!("Cổng báo số tiền {} khác giao dịch {} ({})", vnd(amount), gateway_ref, vnd(t.amount_vnd)),
            json!({"transaction": gateway_ref, "gateway_amount": amount, "amount": t.amount_vnd, "source": source}),
        )
        .await;
        return Ok(Settled::AmountMismatch);
    }
    let mut db = state.db.begin().await?;
    // Khóa yêu cầu thanh toán trước: hai giao dịch của cùng một khoản được xử lý lần lượt.
    let request_status: String =
        sqlx::query_scalar("SELECT status FROM payment_requests WHERE id = $1 FOR UPDATE")
            .bind(t.request_id)
            .fetch_one(&mut *db)
            .await?;
    let current: String =
        sqlx::query_scalar("SELECT status FROM payment_transactions WHERE id = $1 FOR UPDATE")
            .bind(t.id)
            .fetch_one(&mut *db)
            .await?;
    if !TxStatus::parse(&current).can_move(TxStatus::Succeeded) {
        db.commit().await?;
        if current == "succeeded" {
            // Callback lặp lại: nếu lần trước dừng giữa chừng (đã ghi thành công nhưng chưa cộng
            // V-Coin hay chưa bắt đầu đơn) thì làm nốt. Cả hai bước đều idempotent.
            repair_settled(state, t.request_id, now).await?;
        }
        return Ok(Settled::Duplicate);
    }
    sqlx::query("UPDATE payment_transactions SET status = 'succeeded', gateway_trans_id = $2, channel = $3, settled_at = $4 WHERE id = $1")
        .bind(t.id)
        .bind(gateway_trans_id)
        .bind(channel.map(|c| c as i32))
        .bind(now)
        .execute(&mut *db)
        .await?;
    let other_paid: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM payment_transactions WHERE request_id = $1 AND status = 'succeeded' AND id <> $2)")
            .bind(t.request_id)
            .bind(t.id)
            .fetch_one(&mut *db)
            .await?;
    db.commit().await?;
    let (is_topup, is_app): (bool, bool) = sqlx::query_as(
        "SELECT topup_id IS NOT NULL, app_order_id IS NOT NULL FROM payment_requests WHERE id = $1",
    )
    .bind(t.request_id)
    .fetch_one(&state.db)
    .await?;
    // Hóa đơn của lệnh nạp V-Coin và của đơn mua app chưa có mẫu đúng (QUESTIONS.md 85, 148):
    // không xuất hóa đơn dịch vụ xây app cho hai loại này.
    if !is_topup && !is_app {
        issue_invoice(state, t.id).await;
    }
    if other_paid || request_status != "pending" && request_status != "succeeded" {
        // Thu hai lần, hoặc khách trả sau khi đơn đã hủy: hoàn ngay giao dịch này.
        let why = if other_paid {
            "Mốc đã được thanh toán bằng giao dịch khác"
        } else {
            "Khoản này không còn cần thanh toán (đơn đã hủy)"
        };
        let refund =
            request_refund(state, t.id, t.amount_vnd, why, Requester::System, None).await?;
        crate::review::admin_alert(
            state,
            "payment_double_charge",
            &format!(
                "Giao dịch {gateway_ref} thu thừa {}: đã tự tạo lệnh hoàn",
                vnd(t.amount_vnd)
            ),
            json!({"transaction": gateway_ref, "request": t.request_id, "reason": why}),
        )
        .await;
        return Ok(Settled::Refunded(refund));
    }
    if is_topup {
        // Lệnh nạp V-Coin: cộng V-Coin (đã idempotent), ví tự gửi thông báo.
        crate::wallet::topup_settled(state, t.request_id, now).await?;
        return Ok(Settled::Recorded);
    }
    if is_app {
        // Đơn mua app: ghi đã mua và quyền `license`. Người mua đã có app nhờ đơn khác thì hoàn.
        if crate::apps_buy::settled(state, t.request_id, now).await?
            == crate::apps_buy::Outcome::AlreadyOwned
        {
            let refund = request_refund(
                state,
                t.id,
                t.amount_vnd,
                "Người mua đã có app này nhờ một đơn mua khác",
                Requester::System,
                None,
            )
            .await?;
            return Ok(Settled::Refunded(refund));
        }
        return Ok(Settled::Recorded);
    }
    if request_status == "pending" {
        orders::payment_settled(state, t.request_id, true, now).await?;
    }
    let (customer, email, code) = owner(state, t.id).await?;
    mail(
        state,
        customer,
        &email,
        (
            &format!("Đã nhận thanh toán đơn {code}"),
            &format!("V-Eco đã nhận {} cho đơn {code} (mã giao dịch {gateway_ref}). Hóa đơn được gửi trong email riêng.\n", vnd(t.amount_vnd)),
        ),
        (
            &format!("Payment received for order {code}"),
            &format!("V-Eco received {} for order {code} (transaction {gateway_ref}). Your invoice is sent in a separate email.\n", vnd(t.amount_vnd)),
        ),
    )
    .await;
    Ok(Settled::Recorded)
}

/// Làm nốt việc sau khi giao dịch đã ghi thành công: cộng V-Coin của lệnh nạp, hoặc bắt đầu đơn
/// khi yêu cầu thanh toán vẫn đang chờ.
async fn repair_settled(state: &AppState, request: Uuid, now: OffsetDateTime) -> OrderResult<()> {
    let row: Option<(bool, bool, String)> = sqlx::query_as(
        "SELECT topup_id IS NOT NULL, app_order_id IS NOT NULL, status FROM payment_requests WHERE id = $1",
    )
    .bind(request)
    .fetch_optional(&state.db)
    .await?;
    match row {
        Some((true, _, _)) => crate::wallet::topup_settled(state, request, now)
            .await
            .map(|_| ()),
        Some((_, true, _)) => crate::apps_buy::settled(state, request, now)
            .await
            .map(|_| ()),
        Some((false, false, status)) if status == "pending" => {
            orders::payment_settled(state, request, true, now)
                .await
                .map(|_| ())
        }
        _ => Ok(()),
    }
}

/// Phản hồi cho callback của ZaloPay: `return_code` 1 đã nhận, -1 sai chữ ký, 0 lỗi tạm (cổng gửi lại).
pub async fn handle_callback(state: &AppState, body: &Value, now: OffsetDateTime) -> Value {
    let (Some(data), Some(mac)) = (body["data"].as_str(), body["mac"].as_str()) else {
        return json!({"return_code": -1, "return_message": "invalid body"});
    };
    let Some(zp) = state.zalopay.as_ref() else {
        return json!({"return_code": 0, "return_message": "payments disabled"});
    };
    let parsed: Value = serde_json::from_str(data).unwrap_or(Value::Null);
    let gateway_ref = parsed["app_trans_id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let Some(d) = zp.verify_callback(data, mac) else {
        event(
            state,
            &gateway_ref,
            "callback",
            false,
            "invalid_mac",
            &parsed,
        )
        .await;
        tracing::warn!(gateway_ref, "callback ZaloPay sai chữ ký");
        return json!({"return_code": -1, "return_message": "mac not equal"});
    };
    match settle(
        state,
        &d.app_trans_id,
        &d.zp_trans_id.to_string(),
        d.amount,
        Some(d.channel),
        "callback",
        now,
    )
    .await
    {
        Ok(outcome) => {
            event(
                state,
                &d.app_trans_id,
                "callback",
                true,
                &format!("{outcome:?}"),
                &parsed,
            )
            .await;
            json!({"return_code": 1, "return_message": "success"})
        }
        Err(OrderError::Problem {
            status: StatusCode::NOT_FOUND,
            ..
        }) => {
            event(
                state,
                &d.app_trans_id,
                "callback",
                true,
                "unknown_transaction",
                &parsed,
            )
            .await;
            json!({"return_code": 2, "return_message": "unknown transaction"})
        }
        Err(e) => {
            tracing::error!(error = %e, "không xử lý được callback ZaloPay");
            json!({"return_code": 0, "return_message": "retry"})
        }
    }
}

/// IPN của VNPAY (GET, tham số `vnp_*`). Trả JSON `RspCode` theo tài liệu VNPAY: 00 đã nhận,
/// 01 không có đơn, 02 đã xác nhận trước đó, 04 sai số tiền, 97 sai chữ ký, 99 lỗi khác.
pub async fn handle_vnpay_ipn(
    state: &AppState,
    params: &std::collections::BTreeMap<String, String>,
    now: OffsetDateTime,
) -> Value {
    let rsp = |code: &str, message: &str| json!({"RspCode": code, "Message": message});
    let Some(v) = state.vnpay.as_ref() else {
        return rsp("99", "Unknow error");
    };
    let payload = json!(params
        .iter()
        .filter(|(k, _)| *k != "vnp_SecureHash")
        .collect::<std::collections::BTreeMap<_, _>>());
    let txn_ref = params.get("vnp_TxnRef").cloned().unwrap_or_default();
    let Some(ipn) = v.verify_ipn(params) else {
        event(
            state,
            &txn_ref,
            "callback",
            false,
            "invalid_signature",
            &payload,
        )
        .await;
        return rsp("97", "Invalid signature");
    };
    let Ok(t) = by_ref(state, &ipn.txn_ref).await else {
        event(
            state,
            &txn_ref,
            "callback",
            true,
            "unknown_transaction",
            &payload,
        )
        .await;
        return rsp("01", "Order not found");
    };
    if !ipn.succeeded {
        if t.status == TxStatus::Pending {
            let _ = set_status(state, t.id, TxStatus::Failed, now).await;
        }
        event(state, &txn_ref, "callback", true, "failed", &payload).await;
        return rsp("00", "Confirm Success");
    }
    let outcome = settle(
        state,
        &ipn.txn_ref,
        &ipn.transaction_no,
        ipn.amount,
        None,
        "callback",
        now,
    )
    .await;
    event(
        state,
        &txn_ref,
        "callback",
        true,
        &format!("{outcome:?}"),
        &payload,
    )
    .await;
    match outcome {
        Ok(Settled::Duplicate) => rsp("02", "Order already confirmed"),
        Ok(Settled::AmountMismatch) => rsp("04", "invalid amount"),
        Ok(_) => rsp("00", "Confirm Success"),
        Err(e) => {
            tracing::error!(error = %e, "không xử lý được IPN VNPAY");
            rsp("99", "Unknow error")
        }
    }
}

/// IPN của MoMo (POST JSON có chữ ký). `true` khi đã xử lý (trả 204), `false` khi sai chữ ký.
pub async fn handle_momo_ipn(state: &AppState, body: &Value, now: OffsetDateTime) -> bool {
    let Some(m) = state.momo.as_ref() else {
        return false;
    };
    let order_id = body["orderId"].as_str().unwrap_or_default().to_owned();
    let Some(ipn) = m.verify_ipn(body) else {
        event(
            state,
            &order_id,
            "callback",
            false,
            "invalid_signature",
            body,
        )
        .await;
        return false;
    };
    let Ok(t) = by_ref(state, &ipn.order_id).await else {
        event(
            state,
            &order_id,
            "callback",
            true,
            "unknown_transaction",
            body,
        )
        .await;
        return true;
    };
    if !ipn.succeeded {
        if t.status == TxStatus::Pending {
            let _ = set_status(state, t.id, TxStatus::Failed, now).await;
        }
        event(state, &order_id, "callback", true, "failed", body).await;
        return true;
    }
    let outcome = settle(
        state,
        &ipn.order_id,
        &ipn.trans_id,
        ipn.amount,
        None,
        "callback",
        now,
    )
    .await;
    event(
        state,
        &order_id,
        "callback",
        true,
        &format!("{outcome:?}"),
        body,
    )
    .await;
    if let Err(e) = outcome {
        tracing::error!(error = %e, "không xử lý được IPN MoMo");
    }
    true
}

/// Truy vấn chủ động một giao dịch rồi cập nhật theo kết quả của cổng. Giao dịch quá hạn mà cổng
/// chưa thu được tiền thì chuyển "Hết hạn".
pub async fn confirm(
    state: &AppState,
    gateway_ref: &str,
    source: &str,
    now: OffsetDateTime,
) -> OrderResult<TxStatus> {
    let t = by_ref(state, gateway_ref).await?;
    if t.status == TxStatus::Succeeded || t.provider == "manual" {
        return Ok(t.status);
    }
    let result = gateways::query(state, &t, now).await.map_err(upstream)?;
    event(
        state,
        gateway_ref,
        source,
        true,
        &format!("{result:?}"),
        &json!({}),
    )
    .await;
    match result {
        PayStatus::Paid {
            gateway_trans_id: zp_trans_id,
            amount,
        } => {
            settle(state, gateway_ref, &zp_trans_id, amount, None, source, now).await?;
        }
        PayStatus::Failed if t.status == TxStatus::Pending && now > t.expires_at => {
            set_status(state, t.id, TxStatus::Expired, now).await?
        }
        PayStatus::Failed if t.status == TxStatus::Pending => {
            set_status(state, t.id, TxStatus::Failed, now).await?
        }
        PayStatus::Pending { processing: false }
            if t.status == TxStatus::Pending && now > t.expires_at =>
        {
            set_status(state, t.id, TxStatus::Expired, now).await?
        }
        _ => {}
    }
    Ok(transaction(state, t.id).await?.status)
}

async fn set_status(
    state: &AppState,
    id: Uuid,
    to: TxStatus,
    now: OffsetDateTime,
) -> OrderResult<()> {
    sqlx::query("UPDATE payment_transactions SET status = $2, settled_at = $3 WHERE id = $1 AND status = 'pending'")
        .bind(id)
        .bind(to.as_str())
        .bind(now)
        .execute(&state.db)
        .await?;
    Ok(())
}

/// Ghi nhận thanh toán thủ công (chỉ dev và staging, khi chưa nối cổng): tạo một giao dịch
/// "manual" thành công cho khoản phải thu.
pub async fn record_manual(
    state: &AppState,
    request: Uuid,
    now: OffsetDateTime,
) -> OrderResult<Settled> {
    if state.environment.is_production() {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "forbidden",
            "Production chỉ nhận xác nhận từ cổng thanh toán.",
            "Production only accepts gateway confirmations.",
        ));
    }
    let c = charge(state, request).await?;
    let id = Uuid::new_v4();
    let gateway_ref = format!("manual_{}", id.simple());
    let attempt: i32 = sqlx::query_scalar(
        "SELECT coalesce(max(attempt), 0) + 1 FROM payment_transactions WHERE request_id = $1",
    )
    .bind(request)
    .fetch_one(&state.db)
    .await?;
    sqlx::query(
        "INSERT INTO payment_transactions (id, request_id, attempt, provider, method, gateway_ref, amount_vnd, created_at, expires_at)
         VALUES ($1, $2, $3, 'manual', 'manual', $4, $5, $6, $6)",
    )
    .bind(id)
    .bind(request)
    .bind(attempt)
    .bind(&gateway_ref)
    .bind(c.amount_vnd)
    .bind(now)
    .execute(&state.db)
    .await?;
    event(state, &gateway_ref, "manual", true, "recorded", &json!({})).await;
    settle(
        state,
        &gateway_ref,
        &gateway_ref,
        c.amount_vnd,
        None,
        "manual",
        now,
    )
    .await
}

// ---------- Hoàn tiền ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Requester {
    /// Quản trị viên (tên); lệnh của họ tính là một phê duyệt.
    Admin(String),
    /// Hệ thống: hủy đơn (cần quản trị viên duyệt).
    System,
}

#[derive(Debug, Clone, Serialize)]
pub struct Refund {
    pub id: Uuid,
    pub transaction_id: Uuid,
    pub amount_vnd: i64,
    pub reason: String,
    pub kind: String,
    pub status: String,
    pub requested_by: String,
    pub approvals: Vec<String>,
    pub failure: Option<String>,
    pub created_at: OffsetDateTime,
    /// Đặt khi tạo lệnh: tổng hoàn của cùng giao dịch đạt ngưỡng hai người duyệt.
    pub two_approvals: bool,
}

/// Lệnh hoàn `amount` cần hai người duyệt khi tổng với các lệnh hoàn chưa thất bại trước đó của
/// cùng giao dịch (`same_transaction`) đạt ngưỡng.
pub fn needs_two_approvals(amount: i64, same_transaction: i64) -> bool {
    amount.saturating_add(same_transaction) >= TWO_APPROVALS_FROM
}

impl Refund {
    pub fn approvals_needed(&self) -> usize {
        if self.kind == "double_charge" {
            0
        } else if self.two_approvals || self.amount_vnd >= TWO_APPROVALS_FROM {
            2
        } else {
            1
        }
    }

    pub fn label(&self, vi: bool) -> &'static str {
        match (self.status.as_str(), vi) {
            ("pending_approval", true) => "Chờ phê duyệt",
            ("pending_approval", false) => "Awaiting approval",
            ("processing", true) => "Đang hoàn",
            ("processing", false) => "Processing",
            ("succeeded", true) => "Đã hoàn",
            ("succeeded", false) => "Refunded",
            (_, true) => "Hoàn thất bại",
            (_, false) => "Refund failed",
        }
    }
}

type RefundRow = (
    Uuid,
    Uuid,
    i64,
    String,
    String,
    String,
    String,
    Vec<String>,
    Option<String>,
    OffsetDateTime,
    bool,
);

const REFUND_COLUMNS: &str = "id, transaction_id, amount_vnd, reason, kind, status, requested_by, approvals, failure, created_at, two_approvals";

fn refund_from(r: RefundRow) -> Refund {
    Refund {
        id: r.0,
        transaction_id: r.1,
        amount_vnd: r.2,
        reason: r.3,
        kind: r.4,
        status: r.5,
        requested_by: r.6,
        approvals: r.7,
        failure: r.8,
        created_at: r.9,
        two_approvals: r.10,
    }
}

pub async fn refund(state: &AppState, id: Uuid) -> OrderResult<Refund> {
    let r: Option<RefundRow> = sqlx::query_as(&format!(
        "SELECT {REFUND_COLUMNS} FROM refunds WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    r.map(refund_from).ok_or_else(|| {
        problem(
            StatusCode::NOT_FOUND,
            "not_found",
            "Không có lệnh hoàn này.",
            "No such refund.",
        )
    })
}

/// Lệnh hoàn đang chờ phê duyệt hoặc đang xử lý.
pub async fn open_refunds(state: &AppState) -> OrderResult<Vec<Refund>> {
    let rows: Vec<RefundRow> =
        sqlx::query_as(&format!("SELECT {REFUND_COLUMNS} FROM refunds WHERE status IN ('pending_approval', 'processing') ORDER BY created_at")).fetch_all(&state.db).await?;
    Ok(rows.into_iter().map(refund_from).collect())
}

/// Tạo lệnh hoàn cho một giao dịch thành công. Tổng hoàn không vượt số đã thu. Lệnh của quản trị
/// viên dưới 10.000.000 ₫ chạy ngay; từ 10.000.000 ₫ (hoặc lệnh của hệ thống) chờ phê duyệt.
pub async fn request_refund(
    state: &AppState,
    transaction: Uuid,
    amount: i64,
    reason: &str,
    by: Requester,
    order_request: Option<Uuid>,
) -> OrderResult<Uuid> {
    let reason = reason.trim();
    if amount <= 0 {
        return Err(problem(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "Số tiền hoàn phải lớn hơn 0.",
            "The refund amount must be above 0.",
        ));
    }
    if reason.is_empty() {
        return Err(problem(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "Hãy ghi lý do hoàn tiền.",
            "Give a reason for the refund.",
        ));
    }
    let id = Uuid::new_v4();
    let mut db = state.db.begin().await?;
    let row: Option<(String, i64)> = sqlx::query_as(
        "SELECT status, amount_vnd FROM payment_transactions WHERE id = $1 FOR UPDATE",
    )
    .bind(transaction)
    .fetch_optional(&mut *db)
    .await?;
    let (status, paid) = row.ok_or_else(|| {
        problem(
            StatusCode::NOT_FOUND,
            "not_found",
            "Không có giao dịch này.",
            "No such transaction.",
        )
    })?;
    if status != "succeeded" {
        return Err(problem(
            StatusCode::CONFLICT,
            "not_refundable",
            "Chỉ hoàn được giao dịch thành công.",
            "Only a succeeded transaction can be refunded.",
        ));
    }
    // Giao dịch nạp V-Coin chỉ hoàn qua lệnh rút (giữ và hủy đúng số V-Coin). Hoàn thẳng ở trang
    // quản trị sẽ để người dùng giữ V-Coin mà tiền đã trả lại (rà soát trước production).
    if matches!(by, Requester::Admin(_)) {
        let topup: bool = sqlx::query_scalar(
            "SELECT r.topup_id IS NOT NULL FROM payment_transactions t
             JOIN payment_requests r ON r.id = t.request_id WHERE t.id = $1",
        )
        .bind(transaction)
        .fetch_one(&mut *db)
        .await?;
        if topup {
            return Err(problem(
                StatusCode::CONFLICT,
                "topup_refund_via_withdrawal",
                "Giao dịch nạp V-Coin chỉ hoàn qua lệnh rút V-Coin của người dùng.",
                "V-Coin top-ups can only be refunded through the user's V-Coin withdrawal.",
            ));
        }
    }
    let committed: i64 = sqlx::query_scalar("SELECT coalesce(sum(amount_vnd), 0)::bigint FROM refunds WHERE transaction_id = $1 AND status <> 'failed'")
        .bind(transaction)
        .fetch_one(&mut *db)
        .await?;
    if committed + amount > paid {
        return Err(problem(
            StatusCode::CONFLICT,
            "refund_exceeds_payment",
            format!(
                "Tổng hoàn {} vượt số đã thu {}.",
                vnd(committed + amount),
                vnd(paid)
            ),
            format!(
                "Refunds totalling {} would exceed the {} collected.",
                vnd(committed + amount),
                vnd(paid)
            ),
        ));
    }
    let (kind, requested_by, approvals) = match (&by, order_request) {
        (Requester::System, None) => ("double_charge", "system".to_owned(), Vec::new()),
        (Requester::System, Some(_)) => ("order", "system".to_owned(), Vec::new()),
        (Requester::Admin(name), r) => (
            if r.is_some() { "order" } else { "manual" },
            name.clone(),
            vec![name.clone()],
        ),
    };
    // Không tách nhỏ để né người duyệt thứ hai: cộng các lệnh hoàn chưa thất bại của cùng giao
    // dịch (rà soát bảo mật thanh toán 12/12/2026).
    let two_approvals = needs_two_approvals(amount, committed);
    sqlx::query(
        "INSERT INTO refunds (id, transaction_id, order_request_id, amount_vnd, reason, kind, status, requested_by, approvals, two_approvals)
         VALUES ($1, $2, $3, $4, $5, $6, 'pending_approval', $7, $8, $9)",
    )
    .bind(id)
    .bind(transaction)
    .bind(order_request)
    .bind(amount)
    .bind(reason)
    .bind(kind)
    .bind(&requested_by)
    .bind(&approvals)
    .bind(two_approvals)
    .execute(&mut *db)
    .await?;
    db.commit().await?;
    audit::record(
        &state.db,
        audit_actor(&by),
        "payment.refund_request",
        Some(&id.to_string()),
        None,
        json!({"transaction": transaction, "amount": amount, "reason": reason}),
    )
    .await;
    let r = refund(state, id).await?;
    if r.approvals.len() >= r.approvals_needed() {
        execute_refund(state, id, OffsetDateTime::now_utc()).await?;
    } else {
        crate::review::admin_alert(
            state,
            "refund_approval",
            &format!(
                "Lệnh hoàn {} cần phê duyệt ({} người)",
                vnd(amount),
                r.approvals_needed()
            ),
            json!({"refund": id, "amount": amount, "reason": reason, "requested_by": requested_by}),
        )
        .await;
    }
    Ok(id)
}

fn audit_actor(by: &Requester) -> audit::Actor {
    match by {
        Requester::Admin(n) => audit::Actor::Admin(n.clone()),
        Requester::System => audit::Actor::System,
    }
}

/// Quản trị viên phê duyệt một lệnh hoàn. Người đã duyệt (hoặc người tạo lệnh) không duyệt lần hai.
pub async fn approve_refund(state: &AppState, id: Uuid, admin: &str) -> OrderResult<Refund> {
    let admin = admin.trim();
    let mut db = state.db.begin().await?;
    let row: Option<(String, Vec<String>)> =
        sqlx::query_as("SELECT status, approvals FROM refunds WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *db)
            .await?;
    let (status, approvals) = row.ok_or_else(|| {
        problem(
            StatusCode::NOT_FOUND,
            "not_found",
            "Không có lệnh hoàn này.",
            "No such refund.",
        )
    })?;
    if status != "pending_approval" {
        return Err(problem(
            StatusCode::CONFLICT,
            "not_pending",
            "Lệnh hoàn không ở trạng thái chờ phê duyệt.",
            "The refund isn't awaiting approval.",
        ));
    }
    if admin.is_empty() || approvals.iter().any(|a| a == admin) {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "second_approver_required",
            "Cần một quản trị viên khác phê duyệt.",
            "Another administrator must approve this.",
        ));
    }
    sqlx::query("UPDATE refunds SET approvals = array_append(approvals, $2) WHERE id = $1")
        .bind(id)
        .bind(admin)
        .execute(&mut *db)
        .await?;
    db.commit().await?;
    audit::record(
        &state.db,
        audit::Actor::Admin(admin.to_owned()),
        "payment.refund_approve",
        Some(&id.to_string()),
        None,
        json!({}),
    )
    .await;
    let r = refund(state, id).await?;
    if r.approvals.len() >= r.approvals_needed() {
        execute_refund(state, id, OffsetDateTime::now_utc()).await?;
    }
    refund(state, id).await
}

/// Kết quả đối chiếu một lệnh hoàn đang xử lý với trang của cổng.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// Cổng đã hoàn: ghi chú là mã hoàn của cổng.
    Refunded,
    /// Cổng không hoàn: ghi chú là lý do.
    NotRefunded,
}

impl Resolution {
    pub fn parse(s: &str) -> Option<Resolution> {
        match s {
            "refunded" => Some(Resolution::Refunded),
            "not_refunded" => Some(Resolution::NotRefunded),
            _ => None,
        }
    }
}

/// Quản trị viên Tài chính kết thúc một lệnh hoàn đang xử lý (gửi lỗi đường truyền, phản hồi sai
/// chữ ký, cổng báo đang xử lý) sau khi đối chiếu với cổng. Kết quả đi qua `finish_refund` như kết
/// quả từ cổng: lệnh rút được trả hoặc trả V-Coin về ví, khách nhận email.
pub async fn resolve_refund(
    state: &AppState,
    id: Uuid,
    admin: &str,
    outcome: Resolution,
    note: &str,
) -> OrderResult<Refund> {
    let (admin, note) = (admin.trim(), note.trim());
    let r = refund(state, id).await?;
    if r.status != "processing" {
        return Err(problem(
            StatusCode::CONFLICT,
            "not_processing",
            "Lệnh hoàn không ở trạng thái đang xử lý.",
            "The refund isn't being processed.",
        ));
    }
    if admin.is_empty() || note.is_empty() || note.chars().count() > 200 {
        return Err(problem(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "Hãy ghi mã hoàn của cổng, hoặc lý do cổng không hoàn (tối đa 200 ký tự).",
            "Give the gateway's refund reference, or why the gateway didn't refund (up to 200 characters).",
        ));
    }
    if r.kind == "withdrawal" {
        let owner: Option<String> = sqlx::query_scalar(
            "SELECT w.email FROM wallet_withdrawals w JOIN refunds r ON r.withdrawal_id = w.id WHERE r.id = $1",
        )
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
        if owner.is_some_and(|e| e.trim().eq_ignore_ascii_case(admin)) {
            return Err(problem(
                StatusCode::FORBIDDEN,
                "own_withdrawal",
                "Quản trị viên không xử lý lệnh rút của chính mình.",
                "Administrators can't act on their own withdrawals.",
            ));
        }
    }
    let now = OffsetDateTime::now_utc();
    let status = match outcome {
        Resolution::Refunded => {
            sqlx::query("UPDATE refunds SET gateway_refund_id = $2 WHERE id = $1")
                .bind(id)
                .bind(note)
                .execute(&state.db)
                .await?;
            RefundStatus::Succeeded
        }
        Resolution::NotRefunded => RefundStatus::Failed(format!("đối chiếu với cổng: {note}")),
    };
    finish_refund(state, id, status, now).await?;
    audit::record(
        &state.db,
        audit::Actor::Admin(admin.to_owned()),
        "payment.refund_resolve",
        Some(&id.to_string()),
        None,
        json!({
            "outcome": if outcome == Resolution::Refunded { "refunded" } else { "not_refunded" },
            "note": note,
        }),
    )
    .await;
    refund(state, id).await
}

/// Gửi lệnh hoàn tới cổng, về đúng giao dịch (và phương thức) ban đầu.
pub(crate) async fn execute_refund(
    state: &AppState,
    id: Uuid,
    now: OffsetDateTime,
) -> OrderResult<()> {
    let r = refund(state, id).await?;
    let t = transaction(state, r.transaction_id).await?;
    // Chỉ một lần gọi chuyển được lệnh từ "chờ phê duyệt" sang "đang xử lý": hai quản trị viên
    // duyệt cùng lúc không gửi lệnh hoàn tới cổng hai lần (rà soát trước production).
    let claimed = sqlx::query(
        "UPDATE refunds SET status = 'processing' WHERE id = $1 AND status = 'pending_approval'",
    )
    .bind(id)
    .execute(&state.db)
    .await?
    .rows_affected();
    if claimed == 0 {
        return Ok(());
    }
    if t.provider == "manual" {
        sqlx::query("UPDATE refunds SET gateway_ref = $2 WHERE id = $1")
            .bind(id)
            .bind(format!("manual_{}", id.simple()))
            .execute(&state.db)
            .await?;
        return finish_refund(state, id, RefundStatus::Succeeded, now).await;
    }
    let description: String = format!("V-Eco hoan tien: {}", r.reason)
        .chars()
        .take(100)
        .collect();
    let by = r
        .approvals
        .last()
        .cloned()
        .unwrap_or_else(|| "system".into());
    match gateways::refund(state, &t, id, r.amount_vnd, &description, &by, now).await {
        Ok((refund_ref, status)) => {
            sqlx::query("UPDATE refunds SET gateway_ref = $2 WHERE id = $1")
                .bind(id)
                .bind(&refund_ref)
                .execute(&state.db)
                .await?;
            match status {
                // Cổng chỉ xác nhận đã nhận lệnh: hỏi ngay kết quả, chưa xong thì worker hỏi tiếp.
                RefundStatus::Processing => {
                    match gateways::query_refund(state, &t.provider, &refund_ref, now).await {
                        Ok(RefundStatus::Processing) | Err(_) => Ok(()),
                        Ok(status) => finish_refund(state, id, status, now).await,
                    }
                }
                status => finish_refund(state, id, status, now).await,
            }
        }
        Err(gateways::GatewayError::NotConfigured(name)) => {
            // Máy chủ không có cấu hình của cổng: chưa gửi gì đi, nên thất bại chắc chắn.
            finish_refund(
                state,
                id,
                RefundStatus::Failed(format!("cổng {name} chưa được cấu hình trên máy chủ")),
                now,
            )
            .await
        }
        Err(e) => {
            // Lỗi đường truyền hoặc chữ ký phản hồi sai: cổng có thể đã nhận lệnh. Không coi là thất
            // bại (trả V-Coin về ví hay cho hoàn lần nữa sẽ thành trả hai lần); giữ "đang xử lý" và
            // báo quản trị viên đối chiếu trên trang của cổng (rà soát trước production).
            tracing::warn!(error = %e, "không rõ kết quả gửi lệnh hoàn");
            sqlx::query("UPDATE refunds SET failure = $2 WHERE id = $1")
                .bind(id)
                .bind(format!("chưa rõ kết quả: {e}"))
                .execute(&state.db)
                .await?;
            crate::review::admin_alert(
                state,
                "refund_unknown",
                &format!(
                    "Lệnh hoàn {} ({}) chưa rõ kết quả, cần đối chiếu với cổng {}",
                    id.simple(),
                    vnd(r.amount_vnd),
                    t.provider
                ),
                json!({"refund": id, "error": e.to_string()}),
            )
            .await;
            Ok(())
        }
    }
}

/// Chuyển lệnh hoàn từ "đang xử lý" sang `status`; false khi lệnh đã được kết thúc ở nơi khác.
async fn mark_refund(
    state: &AppState,
    id: Uuid,
    status: &str,
    failure: Option<&str>,
    now: OffsetDateTime,
) -> OrderResult<bool> {
    Ok(sqlx::query(
        "UPDATE refunds SET status = $2, failure = coalesce($3, failure), settled_at = $4
         WHERE id = $1 AND status = 'processing'",
    )
    .bind(id)
    .bind(status)
    .bind(failure)
    .bind(now)
    .execute(&state.db)
    .await?
    .rows_affected()
        == 1)
}

/// Kết thúc lệnh hoàn: cập nhật giao dịch, yêu cầu hoàn của đơn, gửi email và hóa đơn điều chỉnh.
async fn finish_refund(
    state: &AppState,
    id: Uuid,
    status: RefundStatus,
    now: OffsetDateTime,
) -> OrderResult<()> {
    let r = refund(state, id).await?;
    if r.status != "processing" {
        return Ok(());
    }
    let (customer, email, code) = owner(state, r.transaction_id).await?;
    let withdrawal = r.kind == "withdrawal";
    match status {
        RefundStatus::Processing => Ok(()),
        RefundStatus::Failed(why) if withdrawal => {
            if !mark_refund(state, id, "failed", Some(&why), now).await? {
                return Ok(());
            }
            crate::wallet::refund_finished(state, id, false, None, &why, now).await
        }
        RefundStatus::Failed(why) => {
            if !mark_refund(state, id, "failed", Some(&why), now).await? {
                return Ok(());
            }
            crate::review::admin_alert(
                state,
                "refund_failed",
                &format!("Hoàn {} cho đơn {code} thất bại: {why}", vnd(r.amount_vnd)),
                json!({"refund": id}),
            )
            .await;
            Ok(())
        }
        RefundStatus::Succeeded => {
            let mut db = state.db.begin().await?;
            // Chỉ một lần gọi kết thúc được lệnh (worker và lần hỏi ngay có thể chạy song song).
            let done = sqlx::query(
                "UPDATE refunds SET status = 'succeeded', settled_at = $2 WHERE id = $1 AND status = 'processing'",
            )
            .bind(id)
            .bind(now)
            .execute(&mut *db)
            .await?
            .rows_affected();
            if done == 0 {
                return Ok(());
            }
            sqlx::query(
                "UPDATE payment_transactions SET refunded_vnd = refunded_vnd + $2 WHERE id = $1",
            )
            .bind(r.transaction_id)
            .bind(r.amount_vnd)
            .execute(&mut *db)
            .await?;
            sqlx::query("UPDATE payment_requests SET status = 'succeeded', settled_at = $2 WHERE id = (SELECT order_request_id FROM refunds WHERE id = $1) AND status = 'pending'")
                .bind(id)
                .bind(now)
                .execute(&mut *db)
                .await?;
            let taken_back = revoke_refunded_app(&mut db, r.transaction_id).await?;
            db.commit().await?;
            if let Some(app) = &taken_back {
                app_taken_back(state, app, id).await;
            }
            if withdrawal {
                let gateway_ref: Option<String> =
                    sqlx::query_scalar("SELECT gateway_ref FROM refunds WHERE id = $1")
                        .bind(id)
                        .fetch_one(&state.db)
                        .await?;
                crate::wallet::refund_finished(state, id, true, gateway_ref.as_deref(), "", now)
                    .await?;
                adjustment_invoice(state, id).await;
                return Ok(());
            }
            mail(
                state,
                customer,
                &email,
                (
                    &format!("Hoàn tiền đơn {code}"),
                    &format!("V-Eco đã hoàn {} cho đơn {code} về phương thức thanh toán ban đầu. Lý do: {}.\nHóa đơn điều chỉnh được gửi trong email riêng.\n", vnd(r.amount_vnd), r.reason),
                ),
                (
                    &format!("Refund for order {code}"),
                    &format!("V-Eco refunded {} for order {code} to the original payment method. Reason: {}.\nThe adjustment invoice is sent in a separate email.\n", vnd(r.amount_vnd), r.reason),
                ),
            )
            .await;
            adjustment_invoice(state, id).await;
            Ok(())
        }
    }
}

/// App bị thu lại vì đơn mua đã được hoàn đủ tiền.
struct TakenBack {
    code: String,
    app_id: String,
    buyer: Uuid,
    client_id: Option<String>,
}

/// Đơn mua app của giao dịch vừa hoàn đã được hoàn đủ (không còn giao dịch thành công nào của đơn
/// chưa hoàn đủ): xóa bản ghi đã mua, thu hồi giấy phép cài theo máy, đơn chuyển "Đã hoàn tiền".
/// Khoản thu hai lần hoặc khoản hoàn vì người mua đã có app nhờ đơn khác không thu lại app (rà soát
/// bảo mật thanh toán 12/12/2026).
async fn revoke_refunded_app(
    db: &mut sqlx::PgConnection,
    transaction: Uuid,
) -> sqlx::Result<Option<TakenBack>> {
    let row: Option<(Uuid, String, String, Uuid)> = sqlx::query_as(
        "SELECT a.id, a.code, a.app_id, a.buyer FROM payment_transactions t
         JOIN payment_requests r ON r.id = t.request_id
         JOIN app_orders a ON a.id = r.app_order_id
         WHERE t.id = $1 AND a.status = 'paid'
           AND NOT EXISTS (SELECT 1 FROM payment_transactions o WHERE o.request_id = r.id
                           AND o.status = 'succeeded' AND o.refunded_vnd < o.amount_vnd)
         FOR UPDATE OF a",
    )
    .bind(transaction)
    .fetch_optional(&mut *db)
    .await?;
    let Some((order, code, app_id, buyer)) = row else {
        return Ok(None);
    };
    let removed = sqlx::query("DELETE FROM app_purchases WHERE app_order_id = $1 AND buyer = $2")
        .bind(order)
        .bind(buyer)
        .execute(&mut *db)
        .await?
        .rows_affected();
    if removed == 0 {
        return Ok(None);
    }
    sqlx::query("UPDATE app_orders SET status = 'refunded' WHERE id = $1")
        .bind(order)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "UPDATE install_licenses SET revoked_at = now()
         WHERE subject = $1 AND app_id = $2 AND revoked_at IS NULL",
    )
    .bind(buyer)
    .bind(&app_id)
    .execute(&mut *db)
    .await?;
    let client_id: Option<String> =
        sqlx::query_scalar("SELECT client_id FROM catalog_apps WHERE id = $1")
            .bind(&app_id)
            .fetch_optional(&mut *db)
            .await?;
    Ok(Some(TakenBack {
        code,
        app_id,
        buyer,
        client_id,
    }))
}

/// Sau khi thu lại app: thu hồi quyền `license` (app con nhận webhook), ghi nhật ký kiểm toán.
async fn app_taken_back(state: &AppState, app: &TakenBack, refund: Uuid) {
    state.catalog.clear();
    if let Some(client_id) = &app.client_id {
        if let Err(e) = crate::entitlements::revoke(state, client_id, app.buyer, "license").await {
            tracing::error!(error = %e, app_id = app.app_id, "không thu hồi được quyền sử dụng sau khi hoàn tiền");
        }
    }
    audit::record(
        &state.db,
        audit::Actor::System,
        "app_order.refunded",
        Some(&app.code),
        None,
        json!({"app": app.app_id, "refund": refund}),
    )
    .await;
}

/// Lệnh hoàn từ đơn hàng (hủy đơn, tranh chấp): tìm giao dịch đã thu của mốc rồi tạo lệnh hoàn.
pub async fn from_order_request(
    state: &AppState,
    request: Uuid,
    by: Requester,
) -> OrderResult<Option<Uuid>> {
    let row: Option<(i64, String, Option<Uuid>)> =
        sqlx::query_as("SELECT amount_vnd, reason, milestone_id FROM payment_requests WHERE id = $1 AND kind = 'refund'").bind(request).fetch_optional(&state.db).await?;
    let Some((amount, reason, Some(milestone))) = row else {
        return Ok(None);
    };
    let tx: Option<Uuid> = sqlx::query_scalar(
        "SELECT t.id FROM payment_transactions t JOIN payment_requests r ON r.id = t.request_id
         WHERE r.milestone_id = $1 AND r.kind = 'charge' AND t.status = 'succeeded' ORDER BY t.settled_at LIMIT 1",
    )
    .bind(milestone)
    .fetch_optional(&state.db)
    .await?;
    let Some(tx) = tx else {
        tracing::warn!(%request, "yêu cầu hoàn của đơn không có giao dịch đã thu");
        return Ok(None);
    };
    request_refund(state, tx, amount, &reason, by, Some(request))
        .await
        .map(Some)
}

// ---------- Việc theo thời gian ----------

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DueReport {
    pub checked: usize,
    pub refunds_checked: usize,
    /// Lệnh nạp quá hạn đã chuyển sang "Đã hủy".
    pub topups_expired: usize,
    /// Lệnh rút đã duyệt được gửi tiếp lệnh hoàn.
    pub withdrawals_resumed: usize,
    /// Khoản đã thu nhưng chưa ghi xong (chưa có app, chưa cộng V-Coin, mốc chưa bắt đầu) được làm nốt.
    pub repaired: usize,
}

/// Truy vấn chủ động giao dịch "Chờ thanh toán" đã quá 15 phút (spec "Liên kết hết hạn") và lệnh
/// hoàn đang xử lý. Chạy mỗi phút.
pub async fn process_due(state: &AppState, now: OffsetDateTime) -> OrderResult<DueReport> {
    let mut report = DueReport::default();
    if !gateways::any(state) {
        return Ok(report);
    }
    let due: Vec<String> = sqlx::query_scalar("SELECT gateway_ref FROM payment_transactions WHERE status = 'pending' AND provider <> 'manual' AND expires_at <= $1 ORDER BY expires_at LIMIT 200")
        .bind(now)
        .fetch_all(&state.db)
        .await?;
    for gateway_ref in due {
        if let Err(e) = confirm(state, &gateway_ref, "query", now).await {
            tracing::warn!(error = %e, gateway_ref, "không truy vấn được giao dịch");
        }
        report.checked += 1;
    }
    let refunds: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT r.id, r.gateway_ref, t.provider FROM refunds r JOIN payment_transactions t ON t.id = r.transaction_id
         WHERE r.status = 'processing' AND r.gateway_ref IS NOT NULL",
    )
    .fetch_all(&state.db)
    .await?;
    for (id, refund_ref, provider) in refunds {
        match gateways::query_refund(state, &provider, &refund_ref, now).await {
            Ok(status) => finish_refund(state, id, status, now).await?,
            Err(e) => tracing::warn!(error = %e, "không truy vấn được lệnh hoàn"),
        }
        report.refunds_checked += 1;
    }
    report.topups_expired = crate::wallet::expire_topups(&state.db, now).await?;
    report.withdrawals_resumed = crate::wallet::resume_approved_withdrawals(state, now).await?;
    // Cổng đã thu (giao dịch thành công) mà khoản phải thu vẫn "Chờ": lần ghi nhận trước lỗi giữa
    // chừng và cổng không gửi lại (MoMo nhận 204 dù xử lý lỗi). Làm nốt, các bước đều idempotent
    // (rà soát bảo mật thanh toán 12/12/2026).
    let unfinished: Vec<(Uuid, OffsetDateTime)> = sqlx::query_as(
        "SELECT r.id, min(t.settled_at) FROM payment_requests r JOIN payment_transactions t ON t.request_id = r.id
         WHERE r.status = 'pending' AND r.kind = 'charge' AND t.status = 'succeeded'
           AND t.settled_at <= $1 GROUP BY r.id LIMIT 50",
    )
    .bind(now - Duration::minutes(2))
    .fetch_all(&state.db)
    .await?;
    for (request, settled_at) in unfinished {
        match repair_settled(state, request, now).await {
            Ok(()) => report.repaired += 1,
            Err(e) => {
                tracing::error!(error = %e, %request, "không làm nốt được khoản đã thu");
                // Báo quản trị viên một lần (lượt quét đầu tiên), không lặp lại mỗi phút.
                if now - settled_at >= Duration::minutes(3) {
                    continue;
                }
                crate::review::admin_alert(
                    state,
                    "payment_unfinished",
                    &format!("Khoản đã thu {request} chưa ghi xong vào đơn"),
                    json!({"request": request, "error": e.to_string()}),
                )
                .await;
            }
        }
    }
    Ok(report)
}

// ---------- Đối soát ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Mismatch {
    pub gateway_ref: String,
    /// missing_webhook: cổng đã thu, V-Eco chưa ghi nhận; local_only: V-Eco ghi thành công, cổng
    /// không có; amount: số tiền khác nhau; query_failed: cổng không trả lời được truy vấn.
    pub kind: String,
    pub local_amount: i64,
    pub gateway_amount: i64,
}

fn day_bounds(day: time::Date) -> (OffsetDateTime, OffsetDateTime) {
    let vn = UtcOffset::from_hms(7, 0, 0).expect("GMT+7");
    let start = day.midnight().assume_offset(vn);
    (start, start + Duration::days(1))
}

/// Đối soát các giao dịch ZaloPay tạo trong một ngày (giờ Việt Nam) với kết quả truy vấn của cổng.
/// Chênh lệch được sửa nếu có thể (cổng đã thu → ghi nhận) và báo quản trị viên.
pub async fn reconcile(
    state: &AppState,
    day: time::Date,
    now: OffsetDateTime,
) -> OrderResult<Vec<Mismatch>> {
    need_gateways(state)?;
    let (from, to) = day_bounds(day);
    let rows: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT gateway_ref, amount_vnd, status FROM payment_transactions WHERE provider <> 'manual' AND created_at >= $1 AND created_at < $2 ORDER BY created_at",
    )
    .bind(from)
    .bind(to)
    .fetch_all(&state.db)
    .await?;
    let mut mismatches = Vec::new();
    for (gateway_ref, amount, status) in &rows {
        let t = by_ref(state, gateway_ref).await?;
        let result = match gateways::query(state, &t, now).await {
            Ok(r) => r,
            // Một giao dịch cổng không trả lời được không làm dừng cả ngày đối soát: ghi chênh
            // lệch rồi đi tiếp (fcoin-payments-hardening).
            Err(e) => {
                tracing::warn!(error = %e, gateway_ref, "đối soát: không truy vấn được giao dịch");
                mismatches.push(Mismatch {
                    gateway_ref: gateway_ref.clone(),
                    kind: "query_failed".into(),
                    local_amount: *amount,
                    gateway_amount: 0,
                });
                continue;
            }
        };
        let local_paid = status == "succeeded";
        match result {
            PayStatus::Paid {
                gateway_trans_id: zp_trans_id,
                amount: paid,
            } => {
                if paid != *amount {
                    mismatches.push(Mismatch {
                        gateway_ref: gateway_ref.clone(),
                        kind: "amount".into(),
                        local_amount: *amount,
                        gateway_amount: paid,
                    });
                } else if !local_paid {
                    settle(
                        state,
                        gateway_ref,
                        &zp_trans_id,
                        paid,
                        None,
                        "reconcile",
                        now,
                    )
                    .await?;
                    mismatches.push(Mismatch {
                        gateway_ref: gateway_ref.clone(),
                        kind: "missing_webhook".into(),
                        local_amount: *amount,
                        gateway_amount: paid,
                    });
                }
            }
            _ if local_paid => mismatches.push(Mismatch {
                gateway_ref: gateway_ref.clone(),
                kind: "local_only".into(),
                local_amount: *amount,
                gateway_amount: 0,
            }),
            _ => {}
        }
    }
    sqlx::query(
        "INSERT INTO reconciliation_runs (day, checked, mismatches, ran_at) VALUES ($1, $2, $3, $4)
         ON CONFLICT (day) DO UPDATE SET checked = $2, mismatches = $3, ran_at = $4",
    )
    .bind(day)
    .bind(rows.len() as i32)
    .bind(json!(mismatches))
    .bind(now)
    .execute(&state.db)
    .await?;
    if !mismatches.is_empty() {
        let lines: Vec<String> = mismatches
            .iter()
            .map(|m| {
                format!(
                    "{} {}: V-Eco {} / cổng {}",
                    m.gateway_ref,
                    m.kind,
                    vnd(m.local_amount),
                    vnd(m.gateway_amount)
                )
            })
            .collect();
        crate::review::admin_alert(
            state,
            "reconciliation",
            &format!("Đối soát ngày {day}: {} chênh lệch", mismatches.len()),
            json!({"day": day.to_string(), "checked": rows.len(), "mismatches": lines}),
        )
        .await;
    }
    Ok(mismatches)
}

/// Đối soát ngày hôm qua (giờ Việt Nam) nếu chưa chạy. Gọi từ worker mỗi giờ.
pub async fn reconcile_if_due(state: &AppState, now: OffsetDateTime) -> OrderResult<Option<usize>> {
    if !gateways::any(state) {
        return Ok(None);
    }
    let vn = now.to_offset(UtcOffset::from_hms(7, 0, 0).expect("GMT+7"));
    // Chạy sau 2 giờ sáng, khi cổng đã chốt số liệu ngày trước.
    if vn.hour() < 2 {
        return Ok(None);
    }
    let yesterday = vn.date().previous_day().expect("có ngày hôm trước");
    let done: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM reconciliation_runs WHERE day = $1)")
            .bind(yesterday)
            .fetch_one(&state.db)
            .await?;
    if done {
        return Ok(None);
    }
    Ok(Some(reconcile(state, yesterday, now).await?.len()))
}

// ---------- Thông tin xuất hóa đơn và hóa đơn ----------

#[derive(Debug, Clone, Serialize, Default)]
pub struct BillingProfile {
    pub kind: String,
    pub name: String,
    pub tax_code: Option<String>,
    pub address: String,
    pub email: String,
}

pub async fn billing_profile(
    state: &AppState,
    subject: Uuid,
) -> OrderResult<Option<BillingProfile>> {
    let row: Option<(String, String, Option<String>, String, String)> = sqlx::query_as(
        "SELECT kind, name, tax_code, address, email FROM billing_profiles WHERE subject = $1",
    )
    .bind(subject)
    .fetch_optional(&state.db)
    .await?;
    Ok(row.map(|r| BillingProfile {
        kind: r.0,
        name: r.1,
        tax_code: r.2,
        address: r.3,
        email: r.4,
    }))
}

/// Mã số thuế Việt Nam: 10 chữ số, hoặc 10 chữ số kèm `-` và 3 chữ số (đơn vị phụ thuộc).
pub fn valid_tax_code(s: &str) -> bool {
    let (main, branch) = s.split_once('-').map_or((s, None), |(a, b)| (a, Some(b)));
    main.len() == 10
        && main.bytes().all(|b| b.is_ascii_digit())
        && branch.is_none_or(|b| b.len() == 3 && b.bytes().all(|c| c.is_ascii_digit()))
}

pub async fn save_billing_profile(
    state: &AppState,
    subject: Uuid,
    p: &BillingProfile,
) -> OrderResult<()> {
    let bad = |vi: &str, en: &str| problem(StatusCode::BAD_REQUEST, "invalid_request", vi, en);
    let name = p.name.trim();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(bad(
            "Tên trên hóa đơn cần từ 1 đến 200 ký tự.",
            "The invoice name needs 1 to 200 characters.",
        ));
    }
    let tax_code = p
        .tax_code
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    match (p.kind.as_str(), tax_code) {
        ("company", Some(t)) if valid_tax_code(t) => {}
        ("company", _) => {
            return Err(bad(
                "Doanh nghiệp cần mã số thuế hợp lệ (10 chữ số, hoặc 10 chữ số-3 chữ số).",
                "A company needs a valid tax code (10 digits, or 10 digits-3 digits).",
            ))
        }
        ("individual", None) => {}
        ("individual", Some(t)) if valid_tax_code(t) => {}
        ("individual", Some(_)) => {
            return Err(bad(
                "Mã số thuế không hợp lệ.",
                "The tax code is not valid.",
            ))
        }
        _ => {
            return Err(bad(
                "Chọn cá nhân hoặc doanh nghiệp.",
                "Choose individual or company.",
            ))
        }
    }
    sqlx::query(
        "INSERT INTO billing_profiles (subject, kind, name, tax_code, address, email) VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (subject) DO UPDATE SET kind = $2, name = $3, tax_code = $4, address = $5, email = $6, updated_at = now()",
    )
    .bind(subject)
    .bind(&p.kind)
    .bind(name)
    .bind(tax_code)
    .bind(p.address.trim())
    .bind(p.email.trim())
    .execute(&state.db)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct Invoice {
    pub id: Uuid,
    pub number: String,
    pub transaction_id: Uuid,
    pub kind: String,
    pub buyer_name: String,
    pub buyer_tax_code: Option<String>,
    pub amount_vnd: i64,
    pub provider: String,
    pub issued_at: OffsetDateTime,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

struct InvoiceDoc<'a> {
    number: &'a str,
    kind: &'a str,
    adjusts: Option<&'a str>,
    buyer: &'a BillingProfile,
    line: &'a str,
    amount: i64,
    transaction: &'a str,
    issued: OffsetDateTime,
}

/// Hóa đơn dạng HTML. Bản nháp nội bộ: chưa phải hóa đơn điện tử hợp lệ cho tới khi tích hợp nhà
/// cung cấp được cấp phép (tasks.md 13.4).
fn render_invoice(d: &InvoiceDoc) -> String {
    let title = if d.kind == "adjustment" {
        "HÓA ĐƠN ĐIỀU CHỈNH (giảm)"
    } else {
        "HÓA ĐƠN"
    };
    let adjusts = d
        .adjusts
        .map(|n| format!("<p>Điều chỉnh cho hóa đơn số <b>{}</b></p>", esc(n)))
        .unwrap_or_default();
    let tax = d
        .buyer
        .tax_code
        .as_deref()
        .map(|t| format!("<tr><td>Mã số thuế</td><td>{}</td></tr>", esc(t)))
        .unwrap_or_default();
    format!(
        "<!doctype html><html lang=\"vi\"><head><meta charset=\"utf-8\"><title>{number}</title></head><body>\
         <p style=\"color:#b3261e\"><b>BẢN NHÁP</b>: chưa phải hóa đơn điện tử hợp lệ (đang chờ tích hợp nhà cung cấp hóa đơn điện tử).</p>\
         <h1>{title}</h1><p>Số: <b>{number}</b> · Ngày: {date}</p>{adjusts}\
         <h2>Người bán</h2><p>V-Eco</p>\
         <h2>Người mua</h2><table><tr><td>Tên</td><td>{name}</td></tr>{tax}<tr><td>Địa chỉ</td><td>{address}</td></tr><tr><td>Email</td><td>{email}</td></tr></table>\
         <h2>Nội dung</h2><table border=\"1\" cellpadding=\"6\"><tr><th>Diễn giải</th><th>Thành tiền</th></tr><tr><td>{line}</td><td>{amount}</td></tr>\
         <tr><td><b>Tổng cộng (đã gồm thuế)</b></td><td><b>{amount}</b></td></tr></table>\
         <p>Mã giao dịch: {transaction}</p></body></html>",
        number = esc(d.number),
        date = orders::date(d.issued),
        name = esc(&d.buyer.name),
        address = esc(&d.buyer.address),
        email = esc(&d.buyer.email),
        line = esc(d.line),
        amount = vnd(d.amount),
        transaction = esc(d.transaction),
    )
}

/// Phát hành hóa đơn cho giao dịch thành công (một lần) và gửi qua email. Lỗi không làm hỏng
/// việc ghi nhận thanh toán: quản trị viên được báo để phát hành lại.
pub async fn issue_invoice(state: &AppState, tx_id: Uuid) {
    if let Err(e) = try_issue_invoice(state, tx_id).await {
        tracing::error!(error = %e, %tx_id, "không phát hành được hóa đơn");
        crate::review::admin_alert(
            state,
            "invoice_failed",
            "Không phát hành được hóa đơn",
            json!({"transaction": tx_id}),
        )
        .await;
    }
}

async fn invoice_buyer(
    state: &AppState,
    customer: Uuid,
    email: &str,
) -> OrderResult<BillingProfile> {
    Ok(billing_profile(state, customer)
        .await?
        .unwrap_or(BillingProfile {
            kind: "individual".into(),
            name: email.to_owned(),
            tax_code: None,
            address: String::new(),
            email: email.to_owned(),
        }))
}

/// Kết quả phát hành ở nhà cung cấp hóa đơn điện tử.
struct Issued {
    provider: &'static str,
    provider_ref: Option<String>,
    meta: Value,
    attachment: Option<Attachment>,
}

impl Issued {
    fn draft() -> Self {
        Issued {
            provider: "draft",
            provider_ref: None,
            meta: json!({}),
            attachment: None,
        }
    }
}

fn misa_buyer(b: &BillingProfile) -> crate::misa::Buyer {
    crate::misa::Buyer {
        company: b.kind == "company",
        name: b.name.clone(),
        tax_code: b.tax_code.clone(),
        address: b.address.clone(),
        email: b.email.clone(),
    }
}

fn misa_err(e: crate::misa::MisaError) -> OrderError {
    tracing::warn!(error = %e, "lỗi khi gọi MISA meInvoice");
    problem(
        StatusCode::BAD_GATEWAY,
        "invoice_provider_error",
        "Nhà cung cấp hóa đơn điện tử đang gặp sự cố.",
        "The e-invoice provider is having trouble.",
    )
}

/// Phát hành hóa đơn điện tử thật qua MISA meInvoice; trả số hóa đơn, tài liệu tóm tắt và dữ liệu
/// cần giữ (ký hiệu, số, ngày để lập hóa đơn điều chỉnh; mã tra cứu để tải PDF).
#[allow(clippy::too_many_arguments)]
async fn publish_misa(
    m: &crate::misa::Misa,
    ref_id: &str,
    buyer: &BillingProfile,
    line: &str,
    amount: i64,
    original: Option<&crate::misa::Original>,
    note: &str,
) -> OrderResult<(String, String, Issued)> {
    let published = m
        .publish(
            ref_id,
            &misa_buyer(buyer),
            line,
            amount,
            OffsetDateTime::now_utc(),
            original,
            note,
        )
        .await
        .map_err(misa_err)?;
    let number = format!("{}-{}", published.series, published.number);
    let doc = format!(
        "<!doctype html><html lang=\"vi\"><meta charset=\"utf-8\"><title>{n}</title><body><h1>Hóa đơn điện tử {n}</h1><p>Mã tra cứu: <b>{r}</b></p><p>{line}: {amount}</p><p>Bản PDF có chữ ký số tải tại Lịch sử thanh toán của V-Eco.</p></body></html>",
        n = esc(&number),
        r = esc(&published.transaction_id),
        line = esc(line),
        amount = vnd(amount)
    );
    let attachment = match m.download_pdf(&published.transaction_id).await {
        Ok(pdf) => Some(Attachment {
            name: format!("{number}.pdf"),
            content_type: "application/pdf".into(),
            bytes: pdf,
        }),
        Err(e) => {
            tracing::warn!(error = %e, "chưa tải được PDF hóa đơn, gửi bản tóm tắt");
            None
        }
    };
    let meta =
        json!({"series": published.series, "number": published.number, "date": published.date});
    Ok((
        number,
        doc,
        Issued {
            provider: "misa",
            provider_ref: Some(published.transaction_id),
            meta,
            attachment,
        },
    ))
}

async fn try_issue_invoice(state: &AppState, tx_id: Uuid) -> OrderResult<()> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM invoices WHERE transaction_id = $1 AND kind = 'original')",
    )
    .bind(tx_id)
    .fetch_one(&state.db)
    .await?;
    if exists {
        return Ok(());
    }
    let t = transaction(state, tx_id).await?;
    let c = charge(state, t.request_id).await?;
    let buyer = invoice_buyer(state, c.customer, &c.email).await?;
    let line = match c.milestone {
        Some(p) => format!(
            "Dịch vụ xây app theo yêu cầu, đơn {}, mốc {p}: {}",
            c.order_code, c.milestone_title
        ),
        None => format!("Dịch vụ xây app theo yêu cầu, đơn {}", c.order_code),
    };
    let mail_subject = (
        format!("Hóa đơn thanh toán đơn {}", c.order_code),
        format!("Invoice for order {}", c.order_code),
    );
    if let Some(m) = &state.misa {
        let (number, doc, issued) =
            publish_misa(m, &tx_id.to_string(), &buyer, &line, t.amount_vnd, None, "").await?;
        return store_and_send(
            state,
            c.customer,
            tx_id,
            None,
            "original",
            None,
            &buyer,
            &number,
            t.amount_vnd,
            &doc,
            &mail_subject,
            issued,
        )
        .await;
    }
    let seq: i64 = sqlx::query_scalar("SELECT nextval('invoice_seq')")
        .fetch_one(&state.db)
        .await?;
    let number = format!("FECO-NHAP-{seq:07}");
    let now = OffsetDateTime::now_utc();
    let doc = render_invoice(&InvoiceDoc {
        number: &number,
        kind: "original",
        adjusts: None,
        buyer: &buyer,
        line: &line,
        amount: t.amount_vnd,
        transaction: &t.gateway_ref,
        issued: now,
    });
    store_and_send(
        state,
        c.customer,
        tx_id,
        None,
        "original",
        None,
        &buyer,
        &number,
        t.amount_vnd,
        &doc,
        &mail_subject,
        Issued::draft(),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn store_and_send(
    state: &AppState,
    subject: Uuid,
    transaction: Uuid,
    refund: Option<Uuid>,
    kind: &str,
    adjusts: Option<Uuid>,
    buyer: &BillingProfile,
    number: &str,
    amount: i64,
    doc: &str,
    mail_subject: &(String, String),
    issued: Issued,
) -> OrderResult<()> {
    let inserted = sqlx::query(
        "INSERT INTO invoices (id, number, subject, transaction_id, refund_id, kind, adjusts, buyer_kind, buyer_name, buyer_tax_code, buyer_address, amount_vnd, provider, document, provider_ref, provider_meta)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $14, $13, $15, $16) ON CONFLICT DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(number)
    .bind(subject)
    .bind(transaction)
    .bind(refund)
    .bind(kind)
    .bind(adjusts)
    .bind(&buyer.kind)
    .bind(&buyer.name)
    .bind(&buyer.tax_code)
    .bind(&buyer.address)
    .bind(amount)
    .bind(doc)
    .bind(issued.provider)
    .bind(&issued.provider_ref)
    .bind(&issued.meta)
    .execute(&state.db)
    .await?
    .rows_affected();
    if inserted == 0 {
        // Đã có hóa đơn cho giao dịch (hoặc lệnh hoàn) này: phát hành lại là thừa. Nếu chưa có
        // thì số hóa đơn bị trùng: phải báo, không được lặng lẽ bỏ qua.
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM invoices WHERE transaction_id = $1 AND kind = $2
               AND refund_id IS NOT DISTINCT FROM $3)",
        )
        .bind(transaction)
        .bind(kind)
        .bind(refund)
        .fetch_one(&state.db)
        .await?;
        if exists {
            return Ok(());
        }
        return Err(problem(
            StatusCode::CONFLICT,
            "invoice_number_conflict",
            format!("Số hóa đơn {number} đã tồn tại."),
            format!("Invoice number {number} already exists."),
        ));
    }
    let attachment = issued.attachment.unwrap_or_else(|| Attachment {
        name: format!("{number}.html"),
        content_type: "text/html; charset=utf-8".into(),
        bytes: doc.as_bytes().to_vec(),
    });
    let english = !crate::notifications::language_of(state, subject)
        .await
        .is_vi();
    let body = if english {
        format!(
            "Invoice no. {number} ({}) issued to {}{}, amount {}.{}\nDownload it again any time from Payment history: {}payments\n",
            if kind == "adjustment" { "adjustment (decrease)" } else { "payment" },
            buyer.name,
            buyer.tax_code.as_deref().map(|t| format!(", tax code {t}")).unwrap_or_default(),
            vnd(amount),
            issued.provider_ref.as_deref().map(|r| format!("\nE-invoice lookup code: {r}")).unwrap_or_default(),
            state.public_url
        )
    } else {
        format!(
            "Hóa đơn số {number} ({}) mang tên {}{}, số tiền {}.{}\nTải lại bất kỳ lúc nào ở Lịch sử thanh toán: {}payments\n",
            if kind == "adjustment" { "điều chỉnh giảm" } else { "thanh toán" },
            buyer.name,
            buyer.tax_code.as_deref().map(|t| format!(", mã số thuế {t}")).unwrap_or_default(),
            vnd(amount),
            issued.provider_ref.as_deref().map(|r| format!("\nMã tra cứu hóa đơn điện tử: {r}")).unwrap_or_default(),
            state.public_url
        )
    };
    let mail_subject = if english {
        &mail_subject.1
    } else {
        &mail_subject.0
    };
    if let Err(e) = state
        .mailer
        .send_with_attachment(&buyer.email, mail_subject, &body, &attachment)
        .await
    {
        tracing::warn!(error = %e, "không gửi được email hóa đơn");
    }
    Ok(())
}

/// Hóa đơn điều chỉnh giảm khi hoàn tiền.
async fn adjustment_invoice(state: &AppState, refund_id: Uuid) {
    let result: OrderResult<()> = async {
        let r = refund(state, refund_id).await?;
        let original: Option<(Uuid, String, String, Value)> = sqlx::query_as(
            "SELECT id, number, provider, provider_meta FROM invoices WHERE transaction_id = $1 AND kind = 'original'",
        )
        .bind(r.transaction_id)
        .fetch_optional(&state.db)
        .await?;
        let t = transaction(state, r.transaction_id).await?;
        // Không có hóa đơn gốc thì không có gì để điều chỉnh. Lệnh nạp V-Coin chưa xuất hóa đơn
        // (QUESTIONS.md 85); đơn xây app thiếu hóa đơn gốc là bất thường nên báo quản trị viên.
        let Some(original) = original else {
            let topup: bool = sqlx::query_scalar(
                "SELECT topup_id IS NOT NULL OR app_order_id IS NOT NULL FROM payment_requests WHERE id = $1",
            )
            .bind(t.request_id)
            .fetch_one(&state.db)
            .await?;
            if !topup {
                crate::review::admin_alert(
                    state,
                    "invoice_failed",
                    "Hoàn tiền cho giao dịch chưa có hóa đơn gốc: chưa lập hóa đơn điều chỉnh",
                    json!({"refund": refund_id, "transaction": t.gateway_ref}),
                )
                .await;
            }
            return Ok(());
        };
        let original = Some(original);
        let c = charge(state, t.request_id).await?;
        let buyer = invoice_buyer(state, c.customer, &c.email).await?;
        let line = format!(
            "Điều chỉnh giảm do hoàn tiền đơn {}: {}",
            c.order_code, r.reason
        );
        let mail_subject = (
            format!("Hóa đơn điều chỉnh đơn {}", c.order_code),
            format!("Adjustment invoice for order {}", c.order_code),
        );
        // Hóa đơn gốc đã phát hành qua MISA: điều chỉnh cũng qua MISA, tham chiếu hóa đơn gốc.
        if let (Some(m), Some((orig_id, _, provider, meta))) = (&state.misa, &original) {
            if provider == "misa" {
                let org = crate::misa::Original {
                    series: meta["series"].as_str().unwrap_or_default().to_owned(),
                    number: meta["number"].as_str().unwrap_or_default().to_owned(),
                    date: meta["date"].as_str().unwrap_or_default().to_owned(),
                };
                let (number, doc, issued) = publish_misa(
                    m,
                    &refund_id.to_string(),
                    &buyer,
                    &line,
                    r.amount_vnd,
                    Some(&org),
                    &format!("Điều chỉnh giảm do hoàn tiền: {}", r.reason),
                )
                .await?;
                return store_and_send(
                    state, c.customer, t.id, Some(refund_id), "adjustment", Some(*orig_id), &buyer,
                    &number, -r.amount_vnd, &doc, &mail_subject, issued,
                )
                .await;
            }
        }
        let seq: i64 = sqlx::query_scalar("SELECT nextval('invoice_seq')")
            .fetch_one(&state.db)
            .await?;
        let number = format!("FECO-NHAP-{seq:07}");
        let doc = render_invoice(&InvoiceDoc {
            number: &number,
            kind: "adjustment",
            adjusts: original.as_ref().map(|o| o.1.as_str()),
            buyer: &buyer,
            line: &line,
            amount: -r.amount_vnd,
            transaction: &t.gateway_ref,
            issued: OffsetDateTime::now_utc(),
        });
        store_and_send(
            state,
            c.customer,
            t.id,
            Some(refund_id),
            "adjustment",
            original.map(|o| o.0),
            &buyer,
            &number,
            -r.amount_vnd,
            &doc,
            &mail_subject,
            Issued::draft(),
        )
        .await
    }
    .await;
    if let Err(e) = result {
        tracing::error!(error = %e, "không lập được hóa đơn điều chỉnh");
        crate::review::admin_alert(
            state,
            "invoice_failed",
            "Không lập được hóa đơn điều chỉnh",
            json!({"refund": refund_id}),
        )
        .await;
    }
}

// ---------- Lịch sử thanh toán ----------

#[derive(Debug, Clone, Serialize)]
pub struct HistoryItem {
    pub transaction: Transaction,
    /// Mã đơn, hoặc mã lệnh nạp V-Coin.
    pub code: String,
    /// Trang của khoản thu: `/orders/{id}` cho đơn, `/wallet` cho lệnh nạp.
    pub link: String,
    /// Nội dung của đơn ("Mốc N" hoặc lý do); trống với lệnh nạp.
    pub what: String,
    /// Số V-Coin của lệnh nạp.
    pub topup_coins: Option<i64>,
    pub refunds: Vec<Refund>,
    pub invoices: Vec<Invoice>,
}

type InvoiceRow = (
    Uuid,
    String,
    Uuid,
    String,
    String,
    Option<String>,
    i64,
    String,
    OffsetDateTime,
);

pub async fn invoices_of(state: &AppState, subject: Uuid) -> OrderResult<Vec<Invoice>> {
    let rows: Vec<InvoiceRow> = sqlx::query_as(
        "SELECT id, number, transaction_id, kind, buyer_name, buyer_tax_code, amount_vnd, provider, issued_at FROM invoices WHERE subject = $1 ORDER BY issued_at",
    )
    .bind(subject)
    .fetch_all(&state.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Invoice {
            id: r.0,
            number: r.1,
            transaction_id: r.2,
            kind: r.3,
            buyer_name: r.4,
            buyer_tax_code: r.5,
            amount_vnd: r.6,
            provider: r.7,
            issued_at: r.8,
        })
        .collect())
}

/// Mọi giao dịch, hoàn tiền và hóa đơn của một khách hàng, mới nhất trước: đơn xây app và lệnh
/// nạp V-Coin (kèm lệnh hoàn của các lệnh rút về giao dịch nạp).
pub async fn history(state: &AppState, subject: Uuid) -> OrderResult<Vec<HistoryItem>> {
    type Row = (
        Uuid,
        Option<Uuid>,
        Option<String>,
        Option<i32>,
        String,
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT t.id, o.id, o.code, m.position, r.reason, w.code, w.coins, a.code, a.app_id FROM payment_transactions t
         JOIN payment_requests r ON r.id = t.request_id
         LEFT JOIN orders o ON o.id = r.order_id LEFT JOIN order_milestones m ON m.id = r.milestone_id
         LEFT JOIN wallet_topups w ON w.id = r.topup_id LEFT JOIN app_orders a ON a.id = r.app_order_id
         WHERE o.customer = $1 OR w.subject = $1 OR a.buyer = $1 ORDER BY t.created_at DESC",
    )
    .bind(subject)
    .fetch_all(&state.db)
    .await?;
    let invoices = invoices_of(state, subject).await?;
    let mut out = Vec::new();
    for (tx, order_id, order_code, position, reason, topup_code, topup_coins, app_code, app_id) in
        rows
    {
        let refunds: Vec<RefundRow> = sqlx::query_as(&format!(
            "SELECT {REFUND_COLUMNS} FROM refunds WHERE transaction_id = $1 ORDER BY created_at"
        ))
        .bind(tx)
        .fetch_all(&state.db)
        .await?;
        let (code, link, what) = match (order_id, order_code) {
            (Some(id), Some(code)) => (
                code,
                format!("/orders/{id}"),
                position.map(|p| format!("Mốc {p}")).unwrap_or(reason),
            ),
            _ if app_code.is_some() => (
                app_code.unwrap_or_default(),
                format!("/store/{}", app_id.unwrap_or_default()),
                reason,
            ),
            _ => (
                topup_code.unwrap_or_default(),
                "/wallet".to_owned(),
                String::new(),
            ),
        };
        out.push(HistoryItem {
            transaction: transaction(state, tx).await?,
            code,
            link,
            what,
            topup_coins,
            refunds: refunds.into_iter().map(refund_from).collect(),
            invoices: invoices
                .iter()
                .filter(|i| i.transaction_id == tx)
                .cloned()
                .collect(),
        });
    }
    Ok(out)
}

/// Tài liệu hóa đơn (HTML) của chính khách hàng.
pub async fn invoice_document(
    state: &AppState,
    subject: Uuid,
    id: Uuid,
) -> OrderResult<Attachment> {
    let row: Option<(String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT number, document, provider, provider_ref FROM invoices WHERE id = $1 AND subject = $2",
    )
    .bind(id)
    .bind(subject)
    .fetch_optional(&state.db)
    .await?;
    let (number, document, provider, provider_ref) = row.ok_or_else(|| {
        problem(
            StatusCode::NOT_FOUND,
            "not_found",
            "Không có hóa đơn này.",
            "No such invoice.",
        )
    })?;
    if let (Some(m), "misa", Some(r)) = (&state.misa, provider.as_str(), provider_ref) {
        let pdf = m.download_pdf(&r).await.map_err(misa_err)?;
        return Ok(Attachment {
            name: format!("{number}.pdf"),
            content_type: "application/pdf".into(),
            bytes: pdf,
        });
    }
    Ok(Attachment {
        name: format!("{number}.html"),
        content_type: "text/html; charset=utf-8".into(),
        bytes: document.into_bytes(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rà soát trước production: lệnh nạp chỉ thanh toán trong 30 phút và khi tỷ giá chưa đổi.
    #[test]
    fn topups_expire() {
        let t0 = OffsetDateTime::UNIX_EPOCH;
        let min = time::Duration::minutes;
        assert!(!topup_expired(t0, 1000, 1000, t0 + min(29)));
        assert!(topup_expired(t0, 1000, 1000, t0 + min(31)));
        assert!(topup_expired(t0, 1000, 1200, t0 + min(1)));
    }

    #[test]
    fn transaction_states() {
        use TxStatus::*;
        let all = [Pending, Succeeded, Failed, Expired];
        let allowed = [
            (Pending, Succeeded),
            (Pending, Failed),
            (Pending, Expired),
            (Failed, Succeeded),
            (Expired, Succeeded),
        ];
        for a in all {
            for b in all {
                assert_eq!(a.can_move(b), allowed.contains(&(a, b)), "{a:?} -> {b:?}");
            }
        }
        // Đã thành công thì webhook lặp lại không làm gì (Succeeded -> Succeeded không hợp lệ).
        assert!(!Succeeded.can_move(Succeeded));
    }

    #[test]
    fn tax_codes() {
        assert!(valid_tax_code("0101234567"));
        assert!(valid_tax_code("0101234567-001"));
        assert!(!valid_tax_code("010123456"));
        assert!(!valid_tax_code("0101234567-01"));
        assert!(!valid_tax_code("01012345AB"));
    }

    #[test]
    fn card_like_fields_are_dropped_before_storing() {
        let v = json!({"app_trans_id": "x", "card_number": "4111111111111111", "cvv": "987", "nested": {"pan": "1"}, "card_last4": "1111"});
        let s = scrub(&v);
        assert_eq!(
            s,
            json!({"app_trans_id": "x", "nested": {}, "card_last4": "1111"})
        );
    }

    #[test]
    fn refunds_from_ten_million_need_two_approvals() {
        let r = |amount, kind: &str| Refund {
            id: Uuid::nil(),
            transaction_id: Uuid::nil(),
            amount_vnd: amount,
            reason: String::new(),
            kind: kind.into(),
            status: "pending_approval".into(),
            requested_by: String::new(),
            approvals: Vec::new(),
            failure: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            two_approvals: false,
        };
        assert_eq!(r(9_999_999, "manual").approvals_needed(), 1);
        assert_eq!(r(10_000_000, "manual").approvals_needed(), 2);
        assert_eq!(r(15_000_000, "order").approvals_needed(), 2);
        assert_eq!(
            r(15_000_000, "double_charge").approvals_needed(),
            0,
            "thu hai lần: tự hoàn"
        );
        let split = Refund {
            two_approvals: true,
            ..r(2_500_000, "manual")
        };
        assert_eq!(
            split.approvals_needed(),
            2,
            "lệnh nhỏ của một chuỗi tách nhỏ"
        );
    }

    #[test]
    fn split_refunds_still_need_two_approvals() {
        assert!(!needs_two_approvals(9_999_999, 0));
        assert!(needs_two_approvals(10_000_000, 0));
        // Mốc 30 triệu hoàn thành bốn lệnh dưới 10 triệu: từ lệnh thứ hai cần hai người.
        assert!(needs_two_approvals(9_999_999, 9_999_999));
        assert!(needs_two_approvals(1, 9_999_999));
        assert!(!needs_two_approvals(1_000_000, 2_000_000));
        assert!(needs_two_approvals(i64::MAX, 1), "không tràn số");
    }

    #[test]
    fn invoice_shows_company_and_tax_code() {
        let buyer = BillingProfile {
            kind: "company".into(),
            name: "Công ty TNHH Kho <Vui>".into(),
            tax_code: Some("0101234567".into()),
            address: "Hà Nội".into(),
            email: "a@b.vn".into(),
        };
        let doc = render_invoice(&InvoiceDoc {
            number: "FECO-NHAP-0000001",
            kind: "original",
            adjusts: None,
            buyer: &buyer,
            line: "Mốc 1",
            amount: 9_000_000,
            transaction: "261111_x",
            issued: OffsetDateTime::UNIX_EPOCH,
        });
        assert!(
            doc.contains("Công ty TNHH Kho &lt;Vui&gt;")
                && doc.contains("0101234567")
                && doc.contains("9.000.000 ₫")
        );
        assert!(doc.contains("BẢN NHÁP"));
    }
}
