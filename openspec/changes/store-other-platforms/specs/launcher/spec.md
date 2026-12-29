# Spec Delta

## Purpose

Bổ sung cho capability `launcher`: cho người dùng biết app nào chưa có bản cho máy của họ.

## ADDED Requirements

### Requirement: App chưa có bản cho máy này
VietLauncher SHALL hiện trong Cửa hàng, sau các app cài được, những app đang phát hành mà không có gói cho nền tảng của máy và không có bản web. Mỗi app SHALL có nhãn "Chưa có bản" kèm tên hệ điều hành thay cho nút Cài hay Mua, và các nền tảng đang có gói. Các app này MUST theo cùng quy tắc ẩn và riêng tư với app cài được.

#### Scenario: App chỉ có gói Windows, mở trên macOS
- **GIVEN** VietPDF chỉ có gói `windows-x64` trong metadata đã ký
- **WHEN** người dùng mở Cửa hàng trên máy `macos-arm64`
- **THEN** VietPDF hiện với nhãn "Chưa có bản macOS" và nền tảng "Windows (x64)", không có nút Cài

#### Scenario: Chưa app nào có bản cho máy này
- **GIVEN** mọi app đang phát hành chỉ có gói cho hệ điều hành khác
- **WHEN** người dùng mở trang Khám phá hoặc Ứng dụng
- **THEN** trang ghi rõ chưa có app nào cho máy này, và liệt kê các app đang có cho máy khác

#### Scenario: Có bản macOS nhưng khác chip
- **GIVEN** VietCalendar chỉ có gói macOS cho chip Apple
- **WHEN** người dùng mở Cửa hàng trên máy Mac chip Intel
- **THEN** VietCalendar có nhãn "Chưa có bản macOS (Intel)"

#### Scenario: Có gói cho máy này nhưng cũ hơn
- **GIVEN** một app có bản 0.9.0 cho máy này và bản 1.0.0 chỉ cho hệ điều hành khác
- **WHEN** người dùng mở Cửa hàng
- **THEN** app hiện là app cài được với bản 0.9.0, và không có nhãn "Chưa có bản"

### Requirement: Không cài gói sai nền tảng
App chưa có bản cho máy này MUST NOT vào danh mục dùng để cài và cập nhật. VietLauncher MUST từ chối cài gói không đúng nền tảng trước khi tải.

#### Scenario: Cài gói sai nền tảng bị từ chối
- **GIVEN** một mục trong danh sách app chưa có bản cho máy này
- **WHEN** có yêu cầu cài mục đó
- **THEN** VietLauncher báo app chưa có bản cho máy này và không tải gói
