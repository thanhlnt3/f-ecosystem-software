# Proposal

## Why

Chủ dự án đồng ý (14/12/2026) thay app VPdf bằng **VietPDF** của Viện QACI
(https://github.com/Qaci-Vietsoft/VietPDF). VietPDF là trình xem và chỉnh sửa PDF tiếng Việt (Rust,
egui), dựng từ mã nguồn của pdfcraft (storytold/pdfcraft), chạy offline trên Windows x64, giấy phép
MIT hoặc Apache-2.0. VietPDF có đủ phần đọc của VPdf (tìm tiếng Việt không dấu, nhiều tab, mở tệp có
mật khẩu) và thêm chú thích, điền biểu mẫu, ký, sắp xếp trang, nén, tạo và xuất PDF. Kho chỉ cần một
app PDF.

## What Changes

- **Thêm `integrations/vietpdf/`**:
  - `README.md` (repo, nhánh, commit ghim; commit craft-fonts), `NOTICE.md`, `scan-allow.toml`, `SCAN.md`;
  - `build.sh`: lấy repo VietPDF và craft-fonts đúng commit, `cargo build --release --locked -p pdfcraft`,
    rồi sắp gói gồm `VietPDF.exe`, `vcruntime140.dll`, `licenses/` và `SOURCE.txt`.
- **Gỡ VPdf**:
  - xóa `integrations/vpdf/` (bản dựng, kết quả quét, giấy phép, danh sách cho phép);
  - `scripts/dev-apps.sh` bỏ `vpdf`, thêm `vietpdf` (kèm logo `assets/logos/vietpdf-128.png`);
  - kho dev: gỡ `vpdf` bằng `veco-catalog remove` và `veco-tuf remove`, không thu hồi bản đã cài.
- **CI**:
  - job `vpdf` thay bằng job `vietpdf` (Windows): dựng gói và kiểm gói đủ tệp;
  - `scan-integrations-all.sh` (job `integration-scan` và workflow hằng tuần) quét VietPDF thay VPdf.
- **VietLauncher di động**: danh mục mẫu (`FECO_DEMO`) thay VPdf bằng VietPDF (app desktop).
- **Tài liệu**: README hai thứ tiếng, QUESTIONS.md, CHANGELOG.md.
- **Không đổi**: tính năng chung của nền tảng. Test giấy phép cài (`licenses.rs`) đổi mã app mẫu `vpdf`
  thành `vietpdf`, không đổi logic.

## Capabilities

### Modified Capabilities
- `app-catalog`: app desktop VietPDF thay VPdf trong kho dev.
- `source-scan`: quét lại định kỳ Mentor, BinhAI Office và VietPDF; không còn VPdf.

## Impact

- Máy dev đã cài VPdf vẫn mở được bản đã cài; Cửa hàng không còn VPdf và không có bản cập nhật mới.
- QUESTIONS.md 135, 136 hết hiệu lực; thêm 167–169 (ký mã, tài khoản nhà phát triển, bản macOS).
- Không thêm thư viện vào workspace V-Eco. Job CI `vietpdf` dựng thêm một app Rust lớn trên Windows
  (giới hạn 120 phút).
