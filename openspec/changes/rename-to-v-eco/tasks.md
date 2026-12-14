# Tasks

## 1. Đổi tên

- [x] 1.1 Đổi tên hiển thị F- → V- trong mã, template, bản dịch, tài liệu, spec; trả lại định danh lưu trữ (kho khóa, thư mục dữ liệu, thư mục dự án V-Builder); xác minh bằng tìm kiếm và test, scenario "Trang web dùng tên mới", "Cập nhật V-Launcher từ bản F-Launcher"
  Đã xác minh: `git grep` không còn tên F- ngoài các định danh giữ lại (`KEYRING_SERVICE "F-Eco Launcher"`, `F-Eco\Launcher`, `Documents\F-Builder`, migration SQL); test launcher (lib 49, main 15, auth 7, chat 3, launcher 20) qua; E2E của máy chủ (trang, email) qua với tên V-Eco.
- [x] 1.2 Đổi tên file chạy qua `[[bin]]`, cập nhật script, CI, đóng gói, tài liệu, test; giữ tên gói và mã app TUF; xác minh bằng build, scenario "Tệp chương trình mới"
  Đã xác minh: `cargo build --workspace --all-targets` dựng ra `veco-server`, `veco-catalog`, `veco-tuf`, `veco-codescan`, `veco-license-check`, `veco-sbom`, `veco-demo-app`, `v-launcher`, `v-dev`; V-Builder dựng ra `v-builder`, `v-builder-cli`; `SELF_APP` vẫn là `feco-launcher`.
- [x] 1.3 V-Builder nhận mục MCP cũ trỏ tới `f-builder-cli` và bản nháp `f-app.toml` có dấu cũ; xác minh bằng test đơn vị, scenario "Cấu hình MCP cũ"
  Đã xác minh: `is_owned_entry` (test với `f-builder-cli.exe`, `/b/f-builder-cli` và `v-builder-cli`), `rebuild::store` (bản nháp `# F-BUILDER-DRAFT` vẫn bị chặn nộp); toàn bộ test V-Builder qua.
- [x] 1.4 Logo V-Launcher và V-Builder vẽ lại thành chữ V (SVG, PNG, ICO, biểu tượng hicolor, logo trong app di động)
  Đã xác minh: dựng bằng Chrome headless và System.Drawing, ICO bằng `cargo xtask ico`; xem ảnh 1024 px. `f-builder.icns` chưa vẽ lại (cần `iconutil` trên macOS).

## 2. Kiểm tra, tài liệu, dựng lại

- [x] 2.1 Test và kiểm tra: máy chủ, launcher, V-Builder (`cargo xtask layers`, `locks`, `i18n-coverage`, `secrets`, `tools --check`), clippy, fmt, Flutter, E2E, tài liệu song ngữ
  Đã xác minh (11/12/2026): máy chủ 195 test đơn vị; E2E 47 qua, 1 bỏ qua (Kratos gửi thư qua Mailpit); các gói còn lại của workspace 223 test; V-Builder 2865 test, clippy `-D warnings`, `xtask layers/locks/i18n-coverage/secrets/tools --check` sạch; clippy và `cargo fmt --check` của cả hai workspace sạch; `flutter analyze` sạch, `flutter test` 33 qua; `check-docs-i18n.py` đủ 8 cặp; `openspec validate --strict` hợp lệ.
- [x] 2.2 CHANGELOG, QUESTIONS.md 153–156
- [x] 2.3 Dựng bản release, chép vào thư mục chạy, mở V-Launcher và V-Builder
  Đã xác minh (11/12/2026): `cargo build --release` dựng `veco-server.exe`, `v-launcher.exe`, `v-builder.exe`, `v-builder-cli.exe`; `veco-server` trả `/healthz` 1.23.0, trang chủ "Trang chủ · V-Eco", `/favicon.svg` là logo mới; cửa sổ "V-Launcher" và "V-Builder" mở được.
