# Spec Delta

## Purpose

VietBuilder theo token VietSoft như VietLauncher, thay cho phong cách Trang nhã và màu V-Eco cũ.

## MODIFIED Requirements

### Requirement: Giao diện VietBuilder đồng bộ với VietLauncher
VietBuilder SHALL dùng phông và token VietSoft như VietLauncher: bảng màu sáng và tối, bo góc, nút chính `primary-strong` `#4F46E5` (tối `#6366F1`). Phông nội dung là DM Sans, đóng gói trong ứng dụng. Phông của hệ điều hành theo cùng danh sách với VietLauncher được dùng làm dự phòng cho chữ còn thiếu.

VietBuilder MUST chỉ dùng phông đọc được và có đủ chữ tiếng Việt, và MUST không dừng khi gặp phông hỏng. Chữ MUST đủ tương phản theo WCAG AA. Giao diện mặc định MUST là giao diện sáng, như VietLauncher.

#### Scenario: Chữ tiếng Việt đủ dấu
- **GIVEN** máy có phông giao diện của hệ điều hành (Segoe UI trên Windows)
- **WHEN** người dùng chọn ngôn ngữ Tiếng Việt trong VietBuilder
- **THEN** mọi chữ tiếng Việt có dấu và mũi tên hiện đầy đủ, không có ô vuông

#### Scenario: Phông chỉ định bị hỏng
- **GIVEN** `F_BUILDER_UI_FONT` trỏ tới một tệp không phải phông
- **WHEN** người dùng mở VietBuilder
- **THEN** VietBuilder bỏ qua tệp đó, dùng phông kế tiếp trong danh sách và vẫn mở bình thường

#### Scenario: Giống VietLauncher
- **WHEN** người dùng mở VietBuilder lần đầu
- **THEN** VietBuilder dùng giao diện sáng với cùng màu nền `#EEF2FF`, thẻ, thanh bên và nút chính `#4F46E5` như VietLauncher
