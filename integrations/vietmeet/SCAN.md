# Quét VietMeet trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 17/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietMeet, `main`
- **Commit**: `47cdc5c566686c38f4c3faeb840110c03365a4ca`
- **Bản trước**: `main` tại `208717c`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietMeet 47cdc5c566686c38f4c3faeb840110c03365a4ca
  ```

- **Phạm vi**: 193 (2632 KB) tệp, thư viện đọc từ lockfile: 677 (crates.io 677); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 0 |
| high | 0 | 0 |
| medium | 7 | 0 |
| info | 0 | 0 |

## Phát hiện

| Mức | Luật | Tệp | Mô tả | Trích đoạn |
|---|---|---|---|---|
| medium | `vulnerability.osv` | `Cargo.lock:604` | chrono 0.4.46 (crates.io): RUSTSEC-2026-0543 [không rõ mức] chrono is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:944` | crypto-bigint 0.5.5 (crates.io): RUSTSEC-2026-0387 [không rõ mức] Multiple timing variability issues in operations intended to be constant-time |  |
| medium | `vulnerability.osv` | `Cargo.lock:972` | curve25519-dalek 4.1.3 (crates.io): RUSTSEC-2026-0620 [không rõ mức] Scalar Multiplication Arithmetic Bug in AVX-512 Backend |  |
| medium | `vulnerability.osv` | `Cargo.lock:2777` | libsqlite3-sys 0.30.1 (crates.io): RUSTSEC-2026-0459 [không rõ mức] `libsqlite3-sys` via C SQLite CVE-2026-119375 |  |
| medium | `vulnerability.osv` | `Cargo.lock:3952` | paste 1.0.15 (crates.io): RUSTSEC-2024-0436 [không rõ mức] paste - no longer maintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:4648` | rsa 0.9.10 (crates.io): GHSA-c38w-74pg-36hr [MODERATE] Marvin Attack: potential key recovery through timing sidechannels |  |
| medium | `vulnerability.osv` | `Cargo.lock:4648` | rsa 0.9.10 (crates.io): RUSTSEC-2023-0071 [MODERATE] Marvin Attack: potential key recovery through timing sidechannels |  |
