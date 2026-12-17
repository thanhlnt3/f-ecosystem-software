# Quét VietSlide trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 17/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietSlide, `v0.2-beta`
- **Commit**: `ced7a75dfefecaaa8dbab446d802742a809f22e1`
- **Bản trước**: v0.1-beta (`cc09518`)
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietSlide ced7a75dfefecaaa8dbab446d802742a809f22e1 integrations/vietslide/scan-allow.toml
  ```

- **Phạm vi**: 1207 (22603 KB) tệp, thư viện đọc từ lockfile: 1199 (crates.io 1199); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 2 |
| high | 0 | 3 |
| medium | 16 | 4 |
| info | 0 | 0 |

## Phát hiện

| Mức | Luật | Tệp | Mô tả | Trích đoạn |
|---|---|---|---|---|
| medium | `vulnerability.osv` | `Cargo.lock:2355` | rustybuzz 0.20.1 (crates.io): RUSTSEC-2026-0206 [không rõ mức] `rustybuzz` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:2835` | ttf-parser 0.25.1 (crates.io): RUSTSEC-2026-0192 [không rõ mức] `ttf-parser` is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:939` | chrono 0.4.45 (crates.io): RUSTSEC-2026-0543 [không rõ mức] chrono is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:2468` | curve25519-dalek 4.1.3 (crates.io): RUSTSEC-2026-0620 [không rõ mức] Scalar Multiplication Arithmetic Bug in AVX-512 Backend |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:6042` | paste 1.0.15 (crates.io): RUSTSEC-2024-0436 [không rõ mức] paste - no longer maintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:6390` | proc-macro-error 1.0.4 (crates.io): RUSTSEC-2024-0370 [không rõ mức] proc-macro-error is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:7070` | rustybuzz 0.20.1 (crates.io): RUSTSEC-2026-0206 [không rõ mức] `rustybuzz` is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:7224` | serde_json 1.0.154 (crates.io): RUSTSEC-2026-0649 [không rõ mức] Deserializing RawValue from Map skips JSON validation |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:7224` | serde_json 1.0.154 (crates.io): RUSTSEC-2026-0650 [không rõ mức] Parsing Value from untrusted input can overflow stack |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:7224` | serde_json 1.0.154 (crates.io): RUSTSEC-2026-0659 [không rõ mức] Deserialization of `bool` in a map key can produce non-UTF-8 error message |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:8275` | tokio 1.53.2 (crates.io): RUSTSEC-2026-0386 [không rõ mức] `AsyncFd::new` and related constructors violate I/O safety |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:8461` | ttf-parser 0.25.1 (crates.io): RUSTSEC-2026-0192 [không rõ mức] `ttf-parser` is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:8610` | url 2.5.8 (crates.io): RUSTSEC-2026-0592 [không rõ mức] Stack overflow in `Url::origin()` on nested `blob:` URLs |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10138` | zbus_names 4.3.4 (crates.io): RUSTSEC-2026-0371 [không rõ mức] `zbus_names` is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10337` | zvariant 5.15.0 (crates.io): RUSTSEC-2026-0370 [không rõ mức] `zvariant` is unmaintained |  |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10352` | zvariant_derive 5.15.0 (crates.io): RUSTSEC-2026-0372 [không rõ mức] `zvariant_derive` is unmaintained |  |

## Đã xem xét và cho phép

