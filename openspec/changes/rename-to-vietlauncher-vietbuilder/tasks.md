# Tasks

## 1. Đổi tên

- [x] 1.1 Đổi tên hiển thị V-Launcher, V-Builder trong mã, template, bản dịch, tài liệu, spec; xác minh bằng tìm kiếm, test và E2E, scenario "Tên mới trên web và cửa sổ"
  - Xác minh (15/12/2026): `git grep` không còn V-Launcher, V-Builder ngoài phần giữ lại (CHANGELOG đã phát hành, `rename-to-v-eco`, LICENSE của VietBuilder, tên cũ vẫn được nhận, QUESTIONS.md 174). Workspace gốc: fmt, clippy `-D warnings` sạch, 488 test qua; E2E `e2e_auth` 47 qua, 1 bỏ qua (Kratos với Mailpit); trang chủ của máy chủ ghi "VietLauncher". VietBuilder: fmt, clippy `-D warnings` sạch. Flutter: analyze sạch, 33 test qua.
- [x] 1.2 Đổi tên file chạy qua `[[bin]]`, script, đóng gói, CI; xác minh bằng build, scenario "Tệp chương trình mới"
  - Xác minh: `cargo build --workspace --bins` dựng ra `vietlauncher.exe`, `veco-server.exe`, `v-dev.exe`; VietBuilder dựng ra `vietbuilder-cli.exe`; `bash -n` qua cho script và script đóng gói; ánh xạ tên gói `f-${bin#viet}`, `'f-' + $b.Substring(4)`.
- [x] 1.3 Nhận mục MCP cũ (`v-builder-cli`) và dấu bản nháp cũ (`# V-BUILDER-DRAFT`); xác minh bằng test đơn vị, scenario "Cấu hình MCP và bản nháp cũ"
  - Xác minh: test `setup::clients::tests::ownership` (`vietbuilder-cli`, `v-builder-cli.exe`, `/b/v-builder-cli`, `f-builder-cli`) và `rebuild::store` (bản nháp `# V-BUILDER-DRAFT`, `# F-BUILDER-DRAFT` vẫn bị chặn) trong cả bộ test VietBuilder: 2865 qua, 0 lỗi; `cargo xtask layers`, `locks`, `i18n-coverage`, `secrets` đều ok.

## 2. Tài liệu, dựng lại, mở lại

- [x] 2.1 README hai thứ tiếng, CHANGELOG, QUESTIONS.md; xác minh bằng `scripts/check-docs-i18n.py` và `openspec validate rename-to-vietlauncher-vietbuilder --strict`
  - Xác minh: `check-docs-i18n.py` đủ 8 cặp; `openspec validate rename-to-vietlauncher-vietbuilder --strict` hợp lệ; CHANGELOG mục chưa phát hành, QUESTIONS.md 174.
- [x] 2.2 Dựng lại máy chủ, VietLauncher, VietBuilder và app di động (web); khởi động lại máy chủ, mở lại VietLauncher và VietBuilder
  - Xác minh: bản release `veco-server`, `vietlauncher`, `vietbuilder`, `vietbuilder-cli` (0.6.0) chép vào `C:\t\feco-run`; máy chủ `/healthz` ok (1.25.2), cửa sổ "VietLauncher" và "VietBuilder" mở; app di động bản web (`flutter build web --dart-define=FECO_DEMO=true`) có tiêu đề "VietLauncher". Client OAuth dev trong Hydra đổi tên bằng API quản trị.
