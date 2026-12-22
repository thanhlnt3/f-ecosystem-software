## ADDED Requirements

### Requirement: Ảnh chụp màn hình lưu trên Blob
Ảnh chụp màn hình mới nạp (của phần mềm sắp ra mắt và của app đã lên kệ) MUST được lưu trong container Blob `screenshots` của nền tảng, với khóa theo nội dung `<app>/<sha256>.<đuôi>`; cơ sở dữ liệu MUST chỉ lưu khóa blob, loại, kích thước và chú thích. Ảnh MUST vẫn được phục vụ từ chính nền tảng ở `/upcoming/{id}/shots/{n}`, kiểm tra như yêu cầu "Ảnh chụp màn hình của phần mềm sắp ra mắt", và ảnh đã lưu trong cơ sở dữ liệu trước thay đổi này MUST vẫn hiện.

#### Scenario: Ảnh nằm trên Blob
- **WHEN** quản trị viên nạp 3 ảnh cho VietWord
- **THEN** container `screenshots` có 3 blob `vietword/<sha256>.<đuôi>`, cơ sở dữ liệu không chứa nội dung ảnh, và `/upcoming/vietword/shots/0` trả ảnh đầu tiên

#### Scenario: Ảnh cũ trong cơ sở dữ liệu
- **GIVEN** VietCalendar có 5 ảnh nạp trước thay đổi này (nội dung nằm trong cơ sở dữ liệu)
- **WHEN** khách mở `/upcoming/vietcalendar`
- **THEN** 5 ảnh vẫn hiện

### Requirement: Nạp ảnh cho app đã lên kệ
Quản trị viên SHALL thay ảnh chụp màn hình của một app đã lên kệ bằng `veco-catalog set-screenshots --app <id> <shots.json>`, với cùng kiểm tra và cùng nơi lưu như ảnh phần mềm sắp ra mắt. Lệnh MUST chỉ thay ảnh, không đổi thông tin khác của app.

#### Scenario: Thay ảnh VietMail đã lên kệ
- **GIVEN** VietMail đã lên kệ, có mô tả và giá
- **WHEN** quản trị viên chạy `set-screenshots --app vietmail shots.json` với 4 ảnh hợp lệ
- **THEN** trang `/store/vietmail` hiện 4 ảnh đó, mô tả và giá không đổi

#### Scenario: Ảnh lỗi thì không đổi gì
- **WHEN** `shots.json` có một ảnh lớn hơn 2 MB
- **THEN** lệnh báo lỗi nêu tên tệp, ảnh đang có của app giữ nguyên

### Requirement: Nối thông tin phần mềm sắp ra mắt khi ra mắt
Khi ra mắt bằng `--launch app.json`, trường tên, nhà phát triển, mô tả ngắn, mô tả và ảnh để trống trong `app.json` MUST lấy giá trị đã nạp lúc sắp ra mắt.

#### Scenario: app.json chỉ có thông tin còn thiếu
- **GIVEN** VietCell ở trạng thái sắp ra mắt, có mô tả và 2 ảnh
- **WHEN** quản trị viên ra mắt VietCell với `app.json` chỉ có `id`, `client_id`, `license`, `category`
- **THEN** `/store/vietcell` có tên, mô tả và 2 ảnh đã nạp lúc sắp ra mắt

### Requirement: Giữ ảnh khi phát hành phiên bản
Phát hành phiên bản mới của một app MUST NOT xóa hay đổi ảnh chụp màn hình đang có của app.

#### Scenario: Nhà phát triển phát hành bản mới
- **GIVEN** app "so-tay" đã lên kệ, có 3 ảnh
- **WHEN** người duyệt phát hành phiên bản 1.1.0 của "so-tay"
- **THEN** trang `/store/so-tay` vẫn có 3 ảnh đó
