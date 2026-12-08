# Proposal

## Why

Trang `/developer` có hai nút chính giống hệt nhau: "Nộp app" (liên kết repo Git) và "Tạo app" (tự tải gói lên trang app hoặc qua `f-dev`). Trang không nói hai nút khác nhau thế nào; chọn sai thì sau này không liên kết repo vào app đã tạo tay được. Khi chưa có app, biểu mẫu "Tạo app mới" mở sẵn và câu hỏi đầu tiên là loại client OAuth và địa chỉ chuyển hướng, là thiết lập đăng nhập, không phải cách nộp app. Mục token cho `f-dev` nằm ngang hàng dù chỉ dùng khi đã có app.

Chủ dự án duyệt bố cục mới (08/12/2026).

## What Changes

- **Chưa có app**: thay "Chưa có app nào." bằng hai lựa chọn cạnh nhau:
  - "Từ repo Git" (khuyên dùng): GitHub, GitLab, Azure DevOps; mỗi release thành phiên bản mới. Nút "Liên kết repo" mở hộp thoại "Nộp app" hiện có.
  - "Tự tải lên": tải gói trên trang app, hoặc dùng `f-dev` trong script và CI. Nút "Tạo app" mở hộp thoại tạo app.
  - Liên kết tới hướng dẫn cho nhà phát triển.
- **Hộp thoại tạo app**: chỉ hỏi mã app và tên. Loại app và địa chỉ chuyển hướng nằm trong phần gập "Thiết lập đăng nhập (không bắt buộc)". App desktop không nhập địa chỉ chuyển hướng thì nhận địa chỉ loopback mặc định `http://127.0.0.1/callback`, như app tạo từ repo; sửa được trên trang app. App có máy chủ riêng vẫn phải nhập.
- **Đã có app**: danh sách app đứng đầu; dưới đó là dòng "App mới" với hai nút nhỏ "Liên kết repo" và "Tạo app".
- **Token cho `f-dev`**: vào phần gập "Công cụ dòng lệnh (f-dev)", chỉ hiện khi đã có ít nhất một app.
- Nút có chiều rộng theo nội dung, không kéo hết trang.

## Capabilities

### Modified Capabilities
- `developer-portal`: trang bắt đầu của cổng nhà phát triển.

## Impact

- `services/feco-server/templates/developer.html`, `src/dev_web.rs` (địa chỉ chuyển hướng mặc định), i18n (vi, en, fr, ja), kiểm thử E2E.
- API `POST /developer/apps` nhận `redirects` rỗng cho app desktop.
