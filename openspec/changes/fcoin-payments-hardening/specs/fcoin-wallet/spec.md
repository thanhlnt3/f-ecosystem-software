# Spec Delta

## Purpose

Bổ sung cho capability `fcoin-wallet`: mua app trọn vẹn, số V-Coin còn thiếu, lệnh nạp và lệnh rút không bị treo, thống kê khớp, ví bị khóa trên web.

## ADDED Requirements

### Requirement: Mua app trọn vẹn
Bút toán mua app, bản ghi đã mua và quyền `license` MUST được ghi trong cùng một giao dịch cơ sở dữ liệu: hoặc có đủ cả ba, hoặc không có gì. Mọi yêu cầu mua một app đã mua, kể cả hai yêu cầu gửi cùng lúc, MUST trả `409 already_owned` và chỉ trừ V-Coin một lần.

#### Scenario: Hai yêu cầu mua cùng lúc
- **GIVEN** app giá 49 V-Coin, ví có 120 V-Coin
- **WHEN** hai yêu cầu mua app đó được gửi cùng lúc
- **THEN** một yêu cầu trả 201, yêu cầu kia trả `409 already_owned`, ví còn 71 V-Coin và người dùng có quyền `license`

### Requirement: Giá đã thấy và số V-Coin còn thiếu
Yêu cầu mua MUST kèm giá người dùng đã thấy (`expected_price`); thiếu thì bị từ chối `400 invalid_request`. Lỗi `402 insufficient_funds` của API MUST có trường `shortfall` (số V-Coin còn thiếu) và `topup_url` (trang ví). Trang app trên web MUST ghi số V-Coin còn thiếu kèm liên kết nạp.

#### Scenario: Thiếu giá đã thấy
- **WHEN** VietLauncher gửi yêu cầu mua không có `expected_price`
- **THEN** trả `400 invalid_request` và không trừ V-Coin

#### Scenario: Số V-Coin còn thiếu
- **GIVEN** ví có 10 V-Coin
- **WHEN** người dùng mua app giá 49 V-Coin qua API, rồi qua trang app trên web
- **THEN** API trả `402` với `shortfall` 39 và `topup_url` là trang ví; trang app ghi "Còn thiếu 39 V-Coin" kèm liên kết "Nạp V-Coin"

### Requirement: Lệnh nạp và lệnh rút không bị treo
Lệnh nạp chưa trả quá 30 phút MUST được chuyển sang "Đã hủy" và không còn liên kết thanh toán. Lệnh rút đã đủ duyệt, hoàn về giao dịch nạp mà chưa có lệnh hoàn (do lỗi giữa hai bước) MUST được gửi tiếp trong vòng vài phút, không tạo hai lệnh hoàn.

#### Scenario: Lệnh nạp quá hạn
- **GIVEN** người dùng tạo lệnh nạp 50 V-Coin và không trả
- **WHEN** 31 phút sau worker chạy
- **THEN** trang ví ghi lệnh nạp đó "Đã hủy" và không có liên kết trả tiền

#### Scenario: Lệnh rút đã duyệt nhưng chưa có lệnh hoàn
- **GIVEN** lệnh rút 20 V-Coin hoàn về giao dịch nạp đã đủ duyệt nhưng chưa có lệnh hoàn
- **WHEN** worker chạy sau đó hơn 1 phút
- **THEN** cổng nhận đúng một lệnh hoàn 20.000 ₫ và lệnh rút ở trạng thái đã trả

### Requirement: Thống kê khớp biểu đồ
Tổng chi và tổng thu theo nhóm trên trang thống kê MUST gồm mọi loại giao dịch, kể cả V-Coin quản trị viên chuyển hoặc cấp, để tổng các nhóm bằng tổng của biểu đồ tháng. Bộ lọc loại ở lịch sử MUST không có lựa chọn trùng.

#### Scenario: Nhận V-Coin từ quản trị viên
- **GIVEN** trong tháng người dùng nạp 100 V-Coin và được quản trị viên cấp 30 V-Coin
- **WHEN** người dùng mở trang thống kê
- **THEN** tháng này có Thu 130, tổng theo nhóm có Nạp 100 và Chuyển 30

### Requirement: Ví bị khóa trên web
Biểu mẫu nạp và rút trên web MUST trả `423` khi ví bị khóa, như API.

#### Scenario: Nạp khi ví bị khóa
- **GIVEN** quản trị viên đã khóa ví của Minh
- **WHEN** Minh gửi biểu mẫu nạp 50 V-Coin trên trang ví
- **THEN** trang trả 423 kèm thông báo ví đang bị khóa, và không có lệnh nạp nào được tạo
