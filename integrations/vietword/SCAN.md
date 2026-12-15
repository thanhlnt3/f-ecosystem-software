# Quét VietWord trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 16/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietWord, `main`
- **Commit**: `32fe3d7fd21317d5019d5c7aa108e93c610beb7c`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietWord 32fe3d7fd21317d5019d5c7aa108e93c610beb7c
  ```

- **Phạm vi**: 143 (1752 KB) tệp, thư viện đọc từ lockfile: 399 (crates.io 399); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 0 |
| high | 0 | 0 |
| medium | 3 | 0 |
| info | 1 | 0 |

## Phát hiện còn lại

| Mức | Luật | Tệp | Mô tả | Trích đoạn |
|---|---|---|---|---|
| medium | `vulnerability.osv` | `Cargo.lock:4034` | zbus_names 4.3.5 (crates.io): RUSTSEC-2026-0371 [không rõ mức] `zbus_names` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:4173` | zvariant 5.15.1 (crates.io): RUSTSEC-2026-0370 [không rõ mức] `zvariant` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:4188` | zvariant_derive 5.15.1 (crates.io): RUSTSEC-2026-0372 [không rõ mức] `zvariant_derive` is unmaintained |  |
| info | `suspicious.download_exec` | `docs/vietsoft/01-quy-trinh/02-huong-dan-openspec.md:51` | Tải mã từ mạng rồi chạy ngay trong tài liệu |  |
