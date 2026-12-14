# Spec Delta

## Purpose

Capability `branding`: tên của hệ sinh thái, các ứng dụng và tệp chương trình.

## ADDED Requirements

### Requirement: Tên V-Eco
Mọi chỗ người dùng nhìn thấy (web, V-Launcher, V-Builder, app di động, email, tiêu đề cửa sổ, tài liệu) MUST dùng tên V-EcoSystem-Software, V-Eco, V-Launcher, V-Builder, V-Store, V-Coin, V-SDK. Tệp chương trình MUST mang tên mới (`veco-server`, `veco-catalog`, `veco-tuf`, `veco-codescan`, `veco-license-check`, `veco-sbom`, `veco-demo-app`, `v-launcher`, `v-dev`, `v-builder`, `v-builder-cli`, `v-builder-web`).

#### Scenario: Trang web dùng tên mới
- **GIVEN** máy chủ `veco-server` đang chạy
- **WHEN** người dùng mở trang chủ hoặc nhận email từ máy chủ
- **THEN** trang và email ghi "V-Eco", không còn "F-Eco"

#### Scenario: Tệp chương trình mới
- **GIVEN** mã nguồn đã dựng bằng `cargo build --release`
- **WHEN** người dùng xem thư mục `target/release`
- **THEN** có `veco-server`, `veco-catalog`, `v-launcher`, `veco-tuf`, `v-dev`, và V-Builder dựng ra `v-builder`, `v-builder-cli`

### Requirement: Dữ liệu cũ vẫn dùng được sau khi đổi tên
Đổi tên MUST NOT làm mất phiên đăng nhập đã lưu, app đã cài, dự án V-Builder hay cấu hình MCP của người dùng. Biến môi trường `FECO_*` và mã app trong kho phân phối MUST giữ nguyên.

#### Scenario: Cập nhật V-Launcher từ bản F-Launcher
- **GIVEN** máy đã đăng nhập và cài app bằng bản trước khi đổi tên
- **WHEN** người dùng mở V-Launcher bản mới
- **THEN** V-Launcher vẫn đăng nhập (kho khóa "F-Eco Launcher") và thấy các app đã cài (thư mục `F-Eco\Launcher`)

#### Scenario: Cấu hình MCP cũ
- **GIVEN** cấu hình của một coding agent có máy chủ MCP `f-builder` chạy `f-builder-cli mcp`
- **WHEN** người dùng chạy `v-builder-cli setup`
- **THEN** mục đó được nhận là của V-Builder và cập nhật sang `v-builder-cli`, không tạo mục thứ hai
