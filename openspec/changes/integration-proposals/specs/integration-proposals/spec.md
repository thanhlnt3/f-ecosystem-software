# Spec Delta

## Purpose

Capability `integration-proposals`: lập trình viên và công ty phát triển phần mềm đề xuất tích hợp app vào V-Eco; người duyệt tích hợp quét, kiểm tra vi phạm và quyết định.

## ADDED Requirements

### Requirement: Ai gửi được đề xuất
Thành viên `owner`, `admin` hoặc `developer` của một tài khoản nhà phát triển cá nhân hoặc công ty, đã chấp nhận Thỏa thuận nhà phát triển và không bị tạm khóa, SHALL gửi được đề xuất tích hợp ở `/developer/integrations` với tên app, mã app, tóm tắt, mô tả, trang web, giấy phép, loại app và địa chỉ chuyển hướng OAuth. Thành viên `viewer` MUST chỉ xem được. Tài khoản đã có 5 đề xuất đang mở MUST không gửi thêm được.

#### Scenario: Viewer không gửi được
- **GIVEN** thành viên `viewer`
- **WHEN** họ gửi biểu mẫu đề xuất
- **THEN** máy chủ trả 403 và không tạo đề xuất

#### Scenario: Quá 5 đề xuất mở
- **GIVEN** tài khoản có 5 đề xuất đang mở
- **WHEN** thành viên gửi đề xuất thứ sáu
- **THEN** biểu mẫu báo "Tài khoản đã có 5 đề xuất đang mở" và không tạo đề xuất

### Requirement: Nguồn mã của đề xuất
Mỗi đề xuất SHALL có đúng một nguồn mã: repo công khai `https://github.com/<chủ>/<repo>` hoặc `https://gitlab.com/<nhóm>[/<nhóm con>…]/<project>` kèm commit 40 ký tự hex, hoặc tệp zip tối đa 200 MB. Hệ thống MUST từ chối repo ở máy chủ khác, commit không đủ 40 ký tự hex và tệp không phải zip hợp lệ.

#### Scenario: Gửi bằng repo GitLab
- **GIVEN** thành viên `developer` của tài khoản công ty đã chấp nhận thỏa thuận
- **WHEN** họ gửi đề xuất với repo `https://gitlab.com/acme/tools/notes` và một commit 40 hex
- **THEN** đề xuất được tạo với trạng thái "Đã gửi", trạng thái quét "Đang chờ quét"

#### Scenario: Repo ở máy chủ khác
- **WHEN** người dùng gửi repo `https://bitbucket.org/acme/notes`
- **THEN** biểu mẫu báo "Chỉ nhận repo công khai trên github.com hoặc gitlab.com" và không tạo đề xuất

### Requirement: Quét đề xuất
Worker nền SHALL tải mã nguồn của đề xuất (chỉ gửi ra ngoài tên repo và commit) và quét bằng `feco-codescan` có tra OSV.dev. Lỗi mạng, HTTP 429 hoặc 5xx SHALL được thử lại sau 10 phút, tối đa 5 lần. Repo không tải được (riêng tư, commit không tồn tại) hoặc zip hỏng SHALL làm quét thất bại với lý do hiện cho người đề xuất. Mã nguồn git tải về MUST bị xóa sau khi quét. Quét xong, đề xuất SHALL chuyển "Đang duyệt".

#### Scenario: Repo riêng tư
- **GIVEN** đề xuất trỏ tới repo GitHub trả HTTP 404
- **WHEN** worker quét
- **THEN** trạng thái quét là "Quét thất bại" với lý do "repo phải công khai và commit phải tồn tại", và người đề xuất gửi lại được nguồn mới

#### Scenario: Máy chủ GitLab tạm lỗi
- **GIVEN** máy chủ GitLab trả HTTP 503
- **WHEN** worker quét
- **THEN** đề xuất vẫn "Đang chờ quét" và được thử lại sau 10 phút

### Requirement: Kiểm tra vi phạm trong mã nguồn
Sau khi quét, các mục `secrets`, `vulnerabilities` và `suspicious` SHALL ở mức "Chặn" khi có phát hiện `critical` cùng loại, "Cần xem" khi có `high` (và khi không tra được OSV với `vulnerabilities`), còn lại "Đạt". Báo cáo và kết quả kiểm tra MUST che bí mật, chỉ giữ 4 ký tự đầu.

#### Scenario: Token lộ bị chặn
- **GIVEN** mã nguồn có token GitHub thật
- **WHEN** quét xong
- **THEN** mục `secrets` ở mức "Chặn", báo cáo ghi luật, tệp và dòng, chỉ hiện 4 ký tự đầu của token

### Requirement: Kiểm tra giấy phép
Mục `license` SHALL ở mức "Chặn" khi giấy phép khai hoặc tìm thấy là GPL, LGPL, AGPL hoặc SSPL; "Cần xem" khi giấy phép tìm thấy lệch giấy phép khai, hoặc khai giấy phép mở mà không tìm thấy tệp giấy phép; "Đạt" khi nằm trong danh sách cho phép của dự án hoặc khai `Proprietary`.

