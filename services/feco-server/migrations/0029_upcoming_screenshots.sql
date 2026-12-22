-- Ảnh chụp màn hình của phần mềm sắp ra mắt (spec app-catalog, "Phần mềm sắp ra mắt").
-- Ảnh nằm trong DB và được phục vụ từ chính máy chủ (/upcoming/{id}/shots/{n}), không nhúng ảnh
-- từ trang ngoài. Kích thước lưu sẵn để trang dành chỗ trước khi ảnh tải xong.

CREATE TABLE catalog_upcoming_shots (
    app_id   TEXT     NOT NULL REFERENCES catalog_apps (id) ON DELETE CASCADE,
    position SMALLINT NOT NULL CHECK (position BETWEEN 0 AND 7),
    mime     TEXT     NOT NULL CHECK (mime IN ('image/png', 'image/jpeg', 'image/webp')),
    width    INT      NOT NULL CHECK (width BETWEEN 1 AND 4096),
    height   INT      NOT NULL CHECK (height BETWEEN 1 AND 4096),
    alt      TEXT     NOT NULL DEFAULT '' CHECK (length(alt) <= 200),
    bytes    BYTEA    NOT NULL CHECK (octet_length(bytes) <= 2097152),
    PRIMARY KEY (app_id, position)
);
