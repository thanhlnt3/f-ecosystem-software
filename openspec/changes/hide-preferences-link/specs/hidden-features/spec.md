## ADDED Requirements

### Requirement: Tạm ẩn lối vào trang Giao diện
Menu tài khoản, chân trang và trang tài khoản của web MUST NOT có liên kết tới trang Giao diện (`/preferences`).
Trang Giao diện MUST vẫn mở và lưu được bằng địa chỉ, và lựa chọn giao diện đã lưu MUST vẫn được áp dụng.

#### Scenario: Không có lối vào trang Giao diện
- **WHEN** khách hoặc người đã đăng nhập mở một trang web bất kỳ, hoặc trang tài khoản
- **THEN** menu tài khoản, chân trang và trang tài khoản không có liên kết tới `/preferences`

#### Scenario: Trang Giao diện vẫn dùng được
- **WHEN** người dùng mở `/preferences` bằng địa chỉ, chọn chủ đề "Tối" rồi lưu
- **THEN** trang lưu lựa chọn và các trang sau hiện chủ đề tối
