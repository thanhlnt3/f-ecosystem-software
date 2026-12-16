# Spec Delta

## Purpose

Bổ sung cho capability `app-catalog`: giá app bằng Việt Nam Đồng, mua app trả bằng ₫ qua cổng thanh toán.

## ADDED Requirements

### Requirement: Giá app bằng Việt Nam Đồng
Giá app MUST được nhà phát triển đặt và hiển thị bằng ₫ trên V-Store, trang app, VietLauncher, app di động và Cổng nhà phát triển. Giá 0 là miễn phí; giá tối đa là 100.000.000 ₫.

#### Scenario: Nhà phát triển đặt giá bằng ₫
- **GIVEN** nhà phát triển có app đã duyệt
- **WHEN** nhà phát triển đặt giá 49000 trong Cổng nhà phát triển và app được niêm yết lại
- **THEN** V-Store và trang app ghi giá "49.000 ₫"

### Requirement: Mua app bằng ₫
Người dùng đã đăng nhập MUST mua được app có giá bằng cách trả đúng giá ₫ qua một cổng thanh toán đã cấu hình. Chỉ khi cổng xác nhận đã thu đủ tiền, người mua mới có app (bản ghi đã mua và quyền `license`). Một app MUST NOT được bán hai lần cho cùng một người; khoản trả thừa MUST được hoàn tự động. Máy chủ không có cổng thanh toán nào thì app có giá MUST hiện "Chưa mở bán".

#### Scenario: Mua qua cổng
- **GIVEN** app giá 49.000 ₫, người dùng đã đăng nhập chưa mua, ZaloPay đã cấu hình
- **WHEN** người dùng bấm Mua, chọn ZaloPay và cổng gửi callback đã thu 49.000 ₫
- **THEN** đơn mua app có trạng thái đã thanh toán, người dùng có app và nhận email xác nhận

#### Scenario: Chưa trả xong thì chưa có app
- **GIVEN** người dùng đã tạo đơn mua app nhưng chưa trả tiền
- **WHEN** VietLauncher xin giấy phép cài app đó
- **THEN** máy chủ từ chối với `402 purchase_required`

#### Scenario: Trả hai lần
- **GIVEN** người dùng đã có app nhờ một đơn mua
- **WHEN** cổng xác nhận đã thu tiền của một đơn mua khác cho cùng app
- **THEN** giao dịch sau được tạo lệnh hoàn tự động và người dùng không bị ghi mua hai lần
