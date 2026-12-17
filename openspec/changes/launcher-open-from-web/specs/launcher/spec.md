## ADDED Requirements

### Requirement: Mở app từ đường dẫn web
VietLauncher SHALL nhận đường dẫn `vn.feco.launcher://store/{mã app}` và mở trang chi tiết của app đó trong Cửa hàng. Đường dẫn MUST chỉ mở trang chi tiết: VietLauncher MUST không cài, mua hay chạy app chỉ vì nhận đường dẫn. Mã app không đúng dạng mã danh mục MUST bị bỏ qua.

#### Scenario: Mở trang app từ web
- **GIVEN** VietLauncher đã cài và chưa chạy
- **WHEN** người dùng bấm "Mở trong VietLauncher" ở trang web của SoundLab
- **THEN** VietLauncher khởi động và mở cửa sổ chi tiết của SoundLab, chưa cài gì

#### Scenario: Mã app sai dạng
- **WHEN** VietLauncher nhận `vn.feco.launcher://store/..%2F..%2Fsecret` hoặc `vn.feco.launcher://install/soundlab`
- **THEN** VietLauncher không mở trang app nào và không cài gì

### Requirement: Một cửa sổ VietLauncher khi mở từ web
Khi VietLauncher đang chạy, tiến trình mới mở bởi đường dẫn SHALL chuyển mã app cho tiến trình đang chạy rồi thoát; tiến trình đang chạy đưa cửa sổ chính lên trước và mở trang app. Khi danh mục chưa tải xong, VietLauncher SHALL chờ có danh mục rồi mới mở; app không có trong danh mục thì mở Cửa hàng và báo "Không tìm thấy app trong Cửa hàng".

#### Scenario: VietLauncher đang chạy
- **GIVEN** VietLauncher đang mở ở trang Thư viện
- **WHEN** hệ điều hành mở `vn.feco.launcher://store/soundlab`
- **THEN** không có cửa sổ VietLauncher thứ hai; cửa sổ đang mở được đưa lên trước và mở chi tiết SoundLab

### Requirement: Đăng ký scheme của VietLauncher
VietLauncher SHALL tự đăng ký scheme `vn.feco.launcher` với hệ điều hành cho người dùng hiện tại mỗi lần chạy (Windows, Linux), không cần quyền quản trị.

#### Scenario: Đăng ký scheme trên Windows
- **WHEN** VietLauncher chạy trên Windows
- **THEN** khóa `HKCU\Software\Classes\vn.feco.launcher\shell\open\command` trỏ tới tệp VietLauncher đang chạy kèm `"%1"`
