## ADDED Requirements

### Requirement: Tạm ẩn lối dẫn tới Cổng nhà phát triển trên web
Các trang web ngoài Cổng nhà phát triển MUST NOT có liên kết tới `/developer` hay `/developer/docs`: thanh trên
cùng, menu thu gọn, chân trang, Trang chủ, trang tài khoản, trang Sắp ra mắt và trang Chính sách nội dung, cho
cả khách lẫn người đã đăng nhập (kể cả Lập trình viên và Quản trị viên). Các trang của Cổng nhà phát triển MUST
vẫn mở được bằng địa chỉ cho người có quyền.

#### Scenario: Không có lối dẫn tới Cổng nhà phát triển
- **WHEN** khách hoặc người đã đăng nhập mở Trang chủ, V-Store hay trang Sắp ra mắt
- **THEN** menu, chân trang và nội dung trang không có liên kết tới `/developer` hay `/developer/docs`

#### Scenario: Lập trình viên vẫn vào được Cổng nhà phát triển
- **GIVEN** người dùng có vai trò Lập trình viên
- **WHEN** mở `/account`, rồi gõ địa chỉ `/developer`
- **THEN** trang tài khoản hiện vai trò "Lập trình viên" nhưng không có lối tắt Cổng nhà phát triển, và
  `/developer` trả 200
