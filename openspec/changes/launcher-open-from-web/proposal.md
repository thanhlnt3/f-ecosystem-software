# Proposal

## Why

Trang Store trên web đang có khu "Tải xuống" (chưa phát hành, QUESTIONS 212) cho tải thẳng gói cài app. Chủ dự án quyết định (15/12/2026): **web không cho tải gói app**. Bấm nút trên web chỉ bật VietLauncher trên máy người dùng và mở đúng trang app; người dùng cài từ VietLauncher, nơi gói được kiểm tra chữ ký TUF. Người dùng chưa có VietLauncher thì được hướng tới tải VietLauncher.

## What Changes

- **VietLauncher nhận đường dẫn `vn.feco.launcher://store/{mã app}`** (cùng scheme với VietLauncher di động):
  - tự đăng ký với hệ điều hành ở mỗi lần chạy, không cần quyền quản trị: Windows ghi `HKCU\Software\Classes\vn.feco.launcher`; Linux ghi `~/.local/share/applications/vn.feco.launcher.desktop` với `x-scheme-handler`. macOS cần gói `.app` (QUESTIONS 214), chưa đăng ký;
  - mã app phải đúng dạng mã danh mục (`^[a-z0-9][a-z0-9._-]{0,62}$`), sai thì bỏ qua;
  - đường dẫn chỉ **mở trang chi tiết app**, không bao giờ tự cài hay tự mua;
  - VietLauncher đang chạy: bản mới mở chuyển mã app cho bản đang chạy qua `127.0.0.1:47202` rồi thoát; bản đang chạy đưa cửa sổ lên trước và mở trang app;
  - danh mục chưa tải xong thì chờ tới khi có; app không có trong danh mục thì mở Cửa hàng và báo "Không tìm thấy app trong Cửa hàng".
- **Web, trang `/store/{id}`**: khu "Tải xuống" thay bằng nút **"Mở trong VietLauncher"** (liên kết `vn.feco.launcher://store/{id}`) và liên kết "Chưa có VietLauncher? Tải về". Sau khi bấm, nếu sau 2 giây trang vẫn đang được xem (VietLauncher không mở), trang hiện khung gợi ý tải VietLauncher. Bỏ route `GET /store/{id}/download` và phần chọn gói theo hệ điều hành.
- **Trang `/download`**: tải VietLauncher cho Windows, macOS, Linux, chọn sẵn hệ điều hành của người xem. Địa chỉ tệp là bản VietLauncher mới nhất trong kho TUF của máy chủ (`/tuf/targets/{sha256}.{tên}`, đọc qua `tough`) (QUESTIONS 213), không có cấu hình địa chỉ riêng; nền tảng chưa có bản thì hiện "Chưa có bản cho hệ điều hành này".

## Capabilities

### Modified Capabilities
- `launcher`: thêm "Mở app từ đường dẫn web".
- `app-catalog`: thêm "Cài app từ web qua VietLauncher" và "Trang tải VietLauncher".

## Impact

- `clients/feco-launcher`: module `deeplink` (phân tích, đăng ký, chuyển cho bản đang chạy), `main.rs` (mở trang app khi nhận mã).
- `services/feco-server`: `templates/store_app.html`, `src/store_web.rs` (bỏ tải gói), trang `/download`, cấu hình `crates/feco-config`, i18n (vi, en, fr, ja).
- Trả lời QUESTIONS 212 (không tải gói app trên web). Thêm QUESTIONS 213 (nơi đặt tệp VietLauncher công khai), 214 (gói `.app` cho macOS).
- VietLauncher đã cài phải cập nhật lên bản mới mới nhận được đường dẫn.
