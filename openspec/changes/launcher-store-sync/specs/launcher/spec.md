# Spec Delta

## Purpose

Bổ sung cho capability `launcher`: Store trong launcher hiện như Store trên web.

## ADDED Requirements

### Requirement: Phần mềm sắp ra mắt trong Store của launcher
VietLauncher SHALL hiện phần mềm sắp ra mắt trong Store sau các app đã phát hành, theo thứ tự của máy chủ, kèm nhãn "Sắp ra mắt" và logo. Bấm vào MUST mở trang giới thiệu trên web; phần mềm sắp ra mắt MUST NOT có trang chi tiết, nút mua hay nút cài trong launcher. Tìm kiếm SHALL áp dụng cho cả phần mềm sắp ra mắt; khi lọc theo nhóm, chúng MUST NOT hiện. Launcher SHALL lưu danh sách cuối cùng đọc được để hiện khi ngoại tuyến. Liên kết MUST chỉ mở khi cùng scheme và máy chủ với nền tảng.

#### Scenario: Phần mềm sắp ra mắt trong launcher
- **GIVEN** VietWord ở trạng thái sắp ra mắt
- **WHEN** người dùng mở Store trong launcher
- **THEN** thẻ VietWord hiện sau các app đã phát hành, có nhãn "Sắp ra mắt", không có giá, và bấm vào mở trang giới thiệu VietWord trên web

#### Scenario: Liên kết lạ bị bỏ
- **WHEN** máy chủ trả một mục sắp ra mắt có liên kết `javascript:` hoặc tới máy chủ khác
- **THEN** launcher hiện mục đó nhưng không mở liên kết
