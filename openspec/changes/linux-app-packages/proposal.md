# Proposal

## Why

VietLauncher đã chạy trên Linux (launcher-linux-keyring), nhưng nhà phát triển chưa nộp được app cho Linux. `f-app.toml` chỉ nhận `os = "windows"` hoặc `"macos"`, và hộp thoại "Nộp app" chỉ có bốn ô gói Windows, macOS x64/arm64. Proposal gốc (add-f-ecosystem-platform) để Linux ngoài phạm vi phiên bản đầu.

Chủ dự án yêu cầu (08/12/2026) mở nộp app cho Linux (Ubuntu), và quyết định:
- Hai nền tảng `linux-x64` và `linux-arm64`, như Windows và macOS.
- Linux không có ký mã của hệ điều hành: gói Linux không cần chữ ký. Toàn vẹn dựa vào quét mã độc, quét packer, quét mã nguồn, duyệt thủ công và chữ ký TUF (launcher chỉ cài gói V-Eco đã ký).

## What Changes

- **Manifest**: `os` nhận thêm `linux`; nền tảng `linux-x64`, `linux-arm64`. `entry` là đường dẫn tới tệp ELF.
- **Nộp gói** (cổng web, `v-dev publish`, repo liên kết): thêm ô gói Linux x64 và Linux arm64. Gói Linux không kiểm chữ ký; tệp chạy phải là ELF.
- **Kiểm tra tự động**: nhận diện kiến trúc ELF (x86-64, AArch64, x86) để so với manifest; tệp chạy không phải ELF bị báo "không phải tệp chạy của linux-…".
- **VietLauncher trên Linux**: đặt quyền chạy cho tệp chạy chính sau khi giải nén, kể cả khi zip được tạo trên Windows và không mang quyền Unix.
- **Cửa hàng web**: bộ lọc hệ điều hành có "Linux"; nhãn "Linux (x64)", "Linux (arm64)".
- Tài liệu tích hợp, trang tài liệu nhà phát triển, README hai thứ tiếng.

Ngoài phạm vi: gói `.deb`, `.rpm`, AppImage, Flatpak, Snap (gói vẫn là zip); chữ ký GPG; đơn đặt làm app riêng (custom-build-orders) vẫn chỉ Windows và macOS.

## Capabilities

### Modified Capabilities
- `developer-portal`: manifest và nộp gói nhận Linux.
- `app-review`: kiểm tra kiến trúc ELF.
- `launcher`: quyền chạy của tệp chạy trên Linux.
- `app-catalog`: lọc và hiển thị nền tảng Linux.

## Impact

- `crates/feco-manifest` (`OS`), `services/feco-server` (`developer.rs`, `dev_web.rs`, `scan.rs`, `store_web.rs`, mẫu và i18n), `tools/f-dev`, `clients/feco-launcher/src/install.rs`.
- Không thêm thư viện.
