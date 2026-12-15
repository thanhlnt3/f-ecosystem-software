# Tasks

## 1. Gỡ khỏi kho

- [x] 1.1 Gỡ `thesisai`, `f-notes`, `f-timer`, `kibi`, `bottom`, `eframe-template` khỏi kho TUF và danh mục dev, xóa client OAuth trong Hydra; xác minh bằng metadata TUF và kết quả `veco-catalog remove`, scenario "Cửa hàng sau khi gỡ", "Bản đã cài vẫn mở được"
  - Xác minh (09/12/2026): `veco-tuf remove` (không thu hồi) và `veco-catalog remove` cho cả sáu app đều báo đã gỡ; metadata targets mới nhất chỉ còn `binhai-office`, `mentor`, `vpdf`, `feco-launcher`; đã ký lại snapshot và timestamp. Hydra xóa client của ThesisAI, Ghi chú, Bấm giờ (HTTP 204); kibi, bottom, eframe template không có client (404). Bản đã cài không bị đụng tới vì không có `revoke`. Chưa xem trang `/store` khi máy chủ chạy.

## 2. Mã nguồn, script và CI

- [x] 2.1 Xóa `integrations/thesisai/`, `examples/apps/`, logo sáu app; bỏ target trong `dev-apps.sh`, `publish`/`revoke` trong `dev-launcher.sh`, job `thesisai-fe`, ThesisAI trong `scan-integrations-all.sh`; xác minh bằng `cargo check --workspace --all-targets`, test launcher và veco-tuf, scenario "Quét hằng tuần", "App đã gỡ không được quét"
  - Xác minh: `cargo check --offline --workspace --all-targets` qua, `Cargo.lock` chỉ bỏ ba crate mẫu; clippy `-D warnings` sạch; test `feco-launcher` (88) và `veco-tuf` (17) qua, gồm `logos_decode` và test logo dùng `f-launcher-128.png`; test `veco-server` biên dịch được (E2E cần hạ tầng đầy đủ). `bash -n` cho ba script. `scan-integrations-all.sh` chỉ còn Mentor ×2, BinhAI Office, VPdf.
- [x] 2.2 Danh mục mẫu của VietLauncher di động: BinhAI Office, VPdf, Sổ tay Pro; xác minh bằng `flutter analyze` và `flutter test`, scenario "Danh mục mẫu trên điện thoại"
  - Xác minh: `flutter analyze` không có lỗi; `flutter test` 32 test qua (mở app web BinhAI Office, VPdf chỉ dùng trên máy tính, thêm và cập nhật app).

## 3. Tài liệu và dựng lại

- [x] 3.1 README hai thứ tiếng, `docs/github-apps.md`, `docs/integration-guide.md`, `assets/logos/README.md`, QUESTIONS.md 143–144, CHANGELOG; xác minh bằng `scripts/check-docs-i18n.py` và `openspec validate remove-store-apps --strict`
  - Xác minh: `check-docs-i18n.py`: đủ 8 cặp tài liệu Việt - Anh.
- [x] 3.2 Dựng lại bản release: máy tính (VietLauncher, VietBuilder), web (`veco-server`, `veco-catalog`), di động (bản web); chép vào `C:\t\feco-run`
  - Xác minh: xem CHANGELOG và báo cáo phiên làm việc; APK, iOS do `release.yml` dựng vì máy dev không có Android SDK, Xcode.
