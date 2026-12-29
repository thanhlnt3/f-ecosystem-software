# Tích hợp VietPDF với V-Eco

VietPDF là trình xem và chỉnh sửa PDF tiếng Việt của VietSoft (Rust, egui), chạy offline, dựng từ
mã nguồn của pdfcraft (storytold/pdfcraft, MIT OR Apache-2.0). Các tính năng chính:
- xem, tìm tiếng Việt không dấu (gõ "nguyen" ra "Nguyễn");
- chú thích, điền biểu mẫu, ký bằng chữ tiếng Việt có dấu;
- sắp xếp trang, nén dưới dung lượng mục tiêu, tạo PDF từ ảnh, xuất ảnh;
- bảo vệ bằng mật khẩu AES-256; JavaScript và XFA trong PDF tắt mặc định khi app khởi động, bật được
  trong Tùy chọn (xem `SCAN.md`);
- Trợ lý AI hỏi đáp có trích dẫn trang bằng khóa API Gemini, Claude hoặc OpenAI của người dùng (khóa
  giữ trong Windows Credential Manager / macOS Keychain); AI bên ngoài điều khiển VietPDF qua MCP
  (`pdfcraft-cli mcp`). Phạm vi PIC chốt 17/12/2026: bỏ VietSoft AI (`fsdk::ai`) vì không app hay spec
  nào khác dùng.

VietPDF là app của Viện QACI (PIC: Nguyễn Minh Trí).

## Mã nguồn

| Phần | Repo | Nhánh | Commit đã dùng |
|---|---|---|---|
| App desktop Windows x64, macOS (chip Apple), Linux x64 | https://github.com/Qaci-Vietsoft/VietPDF | `mvp-wave1` | `0558e5870c13e78be1a89f880c72d7b034fc0747` |

- Font chữ Hán, Nhật, Hàn, Thái, Ả Rập lấy từ https://github.com/storytold/craft-fonts tại commit
  `b076417b5880bd4154bd22f00695b1d28c6bea83` (commit upstream pdfcraft ghim).
- Gói Windows 10/11 x64 dựng bằng `build.sh` dưới đây. Từ 0.2.6, workflow **Desktop release** của repo VietPDF
  dựng gói Windows, macOS (chip Apple) và Linux x64 trên GitHub Actions khi đẩy tag, và đăng lên
  [bản phát hành](https://github.com/Qaci-Vietsoft/VietPDF/releases/tag/v0.2.6) kèm `SHA256SUMS.txt`.
  Gói macOS chỉ ký ad hoc, chưa ký bằng chứng thư Apple và chưa notarize.
- Hướng dẫn sử dụng: `docs/huong-dan-su-dung.md` trong repo VietPDF.
- Trong V-Eco, VietPDF là **app desktop**: VietLauncher cài, mở, cập nhật và gỡ như mọi app con.
  VietPDF không tự cập nhật (không hỏi kho phát hành của pdfcraft).
- Khi VietLauncher mở app, VietPDF lưu cài đặt, khôi phục, nhật ký, từ điển và bộ nhớ đệm clipboard trong
  `FECO_APP_DATA_DIR` (QUESTIONS.md 172, đã sửa ở 0.2.1).
- VietPDF không đăng nhập V-Eco và không cần client OAuth: mọi tính năng chạy không cần tài khoản.
- Ảnh màn hình cửa hàng nằm ở repo VietPDF (`docs/store/`), danh mục trỏ URL tới đó.

## Dựng gói

V-Eco tự dựng gói từ mã nguồn. Cần Windows, Rust (MSVC) và Git Bash.

```bash
integrations/vietpdf/build.sh ~/.feco-dev-ext/vietpdf/pkg
scripts/dev-apps.sh vietpdf
```

Gói macOS và Linux lấy zip trong bản phát hành của VietPDF (đối chiếu `SHA256SUMS.txt` trước); chạy được từ máy
Windows vì nền tảng lấy theo nội dung gói (`VietPDF.app` là `macos-arm64`, tệp `VietPDF` là `linux-x64`):

```bash
VIETPDF_ZIP=vietpdf-0.2.6-macos-aarch64.zip scripts/dev-apps.sh vietpdf
VIETPDF_ZIP=VietPDF-v0.2.6-linux-x64.zip scripts/dev-apps.sh vietpdf
```

`build.sh` làm các bước sau:
1. lấy repo VietPDF ở đúng commit trên (đặt `VIETPDF_SRC` để dùng một bản checkout có sẵn ở đúng commit);
2. lấy craft-fonts ở đúng commit, đặt cạnh mã nguồn (`../craft-fonts`) để nhúng font lúc dựng;
3. chạy `cargo build --release --locked -p pdfcraft`;
4. sắp gói gồm `VietPDF.exe`, `vcruntime140.dll` (thư viện Visual C++ được phép đi kèm) và thư mục
   `licenses/`, cùng `SOURCE.txt` ghi repo và commit.

Chỉ để thử trên máy dev, đặt `VIETPDF_EXE` trỏ tới một `pdfcraft.exe` đã dựng sẵn để bỏ qua bước 3.

`scripts/dev-apps.sh vietpdf` ký gói vào kho TUF dev và ghi danh mục V-Store.

## Đã thử trên máy dev (14/12/2026)

- Hạ tầng chạy trực tiếp, không Docker (`scripts/dev-local.sh`), `veco-server` 1.25.1, VietLauncher dev.
- `build.sh` (với `VIETPDF_EXE`, bản dựng dev) và `scripts/dev-apps.sh vietpdf`: gói 103 MB được ký
  vào kho TUF dev; VietPDF hiện trong Cửa hàng của VietLauncher với logo, nhà phát triển, nhóm, mô tả,
  tính năng, nút Mã nguồn và Website.
- Chưa thử: cài, mở và gỡ VietPDF bằng VietLauncher; bản dựng `--release`.

Lưu ý trên Windows: nếu tên thư mục người dùng có ký tự như `'` hoặc dấu cách, Python của Windows
không đọc được đường dẫn mặc định `~/.feco-dev-ext` mà Git Bash truyền sang, và `zip_dir` tạo gói
rỗng. Đặt `FECO_EXT_DIR` là đường dẫn dạng `D:/...`, ví dụ `FECO_EXT_DIR=D:/veco-dev-ext`.

## Giấy phép

- VietPDF và pdfcraft: MIT OR Apache-2.0 (`licenses/LICENSE-MIT`, `licenses/LICENSE-APACHE`, `licenses/NOTICE`).
- Thành phần bên thứ ba: `licenses/ATTRIBUTION.md` và các tệp trong `licenses/third-party/`.
- Font: OFL-1.1 (`licenses/fonts/`).
- Logo VietPDF thuộc VietSoft, không thuộc giấy phép mã nguồn (`licenses/LICENSE-brand.txt`).

## Chưa xong trước khi phát hành thật

- Ký Authenticode cho `VietPDF.exe` (gói chưa ký bị `v-dev` từ chối).
- `rundll32` không kèm đường dẫn đầy đủ trong craft-libs (SCAN.md).
