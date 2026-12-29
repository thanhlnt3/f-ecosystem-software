# Quét VietPDF trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3). Job CI `integration-scan` và workflow `integration-scan.yml` quét lại commit này, dùng `scan-allow.toml`.

- **Ngày quét**: 29/12/2026 (VietPDF 0.2.6, thêm workflow dựng Windows, macOS, Linux; app như 0.2.5; trước đó 0.2.5 ở `41fd640`, 0.2.4 ở `0844cc7`, 0.2.3 ở `d1d1bcc`, 0.2.2 ở `b1031bc`; lần đầu 14/12/2026 ở commit `8ede511`)
- **Repo**: https://github.com/Qaci-Vietsoft/VietPDF, nhánh `mvp-wave1`
- **Commit**: `0558e5870c13e78be1a89f880c72d7b034fc0747`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietPDF 0558e5870c13e78be1a89f880c72d7b034fc0747 integrations/vietpdf/scan-allow.toml
  ```

- **Phạm vi**: 1.756 tệp, 844 thư viện crates.io đọc từ `Cargo.lock`, đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 1 |
| high | 0 | 0 |
| medium | 11 | 0 |
| info | 0 | 0 |

## Phát hiện đã cho phép

| Luật | Tệp | Lý do |
|---|---|---|
| `secret.assignment` | `crates/engine/src/tests.rs:17303` | Mật khẩu mẫu `MậtKhẩu@2026` trong test kiểm tra tệp mã hóa AES-256 với mật khẩu tiếng Việt. Không phải bí mật thật, không nằm trong gói. |

## Phát hiện medium ngoài thư viện

| Luật | Tệp | Nội dung |
|---|---|---|
| `secret.assignment` | `crates/ai/tests/it.rs` | Khóa API giả trong test Trợ lý AI; test gửi tới máy chủ giả ở `127.0.0.1`, không dùng khóa thật. |

## Phát hiện medium (thư viện trong `Cargo.lock`)

| Thư viện | Phiên bản | Mã | Nội dung |
|---|---|---|---|
| `rsa` | 0.10.0-rc.18 | RUSTSEC-2023-0071, GHSA-c38w-74pg-36hr | Marvin Attack: có thể lộ khóa qua kênh thời gian; chưa có bản vá ở crate `rsa` |
| `p521` | 0.14.0 | RUSTSEC-2026-0662 | có thể lộ khóa riêng khi ký với API digest/prehash |
| `tokio` | 1.53.1 | RUSTSEC-2026-0386 | `AsyncFd::new` và các hàm dựng liên quan vi phạm an toàn I/O |
| `chrono` | 0.4.45 | RUSTSEC-2026-0543 | ngừng bảo trì |
| `proc-macro-error` | 1.0.4 | RUSTSEC-2024-0370 | ngừng bảo trì |
| `zbus` | 5.19.0 | RUSTSEC-2026-0724 | thư báo có trường tiêu đề lạ có thể cắt chương trình khỏi D-Bus (chỉ dùng trên Linux; cảnh báo mới, thư viện không đổi so với 0.2.4; 0.2.6 giữ nguyên) |
| `zbus_names` | 4.3.4 | RUSTSEC-2026-0371 | ngừng bảo trì |
| `zvariant` | 5.15.0 | RUSTSEC-2026-0370 | ngừng bảo trì |
| `zvariant_derive` | 5.15.0 | RUSTSEC-2026-0372 | ngừng bảo trì |

Các thư viện này đến từ pdfcraft (upstream) và thư viện phụ thuộc của nó; VietPDF không thêm thư viện nào trong số đó. `rsa` và `p521` dùng cho ký số và kiểm chữ ký PDF; VietPDF chạy offline, không phải máy chủ ký, nhưng cần theo dõi bản vá và nâng phiên bản ở repo VietPDF. Medium không làm hỏng lần quét.

## Rà tay (14/12/2026, trước khi gộp vào nhánh chính)

Đọc mã nguồn tại commit trên và thư viện git của nó (craft-libs `9888a58`); không chạy app.

- **Mạng**: mặc định không gửi gì ra ngoài. `craft-update` có trong tệp chạy nhưng nguồn bản cập nhật
  luôn rỗng (`crates/ui-egui/src/app.rs`) và kiểm tra lúc mở app tắt mặc định; tải font của
  `craft-font-store` không được gọi tới. Chỉ khi người dùng bấm mới mở mạng: liên kết trong PDF
  (http/https/mailto, có hỏi trước), liên kết Trợ giúp/Giới thiệu.
- **Dựng**: `build.rs` của VietPDF và craft-libs không tải gì, không ghi ngoài `OUT_DIR`. `build.rs` của
  winprint tải PDFium chỉ khi bật feature `pdfium`; cả hai nơi dùng đều tắt.
- **Hành động trong PDF**: GoToR/Launch chỉ mở PDF trong app, từ chối đường dẫn mạng/thiết bị/URL
  (craft-docpath); tệp đính kèm không phải PDF chỉ lưu qua hộp thoại Lưu.
- **Không thấy** bí mật thật trong tệp chạy, tắt kiểm chứng chỉ TLS hay cửa hậu. Kênh điều khiển
  loopback chỉ bật khi có `--control` hoặc `PDFCRAFT_CONTROL_PORT` kèm token.

### Cần VietPDF sửa (đã báo, xem QUESTIONS.md 170–172)

Trả lời của Viện QACI (16/12/2026, VietPDF 0.2.1, commit `1c56d20`):

- **JavaScript**: app desktop tắt JavaScript và XFA ngay khi khởi động từ commit `1ff78b7` (10/12/2026,
  trước bản ghim đầu `8ede511`); giá trị mặc định ở engine (`Session::js_off`) chỉ dùng cho CLI và
  test. 0.2.1 tách bước này thành `PdfCraftApp::apply_desktop_settings` (gọi từ
  `apps/pdfcraft/src/main.rs`) và có test `the_desktop_start_turns_javascript_off_unless_the_user_turned_it_on`.
  Người dùng tự bật trong Tùy chọn thì lựa chọn đó được giữ.
- **Dữ liệu**: khi VietLauncher mở app (`FECO_APP_DATA_DIR`), nhật ký (`logs`), từ điển (`Dictionary`),
  clipboard (`Clipboard`), cài đặt và khôi phục đều nằm trong thư mục đó.
- **Chữ "PdfCraft"**: giao diện mọi ngôn ngữ (kể cả tiếng Anh) không còn tên này (`i18n::rebrand`), cùng
  tiêu đề cửa sổ, thông tin phiên bản, `Producer` của PDF tạo mới, tên app khi ký, DOCX/RTF xuất ra;
  "ArtCraft Launcher" đổi thành VietLauncher; `OriginalFilename` là `VietPDF.exe`. Còn giữ tên thư mục
  dữ liệu cũ ngoài VietLauncher (để không mất cài đặt) và chữ trong CLI cho lập trình viên.
- **`rundll32`**: nằm trong craft-libs, chưa sửa ở VietPDF.

| Mức | Vấn đề | Chỗ |
|---|---|---|
| medium | JavaScript trong PDF **bật** mặc định (`Session::js_off` mặc định `false`). Đã giới hạn: Boa không đọc tệp, không mạng; script lúc mở chỉ được tô sáng, phóng, chuyển trang; mở URL phải hỏi; `submitForm` không gửi. | `crates/engine/src/session.rs`, `crates/engine/src/js.rs` |
| medium | Nhật ký, từ điển, bộ nhớ đệm clipboard ghi vào `%LOCALAPPDATA%\PdfCraft`, không vào `FECO_APP_DATA_DIR`; gỡ app bằng VietLauncher không xóa các thư mục này. | `apps/pdfcraft/src/main.rs`, `crates/ui-egui/src/persist/recovery.rs` |
| low | Giao diện tiếng Anh còn chữ "PdfCraft" (màn hình chào, Tùy chọn, hộp thoại cập nhật, "Sao chép thông tin phiên bản") và nhắc "ArtCraft Launcher" ở trang Tùy chọn ▸ Agents; `OriginalFilename` trong tệp chạy là `pdfcraft.exe`. Tiếng Việt, tiêu đề cửa sổ, hộp Giới thiệu và `ProductName` đã là VietPDF. | `crates/ui-egui/src/...`, `apps/pdfcraft/build.rs` |
| low | `open_external` gọi `rundll32` không kèm đường dẫn đầy đủ (craft-libs `platform/src/open.rs`). | craft-libs |

### Giấy phép thư viện theo danh sách cho phép của V-Eco

`cargo deny check licenses` với danh sách của V-Eco: 3 giấy phép trong tệp chạy `pdfcraft` chưa có trong
danh sách lúc quét (đều là giấy phép dễ dãi, không phải GPL). Chủ dự án đã cho phép cả ba ngày
14/12/2026 (QUESTIONS.md 170); danh sách trong `deny.toml` đã có chúng.

| Giấy phép | Thư viện | Đường vào tệp chạy |
|---|---|---|
| IJG | `jpeg-encoder` 0.6.1 | `craft-image-codecs` → `pdfcraft-engine` |
| CDLA-Permissive-2.0 | `webpki-roots` 1.0.11 (chứng chỉ gốc TLS) | `ureq` → `craft-update`, `craft-font-store` |
| Ubuntu-font-1.0 | `epaint_default_fonts` 0.37.0 (font mặc định của egui) | `craft-ui-contract` (build) → `craft-ui` |

`webpki-root-certs` (CDLA-Permissive-2.0) chỉ có trên nền khác, không vào gói Windows.
