# VietLauncher.app và DMG cho macOS

## Why

Bản macOS của VietLauncher là zip chứa một "Unix Executable File" chứ không phải DMG (đề xuất ngày 25/12/2026:
dựng DMG và đưa các app đã có bản macOS vào). Job dựng macOS chỉ chạy `cargo build` rồi zip tệp chạy: không có `.app` nên không có biểu tượng, không kéo vào Applications được,
Finder mở kèm cửa sổ Terminal, và macOS không đăng ký được scheme `vn.feco.launcher` (QUESTIONS 223).
Kho TUF hiện chưa có gói macOS của app con nào, nên Cửa hàng trên Mac trống.

## What Changes

- `clients/feco-launcher/packaging/macos/package.sh` dựng `VietLauncher.app`, đóng thành DMG (cài lần đầu)
  và zip chứa cùng `.app` (ký vào kho TUF, tự cập nhật). Pipeline desktop gọi script này.
- Chạy từ `.app`, VietLauncher tự cập nhật bằng cách thay cả gói, và bỏ qua gói cũ chỉ có tệp chạy.
- Tùy chọn `--with-apps` đóng kèm gói macOS của VietCalendar, VietMeet, VietNotion, VietWord (bản phát hành
  trên GitHub, ghim SHA-256 trong `apps.json`). Pipeline **không** dùng tùy chọn này (QUESTIONS 230).
- `deploy/publish-launcher.sh` nhận gói có `VietLauncher.app`, và ký thêm DMG vào kho TUF với nền tảng riêng
  `macos-arm64-dmg`.
- Trang `/download` đưa DMG cho macOS, với các bước cài mới (kéo vào Applications, Open Anyway).

## Capabilities

### Modified Capabilities
- `launcher`: thêm yêu cầu gói macOS, tự cập nhật theo gói `.app`, app đóng kèm.
- `app-catalog`: trang tải đưa DMG cho macOS.

## Impact

- `clients/feco-launcher` (mô-đun mới `bundled`; `install`, `selfupdate`, `auth`, `build.rs`),
  `services/feco-server` (`download_web`, bản dịch), `.github/workflows/desktop-build.yml`,
  `ci/desktop-stages.yml`, `deploy/publish-launcher.sh`, tài liệu (VI/EN). Không đổi API hay cơ sở dữ liệu.
- Thứ tự phát hành: cập nhật máy chủ trước, rồi chạy `publish-launcher.sh`. Máy chủ cũ vẫn chạy được nhưng
  hiện DMG thành một dòng riêng "macOS (arm64-dmg)".
- Chưa có Developer ID: `.app` và DMG ký ad-hoc, máy khác tải về bị Gatekeeper chặn ở lần mở đầu.
