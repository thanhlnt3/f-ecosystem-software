## MODIFIED Requirements

### Requirement: Kiểm tra tự động gồm mã nguồn
Khi phiên bản có mã nguồn, kiểm tra tự động SHALL quét mã nguồn sau khi gói qua quét mã độc và trước khi quyết định duyệt tay. Phiên bản có phát hiện mã nguồn mức `critical` thuộc nhóm bí mật lộ, mã đáng ngờ hoặc giấy phép MUST không tới hàng duyệt tay. Phiên bản có phát hiện mức `high`, hoặc lỗ hổng thư viện mức `critical`, MUST không được tự duyệt.

#### Scenario: Thứ tự kiểm tra
- **GIVEN** gói có mã độc và mã nguồn có bí mật lộ
- **WHEN** kiểm tra tự động chạy
- **THEN** phiên bản bị từ chối vì mã độc (`reject_code` `malware`) và mã nguồn không được quét

#### Scenario: Lỗ hổng thư viện CRITICAL không tự duyệt
- **GIVEN** bản cập nhật vốn được tự duyệt, gói sạch, mã nguồn có thư viện lỗ hổng mức CRITICAL
- **WHEN** kiểm tra tự động chạy
- **THEN** phiên bản vào hàng duyệt tay, không được tự duyệt và không bị từ chối
