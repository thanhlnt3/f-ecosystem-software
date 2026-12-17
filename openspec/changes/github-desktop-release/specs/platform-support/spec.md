# Spec Delta

## Purpose

Bổ sung cho capability `platform-support`: dựng và tải lên app desktop bằng GitHub Actions.

## ADDED Requirements

### Requirement: Dựng app desktop bằng GitHub Actions
Workflow `desktop.yml` SHALL dựng app desktop và tải lên container `downloads` theo cùng luồng dev rồi prod và cùng quy tắc tag với pipeline Azure.

- Bản prod MUST NOT được dựng khi chưa có người duyệt đồng ý.
- Thiếu địa chỉ máy chủ, client ID hoặc `1.root.json` thì bản dựng launcher MUST dừng.
- Chỉ job tải lên SHALL đọc bí mật `DOWNLOADS_SAS`.
- Workflow MUST NOT chạy cho pull request.

#### Scenario: Tag chỉ dựng launcher
- **WHEN** đẩy tag `v1.2.3.launcher`
- **THEN** chỉ VietLauncher 1.2.3 được dựng và tải lên `downloads/f-launcher/1.2.3/` của dev
- **AND** lần chạy chờ người duyệt trước khi dựng bản prod

#### Scenario: Tag sai dạng
- **WHEN** đẩy tag `v1.2.3-rc1`
- **THEN** lần chạy dừng trước khi dựng và không tải gì lên

#### Scenario: Chạy từ nhánh
- **WHEN** workflow chạy trên nhánh `releases`
- **THEN** chỉ dựng và tải lên dev, trong thư mục riêng của lần chạy đó

### Requirement: Bản phát hành nháp chỉ chạy tay
Workflow `release.yml` SHALL chỉ chạy khi có người bấm chạy, để một tag không được dựng hai lần.

#### Scenario: Đẩy tag phát hành
- **WHEN** đẩy tag `v1.2.3`
- **THEN** `release.yml` không chạy
