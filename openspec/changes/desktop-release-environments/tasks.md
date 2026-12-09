# Tasks

## 1. Chọn môi trường

- [x] 1.1 `scripts/desktop-env.sh`: nhánh `releases` và tag trên commit của `releases` là prod, còn lại dev; đặt biến đầu ra `FECO_DESKTOP_ENV`; scenario "Tag chỉ có trên dev", "Tag trên commit của releases", "Đẩy tag trước nhánh releases", "Nhánh"
  - Xác minh: `bash scripts/desktop-env-test.sh` trên repo git tạm: tag khi chưa có `releases` → dev; tag trên commit có trên cả `dev` và `releases` → prod; tag chỉ trên `dev` → dev, sau khi gộp vào `releases` → prod; nhánh `releases` → prod; `dev`, nhánh khác → dev; `refs/pull/...` → lỗi; trong Azure (`TF_BUILD`) in `##vso[task.setvariable variable=FECO_DESKTOP_ENV;isOutput=true]prod`. 10 kiểm tra xanh.
- [x] 1.2 Pipeline: stage Detect; Build và Publish thành mẫu `ci/desktop-stages.yml` theo `env`; Publish là deployment job trên môi trường `vietsoft-<env>`; bộ prod chỉ chèn khi chạy từ tag hoặc `releases`
  - Xác minh: hai tệp YAML đọc được bằng `yaml.safe_load`; so với bản cũ (bỏ thụt lề), mẫu chỉ khác ở tên stage, `dependsOn`, `condition` theo `dependencies.Detect.outputs['detect.pick.FECO_DESKTOP_ENV']`, tên group và secure file `vietsoft-<env>`, lời báo lỗi, và job tải lên thành deployment job. Chưa chạy trên Azure DevOps: cần các tài nguyên ở 2.2.

## 2. Tài liệu và thiết lập

- [x] 2.1 Hướng dẫn triển khai (vi, en), CHANGELOG
  - Xác minh: mục 8 của `docs/ops/deployment.md` và `docs/en/ops/deployment.md` có bảng môi trường, thứ tự đẩy `releases` rồi tag, cột giá trị prod trong Library, bước 6 (môi trường và người duyệt), hai dòng lỗi mới; CHANGELOG "Chưa phát hành".
- [ ] 2.2 Azure DevOps: variable group `vietsoft-prod`, secure file `vietsoft-prod-1.root.json`, môi trường `vietsoft-dev` và `vietsoft-prod` có người duyệt (làm tay, cần quyền quản trị dự án Azure DevOps; `1.root.json` của prod cần buổi tạo khóa TUF của prod)
- [ ] 2.3 Chạy thử: một tag chỉ trên `dev` (dev, không chờ duyệt) và một tag trên `releases` (prod, chờ duyệt)
