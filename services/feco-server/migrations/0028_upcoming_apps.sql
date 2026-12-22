-- Phần mềm sắp ra mắt (spec app-catalog, "Phần mềm sắp ra mắt"; QUESTIONS 143, 144).
-- App ở trạng thái 'upcoming' chỉ hiện ở trang chủ và /upcoming/{id}: mọi truy vấn của Store,
-- mua, tải gói và thông báo đều lọc status = 'listed' nên không thấy chúng. Chưa có OAuth client
-- và giấy phép: client_id, license để chuỗi rỗng cho tới khi phát hành.
-- Tính năng nằm trong description theo quy ước "## Nhóm" / "- Tính năng: mô tả".

ALTER TABLE catalog_apps DROP CONSTRAINT catalog_apps_status_check;
ALTER TABLE catalog_apps ADD CONSTRAINT catalog_apps_status_check
    CHECK (status IN ('upcoming', 'listed', 'removed'));

-- Thứ tự ưu tiên (nhỏ trước) và màu nền logo, dùng cho lưới logo và bóng đổ.
ALTER TABLE catalog_apps
    ADD COLUMN sort_order INT,
    ADD COLUMN tint TEXT CHECK (tint IS NULL OR tint ~ '^#[0-9A-Fa-f]{6}$');

CREATE INDEX catalog_apps_upcoming ON catalog_apps (sort_order) WHERE status = 'upcoming';
