# Spec Delta

## Purpose

Ứng dụng điện thoại dùng cùng design system VietSoft với web và VietLauncher.

## ADDED Requirements

### Requirement: Giao diện điện thoại theo design system VietSoft
Ứng dụng điện thoại SHALL dựng `ThemeData` sáng và tối từ token VietSoft:
- màu nền, thẻ, chữ, viền;
- nút chính `primary-strong`, nút mua `cta`;
- màu trạng thái;
- bo góc 8, 12, 20;
- phông DM Sans cho nội dung và Space Grotesk cho tiêu đề, đóng gói trong ứng dụng.

Ứng dụng SHALL hiện tên VietSoft. Chủ đề MUST theo hệ thống. Vùng bấm MUST cao ít nhất 44 điểm. Chữ MUST đạt ngưỡng tương phản của "Bảng màu chung và đọc được".

#### Scenario: Chủ đề tối theo hệ thống
- **GIVEN** điện thoại đặt chế độ tối
- **WHEN** người dùng mở tab Cửa hàng
- **THEN** ứng dụng dùng nền `#0E0C29`, thẻ `#1A1846` và tiêu đề `#EEF2FF`

#### Scenario: Màu khớp token
- **WHEN** kiểm thử so các màu trong `ThemeData` với tệp token xuất từ `feco-core`
- **THEN** mọi màu trùng khớp ở cả chủ đề sáng và tối
