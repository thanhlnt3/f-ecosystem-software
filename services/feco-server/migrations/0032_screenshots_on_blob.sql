-- Ảnh chụp màn hình trên Blob (thay đổi screenshots-on-blob): ảnh mới nằm trong container
-- `screenshots` với khóa theo nội dung; bảng chỉ giữ khóa, SHA-256, loại, kích thước và chú thích.
-- Ảnh nạp trước đó vẫn giữ nội dung trong `bytes` và được phục vụ như cũ.

ALTER TABLE catalog_upcoming_shots
    ALTER COLUMN bytes DROP NOT NULL,
    ADD COLUMN blob_key TEXT CHECK (blob_key IS NULL OR (length(blob_key) BETWEEN 1 AND 200)),
    ADD COLUMN sha256 TEXT CHECK (sha256 IS NULL OR sha256 ~ '^[0-9a-f]{64}$'),
    ADD CONSTRAINT catalog_upcoming_shots_has_content
        CHECK ((bytes IS NULL) <> (blob_key IS NULL));