#### Scenario: Giấy phép GPL bị chặn
- **GIVEN** đề xuất khai `MIT` nhưng thư mục gốc có tệp `COPYING` là GPL-3.0
- **WHEN** quét xong
- **THEN** mục `license` ở mức "Chặn" với thông điệp nêu GPL-3.0 và tệp `COPYING`

### Requirement: Kiểm tra mã app và tên
Mục `app_id` SHALL ở mức "Chặn" khi mã app không hợp lệ, đã có app dùng, hoặc nằm trong đề xuất đang mở của tài khoản khác. Mục `name` SHALL ở mức "Chặn" khi tên dùng thương hiệu V-Eco (V-Eco, V-Store, VietLauncher, VietBuilder, V-Coin, không phân biệt hoa thường và dấu), và "Cần xem" khi trùng tên app trong kho. Cả hai mục MUST được kiểm lại lúc duyệt.

#### Scenario: Giả mạo thương hiệu
- **WHEN** tài khoản bên ngoài đề xuất app tên "V-Store Pro"
- **THEN** mục `name` ở mức "Chặn"

### Requirement: Hàng chờ duyệt tích hợp
Bảng quản trị SHALL có trang "Đề xuất tích hợp" (`/admin/integrations`) cho vai trò `integration_reviewer`, liệt kê đề xuất theo trạng thái, có tìm kiếm, và trang chi tiết gồm thông tin app, người đề xuất, nguồn mã, báo cáo quét, kết quả kiểm tra vi phạm, danh sách kiểm tra tay và lịch sử. Người duyệt SHALL quét lại được. Admin không có vai trò này MUST nhận 403.

#### Scenario: Người không có vai trò
- **GIVEN** admin chỉ có vai trò `finance`
- **WHEN** họ mở `/admin/integrations`
- **THEN** máy chủ trả 403 và ghi audit `admin.forbidden`

### Requirement: Điều kiện duyệt
Duyệt MUST bị từ chối khi còn mục "Chặn", khi có phát hiện `high` chưa được xác nhận kèm lý do, khi chưa đánh dấu đủ bốn mục kiểm tra tay (nội dung hợp pháp, đúng mô tả, quyền riêng tư, thương hiệu), hoặc khi người duyệt là thành viên của tài khoản đề xuất.

#### Scenario: Còn vi phạm chặn
- **GIVEN** mục `secrets` ở mức "Chặn"
- **WHEN** người duyệt gửi yêu cầu duyệt
- **THEN** máy chủ từ chối với thông báo "Còn vi phạm chặn: secrets" và đề xuất không đổi

### Requirement: Duyệt tạo app
Duyệt SHALL tạo app và OAuth client thuộc tài khoản người đề xuất trong một bước; nếu không tạo được OAuth client thì đề xuất MUST giữ nguyên trạng thái. Người gửi đề xuất SHALL nhận thông báo và email.

#### Scenario: Duyệt tạo app
- **GIVEN** đề xuất đang duyệt, không có mục "Chặn", phát hiện `high` đã xác nhận, đủ bốn mục kiểm tra tay
- **WHEN** người duyệt bấm "Duyệt"
- **THEN** đề xuất "Đã duyệt", app với mã app đề xuất xuất hiện trong Developer Portal của tài khoản người đề xuất, và người gửi nhận email "Đề xuất tích hợp đã được duyệt"

### Requirement: Yêu cầu sửa và từ chối
Người duyệt SHALL yêu cầu sửa (bắt buộc ghi chú) hoặc từ chối (bắt buộc lý do) đề xuất đang duyệt. Khi người đề xuất sửa xong, đề xuất SHALL quay lại "Đã gửi", được quét lại, và các xác nhận cũ MUST bị xóa. Mọi quyết định SHALL được ghi lịch sử và audit, kèm thông báo và email cho người gửi.

#### Scenario: Yêu cầu sửa rồi gửi lại
- **GIVEN** người duyệt yêu cầu sửa với ghi chú "Xóa khóa trong config.ts"
- **WHEN** người đề xuất gửi commit mới
- **THEN** đề xuất quay lại "Đã gửi", được quét lại, và các xác nhận cũ bị xóa

### Requirement: Người đề xuất theo dõi đề xuất
Người đề xuất SHALL xem trạng thái, báo cáo quét, kết quả kiểm tra vi phạm, ghi chú gửi cho họ và lịch sử của đề xuất thuộc tài khoản mình, và rút được đề xuất còn mở. Ghi chú nội bộ của người duyệt MUST không hiện cho người đề xuất. Thành viên tài khoản khác MUST không xem được đề xuất.

#### Scenario: Tài khoản khác
- **WHEN** thành viên của tài khoản B mở đề xuất của tài khoản A
- **THEN** máy chủ trả 404