| Mức | Luật | Tệp | Lý do |
|---|---|---|---|
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10268` | zip 3.0.0: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369 (critical) và các cảnh báo high đều nằm ở ZipArchive::extract / ZipStreamReader::extract (giải nén ra thư mục, quyền Unix qua symlink). VietSlide chỉ đọc từng mục .pptx trong bộ nhớ, không gọi extract (đã tìm trong mã nguồn tại commit ghim); quyền Unix không áp dụng trên Windows. Đã đề nghị nhóm VietSlide nâng zip (SCAN.md). |
| critical | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10268` | zip 3.0.0: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369 (critical) và các cảnh báo high đều nằm ở ZipArchive::extract / ZipStreamReader::extract (giải nén ra thư mục, quyền Unix qua symlink). VietSlide chỉ đọc từng mục .pptx trong bộ nhớ, không gọi extract (đã tìm trong mã nguồn tại commit ghim); quyền Unix không áp dụng trên Windows. Đã đề nghị nhóm VietSlide nâng zip (SCAN.md). |
| high | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10268` | zip 3.0.0: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369 (critical) và các cảnh báo high đều nằm ở ZipArchive::extract / ZipStreamReader::extract (giải nén ra thư mục, quyền Unix qua symlink). VietSlide chỉ đọc từng mục .pptx trong bộ nhớ, không gọi extract (đã tìm trong mã nguồn tại commit ghim); quyền Unix không áp dụng trên Windows. Đã đề nghị nhóm VietSlide nâng zip (SCAN.md). |
| high | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10268` | zip 3.0.0: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369 (critical) và các cảnh báo high đều nằm ở ZipArchive::extract / ZipStreamReader::extract (giải nén ra thư mục, quyền Unix qua symlink). VietSlide chỉ đọc từng mục .pptx trong bộ nhớ, không gọi extract (đã tìm trong mã nguồn tại commit ghim); quyền Unix không áp dụng trên Windows. Đã đề nghị nhóm VietSlide nâng zip (SCAN.md). |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10268` | zip 3.0.0: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369 (critical) và các cảnh báo high đều nằm ở ZipArchive::extract / ZipStreamReader::extract (giải nén ra thư mục, quyền Unix qua symlink). VietSlide chỉ đọc từng mục .pptx trong bộ nhớ, không gọi extract (đã tìm trong mã nguồn tại commit ghim); quyền Unix không áp dụng trên Windows. Đã đề nghị nhóm VietSlide nâng zip (SCAN.md). |
| critical | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10268` | zip 3.0.0: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369 (critical) và các cảnh báo high đều nằm ở ZipArchive::extract / ZipStreamReader::extract (giải nén ra thư mục, quyền Unix qua symlink). VietSlide chỉ đọc từng mục .pptx trong bộ nhớ, không gọi extract (đã tìm trong mã nguồn tại commit ghim); quyền Unix không áp dụng trên Windows. Đã đề nghị nhóm VietSlide nâng zip (SCAN.md). |
| high | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10268` | zip 3.0.0: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369 (critical) và các cảnh báo high đều nằm ở ZipArchive::extract / ZipStreamReader::extract (giải nén ra thư mục, quyền Unix qua symlink). VietSlide chỉ đọc từng mục .pptx trong bộ nhớ, không gọi extract (đã tìm trong mã nguồn tại commit ghim); quyền Unix không áp dụng trên Windows. Đã đề nghị nhóm VietSlide nâng zip (SCAN.md). |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10268` | zip 3.0.0: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369 (critical) và các cảnh báo high đều nằm ở ZipArchive::extract / ZipStreamReader::extract (giải nén ra thư mục, quyền Unix qua symlink). VietSlide chỉ đọc từng mục .pptx trong bộ nhớ, không gọi extract (đã tìm trong mã nguồn tại commit ghim); quyền Unix không áp dụng trên Windows. Đã đề nghị nhóm VietSlide nâng zip (SCAN.md). |
| medium | `vulnerability.osv` | `deckcraft-base/Cargo.lock:10268` | zip 3.0.0: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369 (critical) và các cảnh báo high đều nằm ở ZipArchive::extract / ZipStreamReader::extract (giải nén ra thư mục, quyền Unix qua symlink). VietSlide chỉ đọc từng mục .pptx trong bộ nhớ, không gọi extract (đã tìm trong mã nguồn tại commit ghim); quyền Unix không áp dụng trên Windows. Đã đề nghị nhóm VietSlide nâng zip (SCAN.md). |
