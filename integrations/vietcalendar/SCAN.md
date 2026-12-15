# Quét VietCalendar trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3). Job CI `integration-scan` và workflow `integration-scan.yml` quét lại commit này, dùng `scan-allow.toml`.

- **Ngày quét**: 14/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietCalendar, tag `v0.1.2`
- **Commit**: `290d88058b1377be0803c9e33244e7799a2dc221`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietCalendar 290d88058b1377be0803c9e33244e7799a2dc221 integrations/vietcalendar/scan-allow.toml
  ```

- **Phạm vi**: 374 tệp (6.386 KB), 663 thư viện đọc từ lockfile (`Cargo.lock` 654 crates.io, `package-lock.json` 9 npm), đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 0 |
| high | 0 | 0 |
| medium | 16 | 0 |
| info | 0 | 0 |

## Phát hiện medium (thư viện trong `Cargo.lock`)

| Thư viện | Phiên bản | Mã | Nội dung |
|---|---|---|---|
| `chrono` | 0.4.45 | RUSTSEC-2026-0543 | ngừng bảo trì |
| `chrono-tz` | 0.10.4 | RUSTSEC-2026-0555 | ngừng bảo trì |
| `crypto-bigint` | 0.5.5 | RUSTSEC-2026-0387 | nhiều vấn đề về thời gian thực thi không hằng số |
| `curve25519-dalek` | 4.1.3 | RUSTSEC-2026-0620 | lỗi số học nhân vô hướng trên backend AVX-512 |
| `lettre` | 0.11.25 | RUSTSEC-2026-0665 .. RUSTSEC-2026-0669 | 5 cảnh báo gửi mail (`FileTransport::read`, line ending, MIME wasm32, CR/LF header, SMTP command) — chỉ dùng ở `apps/api-rs`, không vào gói desktop |
| `libsqlite3-sys` | 0.30.1 | RUSTSEC-2026-0459 | CVE-2026-119375 trong C SQLite đi kèm |
| `rsa` | 0.9.10 | RUSTSEC-2023-0071, GHSA-c38w-74pg-36hr | Marvin Attack: có thể lộ khóa qua kênh thời gian |
| `unsafe-libyaml` | 0.2.11 | RUSTSEC-2024-0449 | ngừng bảo trì |
| `zbus_names` | 4.3.5 | RUSTSEC-2026-0371 | ngừng bảo trì |
| `zvariant` | 5.15.1 | RUSTSEC-2026-0370 | ngừng bảo trì |
| `zvariant_derive` | 5.15.1 | RUSTSEC-2026-0372 | ngừng bảo trì |

Không có phát hiện `critical` hay `high`; medium không làm hỏng lần quét. Cần theo dõi bản vá `lettre` (trên `apps/api-rs`), `libsqlite3-sys` và `rsa` ở repo VietCalendar.

## Rà tay

- **Bí mật**: không có khóa thật, token hay tệp `.env` trong mã nguồn.
- **Giấy phép**: `apps/desktop/LICENSE` là MIT; `apps/desktop/vendor/fsdk` là `MIT OR Apache-2.0` lấy từ V-Eco.
- **Xác thực V-Eco**: `apps/api-rs/src/feco.rs` kiểm tra token qua JWKS hoặc OAuth2 introspection (chỉ chấp nhận HTTPS hoặc loopback HTTP), đối chiếu `sub` pairwise với bảng `app_user` (`feco_issuer`, `feco_subject`) và yêu cầu `email_verified = true` từ `/v1/me`.
- **Ghi chú nhỏ cho lần cập nhật sau ở repo VietCalendar**: `apps/desktop/f-app.toml` tại tag `v0.1.2` vẫn ghi `source = "https://github.com/XyzHuy/vietcalendar"` và nhắc tên cũ `F-Eco` / `F-Launcher` trong `description` và `release_notes` (không ảnh hưởng tới việc dựng hay chạy thử; `scripts/dev-apps.sh vietcalendar` đã dùng URL `Qaci-Vietsoft/VietCalendar` và tên `V-Eco` / `VietLauncher`).
