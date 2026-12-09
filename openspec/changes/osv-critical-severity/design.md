# Design

## C1. Mức của lỗ hổng thư viện

`osv::finding_severity(level)` đổi mức OSV đã chuẩn hóa (`severity_of`: `database_specific.severity`, `affected[].database_specific|ecosystem_specific.severity`, hoặc điểm CVSS v3) thành mức phát hiện:

| Lỗ hổng | Mức phát hiện |
|---|---|
| CRITICAL | `critical` |
| HIGH | `high` |
| MODERATE, LOW, không rõ | `medium` |

Lời nhắn giữ dạng `tên phiên-bản (hệ sinh thái): MÃ [MỨC] tóm tắt`.

## C2. Duyệt app

`source_scan::decide`:

| Kết quả | Xử lý |
|---|---|
| `critical` nhóm `secret`, `suspicious`, `license` | Từ chối, `reject_code = source_scan`; lý do chỉ liệt kê các phát hiện này |
| `critical` nhóm `vulnerability`, hoặc `high`, hoặc OSV `failed` | Duyệt tay, "Quét mã nguồn: N phát hiện cần xem" (N = số `high` cộng số `critical` nhóm `vulnerability`) |
| Còn lại | Như cũ |

Quét lại định kỳ (dependency-rescan R1) đã báo phát hiện `high` hoặc `critical` mới và không tự thu hồi, nên không đổi.

## C3. Quét tích hợp

`scan-integration.sh` vẫn chạy `--fail-on critical`; nay gồm cả lỗ hổng thư viện CRITICAL.

Lỗ hổng thư viện thật chỉ được cho phép khi đủ ba điều kiện:
- mục `scan-allow.toml` có `contains` là mã lỗ hổng;
- `reason` nêu vì sao lỗ hổng không ảnh hưởng tới bản F-Eco tích hợp;
- có mục QUESTIONS.md đề nghị tác giả sửa.

Lỗ hổng CRITICAL khác của cùng thư viện vẫn làm job thất bại.

## C4. ThesisAI và BinhAI Office

Quét lại 09/12/2026 với mức mới:

| App | Commit | critical | Nguồn |
|---|---|---|---|
| thesisai-fe | `6718221` (cũ) | 3 | `next` 16.4.0 ×2, `cross-spawn` 7.0.6 |
| thesisai-fe | `5ef6f33` (upstream mới nhất) | 1 | `cross-spawn` 7.0.6 (qua `eslint`, dev) |
| BinhAI Office | `86a1fa3` | 1 | `cross-spawn` 7.0.6 (qua `cross-env` của `@react-three/drei`) |
| Mentor ×2, thesisai-be, VPdf | như cũ | 0 | |

- Upstream thesisai-fe có `next` đã vá (commit `5744687`), nên ghim `5ef6f33` thay vì chỉ ghi câu hỏi.
- Hai tệp mà bản vá sửa (`src/app/auth/feco/page.tsx`, `src/app/login/page.tsx`) không đổi giữa hai commit. Bản vá mới đúng bằng phần `src/` của bản vá cũ.
- `cross-spawn` 7.0.6: lỗi chỉ xảy ra trên Windows khi gọi tệp `.bat`/`.cmd`. Ở cả hai app, thư viện chỉ chạy lúc phát triển hoặc dựng (CI dựng trên Linux) và không có trong bản phục vụ người dùng.
  - Chủ dự án chọn cho phép theo mã GHSA (09/12/2026) thay vì để CI đỏ chờ tác giả.
  - F-Eco không sửa repo của tác giả (QUESTIONS.md 142).
