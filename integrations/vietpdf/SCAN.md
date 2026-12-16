# Quét VietPDF trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3). Job CI `integration-scan` và workflow `integration-scan.yml` quét lại commit này, dùng `scan-allow.toml`.

- **Ngày quét**: 16/12/2026 (lần đầu 14/12/2026 ở commit `8ede511`)
- **Repo**: https://github.com/Qaci-Vietsoft/VietPDF, nhánh `mvp-wave1`
- **Commit**: `50858e7991d7e1d592f9b3b950748dfeda4dcfd1`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietPDF 50858e7991d7e1d592f9b3b950748dfeda4dcfd1 integrations/vietpdf/scan-allow.toml
  ```

- **Phạm vi**: 1.724 tệp, 831 thư viện crates.io đọc từ `Cargo.lock`, đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 1 |
| high | 0 | 0 |
| medium | 10 | 0 |
| info | 0 | 0 |

## Phát hiện đã cho phép

| Luật | Tệp | Lý do |
|---|---|---|
| `secret.assignment` | `crates/engine/src/tests.rs:17303` | Mật khẩu mẫu `MậtKhẩu@2026` trong test kiểm tra tệp mã hóa AES-256 với mật khẩu tiếng Việt. Không phải bí mật thật, không nằm trong gói. |

## Phát hiện medium ngoài thư viện

| Luật | Tệp | Nội dung |
|---|---|---|
| `secret.assignment` | `crates/ai/tests/it.rs:125` | Khóa API giả `khoa-thu-123` trong test Trợ lý AI; test gửi tới máy chủ giả ở `127.0.0.1`, không dùng khóa thật. |

## Phát hiện medium (thư viện trong `Cargo.lock`)

| Thư viện | Phiên bản | Mã | Nội dung |
|---|---|---|---|
| `rsa` | 0.10.0-rc.18 | RUSTSEC-2023-0071, GHSA-c38w-74pg-36hr | Marvin Attack: có thể lộ khóa qua kênh thời gian; chưa có bản vá ở crate `rsa` |
| `p521` | 0.14.0 | RUSTSEC-2026-0662 | có thể lộ khóa riêng khi ký với API digest/prehash |
| `tokio` | 1.53.1 | RUSTSEC-2026-0386 | `AsyncFd::new` và các hàm dựng liên quan vi phạm an toàn I/O |
| `chrono` | 0.4.45 | RUSTSEC-2026-0543 | ngừng bảo trì |
| `proc-macro-error` | 1.0.4 | RUSTSEC-2024-0370 | ngừng bảo trì |
| `zbus_names` | 4.3.4 | RUSTSEC-2026-0371 | ngừng bảo trì |
| `zvariant` | 5.15.0 | RUSTSEC-2026-0370 | ngừng bảo trì |
| `zvariant_derive` | 5.15.0 | RUSTSEC-2026-0372 | ngừng bảo trì |

Các thư viện này đến từ pdfcraft (upstream) và thư viện phụ thuộc của nó; VietPDF không thêm thư viện nào trong số đó. `rsa` và `p521` dùng cho ký số và kiểm chữ ký PDF; VietPDF chạy offline, không phải máy chủ ký, nhưng cần theo dõi bản vá và nâng phiên bản ở repo VietPDF. Medium không làm hỏng lần quét.

## Chưa làm

- Rà tay việc dựng (`build.rs` của các crate VietPDF), mạng và giấy phép thư viện (`cargo deny check licenses`) theo danh sách cho phép của V-Eco.
