# Spec Delta

## Purpose

Phiên bản qua kiểm duyệt không còn tự lên Store: nó chờ quản trị nền tảng phát hành, và quản trị được báo.

## MODIFIED Requirements

### Requirement: Duyệt thủ công
Phiên bản đầu tiên của mỗi app, và mọi phiên bản xin thêm scope dữ liệu hoặc thêm quyền hệ thống, SHALL qua duyệt thủ công. Người duyệt kiểm tra việc dùng dữ liệu đúng mục đích đã khai báo, mô tả đúng sự thật, và tuân thủ chính sách nội dung. Các phiên bản khác MUST được tự động duyệt nếu qua kiểm tra tự động. Phiên bản đã duyệt, tự động hay thủ công, SHALL ở trạng thái "Chờ phát hành" cho tới khi quản trị nền tảng phát hành; nó MUST không tự tới tay người dùng.

#### Scenario: Bản cập nhật không đổi quyền
- **GIVEN** SoundLab 1.2.0 đã được duyệt
- **WHEN** nhà phát triển nộp 1.2.1 với cùng scope và quyền, và gói qua kiểm tra tự động
- **THEN** 1.2.1 được duyệt tự động và ở trạng thái "Chờ phát hành"

#### Scenario: Thêm scope
- **WHEN** SoundLab 1.3.0 thêm scope `phone`
- **THEN** 1.3.0 vào hàng chờ duyệt thủ công

## ADDED Requirements

### Requirement: Báo quản trị phiên bản chờ phát hành
Khi một phiên bản qua kiểm tra tự động (được tự duyệt, hoặc vào hàng chờ duyệt tay), nền tảng SHALL báo cho người có vai trò Người duyệt app:
- thông báo trong bảng quản trị (mục "Cảnh báo kiểm duyệt");
- email tới các địa chỉ kiểm duyệt đã cấu hình, như cảnh báo quản trị hiện có.

#### Scenario: Bản mới qua kiểm tra
- **WHEN** SoundLab 1.3.0 tạo từ release qua kiểm tra tự động và được tự duyệt
- **THEN** người duyệt nhận thông báo "SoundLab 1.3.0 chờ phát hành" kèm đường dẫn tới hàng chờ

### Requirement: Nội dung và số lần báo phiên bản chờ phát hành
Thông báo nêu app, phiên bản, nguồn (nộp tay hay release từ repo) và việc cần làm (duyệt tay hay phát hành), kèm đường dẫn tới `/admin/reviews`. Mỗi phiên bản MUST chỉ được báo một lần cho mỗi việc. Phiên bản bị từ chối MUST không được báo cho quản trị, trừ cảnh báo mã độc hiện có.

#### Scenario: Bản mới cần duyệt tay
- **WHEN** SoundLab 1.3.0 qua kiểm tra tự động nhưng thêm scope `phone`
- **THEN** người duyệt nhận thông báo "SoundLab 1.3.0 cần duyệt tay"
- **AND** sau khi duyệt, phiên bản chuyển sang hàng "Chờ phát hành" mà không có thông báo thứ hai
