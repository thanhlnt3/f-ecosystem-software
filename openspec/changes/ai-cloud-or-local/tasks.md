# Tasks

## 1. Repo VietAI trên ổ E

- [x] 1.1 Tạo `E:\F-Eco\VietAI` (git riêng): `scripts/build.sh`, `scripts/package.sh`, `scripts/serve-cloud.sh`, README ghim llama.cpp và mô hình; chuyển mã nguồn, mô hình, runtime từ ổ C; bỏ `integrations/local-ai/`; `scripts/dev-apps.sh local-ai` đọc gói từ VietAI; xác minh bằng sắp lại gói trên ổ E
  - Đã xác minh 16/12/2026: SHA-256 mô hình trên ổ E khớp bản ghim; `scripts/package.sh` sắp `dist/0.1.0` (mô hình là liên kết cứng trên ổ E); `bash -n` cả ba script; `C:\t\local-ai` và `~/.feco-dev-ext/local-ai` đã xóa (ổ C trống thêm khoảng 6 GB).

## 2. Máy chủ

- [x] 2.1 Bảng `ai_preferences` (migration 0027), xóa khi xóa tài khoản; `GET/PUT /v1/ai/preference`; `409 ai_local_only` khi chọn `local`; audit `ai.mode_changed`; xác minh bằng E2E, scenario "Tài khoản mới", "App con muốn đổi lựa chọn", "Chọn trên máy, app gọi API máy chủ"
  - Đã xác minh 16/12/2026: E2E `local_ai_api_end_to_end` (Kratos gửi thư vào Mailpit): tài khoản mới đọc được `cloud` và tên mô hình; token thiếu scope `ai` bị 403; app gửi `PUT` bị 403; chọn `local` thì chat trả `409 ai_local_only` và máy suy luận giả không nhận yêu cầu nào; chọn lại `cloud` thì trả lời 200.
- [x] 2.2 Trang `/account/ai` (vi/en/fr/ja), liên kết ở trang chủ tài khoản; xác minh bằng E2E, scenario "Đổi trên web"
  - Đã xác minh 16/12/2026: cùng E2E: trang `/account/ai` hiện lựa chọn `cloud`, gửi biểu mẫu (CSRF) đổi được lựa chọn; test i18n của máy chủ kiểm khóa dịch của `account_ai.html` ở vi/en/fr/ja.

## 3. VietLauncher và app di động

- [x] 3.1 VietLauncher: đọc lựa chọn khi đăng nhập, Cài đặt hai lựa chọn (gửi `PUT`), `FECO_AI_MODE`, không cấp AI tại chỗ khi chọn `cloud`; mặc định đám mây; xác minh bằng test, scenario "Chọn đám mây trên máy có AI tại chỗ"
  - Đã xác minh 16/12/2026: `launch_command_passes_only_app_specific_values` kiểm `FECO_AI_MODE`; test dịch chuỗi giao diện qua; `cargo test -p feco-launcher` qua.
- [x] 3.2 App di động: mục "AI cho app" ở tab Tài khoản, `GET/PUT /v1/ai/preference`; xác minh bằng test
  - Đã xác minh 16/12/2026: `ai_mode_reads_and_saves_the_account_choice`; `flutter analyze` sạch, `flutter test` 34 test qua.

## 4. V-SDK

- [x] 4.1 `ai()` theo `FECO_AI_MODE` hoặc lựa chọn của tài khoản (Rust, C, Python, TypeScript); xác minh bằng test của từng SDK, scenario "Chọn trên máy nhưng chưa cài gói AI"
  - Đã xác minh 16/12/2026: Rust `local_choice_never_falls_back_to_the_cloud`, `cloud_choice_needs_a_session_and_ignores_local_ai`; C (không phiên, không AI tại chỗ: `ai_busy`); Python 4 test qua thư viện C; TypeScript 5 test.

## 5. Cùng một mô hình

- [ ] 5.1 Máy suy luận đám mây chạy `scripts/serve-cloud.sh` (cùng runtime, cùng GGUF), máy chủ dev đặt `FECO_AI_UPSTREAM`, `FECO_AI_MODEL`; xác minh bằng chạy thật, scenario "Hai app trên hai thiết bị"

## 6. Tài liệu

- [x] 6.1 README VI/EN, hướng dẫn tích hợp VI/EN, CHANGELOG, QUESTIONS.md
  - Đã xác minh 16/12/2026: README VI/EN (AI cho app con, đăng nhập bằng Gmail, repo VietAI), hướng dẫn tích hợp mục 6.1 VI/EN, CHANGELOG, QUESTIONS.md 181–184; `scripts/check-docs-i18n.py` đủ 8 cặp tài liệu.
