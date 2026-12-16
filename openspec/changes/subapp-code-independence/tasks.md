# Tasks

## 1. Rà soát

- [x] 1.1 Rà soát mã app con trong repo V-Eco (thư mục hiện tại và lịch sử git); xác minh bằng danh sách tệp theo thư mục và tìm tên app con trong mã máy chủ, VietLauncher, app di động, V-SDK
  - Đã xác minh 16/12/2026: `integrations/thesisai`, `integrations/vpdf`, `integrations/local-ai` đã bỏ từ trước; chín app con khác chỉ có README, NOTICE, SCAN, cấu hình quét và script; mã nền tảng chỉ nhắc `mentor`, `vietpdf`, `binhai` trong dữ liệu mẫu và test. Còn lại: bản vá Mentor, ba job CI dựng app con, job `mentor` của `release.yml`. VietBuilder là công cụ của nền tảng, giữ nguyên (design S4).

## 2. Mentor

- [x] 2.1 Tạo repo `E:\F-Eco\Mentor-VEco` với hai bản vá, `tauri.feco.conf.json`, `build-desktop.sh` (quét khi có `FECO_ROOT`), `MENTOR_COMMIT`, README, NOTICE; bỏ các tệp đó khỏi `integrations/mentor/`; cập nhật README, NOTICE, SCAN, `scan-allow.toml`, `scripts/dev-apps.sh`; xác minh bằng so từng byte và scenario "V-Eco không có bản vá Mentor"
  - Đã xác minh 16/12/2026: `cmp` bản vá, `tauri.feco.conf.json`, `MENTOR_COMMIT` trong Mentor-VEco với blob ở `a4369a9` trùng khớp; Mentor-VEco commit `e0d7199`; `bash -n build-desktop.sh` đạt; `integrations/mentor/` không còn `*.patch`, `build-desktop.sh`, `tauri.feco.conf.json`.

## 3. CI và bản phát hành

- [x] 3.1 Bỏ job `binhai-office`, `vietpdf`, `mentor-desktop` của `ci.yml` và job `mentor` của `release.yml` (`needs: [build, mobile]`); thêm `scripts/check-integrations.sh` vào job `spec`; xác minh bằng scenario "Thêm bản vá app con vào V-Eco", "Thư mục tích hợp hợp lệ"
  - Đã xác minh 16/12/2026: thêm tạm `integrations/mentor/zz-test.patch` vào index thì script báo tệp đó và thoát 1; sau khi bỏ, script thành công. Không còn job nào gọi `build.sh` hay `build-desktop.sh` của app con; `integration-scan` giữ nguyên.
- [x] 3.2 Xác minh V-Eco không cần app con: scenario "V-Eco không cần app con"
  - Đã xác minh 16/12/2026: `cargo test --workspace --locked` 507 test qua, 2 bỏ qua (không bật E2E). Thay đổi này không sửa mã Rust; lần chạy đủ E2E gần nhất (`FECO_E2E=1`, `a0ded3f`, `e2e_auth` 48 qua) dùng cùng mã Rust. Máy dev vẫn còn mã app con ở `~/.feco-dev-ext`, nhưng test của workspace không đọc thư mục đó.
- [ ] 3.3 Scenario "Bản phát hành không kèm Mentor": xác minh ở lần chạy workflow `release` kế tiếp

## 4. Tài liệu

- [x] 4.1 README (Việt, Anh) mục cấu trúc repo và Mentor, CHANGELOG, QUESTIONS.md 194, 195; xác minh bằng `python -I scripts/check-docs-i18n.py` và `openspec validate subapp-code-independence --strict`
  - Đã xác minh 16/12/2026: 8 cặp tài liệu đủ phần; change hợp lệ.

## 5. VietMail theo PR #5

- [x] 5.1 Gộp PR #5 (VietMail v0.1.0 từ ZIP phát hành ghim SHA-256) thay cho bản V-Eco dựng từ mã nguồn: bỏ `integrations/vietmail/build.sh`, giữ `DESKTOP_PACKAGE`, `fetch-desktop.sh`, cấu hình quét; gỡ bản 0.1.0 tự dựng khỏi kho dev rồi ký ZIP của tác giả; xác minh bằng scenario "Thư mục tích hợp hợp lệ" và mã băm
  - Đã xác minh 16/12/2026: `scripts/dev-apps.sh vietmail` quét `Qaci-Vietsoft/VietMail@8935281` (critical 0, high 0, medium 9, cho phép 1), tải ZIP, ký `vietmail-0.1.0-windows-x64.zip`; SHA-256 của tệp đã ký bằng `b5f5b060…ef8b` trong `DESKTOP_PACKAGE`; `/store/vietmail` trả 200; `dumpbin /dependents` cho thấy `vietmail-desktop.exe` không cần `vcruntime140.dll`. `veco-tuf remove --app vietmail` gỡ bản tự dựng trước đó (không thu hồi). Chưa mở VietMail từ VietLauncher.
