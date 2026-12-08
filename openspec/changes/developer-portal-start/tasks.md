# Tasks

## 1. Trang bắt đầu

- [x] 1.1 `developer.html`: hai lựa chọn khi chưa có app, dòng "App mới" khi đã có app, hộp thoại tạo app với phần "Thiết lập đăng nhập (không bắt buộc)", mục `f-dev` gập; i18n (vi, en, fr, ja); scenario "Chưa có app", "Đã có app"
  - Xác minh: E2E `developer_portal_start`: chưa có app thì `#start` có "Từ repo Git" (nút `#submit-app-open`) và "Tự tải lên" (nút `#create-app-open`), liên kết `/developer/docs`, biểu mẫu tạo app trong hộp thoại đóng, ô địa chỉ chuyển hướng trong phần gập và không bắt buộc, không có `#token-form` (scenario "Chưa có app"); đã có app thì `#apps` đứng trước `#new-app` có hai nút, `#cli-tools` gập chứa `#token-form` (scenario "Đã có app"). `submit_app_dialog` vẫn xanh; `cargo test -p feco-server --lib` 217 test (đủ khóa i18n fr, ja).
- [x] 1.2 `POST /developer/apps`: app desktop không có địa chỉ chuyển hướng nhận `http://127.0.0.1/callback`; app máy chủ vẫn bắt buộc; scenario "Tạo app desktop không nhập địa chỉ chuyển hướng", "App có máy chủ riêng vẫn cần địa chỉ chuyển hướng"
  - Xác minh: E2E `developer_portal_start`: app desktop tạo với `redirects` rỗng có `http://127.0.0.1/callback` trên trang app; app máy chủ không có địa chỉ bị từ chối "Cần từ 1 đến 10 địa chỉ chuyển hướng." và không tạo `developer_apps`. Các E2E tạo app qua `POST /developer/apps` (`e2e_auth -- developer`, `e2e_repo_link` 11 test) xanh.
- [x] 1.3 Kiểm tra truy cập (axe) trang `/developer` khi chưa có và đã có app, giao diện sáng và tối
  - Xác minh: `scripts/axe-check.mjs` trên `developer-start.html`, `developer-apps.html` (lưu từ E2E): không vi phạm mới, chỉ còn `summary-name` cũ của nút tài khoản ở đầu trang. Puppeteer + axe `color-contrast` ở giao diện sáng và tối: 0 vi phạm; hộp thoại tạo app mở, phần gập mở: 0 vi phạm WCAG 2 A/AA; ảnh chụp đã xem.

## 2. Tài liệu

- [x] 2.1 README hai thứ tiếng (bước tạo app), hướng dẫn tích hợp, CHANGELOG
  - Xác minh: `docs/integration-guide.md` và bản tiếng Anh mục 3 (hai cách, phần "Thiết lập đăng nhập", địa chỉ mặc định khớp loopback của V-SDK), README hai thứ tiếng (bước 3, 4, 6), CHANGELOG; `scripts/check-docs-i18n.py` chỉ còn lỗi cũ của MASTER.md.
