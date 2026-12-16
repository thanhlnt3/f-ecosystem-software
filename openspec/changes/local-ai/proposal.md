# Proposal

## Why

Chủ dự án yêu cầu (15/12/2026): dựng một mô hình AI mở trọng số (open-weight) chạy tại chỗ, để khi người dùng đã đăng nhập (qua VietLauncher, web hoặc app di động), mọi app con cần AI đều ưu tiên dùng mô hình này. Chủ dự án chọn:

- **Mô hình**: Muse Glimmer 30B (Meta, Apache-2.0, chưng cất từ Muse Spark) làm mặc định; mô hình nhỏ Apache-2.0 (ví dụ Qwen3.5-9B) cho máy yếu và máy dev (RTX 3060 12 GB). Muse Spark Open (816B, cần ≥ 700 GB VRAM, giấy phép Muse Model License ngoài danh sách cho phép) không dùng lúc này; mô hình là một cấu hình nên có thể thêm sau.
- **Nơi chạy**: trên máy người dùng (VietLauncher chạy mô hình bằng GPU của máy) khi được; nếu không thì dùng máy chủ V-Eco. Web và app di động dùng máy chủ.
- **Khi không có AI tại chỗ**: không gửi dữ liệu ra dịch vụ AI đám mây; API trả "đang bận" để app chờ hoặc báo người dùng.

## What Changes

- **API AI của máy chủ** `POST /v1/ai/chat/completions` (dạng OpenAI, có stream) và `GET /v1/ai/models`: cần token OAuth có scope `ai`; máy chủ chuyển tới máy suy luận tự host cấu hình bằng `FECO_AI_UPSTREAM`; giới hạn theo người dùng; `503 ai_busy` khi máy suy luận bận hoặc tắt; không lưu nội dung câu hỏi, chỉ đếm số lượt và token.
- **Scope `ai`** trên màn hình đồng ý ("Dùng AI của V-Eco, chạy trên máy bạn hoặc máy chủ V-Eco, không gửi ra ngoài").
- **AI tại chỗ trong VietLauncher**:
  - gói chạy mô hình `veco-local-ai` (llama.cpp `llama-server`, MIT, V-Eco dựng từ mã nguồn ghim) và gói mô hình (GGUF) phát hành qua kho TUF như app khác: có chữ ký, hash, độ dài;
  - chọn mô hình theo phần cứng (VRAM ≥ 24 GB: Muse Glimmer; nhỏ hơn: mô hình nhỏ; không đủ: dùng máy chủ);
  - chỉ nghe ở `127.0.0.1`, cổng ngẫu nhiên, khóa riêng cho mỗi lần mở app; tự tắt khi rảnh; người dùng tắt được trong Cài đặt.
- **App con nhận địa chỉ AI**: VietLauncher truyền `FECO_AI_URL`, `FECO_AI_KEY` khi mở app desktop; V-SDK (Rust, Python, TypeScript, C) có hàm `ai()` chọn AI tại chỗ nếu có, không thì máy chủ (bằng token của người dùng); app web và di động gọi API máy chủ.
- **Quản trị**: bật/tắt AI, xem số lượt theo app; admin không xem được nội dung.

## Capabilities

### New Capabilities
- `local-ai`: mô hình AI mở trọng số chạy tại chỗ cho app con.

## Impact

- Thêm phụ thuộc: llama.cpp (MIT, mã nguồn ghim, dựng trong CI); trọng số mô hình Apache-2.0 tải từ Hugging Face. Cần chủ dự án cho phép tải từng thứ.
- Ổ đĩa người dùng: 7–20 GB cho mô hình; máy chủ cần GPU ≥ 24 GB cho Muse Glimmer.
- Không đổi app con hiện có; app nào cần AI thì gọi V-SDK.
- Câu hỏi còn mở ghi ở QUESTIONS.md 175–178.
