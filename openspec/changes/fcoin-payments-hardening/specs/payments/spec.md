# Spec Delta

## Purpose

Bổ sung cho capability `payments`: lịch sử thanh toán gồm lệnh nạp V-Coin, hóa đơn điều chỉnh đúng, kết thúc lệnh hoàn chưa rõ kết quả, đối soát không dừng giữa chừng.

## ADDED Requirements

### Requirement: Lệnh nạp V-Coin trong lịch sử thanh toán
Lịch sử thanh toán của khách hàng SHALL gồm cả giao dịch nạp V-Coin, kèm lệnh hoàn của các lệnh rút hoàn về giao dịch đó. Mỗi dòng nạp MUST ghi mã lệnh nạp, số V-Coin, số tiền, trạng thái và liên kết về trang ví. Khách hàng MUST chỉ thấy giao dịch của chính mình.

#### Scenario: Lệnh nạp trong lịch sử thanh toán
- **GIVEN** người dùng đã nạp 50 V-Coin qua ZaloPay và rút 20 V-Coin hoàn về giao dịch đó
- **WHEN** người dùng mở Lịch sử thanh toán
- **THEN** trang có dòng "Nạp 50 V-Coin" 50.000 ₫ "Thành công" kèm lệnh hoàn 20.000 ₫, và người dùng khác không thấy dòng này

### Requirement: Hóa đơn điều chỉnh có hóa đơn gốc
Nền tảng MUST chỉ lập hóa đơn điều chỉnh khi giao dịch được hoàn đã có hóa đơn gốc.

#### Scenario: Rút V-Coin về giao dịch nạp chưa có hóa đơn
- **GIVEN** giao dịch nạp V-Coin không có hóa đơn
- **WHEN** lệnh rút hoàn về giao dịch đó thành công
- **THEN** không có hóa đơn điều chỉnh nào được lập hay gửi email

### Requirement: Lệnh hoàn không gửi được
Lệnh hoàn chưa gửi được tới cổng vì máy chủ không có cấu hình của cổng đó MUST thất bại ngay, đi qua cùng đường với lệnh hoàn cổng từ chối.

#### Scenario: Cổng chưa cấu hình
- **GIVEN** lệnh rút 20 V-Coin hoàn về một giao dịch nạp qua cổng mà máy chủ không còn cấu hình
- **WHEN** quản trị viên Tài chính duyệt lệnh rút
- **THEN** lệnh hoàn thất bại, lệnh rút thất bại và 20 V-Coin về lại ví

### Requirement: Đối chiếu lệnh hoàn đang xử lý
Quản trị viên Tài chính SHALL kết thúc một lệnh hoàn đang xử lý sau khi đối chiếu với cổng: "Cổng đã hoàn" kèm mã hoàn của cổng, hoặc "Cổng không hoàn" kèm lý do. Kết quả MUST đi qua cùng đường với kết quả từ cổng và được ghi nhật ký kiểm toán. Quản trị viên MUST không kết thúc lệnh hoàn của lệnh rút của chính mình; vai trò khác Tài chính MUST bị từ chối.

#### Scenario: Đối chiếu: cổng đã hoàn
- **GIVEN** lệnh hoàn của lệnh rút 20 V-Coin đang xử lý, chưa rõ kết quả
- **WHEN** quản trị viên Tài chính chọn "Cổng đã hoàn" với mã hoàn của cổng
- **THEN** lệnh hoàn thành công, lệnh rút ở trạng thái đã trả, và nhật ký kiểm toán có `payment.refund_resolve`

#### Scenario: Đối chiếu: cổng không hoàn
- **GIVEN** lệnh hoàn của lệnh rút 20 V-Coin đang xử lý, chưa rõ kết quả
- **WHEN** quản trị viên Tài chính chọn "Cổng không hoàn" kèm lý do
- **THEN** lệnh hoàn thất bại, 20 V-Coin về lại ví và người dùng nhận thông báo

#### Scenario: Hỗ trợ không kết thúc được lệnh hoàn
- **WHEN** quản trị viên chỉ có vai trò Hỗ trợ gửi biểu mẫu đối chiếu
- **THEN** trả 403 và lệnh hoàn vẫn đang xử lý

### Requirement: Đối soát không dừng vì một giao dịch
Khi cổng không trả lời được truy vấn của một giao dịch, đối soát hằng ngày MUST ghi giao dịch đó là chênh lệch "không truy vấn được", đối chiếu tiếp các giao dịch còn lại, lưu kết quả và cảnh báo quản trị viên.

#### Scenario: Cổng không trả lời một giao dịch
- **GIVEN** trong ngày có hai giao dịch, cổng trả lỗi khi truy vấn giao dịch thứ nhất và đã thu giao dịch thứ hai mà V-Eco chưa nhận webhook
- **WHEN** chạy đối soát ngày đó
- **THEN** giao dịch thứ hai chuyển sang Thành công, báo cáo có hai chênh lệch (`query_failed` và `missing_webhook`), và quản trị viên nhận cảnh báo
