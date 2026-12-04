## ADDED Requirements

### Requirement: Giao diện V-Builder đồng bộ với V-Launcher
V-Builder SHALL dùng phông giao diện của hệ điều hành theo cùng danh sách với V-Launcher. V-Builder MUST chỉ dùng phông đọc được và có đủ chữ tiếng Việt, và MUST không dừng khi gặp phông hỏng. Bảng màu sáng và tối, bo góc và nút chính của V-Builder SHALL theo V-Launcher (phong cách Trang nhã, màu V-Eco), với chữ đủ tương phản theo WCAG AA. Giao diện mặc định MUST là giao diện sáng, như V-Launcher.

#### Scenario: Chữ tiếng Việt đủ dấu
- **GIVEN** máy có phông giao diện của hệ điều hành (Segoe UI trên Windows)
- **WHEN** người dùng chọn ngôn ngữ Tiếng Việt trong V-Builder
- **THEN** mọi chữ tiếng Việt có dấu và mũi tên hiện bằng cùng một phông, không có ô vuông

#### Scenario: Phông chỉ định bị hỏng
- **GIVEN** `F_BUILDER_UI_FONT` trỏ tới một tệp không phải phông
- **WHEN** người dùng mở V-Builder
- **THEN** V-Builder bỏ qua tệp đó, dùng phông kế tiếp trong danh sách và vẫn mở bình thường

#### Scenario: Giống V-Launcher
- **WHEN** người dùng mở V-Builder lần đầu
- **THEN** V-Builder dùng giao diện sáng, cùng màu nền, thanh bên, thẻ và nút chính màu V-Eco như V-Launcher
