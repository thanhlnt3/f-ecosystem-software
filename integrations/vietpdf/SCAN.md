# Quét VietPDF trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 17/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietPDF, `mvp-wave1`
- **Commit**: `75c8f9790052346295323502e94311a40ce63675`
- **Bản trước**: `mvp-wave1` tại `8ede511`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietPDF 75c8f9790052346295323502e94311a40ce63675 integrations/vietpdf/scan-allow.toml
  ```

- **Phạm vi**: 1746 (48675 KB) tệp, thư viện đọc từ lockfile: 844 (crates.io 844); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 1 |
| high | 0 | 0 |
| medium | 10 | 0 |
| info | 0 | 0 |

## Phát hiện

| Mức | Luật | Tệp | Mô tả | Trích đoạn |
|---|---|---|---|---|
| medium | `vulnerability.osv` | `Cargo.lock:1108` | chrono 0.4.45 (crates.io): RUSTSEC-2026-0543 [không rõ mức] chrono is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:6140` | p521 0.14.0 (crates.io): RUSTSEC-2026-0662 [không rõ mức] `p521` can potentially leak private keys used with digest/prehash signing APIs |  |
| medium | `vulnerability.osv` | `Cargo.lock:7252` | proc-macro-error 1.0.4 (crates.io): RUSTSEC-2024-0370 [không rõ mức] proc-macro-error is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:7828` | rsa 0.10.0-rc.18 (crates.io): GHSA-c38w-74pg-36hr [MODERATE] Marvin Attack: potential key recovery through timing sidechannels |  |
| medium | `vulnerability.osv` | `Cargo.lock:7828` | rsa 0.10.0-rc.18 (crates.io): RUSTSEC-2023-0071 [MODERATE] Marvin Attack: potential key recovery through timing sidechannels |  |
| medium | `vulnerability.osv` | `Cargo.lock:9245` | tokio 1.53.1 (crates.io): RUSTSEC-2026-0386 [không rõ mức] `AsyncFd::new` and related constructors violate I/O safety |  |
| medium | `vulnerability.osv` | `Cargo.lock:11033` | zbus_names 4.3.4 (crates.io): RUSTSEC-2026-0371 [không rõ mức] `zbus_names` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:11224` | zvariant 5.15.0 (crates.io): RUSTSEC-2026-0370 [không rõ mức] `zvariant` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:11239` | zvariant_derive 5.15.0 (crates.io): RUSTSEC-2026-0372 [không rõ mức] `zvariant_derive` is unmaintained |  |
| medium | `secret.assignment` | `crates/ai/tests/it.rs:125` | Gán bí mật bằng chuỗi cố định (api_key) (trong thư mục kiểm thử: có thể là khóa giả) | `khoa****` |

## Đã xem xét và cho phép

| Mức | Luật | Tệp | Lý do |
|---|---|---|---|
| critical | `secret.assignment` | `crates/engine/src/tests.rs:17303` | Mật khẩu mẫu "MậtKhẩu@2026" trong test của VietPDF (initials_on_three_pages_undo_one_at_a_time_and_an_encrypted_file_stays_encrypted, aes256_vietnamese_passwords_open_precomposed_or_decomposed): kiểm tra tệp mã hóa AES-256 với mật khẩu tiếng Việt. Không phải bí mật thật, không nằm trong gói phát hành. |

## Rà tay (14/12/2026, bản trước tại commit `8ede511`)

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
