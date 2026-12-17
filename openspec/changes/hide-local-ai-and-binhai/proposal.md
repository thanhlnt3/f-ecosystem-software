# Proposal

## Why

Chủ dự án yêu cầu (17/12/2026) tạm ẩn các tính năng liên quan đến Local AI và BinhAI Office trên toàn bộ các phiên bản: web, VietLauncher (máy tính) và VietLauncher di động. Dữ liệu (lựa chọn nơi chạy AI của tài khoản, app đã cài, gói trong kho TUF) giữ nguyên để bật lại sau.

## What Changes

- **Hai công tắc máy chủ**, đọc trong `feco-config`:
  - `FECO_LOCAL_AI` (`true`/`false`), mặc định `false`: Local AI bị ẩn.
  - `FECO_HIDDEN_APPS`: danh sách mã app cách nhau bằng dấu phẩy, `*` ở cuối là tiền tố; mặc định `binhai-office`. Đặt `none` để không ẩn app nào.
  - Khi Local AI ẩn, máy chủ ẩn thêm các gói `veco-local-ai` và `veco-local-ai-*`.
- **Khi ẩn, web**:
  - V-Store, kết quả tìm, "Ứng dụng của tôi" không có app bị ẩn; `/store/{id}` và các đường dẫn con của app bị ẩn trả 404;
  - mất liên kết "AI cho app" ở Trang chủ; `/account/ai` trả 404.
- **Khi ẩn, API**:
  - `GET /v1/catalog`, `GET /v1/library`, `GET /v1/catalog/private` không có app bị ẩn; `GET /v1/catalog/{id}` của app bị ẩn trả `404 app_hidden`;
  - `GET /v1/catalog` có thêm `"local_ai": false` và `"hidden_apps": [...]` (mẫu mã app bị ẩn);
  - nơi chạy AI của mọi tài khoản coi là đám mây: `GET /v1/ai/preference` trả `"mode": "cloud"`, máy chủ không trả `409 ai_local_only`; `PUT /v1/ai/preference` với `"local"` trả `404 local_ai_hidden`.
- **VietLauncher (máy tính)**: đọc `local_ai` và `hidden_apps` của `/v1/catalog`. Cửa hàng và Thư viện không hiện app bị ẩn (kể cả app đã cài); khi Local AI ẩn thì Cài đặt không có mục "AI cho app", runtime AI tại chỗ không chạy, app con dùng AI đám mây. Máy chủ cũ không có hai trường này thì coi như không ẩn gì.
- **Di động**: đọc `local_ai` của `/v1/catalog`; khi ẩn thì bỏ lựa chọn nơi chạy AI. Danh sách app đến từ API nên đã không có app bị ẩn.
- **Không đổi**:
  - bảng `ai_preferences`, bản ghi cài đặt, app đã mua và gói đã ký trong kho TUF;
  - trang quản trị, Cổng nhà phát triển và đề xuất tích hợp của chủ app;
  - API AI đám mây (`/v1/ai/models`, `/v1/ai/chat/completions`).

## Capabilities

### New Capabilities
- `hidden-features`: tạm ẩn Local AI và các app trong danh sách ẩn bằng công tắc của máy chủ.

## Impact

- Người dùng không thấy, không cài mới được BinhAI Office, Local AI và mô hình của Local AI cho đến khi bật lại; AI của app con chạy trên đám mây.
- Không thêm thư viện. Không đổi cơ sở dữ liệu.
- Máy chủ kiểm thử E2E chính bật Local AI và không ẩn app (`local_ai_enabled: true`, `hidden_apps` rỗng); thêm test cho trạng thái ẩn.
