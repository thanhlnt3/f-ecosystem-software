## MODIFIED Requirements

### Requirement: Kiểm tra tự động
Mỗi phiên bản nộp lên SHALL qua kiểm tra tự động: quét mã độc bằng ít nhất hai engine, xác minh chữ ký mã (Windows, macOS), so manifest với gói (tệp chạy có tồn tại, kiến trúc khớp, kể cả tệp ELF của Linux), và phát hiện gói đã bị làm rối (packer) thường gặp ở mã độc. Phiên bản không qua kiểm tra tự động MUST không được chuyển sang duyệt thủ công.

#### Scenario: Phát hiện mã độc
- **WHEN** một engine quét phát hiện gói chứa trojan
- **THEN** phiên bản bị đánh dấu "Bị từ chối: mã độc", tài khoản nhà phát triển bị tạm khóa chờ điều tra, và quản trị viên nhận cảnh báo

#### Scenario: Kiến trúc không khớp
- **WHEN** manifest khai báo `windows-x64` nhưng tệp chạy là ARM64
- **THEN** phiên bản bị từ chối kèm lỗi chỉ rõ chỗ không khớp

#### Scenario: Kiến trúc Linux không khớp
- **WHEN** manifest khai báo `linux-arm64` nhưng tệp chạy là ELF x86-64
- **THEN** phiên bản bị từ chối với lỗi "Kiến trúc không khớp: f-app.toml khai báo linux-arm64 nhưng … là x64"

#### Scenario: Tệp chạy Linux không phải ELF
- **WHEN** manifest khai báo `linux-x64` nhưng tệp chạy là một script shell
- **THEN** phiên bản bị từ chối với lỗi "… không phải tệp chạy của linux-x64"
