## ADDED Requirements

### Requirement: Tạm ẩn Mentor
Khi không đặt `FECO_HIDDEN_APPS`, danh sách app ẩn của máy chủ MUST gồm `mentor` (cùng `binhai-office`), nên
Mentor web và desktop MUST NOT hiện trong V-Store, tìm kiếm, Thư viện của VietLauncher, Ứng dụng của tôi và app di
động. Gói Mentor trong kho phân phối MUST NOT bị thu hồi.

#### Scenario: Mentor bị ẩn
- **GIVEN** máy chủ chạy không đặt `FECO_HIDDEN_APPS`
- **WHEN** người dùng mở V-Store hoặc VietLauncher đồng bộ danh mục
- **THEN** không có Mentor, `GET /store/mentor` trả 404 và `"hidden_apps"` của `GET /v1/catalog` chứa `mentor`

#### Scenario: Chỉ ẩn BinhAI Office
- **GIVEN** máy chủ chạy với `FECO_HIDDEN_APPS=binhai-office`
- **WHEN** người dùng mở V-Store
- **THEN** Mentor hiện như trước
