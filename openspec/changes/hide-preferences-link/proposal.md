# Tạm ẩn lối vào trang Giao diện

## Why

Chủ dự án yêu cầu (18/12/2026) bỏ trang Giao diện (`/preferences`) khỏi web, và chọn cách chỉ ẩn lối vào để
bật lại được.

## What Changes

- Bỏ liên kết tới `/preferences` ở menu tài khoản (thanh trên cùng), cột Hỗ trợ ở chân trang và phần Công cụ
  của trang tài khoản (`/account`). Phần Công cụ chỉ hiện khi còn lối tắt khác (Cổng nhà phát triển, Bảng quản trị).
- Không đổi: `/preferences` vẫn mở và lưu được bằng địa chỉ; lựa chọn đã lưu trong cookie vẫn áp dụng; chủ đề
  sáng/tối và ngôn ngữ vẫn chọn được ở thanh trên cùng.

## Capabilities

### Modified Capabilities
- `hidden-features`: thêm yêu cầu tạm ẩn lối vào trang Giao diện. Yêu cầu trang Giao diện của
  `vietsoft-design-system` (capability `platform-support`) giữ nguyên, vì trang vẫn còn.

## Impact

- `services/feco-server/templates/base.html`, `home.html`. Không đổi API hay cơ sở dữ liệu.
