-- Thay đổi admin-app-releases: quản trị thêm app vào Cửa hàng, máy chủ theo dõi GitHub Releases của
-- app (hoặc Cửa hàng dev, trên máy prod), chép gói mới vào nơi lưu gói và quản trị chọn bản phát hành.

CREATE TABLE app_release_links (
    app_id          TEXT        PRIMARY KEY REFERENCES catalog_apps (id) ON DELETE CASCADE,
    -- https://github.com/<chủ>/<repo>; rỗng khi máy chủ lấy bản từ Cửa hàng dev.
    repository      TEXT        NOT NULL DEFAULT '',
    -- Token chỉ đọc cho repo riêng tư, mã hóa (AAD app-release-token:<app>).
    token_enc       TEXT,
    -- Tệp chạy đã chọn cho mỗi nền tảng, dùng lại cho các bản sau.
    entries         JSONB       NOT NULL DEFAULT '{}'::jsonb,
    next_check_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    checking_at     TIMESTAMPTZ,
    last_checked_at TIMESTAMPTZ,
    last_error      TEXT,
    -- Release mới nhất có tag không theo quy tắc.
    odd_tag         TEXT,
    created_by      TEXT        NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX app_release_links_due ON app_release_links (next_check_at);

CREATE TABLE app_release_versions (
    app_id        TEXT        NOT NULL REFERENCES app_release_links (app_id) ON DELETE CASCADE,
    version       TEXT        NOT NULL,
    tag           TEXT        NOT NULL,
    notes         TEXT        NOT NULL DEFAULT '',
    published_at  TIMESTAMPTZ,
    -- Tệp có vẻ là gói nhưng tên không theo quy tắc.
    odd_files     TEXT[]      NOT NULL DEFAULT '{}',
    -- Quét mã nguồn: 'review' là có phát hiện cần xem, 'blocked' là không được phát hành.
    scan          TEXT        NOT NULL DEFAULT 'pending'
        CHECK (scan IN ('pending', 'passed', 'review', 'blocked', 'dev')),
    scan_note     TEXT        NOT NULL DEFAULT '',
    scan_note_en  TEXT        NOT NULL DEFAULT '',
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (app_id, version)
);

CREATE TABLE app_release_files (
    app_id       TEXT        NOT NULL,
    version      TEXT        NOT NULL,
    platform     TEXT        NOT NULL CHECK (platform IN ('windows-x64', 'macos-arm64', 'linux-x64')),
    name         TEXT        NOT NULL,
    source_url   TEXT        NOT NULL,
    -- SHA-256 nguồn công bố (GitHub có thể không có).
    expected     TEXT,
    status       TEXT        NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'ready', 'failed')),
    error        TEXT        NOT NULL DEFAULT '',
    error_en     TEXT        NOT NULL DEFAULT '',
    sha256       TEXT,
    size_bytes   BIGINT      NOT NULL DEFAULT 0,
    storage_key  TEXT,
    -- Các tệp chạy tìm thấy trong gói, và tệp được chọn.
    entries      TEXT[]      NOT NULL DEFAULT '{}',
    entry        TEXT,
    -- Tệp trên GitHub đã đổi sau khi phát hành.
    changed      BOOLEAN     NOT NULL DEFAULT false,
    job_id       BIGINT REFERENCES tuf_jobs (id) ON DELETE SET NULL,
    PRIMARY KEY (app_id, version, platform),
    FOREIGN KEY (app_id, version) REFERENCES app_release_versions (app_id, version) ON DELETE CASCADE
);

-- Máy prod: lần đọc Cửa hàng dev gần nhất, và app có ở dev mà chưa có ở đây ("Nhập từ dev").
CREATE TABLE app_release_source (
    id              BOOLEAN     PRIMARY KEY DEFAULT true CHECK (id),
    next_check_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    checking_at     TIMESTAMPTZ,
    last_checked_at TIMESTAMPTZ,
    last_error      TEXT
);
INSERT INTO app_release_source DEFAULT VALUES;

CREATE TABLE app_release_imports (
    app_id TEXT  PRIMARY KEY,
    -- `feco_tuf::TargetMeta` đã ký của bản mới nhất ở dev.
    meta   JSONB NOT NULL
);
