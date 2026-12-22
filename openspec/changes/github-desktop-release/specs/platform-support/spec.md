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
- **THEN** chỉ VietLauncher 1.2.3 được dựng và tải lên `downloads/vietlauncher/1.2.3/` của dev
- **AND** lần chạy chờ người duyệt trước khi dựng bản prod

#### Scenario: Tag sai dạng
- **WHEN** đẩy tag `v1.2.3-rc1`
- **THEN** lần chạy dừng trước khi dựng và không tải gì lên

#### Scenario: Chạy từ nhánh
- **WHEN** có người chạy tay workflow trên nhánh `dev` hoặc `releases`
- **THEN** chỉ dựng và tải lên dev, trong thư mục riêng của lần chạy đó

### Requirement: Tự tăng phiên bản khi gộp pull request
Khi một pull request được gộp vào `dev`, hệ thống SHALL tạo tag có số cuối lớn hơn một so với tag phiên bản lớn nhất, ở commit vừa gộp, rồi dựng app desktop từ tag đó như với tag đẩy tay.

- Phiên bản MUST được so theo số, tính cả tag có hậu tố `.launcher`, `.builder`, `.fdev`.
- Commit đẩy thẳng lên nhánh MUST NOT tạo tag.
- Gộp pull request vào `releases` MUST NOT tạo tag: phiên bản đã có tag từ lần gộp vào `dev`, bản prod chỉ cần được duyệt.

#### Scenario: Gộp pull request
- **WHEN** tag lớn nhất là `v1.2.3` và một pull request được gộp vào `dev`
- **THEN** tag `v1.2.4` được tạo ở commit gộp và `desktop.yml` chạy từ tag đó

#### Scenario: Đẩy thẳng lên nhánh
- **WHEN** một commit được đẩy lên `dev` mà không qua pull request
- **THEN** không có tag mới và không dựng gì

#### Scenario: Gộp pull request vào releases
- **WHEN** một pull request được gộp vào `releases`
- **THEN** không có tag mới và không dựng gì

#### Scenario: Hai pull request gộp cùng lúc
- **WHEN** hai pull request được gộp gần như cùng lúc
- **THEN** mỗi lần gộp có một tag riêng

### Requirement: Bản phát hành nháp chỉ chạy tay
Workflow `release.yml` SHALL chỉ chạy khi có người bấm chạy, để một tag không được dựng hai lần.

#### Scenario: Đẩy tag phát hành
- **WHEN** đẩy tag `v1.2.3`
- **THEN** `release.yml` không chạy
