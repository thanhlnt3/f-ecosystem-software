## MODIFIED Requirements

### Requirement: Nộp gói phiên bản
Nhà phát triển SHALL tải gói lên cho từng hệ điều hành và kiến trúc (Windows, macOS, Linux; x64 hoặc arm64) qua cổng web hoặc CLI `f-dev publish`, kèm SHA-256. Gói cho Windows MUST được ký Authenticode, và gói cho macOS MUST được ký Developer ID và notarize, bằng chứng thư của chính nhà phát triển. Gói cho Linux không cần chữ ký mã; tệp chạy chính MUST là tệp ELF. Gói tối đa 2 GB.

#### Scenario: Gói Windows chưa ký
- **WHEN** nhà phát triển nộp gói `.exe` cho Windows chưa được ký
- **THEN** việc nộp bị từ chối với lỗi "Gói Windows phải được ký Authenticode"

#### Scenario: Nộp bằng CLI
- **WHEN** chạy `f-dev publish --manifest f-app.toml --package dist/` với token nhà phát triển hợp lệ
- **THEN** phiên bản được tạo ở trạng thái "Chờ duyệt" và lệnh in ra mã phiên bản

#### Scenario: Nộp gói Linux
- **GIVEN** manifest khai `linux-x64` với `entry = "bin/soundlab"`
- **WHEN** nhà phát triển nộp gói zip có `bin/soundlab` là tệp ELF x86-64 không ký
- **THEN** gói được nhận và phiên bản vào hàng chờ duyệt

#### Scenario: Hộp thoại có ô gói Linux
- **WHEN** nhà phát triển mở hộp thoại "Nộp app"
- **THEN** có ô tải gói cho Linux (x64) và Linux (arm64) bên cạnh Windows và macOS
