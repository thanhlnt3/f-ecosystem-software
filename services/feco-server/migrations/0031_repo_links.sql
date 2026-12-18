-- Thay đổi repo-linked-submission: liên kết repo của app (design L2), quản trị phát hành tới mọi
-- người dùng (L8) và quay lại phiên bản trước (L10).

CREATE TABLE repo_links (
    id                 UUID        PRIMARY KEY,
    app_id             TEXT        NOT NULL UNIQUE REFERENCES developer_apps (app_id) ON DELETE CASCADE,
    provider           TEXT        NOT NULL CHECK (provider IN ('github', 'gitlab', 'azure')),
    -- URL chuẩn hóa, ví dụ https://github.com/acme/app.
    repository         TEXT        NOT NULL,
    -- Gốc API: https://api.github.com, https://<máy>/api/v4, https://dev.azure.com/<tổ chức>.
    api_base           TEXT        NOT NULL,
    -- owner/repo (GitHub), nhóm/.../repo (GitLab), <dự án>/<repo> (Azure DevOps).
    project_ref        TEXT        NOT NULL,
    branch             TEXT        NOT NULL,
    -- Mẫu tên tệp release, ví dụ {app}-{version}-{platform}.zip; NULL với Azure DevOps.
    asset_pattern      TEXT,
    -- Token chỉ đọc, mã hóa bằng crypto::DataKey (AAD repo-token:<id>).
    token_enc          TEXT,
    -- Khóa webhook, mã hóa (AAD repo-hook:<id>).
    webhook_secret_enc TEXT        NOT NULL,
    state              TEXT        NOT NULL DEFAULT 'active'
                           CHECK (state IN ('active', 'paused', 'token_invalid')),
    last_commit        TEXT,
    -- Release (tag) đã xử lý gần nhất, để hiện trên trang app.
    last_release       TEXT,
    -- Mọi tag đã xử lý (kể cả bị bỏ qua, hoặc đã có lúc nộp): mỗi release chỉ xử lý một lần, và
    -- release có phiên bản nhỏ hơn tạo sau vẫn được báo (scenario "Phiên bản không tăng").
    processed_tags     TEXT[]      NOT NULL DEFAULT '{}',
    last_checked_at    TIMESTAMPTZ,
    next_check_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Lần kích hoạt bằng webhook gần nhất (giới hạn 30 giây).
    last_hook_at       TIMESTAMPTZ,
    last_error         TEXT,
    -- Tóm tắt lần quét sớm commit gần nhất (L6): commit, thời điểm, số phát hiện theo mức.
    commit_scan        JSONB,
    -- Người tạo liên kết; việc tự động chạy với quyền của người này (hoặc Chủ sở hữu).
    created_by         UUID        NOT NULL,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX repo_links_due ON repo_links (next_check_at) WHERE state = 'active';

-- Mô tả trên Store nhập ở hộp thoại "Nộp app" (thay mô tả trong manifest khi phát hành).
ALTER TABLE developer_apps ADD COLUMN store_description TEXT;

-- Nguồn của phiên bản: 'upload' (nộp tay, hộp thoại) hoặc tên tag release.
ALTER TABLE app_versions ADD COLUMN origin_ref TEXT;
-- Thời điểm bị rút khi quản trị quay app về phiên bản trước (L10).
ALTER TABLE app_versions ADD COLUMN withdrawn_at TIMESTAMPTZ;

-- Mã nguồn lấy từ liên kết repo của app tại một commit.
ALTER TABLE source_submissions DROP CONSTRAINT source_submissions_origin_check;
ALTER TABLE source_submissions ADD CONSTRAINT source_submissions_origin_check
    CHECK (origin IN ('upload', 'git', 'repo_link'));
ALTER TABLE source_submissions DROP CONSTRAINT source_submissions_check;
ALTER TABLE source_submissions ADD CONSTRAINT source_submissions_check
    CHECK ((origin IN ('git', 'repo_link')) = (repository IS NOT NULL AND commit IS NOT NULL));

-- Trạng thái "Đã rút" (L10): đã phát hành, quản trị quay app về bản trước; không thu hồi trong TUF.
ALTER TABLE app_versions DROP CONSTRAINT app_versions_status_check;
ALTER TABLE app_versions ADD CONSTRAINT app_versions_status_check CHECK (status IN
    ('draft', 'pending_review', 'approved', 'rejected', 'releasing', 'released', 'paused',
     'revoked', 'withdrawn'));
ALTER TABLE catalog_versions DROP CONSTRAINT catalog_versions_status_check;
ALTER TABLE catalog_versions ADD CONSTRAINT catalog_versions_status_check
    CHECK (status IN ('released', 'revoked', 'withdrawn'));

-- Bỏ phát hành dần (L8): bản đang phát hành dưới 100% lên 100% kênh stable. Phần trăm và kênh
-- chỉ nằm trong CSDL nên không cần ký lại kho TUF. Bản đang tạm dừng giữ nguyên.
UPDATE catalog_versions SET channel = 'stable', rollout_percent = 100
WHERE status = 'released' AND (rollout_percent < 100 OR channel <> 'stable')
  AND (app_id, version) IN (SELECT app_id, version FROM app_versions WHERE status = 'released');
UPDATE app_versions SET channel = 'stable', rollout_percent = 100
WHERE status = 'released' AND (rollout_percent < 100 OR channel IS DISTINCT FROM 'stable');
