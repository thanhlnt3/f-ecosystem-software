# Tasks

## 1. Máy chủ

- [x] 1.1 Công tắc `FECO_LOCAL_AI`, `FECO_HIDDEN_APPS` trong `feco-config` và `AppState` (`app_hidden`); xác minh bằng test đơn vị của `feco-config`
  - Xác minh (17/12/2026): `feco-config` 32 test, gồm `local_ai_and_binhai_are_hidden_by_default` và `hidden_features_can_be_turned_back_on` (biến rỗng coi như không đặt nên giá trị bỏ ẩn là `none`).
- [x] 1.2 Middleware `hidden::gate` (404 cho trang, API chi tiết của app bị ẩn và `/account/ai`; lọc `<!--localai-->`); lọc danh sách ở `/store`, `/v1/catalog`, `/library`, `/v1/library`, `/v1/catalog/private`; trường `local_ai`, `hidden_apps` trong `/v1/catalog`; xác minh bằng test đơn vị và E2E, scenario "BinhAI Office bị ẩn", "Bỏ ẩn app", "Trang Tài khoản khi ẩn"
  - Xác minh (17/12/2026): `hidden::tests` (khớp mẫu, đường dẫn, lọc dấu); E2E `hidden_apps_end_to_end` (V-Store, tìm, `/store/{id}` 404, `/v1/catalog`, `404 app_hidden`, `/library`, `/v1/library`, máy chủ không ẩn hiện cả ba app); `feco-server --lib` 211 test, toàn bộ E2E (`e2e_auth` 49, `e2e_chat` 5...) qua.
- [x] 1.4 Trang chủ: "Ứng dụng nổi bật" (`store_web::featured`, thêm từ PR #6) và "Sắp ra mắt" (`upcoming::visible`) lọc app bị ẩn; xác minh bằng test đơn vị và E2E, scenario "Ứng dụng nổi bật trên trang chủ"
  - Xác minh (17/12/2026): `featured_skips_hidden_apps` (mẫu ẩn mặc định bỏ 5 gói, vẫn đủ 8 app); E2E `hidden_apps_end_to_end` kiểm phần nổi bật của trang chủ; trang chủ máy chủ dev không còn liên kết tới 5 app.
- [x] 1.3 `ai::effective_mode`: coi mọi tài khoản là đám mây khi Local AI ẩn; `PUT /v1/ai/preference` với `"local"` trả `404 local_ai_hidden`; xác minh bằng E2E, scenario "Tài khoản đã chọn AI trên máy", "Bật lại Local AI"
  - Xác minh (17/12/2026): E2E `local_ai_api_end_to_end` thêm máy chủ `FECO_LOCAL_AI=false`: tài khoản đã chọn "local" nhận `mode: cloud` và câu trả lời 200, `/account/ai` 404, Trang chủ không có liên kết, `PUT` của VietLauncher trả `404 local_ai_hidden`; máy chủ chính vẫn đọc "local".

## 2. Client

- [x] 2.1 VietLauncher: `State::hidden_apps`, `Launcher::set_hidden_apps`, `is_hidden`; `Shared::local_ai_shown`; ẩn mục "AI cho app"; xác minh bằng test của `feco-launcher`, scenario "App đã cài bị ẩn", "VietLauncher khi ẩn"
  - Xác minh (17/12/2026): `feco-launcher` mọi test qua, gồm `hidden_apps_leave_store_and_library` (Cửa hàng, Thư viện, lưu danh sách, bỏ ẩn) và `hidden_features_are_parsed_with_old_server_defaults`; `cargo clippy --workspace --all-targets -D warnings` sạch.
- [x] 2.2 Di động: `Backend.localAi`, bỏ lựa chọn nơi chạy AI; bản mẫu ẩn `binhai-office`; xác minh bằng `flutter analyze`, `flutter test`
  - Xác minh (17/12/2026): `flutter analyze` không lỗi; `flutter test` qua, gồm `scenario_an_local_ai_va_binhai` và `local_ai_flag_follows_the_catalog`. `integration_test/app_test.dart` sửa theo bản mẫu ẩn BinhAI Office (chưa chạy: cần máy ảo).

## 3. Tài liệu và dựng lại

- [x] 3.1 README hai thứ tiếng, CHANGELOG, QUESTIONS.md; xác minh bằng `scripts/check-docs-i18n.py` và `openspec validate hide-local-ai-and-binhai --strict`
  - Xác minh (17/12/2026): `check-docs-i18n.py` đủ 8 cặp; `openspec validate hide-local-ai-and-binhai --strict` hợp lệ.
- [ ] 3.2 Dựng lại máy chủ và VietLauncher, chép vào `C:\t\feco-run`, khởi động lại máy chủ dev, mở VietLauncher
