//! Mua app trả bằng ₫ qua cổng thanh toán (thay đổi vnd-prices-and-device-licenses, design D2).
//!
//! Mỗi lần mua là một đơn mua app (`app_orders`, mã `MUA-000001`) và một khoản phải thu
//! (`payment_requests.app_order_id`). Thanh toán, xác minh, đối soát, hoàn tiền đi qua cùng luồng
//! với đơn xây app (`payments`). Khi cổng xác nhận đã thu, [`settled`] ghi bản ghi đã mua và
//! quyền `license` trong cùng một giao dịch.

use axum::http::StatusCode;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    audit::{self, Actor},
    notifications::{self, Category, Note},
    orders::{problem, vnd, OrderResult},
    AppState,
};

/// Đơn mua app vừa tạo (hoặc đơn đang chờ được dùng lại).
#[derive(Debug, Clone)]
pub struct Started {
    pub code: String,
    pub request: Uuid,
}

/// Kết quả ghi nhận một đơn mua app đã được thanh toán.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Lần đầu: người mua có app.
    Granted,
    /// Đã ghi trước đó (callback lặp lại).
    Duplicate,
    /// Người mua đã có app nhờ đơn khác: khoản này cần hoàn.
    AlreadyOwned,
}

/// Tạo đơn mua app có giá cho `buyer`. Đơn đang chờ cùng giá được dùng lại.
pub async fn create(
    state: &AppState,
    buyer: Uuid,
    email: &str,
    app_id: &str,
) -> OrderResult<Started> {
    if !crate::gateways::any(state) {
        return Err(problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "payments_unavailable",
            "Chưa cấu hình cổng thanh toán.",
            "No payment gateway is configured.",
        ));
    }
    let row: Option<(String, i64, Option<Uuid>)> = sqlx::query_as(
        "SELECT name, price_vnd, owner_subject FROM catalog_apps
         WHERE id = $1 AND status = 'listed' AND (private_to IS NULL OR private_to = $2)",
    )
    .bind(app_id)
    .bind(buyer)
    .fetch_optional(&state.db)
    .await?;
    let Some((name, price, owner)) = row else {
        return Err(problem(
            StatusCode::NOT_FOUND,
            "not_found",
            "Không có app này trong danh mục.",
            "No app with this id is listed.",
        ));
    };
    if price <= 0 {
        return Err(problem(
            StatusCode::BAD_REQUEST,
            "free_app",
            "App này miễn phí, không cần mua.",
            "This app is free; there's nothing to buy.",
        ));
    }
    if owner == Some(buyer) {
        return Err(problem(
            StatusCode::BAD_REQUEST,
            "own_app",
            "Đây là app của bạn.",
            "This is your own app.",
        ));
    }
    if owns(state, buyer, app_id).await? {
        return Err(problem(
            StatusCode::CONFLICT,
            "already_owned",
            "Bạn đã mua app này.",
            "You already own this app.",
        ));
    }
    let mut tx = state.db.begin().await?;
    // Khóa theo người mua và app: hai lần bấm Mua cùng lúc không tạo hai đơn.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("app-order:{buyer}:{app_id}"))
        .execute(&mut *tx)
        .await?;
    let pending: Option<(String, Uuid)> = sqlx::query_as(
        "SELECT a.code, r.id FROM app_orders a JOIN payment_requests r ON r.app_order_id = a.id
         WHERE a.buyer = $1 AND a.app_id = $2 AND a.status = 'pending' AND a.price_vnd = $3
           AND r.status = 'pending'
         ORDER BY a.created_at DESC LIMIT 1",
    )
    .bind(buyer)
    .bind(app_id)
    .bind(price)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((code, request)) = pending {
        tx.commit().await?;
        return Ok(Started { code, request });
    }
    // Đơn chờ theo giá cũ không còn dùng được.
    sqlx::query(
        "UPDATE payment_requests SET status = 'cancelled' WHERE status = 'pending' AND app_order_id IN
            (SELECT id FROM app_orders WHERE buyer = $1 AND app_id = $2 AND status = 'pending')",
    )
    .bind(buyer)
    .bind(app_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE app_orders SET status = 'cancelled' WHERE buyer = $1 AND app_id = $2 AND status = 'pending'",
    )
    .bind(buyer)
    .bind(app_id)
    .execute(&mut *tx)
    .await?;
    let n: i64 = sqlx::query_scalar("SELECT nextval('app_order_seq')")
        .fetch_one(&mut *tx)
        .await?;
    let code = format!("MUA-{n:06}");
    let order = Uuid::new_v4();
    let request = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO app_orders (id, code, app_id, buyer, email, price_vnd, seller) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(order)
    .bind(&code)
    .bind(app_id)
    .bind(buyer)
    .bind(email.trim().to_ascii_lowercase())
    .bind(price)
    .bind(owner)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO payment_requests (id, app_order_id, kind, amount_vnd, reason) VALUES ($1, $2, 'charge', $3, $4)",
    )
    .bind(request)
    .bind(order)
    .bind(price)
    .bind(format!("Mua app {name}"))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    audit::record(
        &state.db,
        Actor::User(buyer),
        "app_order.create",
        Some(&code),
        None,
        json!({"app": app_id, "price_vnd": price}),
    )
    .await;
    Ok(Started { code, request })
}

