# Spec Delta

## Purpose

Bổ sung cho capability `launcher`: tên tệp VietLauncher người dùng tải về.

## ADDED Requirements

### Requirement: Tên tệp phát hành VietLauncher
Gói VietLauncher cho người dùng tải về SHALL có tên `VietLauncher-<phiên bản>-<nền tảng>.zip`, khi đóng gói ở pipeline desktop, khi ký vào kho phân phối trên máy chủ và khi ký vào kho dev. Tên `f-launcher-…` và `feco-launcher-…` MUST không dùng cho gói mới. Mã app của gói trong kho phân phối SHALL vẫn là `feco-launcher` để VietLauncher đã cài tự cập nhật được.

#### Scenario: Gói phát hành mang tên VietLauncher
- **WHEN** pipeline desktop đóng gói VietLauncher 1.26.0 cho `windows-x64`
- **THEN** tệp là `VietLauncher-1.26.0-windows-x64.zip`
- **AND** gói được ký vào kho với mã app `feco-launcher`

#### Scenario: Bản dựng trước vẫn ký bằng tên mới
- **GIVEN** Blob chỉ có `f-launcher-1.25.0-windows-x64.zip` của một bản dựng trước thay đổi
- **WHEN** quản trị viên chạy `publish-launcher.sh 1.25.0`
- **THEN** gói được ký vào kho bằng tên `VietLauncher-1.25.0-windows-x64.zip`

#### Scenario: Tải bản mới nhất mang tên VietLauncher
- **GIVEN** kho có `feco-launcher-1.17.0-windows-x64.zip` và `VietLauncher-1.26.0-windows-x64.zip`
- **WHEN** người dùng Windows mở `/download/auto`
- **THEN** tệp tải về là `VietLauncher-1.26.0-windows-x64.zip`
