# Quét VietNotion trước khi tích hợp

Quét bằng `veco-codescan` qua `scripts/scan-integration.sh`, theo quy trình của thay đổi chat-and-source-scan (design S3). Job CI `integration-scan` và workflow `integration-scan.yml` quét lại commit này, dùng `scan-allow.toml`.

- **Ngày quét**: 16/12/2026 (quét lại cho bản 1.3; lần đầu 15/12/2026 ở `VietNotion-v1.0`, commit `27549581`)
- **Repo**: https://github.com/Qaci-Vietsoft/VietNotion, tag `VietNotion-v1.3`
- **Commit**: `a26ff6421690fb523128bf283930c6a2d6a3e138`
- **Lệnh**:

  ```bash
  scripts/scan-integration.sh Qaci-Vietsoft/VietNotion a26ff6421690fb523128bf283930c6a2d6a3e138 integrations/vietnotion/scan-allow.toml
  ```

- **Phạm vi**: 812 tệp (24.144 KB), 1.373 thư viện đọc từ lockfile (678 crates.io, 695 npm), đã tra OSV.dev.

Bộ quét đọc **cả repo VietNotion** (máy chủ, giao diện web, vỏ desktop). Gói đưa vào V-Eco chỉ có vỏ desktop `desktop/` (Tauri); máy chủ và giao diện web chạy trên mạng, không nằm trong gói. Phần lớn phát hiện bên dưới thuộc máy chủ hoặc công cụ dựng/test của giao diện web.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 7 |
| high | 19 | 0 |
| medium | 43 | 0 |
| info | 0 | 0 |

## Phát hiện critical đã cho phép (xem `scan-allow.toml`)

| Mục | Thư viện / tệp | Thuộc | Vì sao cho phép |
|---|---|---|---|
| 2 | `zip` 2.6.1: GHSA-m665-v7pm-7grj, RUSTSEC-2026-0369 | máy chủ | Là lỗ hổng thật của phiên bản đang ghim. Máy chủ chỉ đọc tệp nhập trong bộ nhớ (`search_data/archive.rs`), không gọi `extract()`, chặn đường dẫn thoát thư mục và symlink, dùng một bộ đọc zip duy nhất. Không vào gói desktop. |
| 4 | `vitest` 2.1.8 (GHSA-5xrq-8626-4rwp, GHSA-9crc-q9x8-hgqq), `tinypool` 1.1.1 (GHSA-5gmw-xhrv-c9v3, GHSA-85c8-ppgw-ccpr) | web (chỉ để test) | Là lỗ hổng thật nhưng chỉ ở devDependency chạy `vitest run`; lỗi cần máy chủ Vitest UI/API đang lắng nghe, không bật. Không vào bản dựng web và gói desktop. |
| 1 | `secret.assignment` ở `server/static/assets/percentages-*.js` | web (thư viện Excalidraw) | Cấu hình Firebase web công khai của chính Excalidraw (excalidraw.com), không phải khóa của VietNotion. |

## Phát hiện high còn lại (19)

| Nhóm | Số | Ghi chú |
|---|---|---|
| `zip` 2.6.1 (`extract()` với symlink, bit SUID/SGID) | 3 | Như trên: máy chủ không gọi `extract()`. |
| `lopdf` 0.31.0 (tràn ngăn xếp khi đọc PDF lồng sâu) | 2 | Kéo vào qua `printpdf`, máy chủ dùng để **tạo** PDF khi xuất, không đọc PDF của người dùng. |
| `quick-xml` 0.37.5 (chạy chậm, cấp phát không giới hạn khi đọc XML) | 2 | Máy chủ. Cần xem lại nếu có đọc XML do người dùng đưa. |
| `nanoid` 3.3.3 / 4.0.2 | 6 | Thư viện giao diện web; lỗi ở trình sinh tùy biến với kích thước âm/0. |
| `@grpc/grpc-js` 1.9.16, `lodash-es` 4.17.21 | 2 | Giao diện web (phụ thuộc gián tiếp). |
| `vite` 6.0.11 / 5.4.21 (đọc tệp qua máy chủ dev) | 3 | Chỉ khi chạy `vite` dev server; bản dựng không dùng. |
| `suspicious.base64_exec` ở `server/static/assets/index-*.js` | 1 | Phát hiện sai: là `atob(content_base64)` giải mã nội dung tệp đính kèm, không chạy. |

## Phát hiện medium

43 mục: phần lớn là `vite` / `esbuild` / `vitest` ở giao diện web (máy chủ dev, công cụ dựng); ở máy chủ có `zip` (AES, symlink khi `extract()`), `rsa` 0.9.10 (Marvin, chưa có bản vá), `jsonwebtoken` 9.3.1 (GHSA-h395-gr6q-cpjc), `libsqlite3-sys` 0.30.1, và các thư viện ngừng bảo trì (`smallstr`, `ttf-parser`). Danh sách đầy đủ trong báo cáo quét (`.dev/scans/VietNotion-a26ff6421690fb523128bf283930c6a2d6a3e138/scan-report.md`).

## Việc cần làm ở repo VietNotion (bản sau)

Các lỗ hổng trên là thật, chưa được sửa ở bản `VietNotion-v1.3` (bản 1.3 thêm bảng vẽ có viết tay, trang giới thiệu và trang đăng nhập; không đổi thư viện nào, nên số phát hiện giống hệt bản 1.0):
- nâng `zip` (2.x không còn bản vá, cần lên bản mới), `lopdf`/`printpdf`, `quick-xml`, `jsonwebtoken`;
- nâng `vitest`, `vite`, `nanoid`, `lodash-es` ở `web/`.

Khi nâng xong và ghim commit mới, bỏ các mục tương ứng trong `scan-allow.toml`.

## Rà tay

- **Bí mật**: không có khóa thật, token hay tệp `.env` trong mã nguồn. Cấu hình Firebase web của VietNotion (`VITE_FIREBASE_*`) là khóa web công khai, nạp lúc dựng giao diện, không nằm trong repo.
- **Giấy phép**: `LICENSE` ở gốc repo là MIT (có từ `VietNotion-v1.0`).
- **Vỏ desktop** (`desktop/src-tauri`): chỉ mở một cửa sổ tới https://vietnotion-qaci.pages.dev; không có lệnh Tauri (`invoke` handler) nào cho trang gọi vào, `capabilities/default.json` không cấp quyền nào cho trang từ xa, vỏ không đọc hay ghi tệp của người dùng và không đăng nhập bằng V-Eco.
- **Chưa ký mã**: gói dựng bằng `build.sh` chưa ký Authenticode / Developer ID (xem `README.md`).
