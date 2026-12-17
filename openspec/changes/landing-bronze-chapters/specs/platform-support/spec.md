## ADDED Requirements

### Requirement: Trang chào theo bố cục chương
Trang chào khi chưa đăng nhập SHALL theo phương án "Bản sắc Việt" (`docs/design/landing-variants/c-ban-sac.html`): màn đầu có trống đồng màu đồng, tiêu đề và ô tìm kiếm; sau đó các chương đánh số, chương 01 là ứng dụng nổi bật.

Ứng dụng nổi bật SHALL hiện dạng carousel, mỗi app một slide. Carousel:
- MUST tự chuyển sau mỗi 2 giây và chạy thành vòng: từ slide cuối sang slide đầu là một bước trượt tới, không cuộn ngược;
- MUST dừng khi con trỏ ở trên dải slide hoặc khi tiêu điểm bàn phím ở trong carousel, và chạy lại khi rời đi;
- MUST có nút tạm dừng, nút trước, nút sau, điều khiển được bằng phím mũi tên;
- MUST không tự chuyển khi trình duyệt đặt `prefers-reduced-motion: reduce`;
- MUST để mọi slide đọc và bấm được khi tắt JavaScript.

Slide của app sắp ra mắt có ảnh chụp màn hình ở vị trí 0 SHALL dùng ảnh đó làm nền, có lớp bóng mờ sau chữ để chữ đạt tương phản 4.5:1; slide không có ảnh dùng nền đồng có hoa văn trống.

Khi người dùng cuộn tới một chương, các phần của chương SHALL hiện lần lượt. Khi `prefers-reduced-motion: reduce` hoặc tắt JavaScript, mọi phần MUST hiện ngay ở vị trí cuối.

#### Scenario: Carousel tự chuyển và chạy vòng
- **GIVEN** trang chào có 8 phần mềm sắp ra mắt
- **WHEN** người dùng mở trang và không rê chuột vào carousel
- **THEN** bộ đếm đi từ 01 tới 09 rồi về 01, mỗi bước khoảng 2 giây, và dải slide không cuộn ngược về đầu

#### Scenario: Rê chuột vào sản phẩm thì dừng
- **WHEN** người dùng rê chuột vào slide đang hiện
- **THEN** carousel đứng yên tới khi con trỏ rời dải slide; rê chuột vào thanh điều khiển không làm dừng

#### Scenario: Ảnh sản phẩm làm nền slide
- **GIVEN** VietCalendar có ảnh chụp màn hình ở vị trí 0, VietMail không có ảnh
- **WHEN** người dùng xem carousel
- **THEN** slide VietCalendar có nền là `/upcoming/vietcalendar/shots/0`, slide VietMail có nền đồng

#### Scenario: Giảm chuyển động
- **GIVEN** trình duyệt đặt `prefers-reduced-motion: reduce`
- **WHEN** người dùng mở trang chào và cuộn xuống
- **THEN** carousel không tự chuyển và mọi chương hiện ngay, không có hiệu ứng xuất hiện

### Requirement: Màu nhấn cam của web
Màu nhấn của web SHALL là cam: nút chính nền `#C7520B` chữ trắng ở cả chủ đề sáng và tối; chữ và liên kết màu nhấn `#B44A08` ở chủ đề sáng, `#FF9A57` ở chủ đề tối. Màu `#F37021` MUST chỉ dùng để trang trí, không làm nền cho chữ. Logo VietSoft không đổi màu.

#### Scenario: Nút chính màu cam
- **WHEN** người dùng mở trang chào ở chủ đề sáng
- **THEN** nút "Tìm ứng dụng" có nền `#C7520B` và chữ trắng
