# Design

## Bối cảnh

VPdf vào kho từ thay đổi `vpdf-integration` (23/11/2026). VietPDF làm được những gì VPdf làm và
thêm phần sửa, ký; chủ dự án đồng ý giữ một app PDF. Cách gỡ theo `remove-store-apps`: gỡ khỏi kho,
không thu hồi.

## Quyết định

| Phần | Cách làm |
|---|---|
| Dựng gói | `build.sh` lấy VietPDF và craft-fonts đúng commit (giống VPdf), dựng `--release --locked`. `VIETPDF_SRC`, `VIETPDF_EXE` chỉ để thử trên máy dev |
| Thư viện chạy | VietPDF chỉ cần `vcruntime140.dll` (Visual C++ Redistributable, được phép đi kèm); không có thư viện native bên thứ ba như PDFium, qpdf |
| Dữ liệu app | VietPDF lưu cài đặt và dữ liệu khôi phục trong `FECO_APP_DATA_DIR` khi VietLauncher mở |
| Cập nhật | VietPDF không tự cập nhật; VietLauncher lo |
| Đăng nhập | Không khai scope (app offline, không cần tài khoản) |
| Gỡ VPdf | Xóa `integrations/vpdf/`, bỏ `vpdf` trong script và CI; kho dev gỡ bằng `veco-catalog remove`, `veco-tuf remove`, không `revoke` |
| Quét | `scan-integrations-all.sh` quét VietPDF ở commit trong bảng README, dùng `integrations/vietpdf/scan-allow.toml` |
| Di động | Danh mục mẫu: VPdf → VietPDF (`windows-x64`), giữ khóa widget theo mã app |

## Rủi ro

- Job CI `vietpdf` dựng lâu hơn VPdf (workspace pdfcraft lớn); đặt `timeout-minutes: 120`.
- Trên Windows, đường dẫn mặc định `~/.feco-dev-ext` có `'` hoặc dấu cách thì `zip_dir` (Python của
  Windows) tạo gói rỗng; README ghi cách đặt `FECO_EXT_DIR`.
- Gói chưa ký Authenticode: chưa nộp được bản thật (QUESTIONS.md 168).
