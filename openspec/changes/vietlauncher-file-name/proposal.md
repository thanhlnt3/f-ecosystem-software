# Tên tệp phát hành VietLauncher

## Why

Chủ dự án yêu cầu (19/12/2026): tệp VietLauncher người dùng tải về phải mang tên VietLauncher, không còn
tên cũ `f-launcher-…` (pipeline desktop) hay `feco-launcher-…` (kho dev). Trang `/download` phục vụ tệp
bằng đúng tên target trong kho TUF (`Content-Disposition`), nên tên gói khi đóng gói và khi ký là tên
người dùng thấy.

## What Changes

- Pipeline desktop (`ci/desktop-stages.yml`) đóng gói `VietLauncher-<phiên bản>-<nền tảng>.zip`, thư mục
  trong gói cùng tên, cho Windows, macOS và Linux.
- `deploy/publish-launcher.sh` luôn ký vào kho TUF bằng tên `VietLauncher-<phiên bản>-<nền tảng>.zip`;
  bản dựng trước thay đổi này (tệp `f-launcher-…` trên Blob) vẫn nhận nhưng ký bằng tên mới.
- `scripts/dev-launcher.sh publish-self` ký `VietLauncher-<phiên bản>-<nền tảng>.zip` vào kho dev.
- Không đổi: mã app `feco-launcher` trong kho TUF (VietLauncher đã cài tìm bản cập nhật theo mã này),
  thư mục `downloads/f-launcher/` trên Blob và tên artifact của pipeline (đường dẫn nội bộ), gói tổng
  `feco-<phiên bản>-<target>.zip` của GitHub Release (gồm cả máy chủ, không phải tệp tải VietLauncher).

## Capabilities

### Modified Capabilities
- `launcher`: thêm yêu cầu tên tệp phát hành VietLauncher.

## Impact

- `ci/desktop-stages.yml`, `azure-pipelines-desktop.yml` (chú thích), `deploy/publish-launcher.sh`,
  `scripts/dev-launcher.sh`, tài liệu triển khai (VI/EN), README (VI/EN). Không đổi API hay cơ sở dữ liệu.
- Kho dev: bản 1.17.0 cũ (`feco-launcher-1.17.0-windows-x64.zip`) vẫn còn; bản mới ký bằng tên mới.
