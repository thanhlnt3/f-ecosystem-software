# Proposal

## Why

Chủ dự án yêu cầu (09/12/2026) gỡ khỏi kho ứng dụng (V-Store) app ThesisAI (frontend và backend) và các app nhỏ: Ghi chú (`f-notes`), Bấm giờ (`f-timer`), kibi, bottom, eframe template. Kho chỉ giữ các app tích hợp chính: Mentor, VPdf, BinhAI Office. Sau đó dựng lại toàn bộ hệ thống: máy tính, web, di động.

## What Changes

- **Kho dev** (danh mục V-Store và kho TUF):
  - gỡ `thesisai`, `f-notes`, `f-timer`, `kibi`, `bottom`, `eframe-template` bằng `veco-catalog remove` và `veco-tuf remove`, như cách gỡ Demo App;
  - máy đã cài vẫn mở được bản đã cài, vì không thu hồi.
- **Mã nguồn và tích hợp**:
  - xóa `integrations/thesisai/` (bản vá, hướng dẫn, kết quả quét, danh sách cho phép);
  - xóa `examples/apps/` (`f-notes`, `f-timer`, `sample-common`) và ba workspace member;
  - xóa logo của sáu app trong `assets/logos/`.
- **Script**:
  - `scripts/dev-apps.sh` bỏ `samples`, `opensource`, `icons`, `thesisai`, `all`; giữ `github`, `mentor`, `vpdf`, `binhai`;
  - `scripts/dev-launcher.sh` bỏ `publish`, `revoke`, vốn diễn tập trên Ghi chú.
- **CI**:
  - bỏ job `thesisai-fe`;
  - `scan-integrations-all.sh` (job `integration-scan` và workflow hằng tuần) không quét ThesisAI nữa.
- **VietLauncher di động**: danh mục mẫu (`FECO_DEMO`) thay ThesisAI bằng BinhAI Office (app web) và kibi bằng VPdf (app desktop).
- **Tài liệu**: README hai thứ tiếng, `docs/github-apps.md`, `docs/integration-guide.md`, `assets/logos/README.md`, QUESTIONS.md.
- **Không đổi**: tính năng chung của nền tảng (app web, client OAuth phía máy chủ, app terminal, `dev-apps.sh github`). Test của các tính năng này vẫn dùng tên ThesisAI, kibi làm dữ liệu giả.

## Capabilities

### Modified Capabilities
- `source-scan`: quét lại định kỳ Mentor, BinhAI Office và VPdf; không còn ThesisAI.
- `app-catalog`: danh mục dev không còn sáu app đã gỡ.

## Impact

- Người đã cài các app này trên máy dev vẫn giữ bản đã cài. Cửa hàng không còn hiện các app đó, và không có bản cập nhật mới.
- QUESTIONS.md 91, 92 và phần ThesisAI của 109, 130, 142 hết hiệu lực.
- Không thêm thư viện mới. `Cargo.lock` chỉ bỏ ba crate mẫu.
