# Tasks

## 1. Máy chủ

- [x] 1.1 Scope `ai` (danh sách scope, màn hình đồng ý vi/en/fr/ja); xác minh bằng E2E màn hình đồng ý
  - Đã xác minh 15/12/2026: E2E `local_ai_api_end_to_end` thấy mô tả scope `ai` trên màn hình đồng ý; `Scope::Ai` có vi/en/fr/ja; `consent_scopes_pairwise_and_revocation` vẫn qua.
- [x] 1.2 `POST /v1/ai/chat/completions`, `GET /v1/ai/models`: kiểm scope, giới hạn theo người dùng, proxy stream tới `FECO_AI_UPSTREAM`, `503 ai_busy`, bảng `ai_usage` (migration); xác minh bằng test với máy suy luận giả, scenario "Thiếu scope", "Máy suy luận bận", "App web hoặc di động"
  - Đã xác minh 15/12/2026: E2E `local_ai_api_end_to_end` với máy suy luận giả: 403 thiếu scope, 401 token sai, models, trả lời thường và SSE (đổi tên mô hình, gửi khóa upstream, không chuyển token của app, giới hạn max_tokens), `ai_usage` chỉ có số token, `503 ai_busy` kèm Retry-After khi máy suy luận lỗi hoặc chưa cấu hình; test đơn vị `prepare`, chỗ đồng thời, đếm usage SSE; `feco-config` kiểm `FECO_AI_UPSTREAM`.
- [x] 1.3 Trang quản trị: bật/tắt AI, số lượt theo app; xác minh bằng E2E
  - Đã xác minh 15/12/2026: cùng E2E: vai trò Support bị 403, Sysadmin thấy trạng thái và số lượt theo app (không lộ khóa), tắt thì API trả 503, bật lại 200, ghi 2 dòng audit.

## 2. Runtime và mô hình

- [ ] 2.1 `integrations/local-ai/` (nay ở repo VietAI, `E:/F-Eco/VietAI/scripts/build.sh`): dựng `llama-server` từ llama.cpp ở commit ghim (CPU, CUDA, Vulkan), quét mã nguồn và giấy phép; job CI; xác minh bằng dựng trên máy dev
  - Đang làm 15/12/2026: `build.sh` (nay `E:/F-Eco/VietAI/scripts/build.sh`) dựng bản CPU từ tag v1.1.1 (SHA-256 tarball ghim), chép giấy phép; đã dựng trên máy dev. Còn: bản CUDA/Vulkan (QUESTIONS.md 180), job CI, ngoại lệ giấy phép Unlicense/MIT-0/public domain (QUESTIONS.md 179).
- [ ] 2.2 Gói mô hình GGUF (mô hình nhỏ cho dev, Muse Glimmer) ký vào kho TUF dev bằng `scripts/dev-apps.sh local-ai`; kiểm giấy phép trên thẻ mô hình; xác minh bằng ký và tải lại
  - Đang làm 15/12/2026: `package.sh` kiểm SHA-256 mô hình và giấy phép Apache-2.0 lấy từ `Qwen/Qwen3.5-9B`; `scripts/dev-apps.sh local-ai` đã ký `veco-local-ai` 0.1.0 (5,7 GB, zip64 theo luồng) vào kho dev. Còn: Muse Glimmer (cần máy GPU 24 GB, QUESTIONS.md 175).

## 3. VietLauncher

- [x] 3.1 Cài AI tại chỗ qua TUF, chọn mô hình theo VRAM, chạy và tắt `llama-server`; Cài đặt bật/tắt; xác minh bằng test đơn vị và chạy thật trên máy dev, scenario "Gói mô hình bị sửa"
  - Đã xác minh 15/12/2026: test đơn vị chọn mô hình, đọc nvidia-smi, kiểm `local-ai.json`; test `local_ai_bundle_goes_through_tuf_and_tampering_is_refused` (gói bị sửa bị xóa, không cấp `FECO_AI_*`); chạy thật `local_ai_real` với gói đã ký: máy dev (31 GB RAM, GPU 12 GB) chọn Qwen3.5 9B, runtime khởi động khi có câu hỏi, trả lời tiếng Việt đúng sau 9 giây, đếm lượt, dừng được. Cài đặt có thẻ AI tại chỗ (dịch en/fr/ja).
- [x] 3.2 Proxy có khóa riêng cho mỗi lần mở app, `FECO_AI_URL`, `FECO_AI_KEY`; xác minh bằng test, scenario "App dùng khóa của app khác"
  - Đã xác minh 15/12/2026: `proxy_rejects_wrong_keys_without_starting_the_runtime`, `keys_are_per_launch_and_only_when_available`, `launch_command_passes_only_app_specific_values` (FECO_AI_URL, FECO_AI_KEY); chạy thật: khóa sai 401, khóa hết hiệu lực khi app đóng.

## 4. V-SDK và app mẫu

- [x] 4.1 `ai()` trong V-SDK Rust, Python, TypeScript, C; xác minh bằng test của từng SDK, scenario "App desktop trên máy có GPU", "Máy không đủ mạnh"
  - Đã xác minh 15/12/2026: test Rust (ưu tiên tại chỗ, báo bận không chuyển lên máy chủ, không có phiên thì lỗi), C (NULL, không có AI), Python qua thư viện C với máy giả, TypeScript với máy giả; clippy sạch.
- [x] 4.2 App mẫu V-SDK hỏi AI; tài liệu `docs/integration-guide.md` VI/EN
  - Đã xác minh 15/12/2026: `sdk/python/examples/ask_ai.py` chạy với `llama-server` thật trả "Thủ đô của Việt Nam là Hà Nội."; hướng dẫn tích hợp mục 6.1 VI/EN.

## 5. Tài liệu và phát hành

- [x] 5.1 README hai thứ tiếng, CHANGELOG, QUESTIONS.md; xác minh bằng `check-docs-i18n.py`, `openspec validate local-ai --strict`
  - Đã xác minh 15/12/2026: README VI/EN (AI cho app con, biến cấu hình), CHANGELOG "Chưa phát hành", QUESTIONS.md 175-180; `check-docs-i18n.py` đủ 8 cặp, `openspec validate local-ai --strict` hợp lệ.
