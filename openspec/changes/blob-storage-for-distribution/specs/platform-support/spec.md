# Spec Delta

## Purpose

Bổ sung cho capability `platform-support`: kho phân phối (TUF) và gói F-Store được lưu trên Azure
Blob Storage thay vì đĩa của máy chủ.

## ADDED Requirements

### Requirement: Kho phân phối trên Blob Storage
Ở môi trường dev và production, kho phân phối đã ký (metadata TUF và gói đã phát hành) SHALL được lưu
trong một container Blob riêng tư, không trên đĩa của máy chủ. Launcher SHALL tiếp tục đọc kho qua
`https://<máy chủ>/tuf/` mà không cần thay đổi hay thông tin xác thực nào. Khóa ký MUST không được
tải lên Blob.

#### Scenario: Launcher đồng bộ qua máy chủ
- **GIVEN** kho phân phối nằm trong container Blob riêng tư `tuf`
- **WHEN** launcher gọi `GET https://<máy chủ>/tuf/metadata/timestamp.json` rồi tải một target
- **THEN** máy chủ trả đúng nội dung đang lưu trên Blob, và launcher đồng bộ, cài app như trước

#### Scenario: Đọc ẩn danh trực tiếp bị từ chối
- **WHEN** một người gọi thẳng địa chỉ Blob của container `tuf` mà không có SAS
- **THEN** Blob trả lỗi và không lộ nội dung

#### Scenario: Khóa ký không rời máy chủ
- **WHEN** liệt kê mọi blob trong container `tuf` sau khi phát hành và ký lại
- **THEN** không có blob nào chứa khóa riêng

### Requirement: Thứ tự ghi kho phân phối trên Blob Storage
Máy chủ MUST ghi một lần ký theo thứ tự: target, metadata targets, metadata snapshot, rồi
`timestamp.json` sau cùng, để launcher đọc giữa chừng chỉ thấy một bộ metadata nhất quán. Mọi lần ghi
kho SHALL đi qua hàng đợi ký (yêu cầu "Hàng đợi ký kho phân phối").

#### Scenario: Phát hành bị ngắt giữa chừng
- **GIVEN** một lần phát hành đã tải lên target và metadata targets mới
- **WHEN** lần phát hành dừng trước khi tải `timestamp.json`
- **THEN** launcher đồng bộ sau đó vẫn xác minh được kho và thấy danh sách app như trước lần phát hành

### Requirement: Hàng đợi ký kho phân phối
Mọi yêu cầu ghi kho phân phối (phát hành, thu hồi, gỡ app, đặt logo, ký lại định kỳ, phát hành bản
VietLauncher) SHALL được ghi vào một hàng đợi trong cơ sở dữ liệu và được một bộ xử lý duy nhất của máy
chủ ký lần lượt theo thứ tự nhận. Yêu cầu MUST không bị từ chối vì kho đang được ký.

#### Scenario: Nhiều yêu cầu ký cùng lúc
- **WHEN** nhà phát triển phát hành một phiên bản trong lúc máy chủ đang ký lại định kỳ
- **THEN** cả hai yêu cầu được nhận và được ký lần lượt, không yêu cầu nào báo lỗi vì kho đang bận
- **AND** kho sau đó xác minh được và có phiên bản mới

#### Scenario: Phát hành bản VietLauncher qua hàng đợi
- **WHEN** đội vận hành chạy `deploy/publish-launcher.sh 1.23.0`
- **THEN** script đưa yêu cầu vào hàng đợi, chờ kết quả, và in "đã phát hành" hoặc lỗi của yêu cầu

### Requirement: Thử lại yêu cầu ký bị lỗi
Yêu cầu lỗi trong hàng đợi ký kho phân phối SHALL được thử lại tự động và không bị bỏ; sau 3 lần lỗi
liên tiếp, quản trị viên SHALL nhận cảnh báo.

#### Scenario: Không kết nối được Blob
- **GIVEN** Blob Storage không trả lời
- **WHEN** bộ xử lý hàng đợi ký một lần phát hành
- **THEN** yêu cầu ở lại hàng đợi và được thử lại tự động, kho trên Blob giữ nguyên
- **AND** sau 3 lần lỗi liên tiếp quản trị viên nhận cảnh báo
- **AND** khi Blob trả lời lại, phiên bản được phát hành mà nhà phát triển không phải bấm lại

### Requirement: Trạng thái phiên bản chờ ký
Phiên bản đang chờ trong hàng đợi ký kho phân phối SHALL hiện trạng thái "Đang phát hành" cho nhà phát
triển.

#### Scenario: Phát hành chờ ký
- **WHEN** nhà phát triển bấm Phát hành
- **THEN** phiên bản hiện "Đang phát hành" cho tới khi được ký, rồi chuyển sang "Đã phát hành"

### Requirement: Thao tác dùng khóa root ngoại tuyến
Thao tác dùng khóa root ngoại tuyến (tạo kho, xoay khóa) SHALL chạy bằng lệnh của đội vận hành, không
chạy đồng thời với bộ xử lý hàng đợi ký kho phân phối.

#### Scenario: Xoay khóa khi hàng đợi đang chạy
- **GIVEN** bộ xử lý hàng đợi đang ký
- **WHEN** đội vận hành chạy lệnh xoay khóa
- **THEN** lệnh chờ bộ xử lý ký xong rồi mới chạy, và bộ xử lý không ký gì trong lúc lệnh chạy

