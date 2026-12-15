# Spec Delta

## Purpose

Bổ sung cho capability `launcher`: cài app cần đăng nhập, bản cài chỉ có giá trị trên máy đã cài.

## ADDED Requirements

### Requirement: Cài app cần đăng nhập
VietLauncher MUST NOT tải, cài hoặc cập nhật app từ kho khi người dùng chưa đăng nhập. Trước khi tải gói, VietLauncher MUST xin máy chủ giấy phép cài cho máy hiện tại. Máy chủ MUST chỉ cấp giấy phép cho token của VietLauncher, cho app có trong danh mục, và với app có giá thì cho người đã mua.

#### Scenario: Chưa đăng nhập
- **GIVEN** người dùng chưa đăng nhập VietLauncher
- **WHEN** người dùng xem một app chưa cài trong Cửa hàng
- **THEN** nút chính là "Đăng nhập để cài" và VietLauncher không tải gói nào

#### Scenario: Xin giấy phép khi chưa mua
- **GIVEN** app có giá mà người dùng chưa mua
- **WHEN** VietLauncher gửi `POST /v1/licenses` cho app đó
- **THEN** máy chủ trả `402 purchase_required`

### Requirement: Giấy phép theo máy
Giấy phép MUST gắn với người dùng, app và mã máy (băm của mã máy do hệ điều hành cấp), và MUST được máy chủ ký số. VietLauncher MUST NOT mở hoặc cập nhật app khi giấy phép thiếu, sai chữ ký, thuộc máy khác hoặc đã bị gỡ. Máy chủ MUST NOT cấp mã khởi chạy cho app desktop trong danh mục khi máy gửi yêu cầu không có giấy phép còn hiệu lực. Người dùng MUST xem được các máy đã cài trên web và gỡ được một máy.

#### Scenario: Chép bản cài sang máy khác
- **GIVEN** app đã cài trên máy A kèm giấy phép của máy A
- **WHEN** thư mục dữ liệu của VietLauncher được chép sang máy B và người dùng bấm Mở trên máy B
- **THEN** VietLauncher không mở app, báo "Bản cài này không thuộc máy này" và đề nghị Cài lại

#### Scenario: Mã khởi chạy cho máy không có giấy phép
- **GIVEN** app desktop trong danh mục có client OAuth
- **WHEN** VietLauncher xin mã khởi chạy cho app đó với mã máy chưa có giấy phép
- **THEN** máy chủ trả `403 license_required`

#### Scenario: Gỡ máy trên web
- **GIVEN** người dùng đã cài app trên máy A
- **WHEN** người dùng gỡ máy A ở trang Ứng dụng của tôi
- **THEN** giấy phép của máy A hết hiệu lực, máy chủ không cấp mã khởi chạy cho máy A, và VietLauncher trên máy A không mở app cho tới khi cài lại

#### Scenario: Cài trên máy thứ hai
- **GIVEN** người dùng đã cài app trên máy A
- **WHEN** người dùng đăng nhập VietLauncher trên máy B và cài app đó
- **THEN** máy B nhận giấy phép riêng và cả hai máy dùng được app
