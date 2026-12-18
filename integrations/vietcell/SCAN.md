# Quét VietCell trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 17/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietCell, `handoff-2026.12.17-4cd98e8`
- **Commit**: `4cd98e854232af449175a3e1e02156a79c348ab1`
- **Bản trước**: preview-2026.12.10-27e0ce0 (`27e0ce0`)
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietCell 4cd98e854232af449175a3e1e02156a79c348ab1
  ```

- **Phạm vi**: 1227 (9343 KB) tệp, thư viện đọc từ lockfile: 714 (crates.io 648, npm 66); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 0 |
| high | 21 | 0 |
| medium | 7 | 0 |
| info | 0 | 0 |

## Phát hiện

| Mức | Luật | Tệp | Mô tả | Trích đoạn |
|---|---|---|---|---|
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-25mm-r35j-6hgm [HIGH] node-tar UnpackSync never completes sync-stream extraction after any failing entry (PEND/UNPEND imbalance) |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-343g-5v7x-x325 [HIGH] node-tar: Uncapped linkpath drives quadratic getDirs in async path reservation causing uncatchable OOM DoS |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-3wwj-8j6r-q339 [HIGH] node-tar: Symlink containment bypass via chained symlinks lets tar.x() create links that resolve outside the extraction directory (regression since 7.5.5) |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-4pf9-5fpx-xmr6 [HIGH] node-tar: Symlink target escapes the extraction directory through an in-archive symlink chain |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-5qxq-cgm8-6j7r [HIGH] node-tar async extract: deep symlink linkpath reaches quadratic getDirs, causing uncatchable heap-exhaustion DoS |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-6wwr-g865-f46r [HIGH] node-tar: Nested symlink target can escape node-tar extraction root |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-72fp-85cc-g945 [HIGH] node-tar crashes the process with an uncaught exception on a 4-byte zstd magic header when the Node runtime lacks native zstd |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-7c32-79xj-j3jp [HIGH] node-tar: A small archive exhausts memory or CPU through path-reservation bookkeeping |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-9239-v992-p74f [HIGH] node-tar: Denial of service via unbounded memory allocation bypassing maxDecompressionRatio |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-98v3-7xjr-fg83 [HIGH] node-tar async extraction deadlocks permanently when an entry's linkpath is a hierarchical relative of its own path |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-9hmx-4f52-v64x [HIGH] node-tar: Decompression within the ratio limit is buffered in memory without backpressure, and zero-size entries queue without bound |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-ffhw-4r4q-5cwv [HIGH] node-tar: Global PAX extended header injects attacker-controlled linkpath into tar.Parser entries, bypassing strict-mode validation |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-gvrf-jx37-rjv5 [HIGH] node-tar: Symlink linkpath escape check is lexical: '..' after an in-archive symlink creates symlinks outside the extraction directory |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-hqgx-p3r3-2cfg [HIGH] node-tar: SymbolicLink extraction escapes the extraction directory on non-Windows hosts via a backslash separator differential |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-jmj2-9c5q-vw73 [HIGH] node-tar: Symlink linkpath containment bypass via entry paths ending in '/.' |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-mhqm-9wj8-w7r4 [HIGH] node-tar: Symlink containment bypass via nested symlink + '..' (lexical linkpath check) |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-mpg7-vg3p-wc3m [HIGH] node-tar: Newline injection in PAX extended-header records enables entry-attribute forgery (path overwrite → npm postinstall RCE on Windows) |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-qv2w-fc3h-pm27 [HIGH] node-tar: Archive framing differential from PAX size still being applied to GNU/PAX meta entries via ReadEntry and related size/precedence inconsistencies |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-rgjp-p5j7-w36x [HIGH] node-tar parses PAX extended headers by newline-splitting instead of length-delimiting, causing record dropping and forged-field injection |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-wpwg-r92p-fjjh [HIGH] node-tar: Incomplete NUL-byte truncation in ustar, GNU, and PAX names causes name differentials and async crashes |  |
| high | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-xm6h-2993-3ch9 [HIGH] node-tar PathReservations.getDirs() quadratic memory amplification via unbounded symlink linkpath depth — uncatchable OOM process kill |  |
| medium | `vulnerability.osv` | `Cargo.lock:740` | chrono 0.4.45 (crates.io): RUSTSEC-2026-0543 [không rõ mức] chrono is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:4057` | proc-macro-error 1.0.4 (crates.io): RUSTSEC-2024-0370 [không rõ mức] proc-macro-error is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:5674` | ttf-parser 0.25.1 (crates.io): RUSTSEC-2026-0192 [không rõ mức] `ttf-parser` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:7124` | zbus_names 4.3.5 (crates.io): RUSTSEC-2026-0371 [không rõ mức] `zbus_names` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:7313` | zvariant 5.15.1 (crates.io): RUSTSEC-2026-0370 [không rõ mức] `zvariant` is unmaintained |  |
| medium | `vulnerability.osv` | `Cargo.lock:7328` | zvariant_derive 5.15.1 (crates.io): RUSTSEC-2026-0372 [không rõ mức] `zvariant_derive` is unmaintained |  |
| medium | `vulnerability.osv` | `package-lock.json:921` | tar 7.5.24 (npm): GHSA-p96f-8xj2-g85p [MODERATE] node-tar: ReadEntry pending PAX size reapplication permits metadata-body file smuggling |  |

## Ghi chú

21 phát hiện high đều là thư viện npm `tar` 7.5.24 trong `package-lock.json` ở gốc repo. `package.json` ở gốc chỉ khai báo công cụ OpenSpec cho người phát triển (`"description": "Pinned OpenSpec tooling; not a desktop runtime dependency"`); gói V-Eco chỉ chứa `vietcell.exe` và `vietcell-cli.exe` dựng từ Rust, không có Node hay `tar`. Nên báo VietCell nâng `@fission-ai/openspec` hoặc `tar` (QUESTIONS.md).
