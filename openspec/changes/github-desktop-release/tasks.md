# Tasks

## 1. Workflow

- [x] 1.1 `desktop.yml`, `desktop-build.yml`; chỉ job tải lên đọc bí mật.
  - Xác minh: `actionlint` đạt.
- [x] 1.2 `scripts/desktop-plan.sh`: sản phẩm và phiên bản theo tag.
  - Xác minh: `scripts/test-desktop-plan.sh` (chạy trong job `spec` của CI).
- [x] 1.3 `release.yml` chỉ chạy tay.
  - Xác minh: `on:` chỉ còn `workflow_dispatch`.
- [x] 1.4 `auto-tag.yml`, `scripts/auto-tag.sh`, `scripts/next-version.sh`.
  - Xác minh: `scripts/test-auto-tag.sh` (job `spec` của CI, `gh` giả): gộp PR, chạy lại, hai lần gộp cùng lúc, tag có hậu tố `.launcher` và tăng từ tag `.launcher` lớn nhất, đẩy thẳng, PR vào nhánh khác, PR vào `releases` không tạo tag.
- [x] 1.5 VietLauncher lên thư mục `downloads/vietlauncher/` (thay `f-launcher/`), gói tên `VietLauncher-<phiên bản>-<nền tảng>.zip` (thay đổi `vietlauncher-file-name`); `publish-launcher.sh` đọc từ đó; mã app `vietlauncher` bị cấm ở cổng nhà phát triển.
  - Xác minh: `scripts/test-upload-desktop-builds.sh` (job `spec` của CI; trượt với script cũ), test `platform_app_ids_are_reserved`.

## 2. Tài liệu

- [x] 2.1 Hướng dẫn thiết lập (vi, en), README, CHANGELOG.
  - Xác minh: `scripts/check-docs-i18n.py`.

## 3. Chạy thật

- [ ] 3.1 Đặt biến, bí mật, môi trường và người duyệt trên GitHub (cần quyền quản trị repo).
- [ ] 3.2 Đẩy một tag `.launcher`: ba gói có trên Blob của dev, `publish-launcher.sh` phát hành được.
- [ ] 3.3 Duyệt và tải lên prod; tắt pipeline Azure cho tag.
