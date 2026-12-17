# Spec Delta

## Purpose

Thay 10 phong cách và màu nhấn của web bằng design system VietSoft, lấy từ bản thiết kế đã duyệt ở `docs/design/template/`.

## MODIFIED Requirements

### Requirement: Tùy chỉnh giao diện web
Trang Giao diện (`/preferences`) SHALL cho người dùng chọn:
- ngôn ngữ;
- chủ đề: theo hệ thống, sáng hoặc tối;
- mật độ: thường hoặc gọn;
- cỡ chữ: 90–125%.

Trang MUST không còn chọn phong cách hay màu nhấn. Tùy chỉnh MUST lưu trên trình duyệt (cookie `feco_ui`) và áp ngay từ lần vẽ đầu của mọi trang, không cần JavaScript. Giá trị lạ hoặc hỏng MUST về mặc định. Trường `style` và `accent` trong cookie cũ MUST bị bỏ qua, các trường khác MUST giữ nguyên.

#### Scenario: Đổi sang chủ đề tối
- **WHEN** người dùng chọn chủ đề "Tối" ở trang Giao diện rồi lưu
- **THEN** trang tiếp theo có thẻ `<html>` mang `data-theme="dark"` và dùng token tối của VietSoft (nền `#0E0C29`)

#### Scenario: Cookie cũ có phong cách và màu nhấn
- **GIVEN** cookie `feco_ui` là `theme=dark&accent=orange&style=starry_night&size=110`
- **WHEN** người dùng mở một trang
- **THEN** trang dùng chủ đề tối, cỡ chữ 110% và giao diện VietSoft. Thẻ `<html>` không có `data-style`

#### Scenario: Cookie hỏng
- **GIVEN** cookie `feco_ui` có `theme=khong-ton-tai&size=900`
- **WHEN** người dùng mở một trang
- **THEN** trang dùng chủ đề theo hệ thống và cỡ chữ 125%

### Requirement: Bảng màu chung và đọc được
VietLauncher, VietBuilder, ứng dụng điện thoại và trang web SHALL dùng chung một bộ token màu VietSoft (sáng và tối) định nghĩa trong `feco-core`. Mọi cặp màu MUST đạt độ tương phản WCAG 2.1 ở cả hai chủ đề:
- chữ trên nền và trên thẻ: ít nhất 4,5:1;
- chữ mờ: ít nhất 4,5:1 cho chữ thường, 3:1 cho chữ từ 18px đậm trở lên;
- chữ trên nút có nền màu: ít nhất 4,5:1;
- viền ô nhập và vòng focus so với nền: ít nhất 3:1.

#### Scenario: CSS khớp token
- **WHEN** kiểm thử tự động so `/ui.css` của web với token trong `feco-core`
- **THEN** mọi màu nền, chữ, viền, nút và trạng thái trùng khớp ở cả chủ đề sáng và tối

#### Scenario: Kiểm tra tương phản
- **WHEN** kiểm thử tự động tính tỉ lệ tương phản của mọi cặp màu trong token
- **THEN** mọi cặp đạt ngưỡng trên, ví dụ chữ trắng trên nút mua `#15803D` đạt ít nhất 4,5:1

## ADDED Requirements

### Requirement: Design system VietSoft trên web
Mọi trang web SHALL dùng token và component của design system VietSoft:
- nút, chip, badge, chip trạng thái;
- ô nhập, ô chọn dạng tile;
- panel, note, stepper, tab;
- bảng, dialog, toast, breadcrumb;
- thanh điều hướng, chân trang.

#### Scenario: Trang mẫu component chỉ có ở dev
- **WHEN** người dùng mở `/ui/kit` trên máy chủ chạy với `FECO_ENV=production`
- **THEN** máy chủ trả `404`

### Requirement: Bố cục trang web theo bản thiết kế VietSoft
Trang có trong bản thiết kế đã duyệt (`docs/design/template/`) SHALL theo bố cục của bản thiết kế, gồm trang chào, Store, chi tiết app, đăng nhập và đăng ký, đăng app, thanh toán, kết quả thanh toán, lịch sử thanh toán. Trang khác MUST ghép từ component có sẵn và MUST không định nghĩa màu, bo góc hay khoảng cách riêng ngoài token.

#### Scenario: Trang theo bản thiết kế
- **WHEN** người dùng mở trang Store
- **THEN** trang theo bố cục trang Store trong bản thiết kế đã duyệt `docs/design/template/`, dùng token và component của design system VietSoft

