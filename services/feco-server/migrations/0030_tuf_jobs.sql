-- Thay đổi blob-storage-for-distribution, design B3: hàng đợi ký kho phân phối. Mọi lần ghi kho
-- TUF (phát hành, thu hồi, gỡ app, đặt logo, ký lại định kỳ) là một dòng ở đây; một bộ xử lý duy
-- nhất (giữ khóa tư vấn PostgreSQL) ký lần lượt theo `id`.

CREATE TABLE tuf_jobs (
    id              BIGSERIAL   PRIMARY KEY,
    kind            TEXT        NOT NULL CHECK (kind IN
                        ('publish', 'revoke', 'remove_app', 'set_icon', 'maintain')),
    -- Các thay đổi kho (`feco_tuf::Change`) và việc cần làm trong CSDL khi xong.
    payload         JSONB       NOT NULL DEFAULT '{}'::jsonb,
    -- Người hoặc hệ thống yêu cầu (nhật ký kiểm toán), ví dụ `developer:<uuid>`, `system:maintain`.
    requested_by    TEXT        NOT NULL,
    status          TEXT        NOT NULL DEFAULT 'queued' CHECK (status IN
                        ('queued', 'running', 'done', 'failed', 'cancelled')),
    attempts        INT         NOT NULL DEFAULT 0,
    next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_error      TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at     TIMESTAMPTZ
);

CREATE INDEX tuf_jobs_due ON tuf_jobs (next_attempt_at, id) WHERE status = 'queued';

-- Phiên bản đang chờ ký (B3.1): "Đang phát hành" trên cổng nhà phát triển.
ALTER TABLE app_versions DROP CONSTRAINT app_versions_status_check;
ALTER TABLE app_versions ADD CONSTRAINT app_versions_status_check CHECK (status IN
    ('draft', 'pending_review', 'approved', 'rejected', 'releasing', 'released', 'paused',
     'revoked'));
-- Lỗi của lần phát hành gần nhất (yêu cầu bị hủy hay không hợp lệ).
ALTER TABLE app_versions ADD COLUMN release_error TEXT;
