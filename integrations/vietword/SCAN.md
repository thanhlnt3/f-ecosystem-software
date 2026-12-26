# Quét VietWord trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 21/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietWord, `v0.1.0`
- **Commit**: `c7f8230f4385ca9962723fc194d90a4ca7e91dcb`
- **Bản trước**: `main` tại `fa5a0d3`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietWord c7f8230f4385ca9962723fc194d90a4ca7e91dcb
  ```

- **Phạm vi**: 258 (3583 KB) tệp, thư viện đọc từ lockfile: 488 (crates.io 488); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 0 |
| high | 0 | 0 |
| medium | 4 | 0 |
| info | 1 | 0 |

## Phát hiện

| Mức | Luật | Tệp | Mô tả | Trích đoạn |
|---|---|---|---|---|
| medium | `vulnerability.osv` | `Cargo.lock:689` | chrono 0.4.46 (crates.io): RUSTSEC-2026-0543 [không rõ mức] chrono is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:4985` | zbus_names 4.3.5 (crates.io): RUSTSEC-2026-0371 [không rõ mức] `zbus_names` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:5157` | zvariant 5.15.1 (crates.io): RUSTSEC-2026-0370 [không rõ mức] `zvariant` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:5172` | zvariant_derive 5.15.1 (crates.io): RUSTSEC-2026-0372 [không rõ mức] `zvariant_derive` is unmaintained |  |
| info | `suspicious.download_exec` | `docs/vietsoft/01-quy-trinh/02-huong-dan-openspec.md:51` | Tải mã từ mạng rồi chạy ngay trong tài liệu |  |
