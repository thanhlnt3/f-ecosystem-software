-- Thay đổi vnd-prices-and-device-licenses: giá app bằng ₫ (D1), đơn mua app trả bằng ₫ qua cổng
-- thanh toán (D2), giấy phép cài theo máy (D4).

-- ---------- D1. Giá bằng ₫ ----------
ALTER TABLE developer_apps ADD COLUMN price_vnd BIGINT NOT NULL DEFAULT 0
    CHECK (price_vnd BETWEEN 0 AND 100000000);
UPDATE developer_apps SET price_vnd = price_coin * 1000 WHERE price_coin > 0;

-- ---------- D2. Đơn mua app ----------
CREATE SEQUENCE app_order_seq START 1;

CREATE TABLE app_orders (
    id         UUID        PRIMARY KEY,
    code       TEXT        NOT NULL UNIQUE,
    app_id     TEXT        NOT NULL,
    buyer      UUID        NOT NULL,
    email      TEXT        NOT NULL,
    price_vnd  BIGINT      NOT NULL CHECK (price_vnd > 0),
    seller     UUID,
    status     TEXT        NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'paid', 'cancelled')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    paid_at    TIMESTAMPTZ
);
CREATE INDEX app_orders_buyer ON app_orders (buyer, created_at DESC);

ALTER TABLE payment_requests ADD COLUMN app_order_id UUID REFERENCES app_orders (id) ON DELETE CASCADE;
ALTER TABLE payment_requests DROP CONSTRAINT payment_requests_owner;
ALTER TABLE payment_requests ADD CONSTRAINT payment_requests_owner
    CHECK (num_nonnulls(order_id, topup_id, app_order_id) = 1);
CREATE UNIQUE INDEX payment_requests_app_order ON payment_requests (app_order_id) WHERE app_order_id IS NOT NULL;

-- Bản ghi đã mua: mua bằng F-Coin (txn_id, price_coin) hoặc bằng ₫ (app_order_id, price_vnd).
ALTER TABLE app_purchases ALTER COLUMN txn_id DROP NOT NULL;
ALTER TABLE app_purchases DROP CONSTRAINT app_purchases_price_coin_check;
ALTER TABLE app_purchases ADD COLUMN price_vnd BIGINT NOT NULL DEFAULT 0 CHECK (price_vnd >= 0);
ALTER TABLE app_purchases ADD COLUMN app_order_id UUID REFERENCES app_orders (id);
ALTER TABLE app_purchases ADD CONSTRAINT app_purchases_paid CHECK (
    (txn_id IS NOT NULL AND price_coin > 0) OR (app_order_id IS NOT NULL AND price_vnd > 0)
);

-- ---------- D4. Giấy phép cài theo máy ----------
CREATE TABLE install_licenses (
    id          UUID        PRIMARY KEY,
    subject     UUID        NOT NULL,
    app_id      TEXT        NOT NULL,
    -- Băm SHA-256 (32 ký tự hex) của mã máy do hệ điều hành cấp; không lưu mã gốc.
    device      TEXT        NOT NULL CHECK (device ~ '^[0-9a-f]{32}$'),
    device_name TEXT        NOT NULL DEFAULT '',
    issued_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen   TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoked_at  TIMESTAMPTZ,
    UNIQUE (subject, app_id, device)
);
CREATE INDEX install_licenses_device ON install_licenses (subject, device);
