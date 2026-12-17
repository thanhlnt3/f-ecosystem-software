# Spec Delta

## Purpose

VietLauncher bỏ 10 phong cách và màu nhấn, dùng giao diện VietSoft duy nhất theo token chung trong `feco-core`.

## MODIFIED Requirements

### Requirement: Phong cách giao diện
VietLauncher SHALL dùng một giao diện duy nhất theo design system VietSoft, gồm màu, phông chữ, bo góc và khoảng cách lấy từ token chung trong `feco-core`, ở chủ đề sáng và tối. Launcher MUST không còn cho chọn phong cách. Tiêu đề cửa sổ và thanh bên SHALL hiện tên và logo VietSoft. Cài đặt mới SHALL dùng chủ đề sáng và ô lưới lớn.

#### Scenario: Giao diện mặc định
- **WHEN** người dùng mở launcher lần đầu
- **THEN** launcher dùng chủ đề sáng với nền `#EEF2FF`, nút chính màu `#4F46E5`, phông DM Sans, và tiêu đề cửa sổ là "VietSoft"

#### Scenario: Cài đặt cũ có phong cách
- **GIVEN** `settings.json` có `"style": "starry_night"`, `"accent": "orange"` và cỡ chữ 120%
- **WHEN** người dùng mở launcher bản mới
- **THEN** launcher dùng giao diện VietSoft, giữ cỡ chữ 120%, và lần lưu sau không ghi `style` hay `accent`

#### Scenario: Khôi phục mặc định
- **GIVEN** người dùng đang dùng tiếng Pháp và chủ đề tối
- **WHEN** người dùng bấm "Khôi phục mặc định"
- **THEN** launcher về tiếng Việt và chủ đề sáng

### Requirement: Cài đặt giao diện của launcher
VietLauncher SHALL có trang Cài đặt cho người dùng chỉnh:
- chủ đề: theo hệ thống, sáng hoặc tối;
- cỡ chữ: 80–150%;
- bố cục mặc định: lưới hoặc danh sách;
- cỡ ô lưới: nhỏ, vừa hoặc lớn;
- trang mở đầu: Thư viện hoặc Cửa hàng;
- hiện mô tả ngắn;
- chế độ gọn.

Trang cũng gom tùy chọn tự động cập nhật, tài khoản, và thông tin phiên bản. Trang MUST không còn chọn màu nhấn hay phong cách. Thay đổi MUST có hiệu lực ngay, không cần khởi động lại.

#### Scenario: Đổi chủ đề tối
- **WHEN** người dùng chọn chủ đề "Tối" trong Cài đặt
- **THEN** giao diện chuyển sang token tối của VietSoft ngay (nền `#0E0C29`), và vẫn tối khi mở lại launcher

### Requirement: Lưu cài đặt giao diện trên máy
VietLauncher SHALL lưu cài đặt giao diện trên máy người dùng và MUST không gửi lên máy chủ. Trang Cài đặt MUST có nút khôi phục mặc định. File cài đặt hỏng hoặc có giá trị ngoài khoảng MUST không làm launcher lỗi: launcher dùng giá trị mặc định cho trường đó. Trường không còn dùng (`style`, `accent`) MUST bị bỏ qua mà không báo lỗi.

#### Scenario: Khôi phục mặc định
- **GIVEN** người dùng đã đổi cỡ chữ thành 140% và chủ đề thành tối
- **WHEN** người dùng bấm "Khôi phục mặc định"
- **THEN** cỡ chữ về 100%, chủ đề và các tùy chọn khác về mặc định

#### Scenario: File cài đặt hỏng
- **GIVEN** `settings.json` bị ghi đè bằng dữ liệu không phải JSON, hoặc cỡ chữ là 900%
- **WHEN** người dùng mở launcher
- **THEN** launcher mở bình thường với giá trị mặc định cho phần hỏng, và cỡ chữ nằm trong khoảng 80–150%

## REMOVED Requirements

### Requirement: Tên phong cách phổ thông
**Reason**: Không còn phong cách để đặt tên. Launcher chỉ có giao diện VietSoft.
**Migration**: `settings.json` có mã phong cách cũ (gồm mã tên họa sĩ của bản 1.2) vẫn đọc được. Trường `style` bị bỏ qua, xem "Lưu cài đặt giao diện trên máy".

### Requirement: Phong cách đọc được và không sao chép tác phẩm
**Reason**: Phong cách bảng màu bị bỏ. Yêu cầu tương phản chuyển sang "Bảng màu chung và đọc được" của `platform-support`, áp cho token VietSoft.
**Migration**: Test tương phản của launcher chạy trên token VietSoft thay cho 10 bảng màu.
