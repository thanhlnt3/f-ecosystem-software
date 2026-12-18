# Spec Delta

## Purpose

Store là danh mục công khai các app con đã được duyệt, giúp người dùng tìm, đánh giá và chọn app để cài qua VietLauncher.

## ADDED Requirements

### Requirement: Chỉ hiện app đã duyệt
Danh mục SHALL chỉ hiện các phiên bản app đã qua kiểm duyệt (capability `app-review`) và đang ở trạng thái phát hành. App bị gỡ hoặc thu hồi MUST biến khỏi danh mục trong vòng 5 phút.

#### Scenario: App bị gỡ
- **WHEN** quản trị viên gỡ app "FakeCleaner" khỏi danh mục
- **THEN** sau tối đa 5 phút, app không còn xuất hiện trong kết quả tìm kiếm hay trang danh mục

### Requirement: Trang chi tiết app
Mỗi app SHALL có trang chi tiết gồm tên, nhà phát triển (kèm dấu "Đã xác minh" nếu có), mô tả, ảnh chụp màn hình, phiên bản và ngày cập nhật, hệ điều hành hỗ trợ, dung lượng, scope dữ liệu app yêu cầu cùng mục đích, license, liên kết chính sách quyền riêng tư, và lịch sử thay đổi.

#### Scenario: Xem scope dữ liệu trước khi cài
- **WHEN** người dùng mở trang chi tiết của SoundLab
- **THEN** trang liệt kê "Tên và ảnh đại diện (bắt buộc): hiển thị trên bản nhạc bạn chia sẻ" trước nút Cài

### Requirement: Tìm kiếm và lọc
Danh mục SHALL tìm được theo tên, mô tả và nhà phát triển, không phân biệt dấu tiếng Việt và hoa thường, và lọc được theo danh mục, hệ điều hành, miễn phí hay trả phí, và nhà phát triển đã xác minh.

#### Scenario: Tìm không dấu
- **GIVEN** có app tên "Sổ tay Học tập"
- **WHEN** người dùng tìm "so tay hoc tap"
- **THEN** app đó có trong kết quả

### Requirement: Đánh giá và nhận xét
Chỉ người dùng đã cài app SHALL được chấm điểm từ 1 đến 5 sao và viết nhận xét. Nhà phát triển MUST trả lời được nhận xét. Nhận xét vi phạm chính sách MUST bị ẩn sau khi quản trị viên xác nhận báo cáo.

#### Scenario: Chưa cài app
- **WHEN** người dùng chưa từng cài SoundLab bấm Viết nhận xét
- **THEN** nền tảng báo "Bạn cần cài app trước khi đánh giá"

#### Scenario: Nhà phát triển trả lời
- **WHEN** nhà phát triển trả lời một nhận xét 2 sao
- **THEN** câu trả lời hiện ngay dưới nhận xét, có nhãn "Nhà phát triển"

### Requirement: Báo cáo vi phạm
Mọi người dùng đã đăng nhập SHALL báo cáo được một app hoặc một nhận xét kèm lý do (mã độc, lừa đảo, vi phạm bản quyền, nội dung không phù hợp, khác). Báo cáo MUST vào hàng chờ của quản trị viên, và người báo cáo MUST nhận được kết quả xử lý.

#### Scenario: Báo cáo vi phạm bản quyền
- **WHEN** người dùng báo cáo app "PhotoKlone" vi phạm bản quyền kèm mô tả
- **THEN** báo cáo xuất hiện trong hàng chờ quản trị, và người báo cáo nhận email khi báo cáo được xử lý

### Requirement: App có sẵn của nền tảng
Danh mục SHALL đánh dấu các app do chính V-Eco phát triển (gồm VietBuilder) bằng nhãn "Của V-Eco". Các app này MUST đi qua cùng quy trình kiểm duyệt và hiện cùng thông tin như app của bên thứ ba.

#### Scenario: Nhãn app của nền tảng
- **WHEN** người dùng xem trang chi tiết của VietBuilder
- **THEN** trang có nhãn "Của V-Eco" và vẫn hiện đầy đủ scope dữ liệu cùng chính sách quyền riêng tư

### Requirement: Phần mềm sắp ra mắt
Danh mục SHALL lưu được phần mềm chưa phát hành ở trạng thái "sắp ra mắt", gồm tên, câu giới thiệu, thứ tự ưu tiên, màu logo và danh sách tính năng dự kiến. Danh sách tính năng MUST viết trong phần mô tả theo quy ước: dòng `## Tên nhóm` mở một nhóm, dòng `- Tính năng: mô tả` là một tính năng (mô tả có thể bỏ trống); mô tả MUST NOT chứa HTML.

