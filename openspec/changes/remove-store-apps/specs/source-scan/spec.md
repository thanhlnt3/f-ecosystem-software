## MODIFIED Requirements

### Requirement: Quét lại app tích hợp định kỳ
App tích hợp từ bên ngoài (Mentor, BinhAI Office, VPdf) SHALL được quét lại ở commit đã ghi mỗi tuần, kể cả khi repo V-Eco không có thay đổi. Phát hiện `critical` chưa được cho phép MUST làm lần quét thất bại để chủ repo được báo. App đã gỡ khỏi kho MUST không còn được quét.

#### Scenario: Quét hằng tuần
- **WHEN** tới thứ Hai hằng tuần
- **THEN** workflow `integration-scan` quét Mentor, BinhAI Office và VPdf, và báo cáo được đính kèm

#### Scenario: App đã gỡ không được quét
- **GIVEN** ThesisAI đã gỡ khỏi kho
- **WHEN** `scripts/scan-integrations-all.sh` chạy
- **THEN** không có lần quét nào cho thesisai-fe hay thesisai-be
