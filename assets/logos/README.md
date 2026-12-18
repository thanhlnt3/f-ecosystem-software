# Logo

Logo của VietLauncher và các app trong danh mục dev. Logo của ThesisAI, Ghi chú, Bấm giờ, kibi, bottom và eframe template đã gỡ cùng các app đó (thay đổi remove-store-apps).

- VietLauncher hiện logo app trong Thư viện, Cửa hàng và cửa sổ chi tiết.
- Store trên web hiện logo ở `/store/{id}/icon.png`.

Logo được nhúng (PNG 128 px, mã hóa base64) vào metadata TUF đã ký và vào danh mục.

| Tệp | Nguồn | Giấy phép |
|---|---|---|
| `vietsoft.svg` | Logo chữ V của VietSoft (chủ dự án gửi 16/12/2026), dùng làm biểu tượng trang web và logo ở đầu, cuối trang | MIT OR Apache-2.0 (như dự án) |
| `f-launcher.svg` | V-Eco tự thiết kế | MIT OR Apache-2.0 (như dự án) |
| `upcoming/viet*.svg` (8 tệp) | Bộ logo la bàn nền ngọc của 8 phần mềm Việt sắp ra mắt (`docs/design/logos/bo-8-app-la-ban-nen-ngoc/svg`), bỏ `<title>` và kích thước cố định. Bản `*-128.png` nhúng vào máy chủ cho `GET /v1/upcoming` (Store của VietLauncher) | Thiết kế của dự án; chờ xác nhận giấy phép và tên (QUESTIONS 199) |

Các tệp `*-256.png` và `*-128.png` được vẽ lại từ tệp gốc:
- SVG: dùng Chrome headless;
- PNG: thu nhỏ bằng System.Drawing của .NET (lần vẽ lại cho tên V-Eco), trước đó bằng Pillow.

## Logo VietLauncher

Chữ V ghép từ ba thanh màu: xanh dương, cam, xanh lá (trước khi đổi tên thành V-Eco là chữ F). Logo chỉ lấy cảm hứng từ bộ ba màu của Tập đoàn FPT, không dùng lại hình hay chữ trong logo FPT.

Trước khi phát hành thương mại, cần bộ phận thương hiệu của FPT đồng ý dùng yếu tố nhận diện này (QUESTIONS.md, mục 89).

## Thêm logo cho app

Mỗi app có một logo PNG, tối đa 64 KB; nên dùng 128 × 128 px, nền vuông bo góc.

- `veco-tuf publish ... --icon LOGO.png`: phát hành kèm logo.
- `veco-tuf set-icon --app ID --icon LOGO.png`: đặt logo cho các phiên bản đã có.
- Trường `icon_file` trong tệp JSON của `veco-catalog add-app`.
- `scripts/dev-apps.sh github ... --icon LOGO.png`, `mentor`: phát hành app dev kèm logo.
