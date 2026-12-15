# Spec Delta

## Purpose

Bổ sung cho capability `branding`: tên VietLauncher, VietBuilder và tệp chương trình của chúng.

## ADDED Requirements

### Requirement: Tên VietLauncher và VietBuilder
Mọi chỗ người dùng nhìn thấy (web, launcher desktop và di động, trình tạo app, email, tiêu đề cửa sổ, gói cài, tài liệu) MUST dùng tên VietLauncher và VietBuilder. Tệp chương trình MUST là `vietlauncher`, `vietbuilder`, `vietbuilder-cli`, `vietbuilder-web`. Phiên đăng nhập, app đã cài, dự án và cấu hình MCP đã có MUST vẫn dùng được.

#### Scenario: Tên mới trên web và cửa sổ
- **GIVEN** máy chủ và các ứng dụng dựng từ mã mới
- **WHEN** người dùng mở trang chủ, launcher desktop hoặc trình tạo app
- **THEN** chỉ thấy "VietLauncher" và "VietBuilder", không còn "V-Launcher" hay "V-Builder"

#### Scenario: Tệp chương trình mới
- **GIVEN** mã nguồn đã dựng bằng `cargo build --release`
- **WHEN** người dùng xem thư mục `target/release`
- **THEN** có `vietlauncher` và VietBuilder dựng ra `vietbuilder`, `vietbuilder-cli`

#### Scenario: Cấu hình MCP và bản nháp cũ
- **GIVEN** cấu hình của một coding agent có máy chủ MCP `f-builder` chạy `v-builder-cli mcp`, và một bản nháp `app/f-app.toml` còn dòng `# V-BUILDER-DRAFT`
- **WHEN** người dùng chạy `vietbuilder-cli setup` rồi nộp app
- **THEN** mục MCP được nhận là của VietBuilder và cập nhật sang `vietbuilder-cli`, và bản nháp vẫn bị chặn nộp
