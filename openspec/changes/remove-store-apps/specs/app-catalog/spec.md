## ADDED Requirements

### Requirement: Gỡ app khỏi kho dev
Chủ dự án SHALL gỡ được một app khỏi kho dev: app MUST không còn trong metadata TUF đã ký, trong danh mục V-Store và trong `scripts/dev-apps.sh`. Việc gỡ MUST không thu hồi bản đã cài: máy đã cài vẫn mở được. Kho dev SHALL chỉ còn Mentor, VPdf và BinhAI Office; ThesisAI, Ghi chú, Bấm giờ, kibi, bottom và eframe template đã gỡ.

#### Scenario: Cửa hàng sau khi gỡ
- **GIVEN** ThesisAI, Ghi chú, Bấm giờ, kibi, bottom và eframe template đã gỡ khỏi kho dev
- **WHEN** người dùng mở V-Store trên web hoặc Cửa hàng trong VietLauncher sau khi đồng bộ
- **THEN** không thấy sáu app đó; Mentor, VPdf, BinhAI Office vẫn còn

#### Scenario: Bản đã cài vẫn mở được
- **GIVEN** máy đã cài kibi trước khi gỡ
- **WHEN** người dùng mở kibi từ Thư viện sau khi gỡ
- **THEN** kibi vẫn chạy, và không có bản cập nhật mới

#### Scenario: Danh mục mẫu trên điện thoại
- **WHEN** VietLauncher di động chạy với `FECO_DEMO=true`
- **THEN** Cửa hàng có BinhAI Office (app web), VPdf (app desktop) và Sổ tay Pro, không có ThesisAI hay kibi
