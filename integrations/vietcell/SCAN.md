# Quét VietCell trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 16/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietCell, `preview-2026.12.10-27e0ce0`
- **Commit**: `27e0ce06a2a0e3daae66c4079588cfa48dd1ea20`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietCell 27e0ce06a2a0e3daae66c4079588cfa48dd1ea20
  ```

- **Phạm vi**: 410 (4089 KB) tệp, thư viện đọc từ lockfile: 466 (crates.io 466); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 0 |
| high | 0 | 0 |
| medium | 5 | 0 |
| info | 0 | 0 |

## Phát hiện còn lại

| Mức | Luật | Tệp | Mô tả | Trích đoạn |
|---|---|---|---|---|
| medium | `vulnerability.osv` | `Cargo.lock:675` | chrono 0.4.45 (crates.io): RUSTSEC-2026-0543 [không rõ mức] chrono is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:3800` | ttf-parser 0.25.1 (crates.io): RUSTSEC-2026-0192 [không rõ mức] `ttf-parser` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:4894` | zbus_names 4.3.5 (crates.io): RUSTSEC-2026-0371 [không rõ mức] `zbus_names` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:5025` | zvariant 5.15.1 (crates.io): RUSTSEC-2026-0370 [không rõ mức] `zvariant` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:5040` | zvariant_derive 5.15.1 (crates.io): RUSTSEC-2026-0372 [không rõ mức] `zvariant_derive` is unmaintained |  |
