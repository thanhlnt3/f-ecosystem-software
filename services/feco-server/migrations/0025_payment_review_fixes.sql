-- Rà soát bảo mật thanh toán (12/12/2026).

-- Hoàn đủ tiền một đơn mua app thì thu lại app: đơn chuyển "Đã hoàn tiền".
ALTER TABLE app_orders DROP CONSTRAINT app_orders_status_check;
ALTER TABLE app_orders ADD CONSTRAINT app_orders_status_check
    CHECK (status IN ('pending', 'paid', 'cancelled', 'refunded'));

-- Lệnh hoàn cần hai người duyệt khi tổng hoàn của cùng giao dịch đạt ngưỡng (không tách nhỏ lệnh
-- hoàn để né người duyệt thứ hai).
ALTER TABLE refunds ADD COLUMN two_approvals BOOLEAN NOT NULL DEFAULT false;
