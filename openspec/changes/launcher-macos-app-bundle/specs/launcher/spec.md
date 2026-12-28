# Spec Delta

## Purpose

Bổ sung cho capability `launcher`: gói macOS của VietLauncher và app đóng kèm.

## ADDED Requirements

### Requirement: Gói macOS của VietLauncher
Bản macOS của VietLauncher SHALL là `VietLauncher.app`, phát hành thành `VietLauncher-<phiên bản>-macos-arm64.dmg` để cài lần đầu và `VietLauncher-<phiên bản>-macos-arm64.zip` chứa cùng `.app` để ký vào kho phân phối.

#### Scenario: Pipeline dựng DMG và zip cho macOS
- **WHEN** pipeline desktop đóng gói VietLauncher cho `macos-arm64`
- **THEN** artifact có cả tệp `.dmg` và `.zip`, không đóng kèm app con
- **AND** `publish-launcher.sh` ký tệp zip với tệp chạy `VietLauncher.app/Contents/MacOS/vietlauncher`

### Requirement: Tự cập nhật khi chạy từ gói .app
Khi chạy từ `VietLauncher.app`, VietLauncher SHALL cập nhật bằng cách thay cả gói `.app`, và MUST không đề nghị gói không chứa `.app`. Thay không được thì bản đang dùng MUST còn nguyên.

#### Scenario: Thay cả gói .app
- **GIVEN** VietLauncher chạy từ `VietLauncher.app` và đã tải xong một bản mới có `.app`
- **WHEN** VietLauncher khởi động lại
- **THEN** cả gói `VietLauncher.app` là bản mới

#### Scenario: Bỏ qua bản cập nhật không có .app
- **GIVEN** kho có bản VietLauncher mới hơn nhưng gói chỉ có tệp chạy
- **WHEN** VietLauncher chạy từ `VietLauncher.app` đồng bộ kho
- **THEN** VietLauncher không đề nghị bản đó

#### Scenario: DMG không phải bản cập nhật
- **GIVEN** kho có zip và DMG của cùng một phiên bản VietLauncher mới hơn
- **WHEN** VietLauncher đã cài đồng bộ kho
- **THEN** VietLauncher đề nghị cập nhật bằng gói zip, không dùng DMG

### Requirement: App đóng kèm VietLauncher.app
Bản dựng macOS SHALL có thể đóng kèm gói của app con, hiện trong Cửa hàng khi kho chưa có bản bằng hoặc mới hơn cho máy này. Gói đóng kèm MUST được kiểm SHA-256 theo danh sách nhúng lúc dựng trước khi cài.

#### Scenario: Cài app đóng kèm rồi cập nhật từ kho
- **GIVEN** kho chưa có VietMeet cho macOS và VietLauncher đóng kèm VietMeet 0.1.1
- **WHEN** người dùng cài VietMeet, sau đó kho có VietMeet 0.2.0
- **THEN** VietMeet 0.1.1 được cài từ gói đóng kèm
- **AND** VietLauncher đề nghị cập nhật lên 0.2.0 từ kho và xin giấy phép trước khi tải

#### Scenario: Gói đóng kèm bị sửa
- **GIVEN** tệp gói trong `VietLauncher.app` bị thay sau khi dựng
- **WHEN** người dùng cài app đó
- **THEN** VietLauncher từ chối gói và ghi sự kiện bảo mật
