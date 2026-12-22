# Proposal

## Why

Mã nguồn chuyển về GitHub nhưng app desktop vẫn chỉ dựng và tải lên Azure Blob Storage bằng Azure Pipelines. Workflow `release.yml` của GitHub dựng một gói chung, không có cấu hình dev hay prod, và chỉ tạo bản phát hành nháp trên GitHub.

Chủ dự án yêu cầu (17/12/2026): workflow GitHub làm việc như pipeline Azure, dựng app và đẩy lên Azure Blob Storage; những phần phát hành khác thì tắt.

## What Changes

- `.github/workflows/desktop.yml` (gọi `desktop-build.yml` cho từng môi trường): Build (dev) → Upload (dev); từ tag thì tiếp Approve (prod) → Build (prod) → Upload (prod).
- `scripts/desktop-plan.sh`: tag quyết định sản phẩm và phiên bản, cùng quy tắc với pipeline Azure.
- `auto-tag.yml` (yêu cầu thêm ngày 17/12/2026): gộp pull request vào `dev` thì tạo tag tiếp theo có hậu tố `.launcher` (yêu cầu ngày 22/12/2026: chỉ dựng VietLauncher; bỏ `releases`, vì bản prod là lần chạy của tag đó sau khi duyệt) và chạy `desktop.yml` từ tag đó.
- `release.yml` chỉ chạy tay.
- Phát hành vào kho TUF không đổi: `deploy/publish-launcher.sh`. CI (`ci.yml`, `integration-scan.yml`) không đổi.

## Capabilities

### Modified Capabilities
- `platform-support`: app desktop dựng và tải lên Blob bằng GitHub Actions.

## Impact

- `.github/workflows/`, `scripts/desktop-plan.sh`, `scripts/test-desktop-plan.sh`, `docs/ops/deployment.md` (vi, en), README (vi, en), CHANGELOG.
- Thiết lập trên GitHub cần quyền quản trị repo: biến, bí mật, môi trường, người duyệt.
- Repo công khai: chỉ job tải lên đọc bí mật; workflow không chạy cho pull request.
