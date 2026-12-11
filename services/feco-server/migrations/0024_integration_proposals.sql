-- Thay đổi integration-proposals: đề xuất tích hợp app (design I1) và vai trò duyệt tích hợp (I6).

ALTER TABLE admin_members DROP CONSTRAINT admin_members_roles_check;
ALTER TABLE admin_members ADD CONSTRAINT admin_members_roles_check CHECK (roles <@ ARRAY[
    'reviewer', 'support', 'project_manager', 'finance', 'sysadmin', 'integration_reviewer'
]::TEXT[]);

CREATE TABLE integration_proposals (
    id              UUID        PRIMARY KEY,
    account_id      UUID        NOT NULL REFERENCES developer_accounts (id),
    submitted_by    UUID        NOT NULL,
    submitter_email TEXT        NOT NULL,
    app_id          TEXT        NOT NULL CHECK (app_id ~ '^[a-z0-9][a-z0-9._-]{0,62}$'),
    name            TEXT        NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    summary         TEXT        NOT NULL CHECK (length(summary) BETWEEN 1 AND 200),
    description     TEXT        NOT NULL CHECK (length(description) <= 5000),
    website         TEXT,
    -- Biểu thức SPDX hoặc `Proprietary`.
    license         TEXT        NOT NULL,
    server_side     BOOLEAN     NOT NULL,
    redirect_uris   TEXT[]      NOT NULL,
    -- Nguồn mã (design I2).
    origin          TEXT        NOT NULL CHECK (origin IN ('github', 'gitlab', 'upload')),
    repository      TEXT,
    commit          TEXT        CHECK (commit ~ '^[0-9a-f]{40}$'),
    storage_path    TEXT,
    size_bytes      BIGINT,
    sha256          TEXT,
    -- Quét (design I3).
    scan_status     TEXT        NOT NULL DEFAULT 'pending'
        CHECK (scan_status IN ('pending', 'running', 'scanned', 'failed')),
    -- Lý do quét thất bại, `{"vi": ..., "en": ...}`.
    scan_error      JSONB,
    scan_attempts   INT         NOT NULL DEFAULT 0,
    -- Lượt quét đang chạy: kết quả của lượt cũ (đề xuất đã được gửi lại) bị bỏ.
    scan_run        UUID,
    scan_not_before TIMESTAMPTZ,
    report          JSONB,
    checks          JSONB,
    scanned_at      TIMESTAMPTZ,
    -- Duyệt (design I4, I5).
    status          TEXT        NOT NULL DEFAULT 'submitted' CHECK (status IN
        ('submitted', 'in_review', 'changes_requested', 'approved', 'rejected', 'withdrawn')),
    manual_checks   JSONB       NOT NULL DEFAULT '[]',
    acknowledged    JSONB       NOT NULL DEFAULT '{}',
    decision_note   TEXT,
    decided_by      TEXT,
    decided_at      TIMESTAMPTZ,
    created_app_id  TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((origin IN ('github', 'gitlab')) = (repository IS NOT NULL AND commit IS NOT NULL)),
    CHECK ((origin = 'upload') = (storage_path IS NOT NULL))
);
CREATE INDEX integration_proposals_account ON integration_proposals (account_id, created_at DESC);
CREATE INDEX integration_proposals_scan ON integration_proposals (scan_status, scan_not_before)
    WHERE scan_status = 'pending';
-- Một mã app chỉ nằm trong một đề xuất đang mở.
CREATE UNIQUE INDEX integration_proposals_open_app ON integration_proposals (app_id)
    WHERE status IN ('submitted', 'in_review', 'changes_requested');

CREATE TABLE integration_proposal_events (
    id          BIGSERIAL   PRIMARY KEY,
    proposal_id UUID        NOT NULL REFERENCES integration_proposals (id) ON DELETE CASCADE,
    -- Email của người làm, hoặc `system` với worker quét.
    actor       TEXT        NOT NULL,
    action      TEXT        NOT NULL,
    note        TEXT,
    -- Ghi chú nội bộ của người duyệt, không hiện cho người đề xuất.
    internal    BOOLEAN     NOT NULL DEFAULT false,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX integration_proposal_events_proposal ON integration_proposal_events (proposal_id, id);
