# Tasks

## 1. Máy chủ

- [x] 1.1 Bảng `app_release_*` (migration 0033), quy tắc đặt tên và tên cũ của 7 app.
  - Xác minh: unit test `standard_names`, `legacy_names`, `wanted_versions`, `entries`, `notes_are_plain_text`; chạy với bản sao release thật của 7 app ngày 29/12/2026: nhận đúng phiên bản và nền tảng của cả 7 (VietNotion chỉ có tệp .msi nên hiện là tệp bỏ qua).
- [x] 1.2 Kiểm GitHub mỗi giờ và khi bấm "Kiểm tra ngay", chép gói, kiểm SHA-256, bố cục, tệp chạy, mã độc, mã nguồn; dọn gói không phát hành.
  - Xác minh: `tests/app_releases.rs` `add_check_and_publish`, `warnings_blocks_and_cleanup` (GitHub giả, PostgreSQL thật).
- [x] 1.3 Thêm app: OAuth client, logo, token mã hóa, trạng thái "Sắp ra mắt".
  - Xác minh: `add_check_and_publish`, `add_errors_and_private_repo`.
- [x] 1.4 Phát hành qua hàng đợi ký, mỗi nền tảng một yêu cầu, không hạ phiên bản.
  - Xác minh: `add_check_and_publish`, `warnings_blocks_and_cleanup`; `tests/tuf_queue.rs` vẫn đạt.
- [x] 1.5 Prod lấy phiên bản từ Cửa hàng dev (`FECO_APP_RELEASES_FROM`), "Nhập từ dev".
  - Xác minh: `prod_takes_versions_from_dev`; test của `feco-config`.
- [x] 1.7 Thêm sẵn liên kết GitHub của 8 app đang có lúc khởi động (chủ dự án yêu cầu 29/12/2026).
  - Xác minh: `existing_apps_are_linked_at_startup`; cả 8 repo có thật và công khai (GitHub API).
- [x] 1.6 Giới hạn quét virus mỗi tệp 400 MB, `clamd.conf` cùng mức.
  - Xác minh: gói Linux thật của VietPDF 0.2.6 (tệp 261 MB) qua kiểm với engine chữ ký. Chưa thử với ClamAV thật (xem 3.2).

## 2. Giao diện và tài liệu

- [x] 2.1 Trang `/manage-apps` và trang từng app, hộp thoại thêm app và phát hành, cảnh báo; 4 ngôn ngữ; chỉ vai trò Người duyệt.
  - Xác minh: `only_reviewers`, test i18n; đi hết các bước trên trình duyệt với Kratos, Hydra, PostgreSQL thật và GitHub giả, máy dev và máy prod.
- [x] 2.3 Mục "Quản lý ứng dụng" trên header thay cho mục trong bảng quản trị (chủ dự án yêu cầu 29/12/2026: chỉ dùng phần quản trị viên vào được từ giao diện); trang riêng khi phiên chưa có passkey.
  - Xác minh: `only_reviewers`, `passkey_is_required_unless_dev_opts_out`, unit test `reviewer_item_is_shown_only_when_unwrapped`; ảnh chụp trên trình duyệt.
- [x] 2.2 `docs/ops/deployment.md` mục 11 (vi, en), `.env.example`, CHANGELOG.
  - Xác minh: `scripts/check-docs-i18n.py`.

## 3. Chạy thật

- [ ] 3.1 Triển khai dev, đặt `FECO_GITHUB_TOKEN` và `FECO_ADMIN_PASSKEY_OPTIONAL=true` (nếu quản trị viên không dùng passkey), kiểm 8 app đang có đã có liên kết GitHub.
- [ ] 3.2 Phát hành một phiên bản trên dev, có gói Linux của VietPDF (ClamAV quét tệp trên 256 MB).
- [ ] 3.3 Triển khai prod với `FECO_APP_RELEASES_FROM`, phát hành cùng phiên bản đó.
