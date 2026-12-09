# Proposal

## Why

Pipeline dựng ứng dụng desktop (`azure-pipelines-desktop.yml`) chỉ biết cấu hình của dev: variable group `vietsoft-dev`, secure file `vietsoft-dev-1.root.json`, Blob `vietsoftstoragedev`. Mọi tag, kể cả tag phát hành, đều dựng launcher trỏ tới máy chủ dev. Máy ảo prod đã chạy và đã có client V-Launcher trong Hydra của prod (09/12/2026), nên cần dựng và phát hành launcher cho prod.

Chủ dự án chọn (09/12/2026): tag từ nhánh `dev` dựng bản dev, tag từ nhánh `releases` dựng bản prod, giống Jenkins (`dev` → máy ảo dev, `releases` → máy ảo prod).

## What Changes

- Stage mới **Detect** chạy `scripts/desktop-env.sh` để chọn môi trường:
  - nhánh `releases` là prod; nhánh khác là dev;
  - tag là prod khi commit của nó đã có trên `releases` (kể cả khi cũng có trên `dev`), còn lại là dev.
- Stage Build và Publish chuyển sang mẫu `ci/desktop-stages.yml`, chèn một lần cho mỗi môi trường. Chỉ bộ của môi trường được chọn chạy. Tên tài nguyên lấy theo môi trường: `vietsoft-<env>`, `vietsoft-<env>-1.root.json`.
- Publish là deployment job trên môi trường Azure DevOps `vietsoft-<env>`; người duyệt đặt trên `vietsoft-prod` phải duyệt trước khi tải bản prod lên Blob.
- Chỉ lần chạy từ tag hoặc nhánh `releases` mới chèn bộ của prod, để lần chạy trên `dev` vẫn chạy khi tài nguyên của prod chưa có.
- Hướng dẫn triển khai (vi, en): bảng môi trường, cột giá trị prod trong Library, bước tạo môi trường và người duyệt, lỗi thường gặp.

## Capabilities

### Modified Capabilities
- `platform-support`: môi trường của bản dựng desktop.

## Impact

- `azure-pipelines-desktop.yml`, `ci/desktop-stages.yml` (mới), `scripts/desktop-env.sh` và `scripts/desktop-env-test.sh` (mới), `docs/ops/deployment.md`, `docs/en/ops/deployment.md`, CHANGELOG.
- Cần làm tay trong Azure DevOps trước lần phát hành prod đầu tiên: variable group `vietsoft-prod`, secure file `vietsoft-prod-1.root.json`, môi trường `vietsoft-dev` và `vietsoft-prod` (người duyệt).
- Thứ tự đẩy: nhánh `releases` trước, tag sau. Một tên tag chỉ có một, nên cùng một phiên bản không phát hành được cho cả hai môi trường.
