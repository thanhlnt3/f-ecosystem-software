# Spec Delta

## Purpose

Bổ sung cho capability `app-catalog`: danh mục launcher đọc khớp với Store trên web.

## ADDED Requirements

### Requirement: Xóa app trên cổng gỡ app khỏi launcher
Khi chủ sở hữu xóa app trên cổng nhà phát triển, nền tảng SHALL gỡ app khỏi metadata TUF đã ký, để app biến khỏi Store của launcher như đã biến khỏi Store trên web. Việc gỡ MUST đi qua hàng đợi TUF như mọi thay đổi metadata khác, và MUST ghi người xóa.

#### Scenario: App bị xóa trên web
- **GIVEN** app đã phát hành, có gói trong metadata TUF
- **WHEN** chủ sở hữu xóa app trên cổng nhà phát triển
- **THEN** sau khi hàng đợi TUF chạy, metadata targets không còn gói nào của app, nên launcher không còn hiện app trong Store

### Requirement: API phần mềm sắp ra mắt
Nền tảng SHALL có API công khai `GET /v1/upcoming` trả các phần mềm sắp ra mắt theo thứ tự ưu tiên, mỗi mục có mã, tên, nhà phát triển, câu giới thiệu, màu logo, liên kết tuyệt đối tới trang giới thiệu, và logo PNG 128 px mã hóa base64 (hoặc rỗng khi chưa có). API này MUST tách khỏi danh mục launcher đọc qua TUF và `/v1/catalog`: phần mềm sắp ra mắt vẫn MUST NOT có trong danh mục đó.

#### Scenario: Launcher đọc danh sách sắp ra mắt
- **GIVEN** VietWord ở trạng thái sắp ra mắt
- **WHEN** launcher gọi `GET /v1/upcoming`
- **THEN** mục VietWord có tên, màu logo, liên kết tới trang giới thiệu `/upcoming/vietword` và logo PNG 128 × 128
