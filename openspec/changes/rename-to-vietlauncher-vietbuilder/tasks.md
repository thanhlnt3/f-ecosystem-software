# Tasks

## 1. Đổi tên

- [x] 1.1 Đổi tên hiển thị V-Launcher, V-Builder trong mã, template, bản dịch, tài liệu, spec; xác minh bằng tìm kiếm, test và E2E, scenario "Tên mới trên web và cửa sổ"
  - Xác minh (15/12/2026): `git grep` không còn V-Launcher, V-Builder ngoài phần giữ lại (CHANGELOG đã phát hành, `rename-to-v-eco`, LICENSE của VietBuilder, tên cũ vẫn được nhận, QUESTIONS.md 174). Workspace gốc: fmt, clippy `-D warnings` sạch, 488 test qua; E2E `e2e_auth` 47 qua, 1 bỏ qua (Kratos với Mailpit); trang chủ của máy chủ ghi "VietLauncher". VietBuilder: fmt, clippy `-D warnings` sạch. Flutter: analyze sạch, 33 test qua.
- [x] 1.2 Đổi tên file chạy qua `[[bin]]`, script, đóng gói, CI; xác minh bằng build, scenario "Tệp chương trình mới"
  - Xác minh: `cargo build --workspace --bins` dựng ra `vietlauncher.exe`, `veco-server.exe`, `v-dev.exe`; VietBuilder dựng ra `vietbuilder-cli.exe`; `bash -n` qua cho script và script đóng gói; ánh xạ tên gói `f-${bin#viet}`, `'f-' + $b.Substring(4)`.
- [ ] 1.3 Nhận mục MCP cũ (`v-builder-cli`) và dấu bản nháp cũ (`# V-BUILDER-DRAFT`); xác minh bằng test đơn vị, scenario "Cấu hình MCP và bản nháp cũ"

## 2. Tài liệu, dựng lại, mở lại

- [x] 2.1 README hai thứ tiếng, CHANGELOG, QUESTIONS.md; xác minh bằng `scripts/check-docs-i18n.py` và `openspec validate rename-to-vietlauncher-vietbuilder --strict`
  - Xác minh: `check-docs-i18n.py` đủ 8 cặp; `openspec validate rename-to-vietlauncher-vietbuilder --strict` hợp lệ; CHANGELOG mục chưa phát hành, QUESTIONS.md 174.
- [ ] 2.2 Dựng lại máy chủ, VietLauncher, VietBuilder và app di động (web); khởi động lại máy chủ, mở lại VietLauncher và VietBuilder
