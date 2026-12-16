# Proposal

## Why

Chủ dự án yêu cầu (16/12/2026):

- chuyển phần AI mở trọng số (runtime, mô hình, script dựng) sang ổ E, thư mục `E:\F-Eco` như VietShield;
- ứng dụng có tùy chọn dùng AI **trên đám mây** hoặc **trên máy**, mặc định là đám mây khi người dùng đã đăng nhập và xác thực bằng tài khoản của họ;
- mọi app con dùng cùng một mô hình AI theo tùy chọn đó.

Thay đổi `local-ai` (15/12/2026) ưu tiên AI tại chỗ cho mọi app desktop và chỉ dùng máy chủ khi máy không chạy được. Nay lựa chọn thuộc về tài khoản, mặc định đám mây.

## What Changes

- **Lựa chọn theo tài khoản** `cloud` (mặc định) hoặc `local`, lưu ở máy chủ (bảng `ai_preferences`), xóa khi xóa tài khoản:
  - trang web `/account/ai`;
  - VietLauncher: thẻ "AI cho app" trong Cài đặt (hai lựa chọn thay cho ô đánh dấu);
  - app di động: mục "AI cho app" ở tab Tài khoản;
  - API `GET /v1/ai/preference` (app có scope `ai` và VietLauncher) và `PUT /v1/ai/preference` (chỉ VietLauncher desktop và di động).
- **Cùng một mô hình**: máy suy luận đám mây chạy cùng runtime và mô hình với gói AI tại chỗ (`scripts/serve-cloud.sh` của repo VietAI); `GET /v1/ai/preference` trả tên mô hình.
- **Không tự chuyển nơi chạy**:
  - chọn `local` thì `POST /v1/ai/chat/completions` trả `409 ai_local_only`, máy chủ không trả lời thay;
  - chọn `cloud` thì VietLauncher không cấp AI tại chỗ cho app.
- **VietLauncher** truyền thêm `FECO_AI_MODE` (`cloud` hoặc `local`) khi mở app desktop; đọc lựa chọn của tài khoản khi đăng nhập.
- **V-SDK** `ai()` (Rust, C, Python, TypeScript) đi theo `FECO_AI_MODE`; không có thì hỏi máy chủ; chưa đăng nhập thì chỉ AI tại chỗ. Chọn `local` mà AI tại chỗ chưa sẵn sàng thì báo `ai_busy`.
- **Repo VietAI** ở `E:\F-Eco\VietAI` (git riêng, như VietShield): `scripts/build.sh`, `scripts/package.sh`, `scripts/serve-cloud.sh`, README ghim phiên bản; mô hình, runtime, gói nằm trên ổ E. `integrations/local-ai/` bị bỏ khỏi repo V-Eco; `scripts/dev-apps.sh local-ai` đọc gói từ `E:/F-Eco/VietAI/dist/<phiên bản>` (`VIETAI_DIR`).

## Capabilities

### New Capabilities
- `ai-placement`: lựa chọn nơi chạy AI theo tài khoản, dùng chung cho mọi app con và mọi thiết bị.

## Impact

- Migration `0031_ai_preference.sql`.
- Mặc định đổi: trước đây app desktop dùng AI tại chỗ khi có; nay dùng đám mây cho tới khi người dùng chọn "Trên máy này". Thay đổi `local-ai` chưa phát hành nên không có người dùng cũ bị ảnh hưởng.
- Máy chủ cần `FECO_AI_UPSTREAM` trỏ tới máy suy luận để AI đám mây trả lời; chưa cấu hình thì `503 ai_busy` như trước.
