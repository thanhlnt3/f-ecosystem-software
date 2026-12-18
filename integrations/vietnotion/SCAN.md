# Quét VietNotion trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 18/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietNotion, `VietNotion-v1.6`
- **Commit**: `4c35e7011249e775ea1d032263e5052c8f4802cc`
- **Bản trước**: VietNotion-v1.4 (`7f33833`)
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietNotion 4c35e7011249e775ea1d032263e5052c8f4802cc integrations/vietnotion/scan-allow.toml
  ```

- **Phạm vi**: 944 (25544 KB) tệp, thư viện đọc từ lockfile: 1396 (crates.io 736, npm 660); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 1 |
| high | 0 | 1 |
| medium | 0 | 5 |
| info | 0 | 0 |

## Phát hiện

Không có phát hiện.

## Đã xem xét và cho phép

| Mức | Luật | Tệp | Lý do |
|---|---|---|---|
| high | `suspicious.base64_exec` | `vietnotion/crates/server/static/assets/index-CDb-pFY9.js:156` | Tệp JS đã dựng (Vite) của bản web VietNotion: khối base64 là mã worker được Vite nhúng sẵn. Phục vụ từ máy chủ VietNotion, không nằm trong gói desktop của V-Eco (SCAN.md). |
| critical | `secret.assignment` | `vietnotion/crates/server/static/assets/percentages-BXMCSKIN-Dug5u-C2.js:42` | Khóa trình duyệt của Google (AIza…) trong tệp JS đã dựng của bản web VietNotion: khóa phía client, vốn công khai trên trang web. Không nằm trong gói desktop; đề nghị nhóm VietNotion giới hạn khóa theo tên miền (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:1337` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock: libsqlite3-sys 0.30.1 RUSTSEC-2026-0459, rsa 0.9.10 GHSA-c38w-74pg-36hr/RUSTSEC-2023-0071, smallstr 0.3.1 và ttf-parser 0.25.1 ngừng bảo trì). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:2090` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock: libsqlite3-sys 0.30.1 RUSTSEC-2026-0459, rsa 0.9.10 GHSA-c38w-74pg-36hr/RUSTSEC-2023-0071, smallstr 0.3.1 và ttf-parser 0.25.1 ngừng bảo trì). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:2090` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock: libsqlite3-sys 0.30.1 RUSTSEC-2026-0459, rsa 0.9.10 GHSA-c38w-74pg-36hr/RUSTSEC-2023-0071, smallstr 0.3.1 và ttf-parser 0.25.1 ngừng bảo trì). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:2387` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock: libsqlite3-sys 0.30.1 RUSTSEC-2026-0459, rsa 0.9.10 GHSA-c38w-74pg-36hr/RUSTSEC-2023-0071, smallstr 0.3.1 và ttf-parser 0.25.1 ngừng bảo trì). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:2988` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock: libsqlite3-sys 0.30.1 RUSTSEC-2026-0459, rsa 0.9.10 GHSA-c38w-74pg-36hr/RUSTSEC-2023-0071, smallstr 0.3.1 và ttf-parser 0.25.1 ngừng bảo trì). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion (SCAN.md). |
