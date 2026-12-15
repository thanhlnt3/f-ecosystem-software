# Quét VietSlide trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 16/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietSlide, `v0.1-beta`
- **Commit**: `cc09518ef0bcb3fcb9882103519336ad8763235b`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietSlide cc09518ef0bcb3fcb9882103519336ad8763235b integrations/vietslide/scan-allow.toml
  ```

- **Phạm vi**: 1193 (22379 KB) tệp, thư viện đọc từ lockfile: 1199 (crates.io 1199); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 2 |
| high | 0 | 3 |
| medium | 16 | 4 |
| info | 0 | 0 |

## Đã cho phép

9 phát hiện của `zip` 3.0.0 (2 critical, 3 high, 4 medium) đều ở hàm giải nén ra thư mục (`extract`), VietSlide không gọi; lý do ghi trong `scan-allow.toml`. Đề nghị nhóm VietSlide nâng `zip` lên bản đã vá.

## Phát hiện còn lại

| Mức | Luật | Tệp | Mô tả | Trích đoạn |
|---|---|---|---|---|
| medium | `vulnerability.osv` | `Cargo.lock:2355` | rustybuzz 0.20.1 (crates.io): RUSTSEC-2026-0206 [không rõ mức] `rustybuzz` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:2835` | ttf-parser 0.25.1 (crates.io): RUSTSEC-2026-0192 [không rõ mức] `ttf-parser` is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:939` | chrono 0.4.45 (crates.io): RUSTSEC-2026-0543 [không rõ mức] chrono is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:2468` | curve25519-dalek 4.1.3 (crates.io): RUSTSEC-2026-0620 [không rõ mức] Scalar Multiplication Arithmetic Bug in AVX-512 Backend |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:6041` | paste 1.0.15 (crates.io): RUSTSEC-2024-0436 [không rõ mức] paste - no longer maintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:6389` | proc-macro-error 1.0.4 (crates.io): RUSTSEC-2024-0370 [không rõ mức] proc-macro-error is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:7069` | rustybuzz 0.20.1 (crates.io): RUSTSEC-2026-0206 [không rõ mức] `rustybuzz` is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:7223` | serde_json 1.0.154 (crates.io): RUSTSEC-2026-0649 [không rõ mức] Deserializing RawValue from Map skips JSON validation |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:7223` | serde_json 1.0.154 (crates.io): RUSTSEC-2026-0650 [không rõ mức] Parsing Value from untrusted input can overflow stack |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:7223` | serde_json 1.0.154 (crates.io): RUSTSEC-2026-0659 [không rõ mức] Deserialization of `bool` in a map key can produce non-UTF-8 error message |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:8274` | tokio 1.53.2 (crates.io): RUSTSEC-2026-0386 [không rõ mức] `AsyncFd::new` and related constructors violate I/O safety |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:8460` | ttf-parser 0.25.1 (crates.io): RUSTSEC-2026-0192 [không rõ mức] `ttf-parser` is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:8609` | url 2.5.8 (crates.io): RUSTSEC-2026-0592 [không rõ mức] Stack overflow in `Url::origin()` on nested `blob:` URLs |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10126` | zbus_names 4.3.4 (crates.io): RUSTSEC-2026-0371 [không rõ mức] `zbus_names` is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10325` | zvariant 5.15.0 (crates.io): RUSTSEC-2026-0370 [không rõ mức] `zvariant` is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10340` | zvariant_derive 5.15.0 (crates.io): RUSTSEC-2026-0372 [không rõ mức] `zvariant_derive` is unmaintained |  |