### Requirement: Trang web dùng được trên điện thoại, bàn phím và không cần JavaScript
Mọi trang web MUST đáp ứng các điều kiện sau:
- dùng được ở bề rộng 375px mà không cuộn ngang;
- vùng bấm cao ít nhất 44px;
- vòng focus luôn thấy khi dùng bàn phím;
- tắt chuyển động khi trình duyệt đặt `prefers-reduced-motion: reduce`;
- hiển thị và thao tác được khi tắt JavaScript.

#### Scenario: Bảng thành thẻ trên điện thoại
- **GIVEN** người dùng có ba giao dịch ở Lịch sử thanh toán
- **WHEN** người dùng mở `/payments` ở bề rộng 375px
- **THEN** mỗi giao dịch hiện thành một thẻ có nhãn cho từng giá trị, và trang không cuộn ngang

#### Scenario: Không cần JavaScript
- **GIVEN** trình duyệt tắt JavaScript
- **WHEN** người dùng mở Store, lọc theo danh mục rồi mở chi tiết một app
- **THEN** danh sách lọc đúng và trang chi tiết hiện đủ nội dung với giao diện VietSoft

#### Scenario: Giảm chuyển động
- **GIVEN** trình duyệt đặt `prefers-reduced-motion: reduce`
- **WHEN** người dùng mở trang chào
- **THEN** các thẻ hiện ngay ở vị trí cuối, không có hiệu ứng xuất hiện lần lượt

### Requirement: Thương hiệu VietSoft trên giao diện
Khung giao diện của web, VietLauncher và ứng dụng điện thoại SHALL hiện tên và logo VietSoft:
- web: thanh trên cùng, tiêu đề trang, favicon;
- VietLauncher: tiêu đề cửa sổ, thanh bên;
- ứng dụng điện thoại: tên hiển thị.

Chân trang web SHALL ghi rằng VietSoft chạy trên nền tảng V-EcoSystem-Software. Tên thành phần (VietLauncher, Store, VietBuilder, V-SDK, V-Coin), email và văn bản pháp lý MUST giữ nguyên cho tới khi chủ dự án quyết định khác.

#### Scenario: Tiêu đề trang
- **WHEN** người dùng mở `/store`
- **THEN** tiêu đề trang kết thúc bằng "· VietSoft" và thanh trên cùng hiện logo VietSoft

### Requirement: Phông chữ và icon có license rõ, không tải từ bên thứ ba
Giao diện SHALL dùng Space Grotesk cho tiêu đề, DM Sans cho nội dung và JetBrains Mono cho mã (OFL 1.1), cùng icon Lucide (ISC). Phông và icon MUST được đóng gói và phục vụ từ chính V-Eco. Trang web MUST không tải phông, icon hay CSS từ máy chủ bên thứ ba. License của phông và icon MUST có trong `THIRD_PARTY_NOTICES`.

#### Scenario: Không gọi máy chủ bên ngoài
- **WHEN** kiểm thử tự động tải mọi trang công khai và liệt kê tài nguyên mà trang tham chiếu
- **THEN** mọi tài nguyên (CSS, phông, icon, ảnh, script) có cùng nguồn với V-Eco

### Requirement: Không dùng logo của hãng hệ điều hành hay cổng thanh toán
Giao diện MUST không dùng logo của hãng hệ điều hành hay cổng thanh toán. Nền tảng và phương thức thanh toán hiện bằng chữ kèm icon chung.

#### Scenario: Phương thức thanh toán không dùng logo
- **WHEN** người dùng mở trang chọn phương thức thanh toán
- **THEN** VNPAY, ZaloPay, MoMo, VietQR và thẻ quốc tế hiện bằng tên chữ kèm icon chung

### Requirement: Chữ tiếng Việt có dấu hiện đầy đủ
Chữ tiếng Việt có dấu trên giao diện MUST hiện đầy đủ. Phông thiếu chữ MUST rơi về phông dự phòng của hệ thống.

#### Scenario: Chữ tiếng Việt đủ dấu
- **WHEN** kiểm thử vẽ chuỗi "Đăng nhập tài khoản — Ứng dụng đã kết nối" bằng từng phông
- **THEN** mọi ký tự có glyph trong phông đó hoặc trong phông dự phòng, không có ô vuông
