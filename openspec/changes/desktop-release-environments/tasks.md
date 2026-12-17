# Tasks

## 1. Pipeline

- [x] 1.1 Build và Publish thành mẫu `ci/desktop-stages.yml` theo `env`; tên group và secure file `vietsoft-<env>`
  - Xác minh: hai tệp YAML đọc được bằng `yaml.safe_load`; so với bản trước thay đổi (bỏ thụt lề), mẫu chỉ khác ở tên stage, `dependsOn`, tên group và secure file `vietsoft-<env>`, lời báo lỗi. Job tải lên giữ nguyên.
- [x] 1.2 Dev luôn chạy; tag đi tiếp Approve (prod) → Build (prod) → Publish (prod); Approve (prod) phụ thuộc Publish (dev); lần chạy không từ tag không có stage prod; scenario "Tag được duyệt", "Dev thất bại", "Không được duyệt", "Lần chạy không từ tag"
  - Xác minh: `Approve_prod` có `dependsOn: Publish_dev`, `condition: succeeded()`, deployment job trên môi trường `vietsoft-prod`; `Build_prod` có `dependsOn: [Approve_prod]`; cả ba chỉ được chèn khi `Build.SourceBranch` bắt đầu bằng `refs/tags/`. Người duyệt của `vietsoft-prod` đã đặt (Approvals, 24 giờ). Chạy thật: 2.2.

## 2. Tài liệu và thiết lập

- [x] 2.1 Hướng dẫn triển khai (vi, en), CHANGELOG
  - Xác minh: mục 8 của `docs/ops/deployment.md` và `docs/en/ops/deployment.md` có luồng dev rồi prod, cột giá trị prod trong Library, bước 6 (môi trường `vietsoft-prod` và người duyệt), dòng lỗi "dừng ở Approve (prod)"; CHANGELOG "Chưa phát hành".
- [x] 2.2 Azure DevOps: variable group `vietsoft-prod`, secure file `vietsoft-prod-1.root.json`, môi trường `vietsoft-prod` có người duyệt, quyền cho pipeline `vietsoft`
  - Xác minh: qua REST API của Azure DevOps (09/12/2026): group `vietsoft-prod` có `DOWNLOADS_SAS`, `LAUNCHER_CLIENT_ID`, `LAUNCHER_SERVER_URL`, `STORAGE_ACCOUNT`; secure file `vietsoft-prod-1.root.json` có; pipeline 2 (`vietsoft`) được cấp quyền trên group, secure file và môi trường; kiểm tra Approval trên `vietsoft-prod` với chủ dự án là người duyệt, thời hạn 1440 phút.
- [ ] 2.3 Chạy thử một tag: dev tải lên, chờ duyệt, prod dựng và tải lên sau khi duyệt
