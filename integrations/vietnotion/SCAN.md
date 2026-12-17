# Quét VietNotion trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 17/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietNotion, `VietNotion-v1.4`
- **Commit**: `7f33833e070c822bed161de817c82f0fcc4842be`
- **Bản trước**: VietNotion-v1.0 (`2754958`)
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietNotion 7f33833e070c822bed161de817c82f0fcc4842be integrations/vietnotion/scan-allow.toml
  ```

- **Phạm vi**: 900 (25049 KB) tệp, thư viện đọc từ lockfile: 1390 (crates.io 733, npm 657); đã tra OSV.dev.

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
| high | `suspicious.base64_exec` | `vietnotion/crates/server/static/assets/index-BlnIpGnL.js:158` | Tệp JS đã dựng (Vite) của bản web VietNotion: khối base64 là mã worker được Vite nhúng sẵn. Phục vụ từ máy chủ VietNotion, không nằm trong gói desktop của V-Eco (SCAN.md). |
| critical | `secret.assignment` | `vietnotion/crates/server/static/assets/percentages-BXMCSKIN-86Z69b1J.js:42` | Khóa trình duyệt của Google (AIza…) trong tệp JS đã dựng của bản web VietNotion: khóa phía client, vốn công khai trên trang web. Không nằm trong gói desktop; đề nghị nhóm VietNotion giới hạn khóa theo tên miền (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:1316` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock, ví dụ zip 2.6.1: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion nâng cấp (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:2058` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock, ví dụ zip 2.6.1: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion nâng cấp (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:2058` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock, ví dụ zip 2.6.1: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion nâng cấp (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:2355` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock, ví dụ zip 2.6.1: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion nâng cấp (SCAN.md). |
| medium | `vulnerability.osv` | `vietnotion/Cargo.lock:2956` | Thư viện của máy chủ VietNotion (vietnotion/Cargo.lock, ví dụ zip 2.6.1: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369). Không nằm trong gói desktop của V-Eco; đã báo nhóm VietNotion nâng cấp (SCAN.md). |
