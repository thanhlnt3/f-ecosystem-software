# Proposal

## Why

Sau bản 1.23.0 (08/12/2026), job CI `integration-scan` xanh dù thesisai-fe ở commit đã ghim có ba lỗ hổng OSV mức CRITICAL: `next` 16.4.0 (GHSA-2464-fhr4-w9xw, GHSA-673q-mjm6-r5xr, chạy mã từ xa không cần đăng nhập) và `cross-spawn` 7.0.6 (GHSA-ghv9-86vm-4v8m). Báo cáo ghi "critical 0, high 13".

Nguyên nhân: design S1 của chat-and-source-scan đổi lỗ hổng CRITICAL thành phát hiện `high`, để duyệt app không tự từ chối vì lỗ hổng thư viện. Nhưng cổng `critical` của quét tích hợp (S3, dependency-rescan R5) vì thế không bao giờ bắt được lỗ hổng thư viện, dù nghiêm trọng đến đâu. QUESTIONS.md 109 đã hỏi điểm này.

## What Changes

- **Bộ quét**: lỗ hổng OSV mức CRITICAL thành phát hiện `critical`; HIGH vẫn `high`; MODERATE, LOW, không rõ vẫn `medium`. Số đếm, báo cáo và `--fail-on critical` theo mức mới.
- **Duyệt app** giữ quyết định của S1: lỗ hổng thư viện không tự từ chối app. Phát hiện `critical` nhóm `vulnerability` chuyển duyệt tay (như `high`). Bí mật, mã đáng ngờ, giấy phép mức `critical` vẫn bị từ chối.
- **Quét tích hợp**: lỗ hổng CRITICAL chưa được cho phép làm `integration-scan` thất bại. Lỗ hổng thư viện thật chỉ được cho phép theo đúng mã lỗ hổng (`contains`), kèm lý do và mục QUESTIONS.md đề nghị tác giả sửa.
- **ThesisAI**:
  - ghim thesisai-fe `5ef6f33`: upstream đã tự nâng Next.js lên 16.4.6 và bỏ `shadcn`;
  - `thesisai-fe.patch` chỉ còn phần đăng nhập F-Eco.
- **`cross-spawn` 7.0.6** (CRITICAL, công bố 01/12/2026) còn trong thesisai-fe và BinhAI Office, chỉ dùng khi dựng hoặc phát triển. Chủ dự án cho phép theo mã GHSA ngày 09/12/2026; đề nghị tác giả nâng lên 7.1.0 (QUESTIONS.md 142).

## Capabilities

### Modified Capabilities
- `source-scan`: mức của lỗ hổng thư viện CRITICAL; duyệt app với lỗ hổng `critical`; cổng quét tích hợp.
- `app-review`: lỗ hổng thư viện `critical` chuyển duyệt tay, không từ chối.

## Impact

- `crates/feco-codescan/src/osv.rs` (`finding_severity`), `services/feco-server/src/source_scan.rs` (`decide`).
- `integrations/thesisai/`: README (commit), `thesisai-fe.patch`, `SCAN.md`, `NOTICE.md`, `scan-allow.toml`; `integrations/binhai-office/`: `SCAN.md`, `scan-allow.toml`.
- Phiên bản đang phát hành: lần quét lại định kỳ có thể báo lại thành `critical` lỗ hổng vốn đã báo là `high`. Khóa chống báo trùng là `rule|path|message`, không gồm mức, nên không có email trùng.
- Không thêm thư viện mới.
