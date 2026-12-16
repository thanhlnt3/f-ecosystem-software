# Quét VietNotion trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3).

- **Ngày quét**: 16/12/2026
- **Repo**: https://github.com/Qaci-Vietsoft/VietNotion, `VietNotion-v1.0`
- **Commit**: `275495812f7555aad296e0c8dbbdece83227a96b`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietNotion 275495812f7555aad296e0c8dbbdece83227a96b integrations/vietnotion/scan-allow.toml
  ```

- **Phạm vi**: 760 (19602 KB) tệp, thư viện đọc từ lockfile: 1373 (crates.io 678, npm 695); đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 7 |
| high | 0 | 19 |
| medium | 0 | 43 |
| info | 0 | 0 |

## Đã cho phép

69 phát hiện đều nằm ngoài gói desktop: thư viện của máy chủ `vietnotion/` (ví dụ `zip` 2.6.1), công cụ dựng và test của `web/` (tinypool, vitest, vite), khóa trình duyệt Google và mã worker base64 trong JS đã dựng của bản web. Gói V-Eco chỉ dựng `desktop/src-tauri`. Đề nghị nhóm VietNotion nâng các thư viện này và giới hạn khóa Google theo tên miền.

Không còn phát hiện nào.
