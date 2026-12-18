# Spec Delta

## Purpose

VietLauncher theo khi quản trị quay app về phiên bản trước: tự chuyển về phiên bản đích, kể cả khi nó nhỏ hơn bản đang cài.

## ADDED Requirements

### Requirement: Quay về phiên bản do quản trị chỉ định
Khi bản đang cài của một app đã bị rút (`admin-console`, "Quay lại phiên bản trước"), VietLauncher SHALL chuyển app về phiên bản hiện hành mà máy chủ trả, kể cả khi phiên bản đó nhỏ hơn bản đang cài. Việc chuyển SHALL diễn ra ở lần kiểm tra cập nhật kế tiếp (khi khởi động hoặc mỗi 6 giờ), không cần người dùng làm gì, kể cả khi tự động cập nhật đang tắt.

#### Scenario: Cài mới ở bản đã rút
- **GIVEN** người dùng cài SoundLab lần đầu ở 1.3.0, máy không có 1.2.0
- **WHEN** quản trị quay SoundLab về 1.2.0 và launcher kiểm tra cập nhật
- **THEN** launcher tải 1.2.0, xác minh qua TUF và chuyển sang 1.2.0

### Requirement: Không hạ phiên bản ngoài lệnh quay lại
Launcher MUST không hạ phiên bản trong các trường hợp khác ngoài khi bản đang cài đã bị rút. Ví dụ, một bản nhỏ hơn chỉ vì phát hành muộn hơn thì không làm launcher hạ phiên bản.

#### Scenario: Bản nhỏ hơn phát hành muộn hơn
- **GIVEN** người dùng đang cài SoundLab 1.3.0, và 1.3.0 chưa bị rút
- **WHEN** một bản 1.2.5 của SoundLab được phát hành sau 1.3.0 và launcher kiểm tra cập nhật
- **THEN** launcher giữ SoundLab 1.3.0, không hạ về 1.2.5

### Requirement: Cách chuyển về phiên bản đích
Khi chuyển app về phiên bản đích, launcher MUST:
- dùng bản trên máy nếu phiên bản đích còn ở đó; nếu không thì tải và xác minh qua TUF như cài đặt thường;
- cài kiểu nguyên tử: lỗi giữa chừng thì bản đang cài vẫn mở được, và launcher thử lại ở lần kiểm tra sau;
- không chuyển nếu app đang chạy, mà chuyển sau khi app đóng;
- báo người dùng một lần: "{app} đã được đưa về {phiên bản} theo V-Eco".

Dữ liệu cục bộ của app MUST được giữ nguyên.

#### Scenario: Có sẵn bản trước trên máy
- **GIVEN** người dùng đã cập nhật SoundLab từ 1.2.0 lên 1.3.0, và 1.2.0 còn trên máy
- **WHEN** quản trị quay SoundLab về 1.2.0 và launcher kiểm tra cập nhật
- **THEN** SoundLab 1.2.0 được dùng lại mà không tải, và người dùng thấy thông báo một lần

#### Scenario: App đang chạy
- **GIVEN** SoundLab 1.3.0 đang mở
- **WHEN** launcher thấy 1.3.0 đã rút
- **THEN** 1.3.0 tiếp tục chạy, và launcher chuyển sang 1.2.0 sau khi SoundLab đóng
