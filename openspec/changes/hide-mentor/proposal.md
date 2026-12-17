# Tạm ẩn Mentor khỏi Cửa hàng

## Why

Repo nguồn của Mentor (`katD2707/agent-mentor-maximum-experience`) trả 404 nên Mentor đã bị bỏ khỏi job quét CI
và quét hằng tuần (QUESTIONS.md 220): bản trong Cửa hàng không còn được quét lại khi có lỗ hổng thư viện mới.
Chủ dự án yêu cầu (17/12/2026) tạm ẩn Mentor khỏi Cửa hàng.

## What Changes

- Danh sách app ẩn mặc định của máy chủ (`FECO_HIDDEN_APPS` khi không đặt) thêm `mentor`: thành
  `binhai-office,mentor`. Mentor web và desktop là một app (`mentor`) nên cả hai cùng bị ẩn.
- Cách ẩn giống thay đổi `hide-local-ai-and-binhai`: không có trong V-Store, tìm kiếm, Thư viện, Ứng dụng của
  tôi, `/v1/catalog`, `/v1/library`; `/store/mentor` trả 404, `/v1/catalog/mentor` trả `404 app_hidden`;
  VietLauncher và di động theo `hidden_apps` của máy chủ, không cần bản client mới.
- Không đổi: gói Mentor trong kho TUF, app đã cài trên máy, client OAuth của Mentor. Bỏ ẩn bằng
  `FECO_HIDDEN_APPS=binhai-office` (chỉ ẩn BinhAI Office) hoặc `none`.

## Impact

- Capability `hidden-features` (thêm yêu cầu).
- `crates/feco-config` (`DEFAULT_HIDDEN_APPS`), bản mẫu của app di động, tài liệu.
