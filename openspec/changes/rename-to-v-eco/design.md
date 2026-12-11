# Design

## D1. Đổi bằng script, phân biệt chữ hoa

Tên hiển thị đổi bằng một lượt thay thế phân biệt chữ hoa trên mọi tệp văn bản git theo dõi (`F-Eco` → `V-Eco`, `F-Launcher` → `V-Launcher`, ...), chỉ khi trước tên không phải chữ hay số. Định danh viết thường (`feco-device-v1`, `feco_csrf`, `f-builder-*`, `f-eco.example`) không bị chạm. Neo trong mục lục README (`#6-try-f-launcher`) đổi theo tiêu đề. Migration SQL bỏ qua vì sqlx so checksum với cơ sở dữ liệu đã chạy.

## D2. Định danh lưu trữ giữ tên cũ

Một số chuỗi trông như tên hiển thị nhưng là khóa của dữ liệu đã lưu: tên dịch vụ kho khóa `F-Eco Launcher`, thư mục `F-Eco\Launcher`, `Documents\F-Builder`, bộ nhớ đệm `F-Builder`. Đổi chúng sẽ làm mất phiên đăng nhập, app đã cài và dự án. Các chuỗi này được trả lại sau lượt thay thế, kể cả đường dẫn nhắc trong tài liệu.

## D3. Tên file chạy qua `[[bin]]`, tên gói giữ nguyên

Mỗi gói khai báo `[[bin]] name = "veco-..."` (hoặc `v-...`) với `path = "src/main.rs"`; tệp trong `src/bin/` đổi tên (`veco-catalog.rs`, `veco-tuf.rs`, `veco-sbom.rs`). Như vậy `cargo run -p feco-server`, `cargo test -p feco-launcher` và các khóa phụ thuộc không đổi, còn tệp dựng ra là `veco-server.exe`, `v-launcher.exe`.

Script đóng gói V-Builder (`packaging/env.sh`, `windows/package.ps1`) giữ danh sách tên file chạy (`v-builder`, `v-builder-cli`) và suy ra tên gói (`f-builder`, `f-builder-cli`) khi gọi `cargo build -p`.

## D4. Mã app và tên giao thức không đổi

`feco-launcher` vẫn là mã app của gói tự cập nhật trong kho TUF; tệp chạy bên trong gói (`entry`) là `v-launcher.exe`. Bản cũ cập nhật lên vẫn tìm đúng gói, rồi thay tệp đang chạy bằng tệp mới. Tên máy chủ MCP `f-builder` nằm trong cấu hình của người dùng ở Claude Code, Codex, Cursor...; đổi sẽ tạo mục trùng, nên giữ. V-Builder coi mục cũ trỏ tới `f-builder-cli` là của mình để `setup` sửa sang `v-builder-cli`.
