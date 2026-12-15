# Quét VietMail trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 16/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietMail, `v0.1.0`
- **Commit**: `89352815af38408c4035a3361f46d89e5dafcd8e`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietMail 89352815af38408c4035a3361f46d89e5dafcd8e integrations/vietmail/scan-allow.toml
  ```

- **Phạm vi**: 388 (4425 KB) tệp, thư viện đọc từ lockfile: 656 (crates.io 656); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 1 |
| high | 0 | 0 |
| medium | 9 | 0 |
| info | 0 | 0 |

## Đã cho phép

1 critical: khóa giả `sk-t…` trong test `a_key_goes_to_the_official_endpoint_and_is_never_printed` (`#[cfg(test)]`), không phải khóa thật.

## Phát hiện còn lại

| Mức | Luật | Tệp | Mô tả | Trích đoạn |
|---|---|---|---|---|
| medium | `vulnerability.osv` | `Cargo.lock:1198` | crypto-bigint 0.5.5 (crates.io): RUSTSEC-2026-0387 [không rõ mức] Multiple timing variability issues in operations intended to be constant-time |  |
| medium | `vulnerability.osv` | `Cargo.lock:1263` | curve25519-dalek 4.1.3 (crates.io): RUSTSEC-2026-0620 [không rõ mức] Scalar Multiplication Arithmetic Bug in AVX-512 Backend |  |
| medium | `vulnerability.osv` | `Cargo.lock:4543` | rsa 0.9.10 (crates.io): GHSA-c38w-74pg-36hr [MODERATE] Marvin Attack: potential key recovery through timing sidechannels |  |
| medium | `vulnerability.osv` | `Cargo.lock:4543` | rsa 0.9.10 (crates.io): RUSTSEC-2023-0071 [MODERATE] Marvin Attack: potential key recovery through timing sidechannels |  |
| medium | `vulnerability.osv` | `Cargo.lock:7112` | zbus_names 4.3.5 (crates.io): RUSTSEC-2026-0371 [không rõ mức] `zbus_names` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:7265` | zvariant 5.15.1 (crates.io): RUSTSEC-2026-0370 [không rõ mức] `zvariant` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:7280` | zvariant_derive 5.15.1 (crates.io): RUSTSEC-2026-0372 [không rõ mức] `zvariant_derive` is unmaintained |  |
| medium | `secret.private_key` | `testdata/crypto/pgp/alice.sec.asc:1` | Khóa riêng (private key) (trong thư mục kiểm thử: có thể là khóa giả) | `lFgE****` |
| medium | `secret.private_key` | `testdata/crypto/pgp/bob.sec.asc:1` | Khóa riêng (private key) (trong thư mục kiểm thử: có thể là khóa giả) | `lQOY****` |
