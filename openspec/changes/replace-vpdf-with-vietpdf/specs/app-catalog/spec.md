## ADDED Requirements

### Requirement: VietPDF thay VPdf trong kho dev
Kho dev SHALL có app desktop VietPDF (Windows x64), dựng từ mã nguồn tại commit ghim trong `integrations/vietpdf/README.md`, ký vào kho TUF bằng `scripts/dev-apps.sh vietpdf`. VPdf MUST không còn trong `scripts/dev-apps.sh`, trong danh mục V-Store và trong metadata TUF mới nhất; bản VPdf đã cài MUST vẫn mở được vì không thu hồi.

#### Scenario: Cửa hàng có VietPDF, không còn VPdf
- **GIVEN** VietPDF đã ký vào kho dev và VPdf đã gỡ
- **WHEN** người dùng mở Cửa hàng trong VietLauncher sau khi đồng bộ
- **THEN** thấy VietPDF với logo, nhà phát triển Viện QACI, nhóm Năng suất, mô tả, tính năng, nút Mã nguồn; không thấy VPdf

#### Scenario: Gói VietPDF đủ tệp
- **WHEN** `integrations/vietpdf/build.sh` dựng gói
- **THEN** gói có `VietPDF.exe`, `vcruntime140.dll`, `SOURCE.txt` và giấy phép MIT, Apache-2.0, NOTICE, ATTRIBUTION, font OFL

#### Scenario: Danh mục mẫu trên điện thoại
- **WHEN** VietLauncher di động chạy với `FECO_DEMO=true`
- **THEN** Cửa hàng có BinhAI Office (app web), VietPDF (app desktop) và Sổ tay Pro, không có VPdf
