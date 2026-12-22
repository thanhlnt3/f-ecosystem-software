## ADDED Requirements

### Requirement: Ra mắt phần mềm sắp ra mắt
Quản trị viên SHALL ra mắt phần mềm sắp ra mắt cùng lúc ký gói vào kho TUF bằng `veco-catalog tuf-enqueue publish ... --launch <app.json>` (`app.json` cùng định dạng `add-app`). Khi gói ký xong, trong cùng giao dịch đánh dấu yêu cầu hoàn tất, máy chủ SHALL ghi thông tin app, ghi phiên bản vừa ký là đã phát hành và chuyển phần mềm sang đã phát hành. Ký lỗi thì danh mục MUST NOT thay đổi. App đã phát hành thì chỉ ghi thông tin và phiên bản.

#### Scenario: Ra mắt cùng lúc ký gói
- **GIVEN** VietWord ở trạng thái sắp ra mắt, có 3 ảnh chụp màn hình
- **WHEN** quản trị viên chạy `veco-catalog tuf-enqueue publish --app vietword --version 1.0.0 --platform windows-x64 ... --launch vietword.json` (`client_id`, `license` hợp lệ, `screenshots` rỗng) và bộ xử lý ký xong
- **THEN** gói có trong TUF; VietWord có trang `/store/vietword` với 3 ảnh đó và phiên bản `1.0.0` `windows-x64`, mua và cài được, và không còn trong `/v1/upcoming` hay lưới sắp ra mắt ở trang chủ

#### Scenario: Ký lỗi thì không ra mắt
- **GIVEN** VietWord ở trạng thái sắp ra mắt, yêu cầu ký có `--launch` đã xếp
- **WHEN** bộ xử lý ký lỗi (ví dụ tệp khác SHA-256 đã khai)
- **THEN** yêu cầu ở trạng thái lỗi và VietWord vẫn ở trạng thái sắp ra mắt, không có phiên bản mới

#### Scenario: Ký thêm nền tảng sau khi ra mắt
- **GIVEN** VietWord đã ra mắt với bản `windows-x64`
- **WHEN** quản trị viên ký bản `macos-arm64` với `--launch vietword.json`
- **THEN** VietWord có thêm phiên bản `macos-arm64`, vẫn ở trạng thái đã phát hành

### Requirement: Kiểm điều kiện ra mắt khi xếp yêu cầu
Khi xếp yêu cầu có `--launch`, lệnh MUST từ chối, nêu rõ điều kiện sai, và MUST NOT xếp gì nếu: mã trong `app.json` khác `--app`; `client_id` hoặc `license` rỗng; app không có trong danh mục hoặc đã bị gỡ.

#### Scenario: Thiếu OAuth client hoặc giấy phép
- **GIVEN** VietCell ở trạng thái sắp ra mắt
- **WHEN** quản trị viên chạy `tuf-enqueue publish ... --launch vietcell.json` với `client_id` rỗng (hoặc `license` rỗng, hoặc mã trong tệp khác `--app`)
- **THEN** lệnh báo lỗi nêu rõ điều kiện, không xếp yêu cầu nào, VietCell vẫn ở trạng thái sắp ra mắt

#### Scenario: App đã bị gỡ
- **GIVEN** app "vietdemo" đã bị gỡ khỏi danh mục
- **WHEN** quản trị viên chạy `tuf-enqueue publish --app vietdemo ... --launch vietdemo.json`
- **THEN** lệnh báo app đã bị gỡ và không xếp yêu cầu nào

### Requirement: Phần mềm đã ra mắt trên web
Sau khi ra mắt, phần mềm SHALL hiện trong Store như app đã phát hành, giữ mã, và MUST NOT còn ở trang chủ (phần sắp ra mắt), trang "Sắp ra mắt" hay API phần mềm sắp ra mắt. `app.json` không khai báo ảnh thì Store SHALL dùng ảnh đã nạp lúc sắp ra mắt, phục vụ từ chính nền tảng. `/upcoming/{id}` SHALL chuyển hướng `308` tới `/store/{id}`.

#### Scenario: Liên kết cũ tới trang giới thiệu
- **GIVEN** VietWord đã ra mắt
- **WHEN** khách mở `/upcoming/vietword`
- **THEN** máy chủ trả `308` tới `/store/vietword`; `/upcoming/khong-co` vẫn trả "không tìm thấy"

### Requirement: Ẩn mục "Sắp ra mắt" trên header khi không còn phần mềm nào
Header của web (thanh menu chính và menu thu gọn) SHALL chỉ có mục "Sắp ra mắt" khi danh mục còn ít nhất một phần mềm ở trạng thái sắp ra mắt. Khi phần mềm cuối cùng được ra mắt (hay danh sách trống), mục này MUST biến khỏi header trong vòng 1 phút, kể cả khi thay đổi đến từ một tiến trình khác (`veco-catalog`). Khi chưa đọc được danh mục (máy chủ vừa khởi động, CSDL lỗi), header SHALL giữ mục này. Trang `/upcoming` vẫn mở được bằng đường dẫn.

#### Scenario: Không còn phần mềm sắp ra mắt
- **GIVEN** danh mục không còn phần mềm nào ở trạng thái sắp ra mắt
- **WHEN** khách mở một trang bất kỳ của web
- **THEN** header không có liên kết `/upcoming` ở menu chính lẫn menu thu gọn

#### Scenario: Còn phần mềm sắp ra mắt
- **GIVEN** VietCell ở trạng thái sắp ra mắt
- **WHEN** khách mở một trang bất kỳ của web
- **THEN** header có mục "Sắp ra mắt" trỏ tới `/upcoming`