#### Scenario: Trang giới thiệu phần mềm sắp ra mắt
- **GIVEN** VietBrowser ở trạng thái sắp ra mắt, mô tả có nhóm "Riêng tư và bảo mật" với tính năng "Quản lý quyền từng trang: Camera, micro, vị trí"
- **WHEN** khách mở trang giới thiệu VietBrowser
- **THEN** trang hiện nhãn "Sắp ra mắt", logo, nhóm "Riêng tư và bảo mật" với tên tính năng và mô tả của nó, cùng liên kết tới các phần mềm sắp ra mắt khác

### Requirement: Nơi hiện phần mềm sắp ra mắt
Phần mềm sắp ra mắt MUST hiện ở trang chủ (lưới logo và phần ứng dụng nổi bật), ở trang danh sách "Sắp ra mắt" (theo thứ tự ưu tiên, có số tính năng dự kiến), ở trang giới thiệu riêng, và trong danh sách Store trên web sau các app đã phát hành, kèm nhãn "Sắp ra mắt" và dẫn tới trang giới thiệu. Khi lọc Store theo nhóm, hệ điều hành hoặc giá, phần mềm sắp ra mắt không hiện vì chưa có các thông tin đó.

#### Scenario: Phần mềm sắp ra mắt trong Store có nhãn
- **GIVEN** VietBrowser ở trạng thái sắp ra mắt
- **WHEN** khách tìm "quan ly quyen" trong Store trên web
- **THEN** thẻ VietBrowser hiện sau các app đã phát hành, có nhãn "Sắp ra mắt", không có giá và điểm đánh giá, và dẫn tới trang giới thiệu VietBrowser

### Requirement: Phần mềm sắp ra mắt chưa cài được
Phần mềm sắp ra mắt MUST NOT có trang chi tiết Store, MUST NOT mua hay cài được, và MUST NOT có trong danh mục mà launcher đọc (API) cho tới khi được phát hành.

#### Scenario: Phần mềm sắp ra mắt không cài được
- **GIVEN** VietBrowser ở trạng thái sắp ra mắt
- **WHEN** launcher đọc danh mục, mở trang chi tiết Store của VietBrowser hoặc báo đã cài VietBrowser
- **THEN** danh mục của launcher không có VietBrowser, trang chi tiết Store trả "không tìm thấy" và lượt cài không được ghi nhận

### Requirement: Ảnh chụp màn hình của phần mềm sắp ra mắt
Trang giới thiệu phần mềm sắp ra mắt SHALL có khu ảnh chụp màn hình (tối đa 8 ảnh PNG, JPEG hoặc WebP, mỗi ảnh tối đa 2 MB, cạnh dài tối đa 4096 pixel); ảnh MUST được phục vụ từ chính nền tảng, không nhúng từ trang ngoài, và MUST được nhận dạng theo nội dung tệp chứ không theo đuôi tệp. Khi chưa có ảnh, trang MUST hiện chỗ dành sẵn kèm lời báo ảnh sẽ được cập nhật.

#### Scenario: Xem ảnh chụp màn hình
- **GIVEN** VietWord ở trạng thái sắp ra mắt, có 3 ảnh chụp màn hình
- **WHEN** khách mở trang giới thiệu VietWord và chọn ảnh thứ hai
- **THEN** ảnh mở phóng to, ghi "2 / 3"; phím mũi tên chuyển ảnh, phím Esc đóng và trả tiêu điểm về ảnh đã chọn

#### Scenario: Ảnh không hợp lệ
- **WHEN** quản trị viên nạp một tệp SVG hoặc GIF làm ảnh chụp màn hình
- **THEN** lệnh nạp báo lỗi và ảnh đang có của phần mềm vẫn giữ nguyên

### Requirement: Nạp lại phần mềm sắp ra mắt
Nạp lại dữ liệu phần mềm sắp ra mắt MUST NOT ghi đè app đã phát hành.

#### Scenario: Nạp lại không ghi đè app đã phát hành
- **GIVEN** app "vietpdf" đã phát hành trong Store
- **WHEN** quản trị viên nạp lại danh sách sắp ra mắt có "vietpdf"
- **THEN** lệnh nạp báo lỗi và app "vietpdf" vẫn ở trạng thái đã phát hành