### Requirement: Gói F-Store trên Blob Storage
Ở môi trường dev và production, gói nhà phát triển nộp SHALL được ghi thẳng vào container `downloads`
theo đường dẫn `<app>/<phiên bản>/<app>-<phiên bản>-<nền tảng>.zip`. Mã nguồn nộp kèm, tệp của đơn
xây app và tệp đính kèm chat SHALL được ghi vào một container riêng tư khác. Các container này MUST
không cho đọc ẩn danh. Tệp tạm trên đĩa máy chủ MUST bị xóa khi xử lý xong.

#### Scenario: Nộp bằng CLI
- **WHEN** chạy `v-dev publish` cho app `app-a` 1.0.0, nền tảng `windows-x64`
- **THEN** Blob có `downloads/app-a/1.0.0/app-a-1.0.0-windows-x64.zip` đúng SHA-256 đã khai báo
- **AND** đĩa máy chủ không còn bản nào của gói đó

#### Scenario: Tải lên bị ngắt
- **WHEN** kết nối bị ngắt khi đang tải gói lên
- **THEN** không có gói dở dang nào được coi là gói của phiên bản, và nhà phát triển tải lại được

#### Scenario: App id trùng thư mục của nền tảng
- **WHEN** nhà phát triển đăng ký app với id `f-launcher` hoặc `f-devkit`
- **THEN** việc đăng ký bị từ chối vì id dành cho bản dựng của nền tảng

#### Scenario: Tệp riêng tư không nằm cạnh bản tải về
- **WHEN** nhà phát triển nộp kèm mã nguồn, hoặc khách hàng gửi tệp trong đơn xây app
- **THEN** các tệp đó nằm trong container riêng tư, không nằm trong `downloads`

### Requirement: Kiểm tra và phát hành gói F-Store từ Blob Storage
Ở môi trường dev và production, kiểm tra tự động và kiểm tra lại định kỳ SHALL đọc gói từ Blob. Phát
hành SHALL chép gói sang kho phân phối bằng thao tác chép phía Blob.

#### Scenario: Kiểm tra tự động đọc từ Blob
- **GIVEN** gói đã nộp chứa mẫu EICAR
- **WHEN** kiểm tra tự động chạy
- **THEN** phiên bản bị chặn với kết quả mã độc như khi gói nằm trên đĩa

#### Scenario: Phát hành không tải gói qua máy chủ
- **WHEN** nhà phát triển phát hành một phiên bản đã duyệt
- **THEN** target trong container `tuf` có cùng SHA-256 với gói trong `downloads`, và máy chủ không tải gói về

### Requirement: Chọn nơi lưu bằng cấu hình
Nơi lưu kho phân phối và gói SHALL được chọn bằng cấu hình: thư mục trên đĩa hoặc Blob Storage.
Thư mục trên đĩa SHALL là mặc định khi chạy ở máy dev và trong test. Ở production, máy chủ MUST
không khởi động nếu chọn Blob mà thiếu thông tin kết nối. Máy chủ MUST không giữ khóa tài khoản lưu
trữ: nó dùng SAS ngắn hạn theo từng container, được làm mới tự động; quản trị viên SHALL được cảnh
báo khi SAS sắp hết hạn mà chưa được làm mới.

#### Scenario: Máy dev không cấu hình Blob
- **WHEN** máy chủ chạy ở máy dev không có cấu hình Blob
- **THEN** kho phân phối và gói nằm trong thư mục trên đĩa như trước

#### Scenario: Production thiếu thông tin kết nối
- **GIVEN** cấu hình chọn Blob ở production nhưng không có địa chỉ Blob hay SAS còn hạn
- **WHEN** máy chủ khởi động
- **THEN** máy chủ dừng với thông báo nêu biến còn thiếu

#### Scenario: SAS không được làm mới
- **GIVEN** bộ làm mới SAS đã dừng
- **WHEN** SAS của một container còn dưới 1 giờ
- **THEN** quản trị viên nhận đúng một cảnh báo
- **AND** khi SAS đã hết hạn, yêu cầu ký nằm lại hàng đợi và chạy tiếp khi có SAS mới

### Requirement: Chuyển dữ liệu lên Blob Storage
Đội vận hành SHALL có lệnh chép kho phân phối và gói hiện có từ đĩa lên Blob, kiểm SHA-256 từng tệp,
và chạy lại an toàn. Sau khi chuyển, kho trên Blob MUST xác minh được bằng `veco-tuf status`.

#### Scenario: Chuyển kho đang dùng
- **GIVEN** máy chủ dev có kho TUF và gói VietBuilder 0.6.0 trên đĩa
- **WHEN** đội vận hành chạy lệnh chuyển rồi đổi cấu hình sang Blob
- **THEN** `veco-tuf status` trên Blob báo xác minh OK với cùng target, và launcher đã cài vẫn đồng bộ và cài được VietBuilder

#### Scenario: Chạy lại lệnh chuyển
- **WHEN** chạy lệnh chuyển lần thứ hai
- **THEN** tệp đã có và đúng SHA-256 được bỏ qua, không tệp nào bị ghi đè sai
