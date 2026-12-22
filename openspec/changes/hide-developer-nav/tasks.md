# Tasks

## 1. Thực hiện

- [x] 1.1 Bỏ liên kết tới `/developer`, `/developer/docs` khỏi menu, chân trang (`base.html`), Trang chủ và trang tài khoản (`home.html`), trang Sắp ra mắt (`upcoming_index.html`), trang Chính sách nội dung (`policy.html`); xác minh bằng test `store_web::tests::layout_has_no_developer_links` và `auth::tests::landing_slides_use_the_first_screenshot_as_background`
  - Xác minh (18/12/2026): `cargo test -p feco-server --lib` 281 test đạt; `cargo clippy -p feco-server --tests` không cảnh báo.
- [ ] 1.2 Scenario "Lập trình viên vẫn vào được Cổng nhà phát triển": E2E `e2e_auth` (phần trang hồ sơ) kiểm không có `link-developer` và `/developer` trả 200
  - Đã sửa test, đã biên dịch; chưa chạy (cần hạ tầng E2E).
- [x] 1.3 `openspec validate hide-developer-nav --strict`
  - Xác minh (18/12/2026): hợp lệ.
