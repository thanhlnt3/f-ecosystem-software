# VietMail cho VietLauncher

VietMail là ứng dụng thư điện tử trên Windows x64. [Bản thử nghiệm v0.2.0](https://github.com/Qaci-Vietsoft/VietMail/releases/tag/v0.2.0) hỗ trợ IMAP/SMTP, soạn thư ngoại tuyến, tìm kiếm tiếng Việt không dấu, kiểm tra chính tả và trợ lý AI qua Claude Code trên máy hoặc khóa API.

## Thử trên máy phát triển

Trong Git Bash ở gốc kho V-Eco, dùng Rust, Git, curl và Python 3. Để chỉ quét [mã nguồn](https://github.com/Qaci-Vietsoft/VietMail/tree/128d129029dfa9287dffdb808bd7e11f1a1feb31) và kiểm tra ZIP, chạy

```bash
integrations/vietmail/fetch-desktop.sh
```

Script đọc [DESKTOP_PACKAGE](DESKTOP_PACKAGE), quét commit, tải ZIP từ GitHub Release rồi kiểm tra SHA-256, danh sách tệp và CRC. Gói hợp lệ nằm ở `$FECO_EXT_DIR/vietmail/`, mặc định là `~/.feco-dev-ext/vietmail/`. Xem [kết quả quét](SCAN.md) và [giấy phép](NOTICE.md).

Khi Hydra và PostgreSQL đang chạy và đã khởi tạo kho TUF bằng `scripts/dev-launcher.sh setup`, chạy

```bash
scripts/dev-apps.sh vietmail
```

Lệnh tự chạy bước kiểm tra ZIP, đăng ký client OAuth công khai, ký metadata TUF cho ZIP gốc và ghi danh mục dev. Tệp khởi chạy là `vietmail-desktop.exe`. Bản này chưa có chữ ký Authenticode nên chỉ dùng để thử trên môi trường dev.

## Kiểm tra từ Launcher

1. Cài VietMail từ danh mục dev. Mở ứng dụng và kiểm tra phiên VietSoft. VietMail đổi mã khởi chạy qua PKCE với địa chỉ chuyển hướng `http://127.0.0.1:47280/callback`. Theo [manifest](https://github.com/Qaci-Vietsoft/VietMail/blob/128d129029dfa9287dffdb808bd7e11f1a1feb31/f-app.toml), quyền hồ sơ là bắt buộc, email là tùy chọn.
2. Chọn **Xem thử hộp thư mẫu** để đọc và soạn thư ngoại tuyến. Phiên VietSoft không cấp quyền đọc hộp thư Gmail. Để thử Gmail, thêm tài khoản thử với mật khẩu ứng dụng Google.
3. Đóng và mở lại từ Launcher. Kiểm tra thư và nháp trong cùng hồ sơ `FECO_APP_DATA_DIR`. Khi nâng cấp, kiểm tra lại hồ sơ này. Với Gmail, kiểm tra sau gửi và đồng bộ chỉ còn một thư đã gửi và không còn nháp tương ứng.

Khi cập nhật, đối chiếu tag với commit, URL và SHA-256 trong DESKTOP_PACKAGE. Đọc lại ngoại lệ quét trước khi thay commit. Dùng số phiên bản mới cho mỗi ZIP mới.

## Ghi chú của V-Eco

- V-Eco không dựng VietMail: chỉ ghim phiên bản, commit và SHA-256 của ZIP phát hành, quét mã nguồn ở commit đó và ký nguyên ZIP vào kho (thay đổi `subapp-code-independence`). Ngày 18/12/2026, ZIP v0.2.0 khớp SHA-256 đã ghim; `vietmail-desktop.exe` dùng C runtime tĩnh (không cần `vcruntime140.dll`).
- VietMail và VietCalendar cùng dùng redirect `http://127.0.0.1:47280/callback` (QUESTIONS.md 192).
- ZIP chưa có danh sách giấy phép của thư viện Rust đi kèm (QUESTIONS.md 196).
