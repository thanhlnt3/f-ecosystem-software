# Quét VietNotion trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 26/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietNotion, `VietNotion-v1.8`
- **Commit**: `dafa52b8c53306eb0e394b4720133dc85999c58f`
- **Bản trước**: VietNotion-v1.7 (`71973d5`)
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietNotion dafa52b8c53306eb0e394b4720133dc85999c58f integrations/vietnotion/scan-allow.toml
  ```

- **Phạm vi**: 959 (25646 KB) tệp, thư viện đọc từ lockfile: 1396 (crates.io 736, npm 660); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 1 |
| high | 0 | 2 |
| medium | 0 | 5 |
| info | 0 | 0 |

## Phát hiện

Không có phát hiện.

## Đã xem xét và cho phép

| Mức | Luật | Tệp | Lý do |
|---|---|---|---|
| high | `suspicious.base64_exec` | `vietnotion/crates/server/static/assets/index-DDyBIMyU.js:156` | Tệp JS đã dựng (Vite) của bản web VietNotion: khối base64 là mã worker được Vite nhúng sẵn. Phục vụ từ máy chủ VietNotion, không nằm trong gói desktop của V-Eco (SCAN.md). |
| critical | `secret.assignment` | `vietnotion/crates/server/static/assets/percentages-BXMCSKIN-DLyhzdpV.js:42` | Khóa trình duyệt của Google (AIza…) trong tệp JS đã dựng của bản web VietNotion: khóa phía client, vốn công khai trên trang web. Không nằm trong gói desktop; đề nghị nhóm VietNotion giới hạn khóa theo tên miền (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:1337` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock: libsqlite3-sys 0.30.1 RUSTSEC-2026-0459, rsa 0.9.10 GHSA-c38w-74pg-36hr/RUSTSEC-2023-0071, smallstr 0.3.1 và ttf-parser 0.25.1 ngừng bảo trì). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:2090` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock: libsqlite3-sys 0.30.1 RUSTSEC-2026-0459, rsa 0.9.10 GHSA-c38w-74pg-36hr/RUSTSEC-2023-0071, smallstr 0.3.1 và ttf-parser 0.25.1 ngừng bảo trì). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:2090` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock: libsqlite3-sys 0.30.1 RUSTSEC-2026-0459, rsa 0.9.10 GHSA-c38w-74pg-36hr/RUSTSEC-2023-0071, smallstr 0.3.1 và ttf-parser 0.25.1 ngừng bảo trì). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:2387` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock: libsqlite3-sys 0.30.1 RUSTSEC-2026-0459, rsa 0.9.10 GHSA-c38w-74pg-36hr/RUSTSEC-2023-0071, smallstr 0.3.1 và ttf-parser 0.25.1 ngừng bảo trì). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:2988` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock: libsqlite3-sys 0.30.1 RUSTSEC-2026-0459, rsa 0.9.10 GHSA-c38w-74pg-36hr/RUSTSEC-2023-0071, smallstr 0.3.1 và ttf-parser 0.25.1 ngừng bảo trì). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion (SCAN.md). |
| high | `vulnerability.osv` | `web/package-lock.json:6923` | parse5 7.3.0 (GHSA-wp8c-jm64-5g84) chỉ đến qua jsdom, môi trường chạy test của app web ("dev": true trong web/package-lock.json). Không vào bản web đã dựng, không nằm trong gói desktop của V-Eco. Bản vá chỉ có ở parse5 8.x, cần nâng jsdom; đã báo nhóm VietNotion (SCAN.md). |
