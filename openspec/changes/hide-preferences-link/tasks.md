# Tasks

## 1. Thực hiện

- [x] 1.1 Bỏ liên kết `/preferences` ở menu tài khoản, chân trang (`base.html`) và phần Công cụ của trang tài khoản (`home.html`); xác minh bằng test `download_web::tests::layout_has_no_preferences_link`
  - Xác minh (18/12/2026): `cargo test -p feco-server --lib` đạt.
- [ ] 1.2 Scenario "Trang Giao diện vẫn dùng được" và trang tài khoản không có `href="/preferences"`: E2E `e2e_auth` (phần Giao diện và trang hồ sơ)
  - Đã sửa test, đã biên dịch; chưa chạy (cần hạ tầng E2E).
- [x] 1.3 `openspec validate hide-preferences-link --strict`
