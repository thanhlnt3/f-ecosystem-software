# Spec Delta

## Purpose

Quản trị nền tảng thêm app vào Cửa hàng và phát hành phiên bản mới của app từ bảng quản trị, trên dev rồi trên prod.

## ADDED Requirements

### Requirement: Thêm app vào Cửa hàng
Trang `/manage-apps` SHALL cho Người duyệt thêm app bằng hộp thoại gồm tên, mã app, logo, liên kết GitHub, token GitHub (chỉ cho repo riêng tư), mô tả ngắn, mô tả, nhà phát triển, giấy phép, danh mục và giá. App mới MUST ở trạng thái "Sắp ra mắt" cho tới khi phiên bản đầu được ký. Token MUST được mã hóa khi lưu và không hiện lại.

#### Scenario: Thêm app mới
- **WHEN** Người duyệt gửi hộp thoại với dữ liệu hợp lệ
- **THEN** app có trong danh mục ở trạng thái "Sắp ra mắt" với logo đã tải lên, có OAuth client và liên kết GitHub
- **AND** nhật ký kiểm toán ghi người thêm

#### Scenario: Dữ liệu sai
- **WHEN** hộp thoại thiếu tên, mã app sai dạng hoặc đã có, logo không phải ảnh PNG, giá sai, hay repo không đọc được
- **THEN** app không được tạo và lỗi được báo ở đúng trường
- **AND** không còn OAuth client nào của lần gửi đó

#### Scenario: Repo riêng tư
- **WHEN** repo riêng tư được thêm mà không có token
- **THEN** hộp thoại báo không tìm thấy repo
- **AND** thêm lại với token đúng thì app được tạo và token lưu dạng mã hóa

### Requirement: Mục "Quản lý ứng dụng" trên header
Trang `/manage-apps` SHALL là một mục riêng trên header, chỉ hiện với Người duyệt. Người không có vai trò Người duyệt MUST bị từ chối. Phiên MUST đăng nhập bằng passkey hoặc khóa bảo mật, trừ máy dev đặt `FECO_ADMIN_PASSKEY_OPTIONAL=true`.

#### Scenario: Sai vai trò
- **WHEN** quản trị viên không có vai trò Người duyệt mở trang hoặc gửi biểu mẫu
- **THEN** máy chủ trả 403

#### Scenario: Lối vào
- **WHEN** Người duyệt đã đăng nhập mở một trang bất kỳ
- **THEN** header có mục "Quản lý ứng dụng"
- **AND** người dùng khác không thấy mục này

#### Scenario: Chưa đăng nhập bằng passkey
- **WHEN** Người duyệt đăng nhập bằng mật khẩu mở trang ở nơi bắt buộc passkey
- **THEN** trang hướng dẫn thêm passkey, không hiện app nào, và mọi biểu mẫu trả 403

### Requirement: Theo dõi phiên bản mới
Máy chủ SHALL kiểm GitHub Releases của mỗi app đã liên kết mỗi giờ một lần, và ngay khi Người duyệt bấm "Kiểm tra ngay". Máy chủ MUST chỉ chép vào nơi lưu gói các phiên bản mới hơn bản đang phát hành, hoặc nền tảng còn thiếu của chính bản đó, và MUST xóa gói chưa phát hành khi không còn cần. Release nháp MUST bị bỏ qua. Gói đã chép MUST NOT được tải lại.

#### Scenario: App đang có
- **WHEN** máy chủ đã triển khai khởi động và một trong 8 app VietSoft có trước trang này chưa có liên kết GitHub
- **THEN** liên kết được thêm sẵn, liên kết quản trị đã đặt giữ nguyên
- **AND** máy prod lấy bản từ dev thì không thêm liên kết

#### Scenario: Tìm thấy phiên bản mới
- **WHEN** nhóm app công bố release `v1.0.0` có tệp theo quy tắc đặt tên
- **THEN** lần kiểm sau chép các gói về và trang app liệt kê 1.0.0 là "Sẵn sàng", chưa phát hành

#### Scenario: Tên cũ của app hiện có
- **WHEN** một app có trước quy tắc công bố release theo tên cũ của nó
- **THEN** phiên bản và nền tảng vẫn được nhận đúng

#### Scenario: Dọn bản không phát hành
- **WHEN** 1.2.0 được phát hành trong khi 1.1.0 đã chép về nhưng chưa phát hành
- **THEN** lần kiểm sau bỏ 1.1.0 khỏi danh sách và xóa gói của nó

