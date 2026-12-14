## ADDED Requirements

### Requirement: Quét lại VietPDF thay VPdf
`scripts/scan-integrations-all.sh` (job `integration-scan` và workflow hằng tuần) SHALL quét VietPDF ở commit ghim trong `integrations/vietpdf/README.md`, dùng `integrations/vietpdf/scan-allow.toml`. VPdf đã gỡ MUST không còn được quét. Phát hiện `critical` chưa được cho phép MUST làm lần quét thất bại.

#### Scenario: Quét hằng tuần có VietPDF
- **WHEN** tới thứ Hai hằng tuần
- **THEN** workflow `integration-scan` quét Mentor, BinhAI Office và VietPDF, không quét VPdf

#### Scenario: Quét trước khi tích hợp
- **WHEN** chạy `scripts/scan-integration.sh Qaci-Vietsoft/VietPDF <commit> integrations/vietpdf/scan-allow.toml`
- **THEN** báo cáo nằm ở `.dev/scans/VietPDF-<commit>/` và tóm tắt trong `integrations/vietpdf/SCAN.md`
