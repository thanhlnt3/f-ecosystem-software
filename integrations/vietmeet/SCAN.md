# Quét VietMeet trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 16/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietMeet, `main`
- **Commit**: `208717c84a373f4c13f581bb2c6d79c737f46cd2`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietMeet 208717c84a373f4c13f581bb2c6d79c737f46cd2
  ```

- **Phạm vi**: 98 (1219 KB) tệp, thư viện đọc từ lockfile: 662 (crates.io 662); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 0 |
| high | 0 | 0 |
| medium | 7 | 0 |
| info | 0 | 0 |

## Phát hiện còn lại

| Mức | Luật | Tệp | Mô tả | Trích đoạn |
|---|---|---|---|---|
| medium | `vulnerability.osv` | `Cargo.lock:575` | chrono 0.4.46 (crates.io): RUSTSEC-2026-0543 [không rõ mức] chrono is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:915` | crypto-bigint 0.5.5 (crates.io): RUSTSEC-2026-0387 [không rõ mức] Multiple timing variability issues in operations intended to be constant-time |  |
| medium | `vulnerability.osv` | `Cargo.lock:943` | curve25519-dalek 4.1.3 (crates.io): RUSTSEC-2026-0620 [không rõ mức] Scalar Multiplication Arithmetic Bug in AVX-512 Backend |  |
| medium | `vulnerability.osv` | `Cargo.lock:2707` | libsqlite3-sys 0.30.1 (crates.io): RUSTSEC-2026-0459 [không rõ mức] `libsqlite3-sys` via C SQLite CVE-2026-119375 |  |
| medium | `vulnerability.osv` | `Cargo.lock:3881` | paste 1.0.15 (crates.io): RUSTSEC-2024-0436 [không rõ mức] paste - no longer maintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:4566` | rsa 0.9.10 (crates.io): GHSA-c38w-74pg-36hr [MODERATE] Marvin Attack: potential key recovery through timing sidechannels |  |
| medium | `vulnerability.osv` | `Cargo.lock:4566` | rsa 0.9.10 (crates.io): RUSTSEC-2023-0071 [MODERATE] Marvin Attack: potential key recovery through timing sidechannels |  |