### Requirement: Kiểm gói và cảnh báo
Máy chủ SHALL kiểm mỗi gói trước khi cho phát hành: SHA-256, bố cục zip, tệp chạy đúng nền tảng, mã độc; và quét mã nguồn ở commit của tag. Trang app MUST hiện cảnh báo khi thiếu gói cho một nền tảng, tên tệp không theo quy tắc, gói lỗi, hoặc tệp trên GitHub đổi sau khi phát hành. Tệp đã phát hành MUST NOT bị thay.

#### Scenario: Thiếu gói cho một nền tảng
- **WHEN** release chỉ có gói Windows và macOS
- **THEN** trang hiện cảnh báo không có tệp cho Linux
- **AND** Windows và macOS vẫn phát hành được

#### Scenario: Tên tệp sai quy tắc
- **WHEN** release có tệp cài đặt với tên không theo quy tắc
- **THEN** trang liệt kê tên tệp đó là đã bỏ qua

#### Scenario: Gói là bộ cài
- **WHEN** zip chỉ chứa bộ cài đặt
- **THEN** gói ở trạng thái "Lỗi" với lý do và không phát hành được

#### Scenario: Mã nguồn có khóa bí mật
- **WHEN** mã nguồn ở commit của tag chứa khóa bí mật
- **THEN** trang cảnh báo kèm tên tệp và dòng, không hiện khóa
- **AND** phiên bản vẫn phát hành được

#### Scenario: Mã nguồn có dấu hiệu độc hại
- **WHEN** mã nguồn có đoạn mã độc hại (đào tiền ảo, tắt Windows Defender, ghi phím…)
- **THEN** phiên bản ở trạng thái "Bị chặn" và không phát hành được

#### Scenario: Tệp bị đổi sau khi phát hành
- **WHEN** tệp của phiên bản đã phát hành bị thay trên GitHub
- **THEN** trang cảnh báo và Cửa hàng vẫn phục vụ tệp đã phát hành

### Requirement: Chọn phiên bản để phát hành
Người duyệt SHALL phát hành một phiên bản bằng hộp thoại xác nhận, hiện các nền tảng, tệp mở app và ghi chú phát hành. Mỗi nền tảng sẵn sàng MUST được đưa vào hàng đợi ký; Cửa hàng và VietLauncher đổi khi ký xong. Bấm hai lần MUST chỉ phát hành một lần. Phiên bản thấp hơn bản đang phát hành, hoặc đã thu hồi, MUST NOT phát hành được.

#### Scenario: Phát hành phiên bản đầu tiên
- **WHEN** Người duyệt phát hành 1.0.0 của app "Sắp ra mắt"
- **THEN** app thành app đang niêm yết với 1.0.0 cho các nền tảng có gói khi ký xong
- **AND** nhật ký kiểm toán ghi người phát hành, phiên bản và nền tảng

#### Scenario: Gói thêm sau
- **WHEN** nhóm app thêm gói Linux vào release đã phát hành
- **THEN** Người duyệt phát hành thêm được Linux mà không đổi các nền tảng khác

#### Scenario: Không hạ phiên bản
- **WHEN** Người duyệt gửi yêu cầu phát hành phiên bản thấp hơn bản đang phát hành
- **THEN** yêu cầu bị từ chối

### Requirement: Prod phát hành từ dev
Khi đặt `FECO_APP_RELEASES_FROM`, máy chủ SHALL lấy phiên bản từ Cửa hàng ở địa chỉ đó thay cho GitHub, xác minh bằng metadata TUF đã ký, và chỉ liệt kê phiên bản đã phát hành ở đó. App chưa có trên máy chủ này MUST được liệt kê kèm nút "Nhập từ dev", mở hộp thoại điền sẵn thông tin.

#### Scenario: Máy prod chỉ thấy bản đã ở dev
- **WHEN** 1.0.0 đã chép về dev nhưng chưa phát hành ở dev
- **THEN** trang của prod không có 1.0.0
- **AND** sau khi 1.0.0 được phát hành ở dev, prod liệt kê nó và phát hành đúng tệp có cùng SHA-256

#### Scenario: Nhập app từ dev
- **WHEN** Người duyệt bấm "Nhập từ dev" cho một app chưa có ở prod
- **THEN** hộp thoại mở với tên, mô tả, nhà phát triển, giấy phép và logo lấy từ dev

#### Scenario: Cửa hàng dev không trả lời
- **WHEN** prod không đọc được Cửa hàng dev
- **THEN** trang báo lần kiểm gần nhất có lỗi và máy chủ thử lại ở lần kiểm sau