/// Người dùng đã có app có giá này chưa (mua bằng ₫ hay bằng V-Coin).
pub async fn owns(state: &AppState, buyer: Uuid, app_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM app_purchases WHERE app_id = $1 AND buyer = $2)",
    )
    .bind(app_id)
    .bind(buyer)
    .fetch_one(&state.db)
    .await
}

/// id, mã, app, người mua, email, giá ₫, người bán, trạng thái.
type OrderRow = (
    Uuid,
    String,
    String,
    Uuid,
    String,
    i64,
    Option<Uuid>,
    String,
);

/// Cổng đã xác nhận thu đủ tiền của khoản `request` (thuộc một đơn mua app). Idempotent.
pub async fn settled(state: &AppState, request: Uuid, now: OffsetDateTime) -> OrderResult<Outcome> {
    let mut tx = state.db.begin().await?;
    let row: Option<OrderRow> = sqlx::query_as(
        "SELECT a.id, a.code, a.app_id, a.buyer, a.email, a.price_vnd, a.seller, a.status
             FROM payment_requests r JOIN app_orders a ON a.id = r.app_order_id
             WHERE r.id = $1 FOR UPDATE OF a",
    )
    .bind(request)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((order, code, app_id, buyer, email, price, seller, status)) = row else {
        return Err(problem(
            StatusCode::NOT_FOUND,
            "not_found",
            "Không có đơn mua app này.",
            "No such app order.",
        ));
    };
    if status == "paid" {
        tx.commit().await?;
        return Ok(Outcome::Duplicate);
    }
    let inserted = sqlx::query(
        "INSERT INTO app_purchases (id, app_id, buyer, price_coin, price_vnd, seller, app_order_id)
         VALUES ($1, $2, $3, 0, $4, $5, $6) ON CONFLICT (app_id, buyer) DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(&app_id)
    .bind(buyer)
    .bind(price)
    .bind(seller)
    .bind(order)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    sqlx::query("UPDATE app_orders SET status = 'paid', paid_at = $2 WHERE id = $1")
        .bind(order)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE payment_requests SET status = 'succeeded', settled_at = $2 WHERE id = $1 AND status = 'pending'")
        .bind(request)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    if inserted == 0 {
        tx.commit().await?;
        return Ok(Outcome::AlreadyOwned);
    }
    let client_id: Option<String> =
        sqlx::query_scalar("SELECT client_id FROM catalog_apps WHERE id = $1")
            .bind(&app_id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some(client_id) = &client_id {
        crate::entitlements::grant_in(
            &mut *tx,
            client_id,
            buyer,
            "license",
            &format!("vnd:{code}"),
            None,
        )
        .await?;
    }
    let name: String = sqlx::query_scalar("SELECT name FROM catalog_apps WHERE id = $1")
        .bind(&app_id)
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or_else(|| app_id.clone());
    tx.commit().await?;
    state.catalog.clear();
    if let Some(client_id) = &client_id {
        if let Err(e) =
            crate::entitlements::notify_granted(state, client_id, buyer, "license").await
        {
            tracing::error!(error = %e, app_id, "không gửi được webhook quyền sử dụng sau khi mua");
        }
    }
    audit::record(
        &state.db,
        Actor::User(buyer),
        "app_order.paid",
        Some(&code),
        None,
        json!({"app": app_id, "price_vnd": price}),
    )
    .await;
    let link = format!("/store/{app_id}");
    let note = Note::vi(
        format!("Đã mua {name}"),
        format!(
            "V-Eco đã nhận {} cho đơn {code}. Mở VietLauncher để cài {name}.",
            vnd(price)
        ),
        &link,
    )
    .en(
        format!("You bought {name}"),
        format!(
            "V-Eco received {} for order {code}. Open VietLauncher to install {name}.",
            vnd(price)
        ),
    );
    notifications::notify(state, buyer, Some(&email), Category::Payment, &note).await;
    Ok(Outcome::Granted)
}
