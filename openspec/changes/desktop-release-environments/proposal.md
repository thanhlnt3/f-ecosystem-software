# Proposal

## Why

Pipeline dựng ứng dụng desktop (`azure-pipelines-desktop.yml`) chỉ biết cấu hình của dev: variable group `vietsoft-dev`, secure file `vietsoft-dev-1.root.json`, Blob `vietsoftstoragedev`. Mọi tag, kể cả tag phát hành, đều dựng launcher trỏ tới máy chủ dev. Máy ảo prod đã chạy và đã có client VietLauncher trong Hydra của prod (09/12/2026), nên cần dựng và phát hành launcher cho prod.

Chủ dự án chọn (09/12/2026): mỗi tag dựng và tải lên dev trước; dev thành công thì chờ người duyệt, rồi dựng và tải lên prod. Không phân biệt tag theo nhánh. (Bản đầu của thay đổi này chọn môi trường theo nhánh chứa commit của tag; đã bỏ vì một tag không đi được cả dev lẫn prod và phải nhớ thứ tự đẩy nhánh.)

## What Changes

- Stage Build và Publish chuyển sang mẫu `ci/desktop-stages.yml`, chèn một lần cho mỗi môi trường; tên tài nguyên theo môi trường: `vietsoft-<env>`, `vietsoft-<env>-1.root.json`.
- Mọi lần chạy: Build (dev) → Publish (dev).
- Lần chạy từ tag đi tiếp: Approve (prod) → Build (prod) → Publish (prod). Approve (prod) chỉ bắt đầu khi Publish (dev) thành công, và chờ người duyệt của môi trường Azure DevOps `vietsoft-prod`.
- Lần chạy không từ tag không nhắc tới tài nguyên của prod.
- Hướng dẫn triển khai (vi, en): luồng dev rồi prod, cột giá trị prod trong Library, bước tạo môi trường và người duyệt, lỗi thường gặp.

## Capabilities

### Modified Capabilities
- `platform-support`: môi trường của bản dựng desktop.

## Impact

- `azure-pipelines-desktop.yml`, `ci/desktop-stages.yml` (mới), `docs/ops/deployment.md`, `docs/en/ops/deployment.md`, CHANGELOG.
- Thiết lập trong Azure DevOps: variable group `vietsoft-prod`, secure file `vietsoft-prod-1.root.json`, môi trường `vietsoft-prod` có người duyệt.
- Một lần chạy từ tag dựng hai lần (dev và prod), nên lâu gấp đôi khi có người duyệt.
