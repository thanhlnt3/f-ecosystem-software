# Spec Delta

## Purpose

Bổ sung cho capability `platform-support`: bản dựng desktop (F-Launcher, F-Builder, F-Devkit) cho môi trường dev hoặc prod.

## ADDED Requirements

### Requirement: Môi trường của bản dựng desktop
Mỗi lần chạy pipeline desktop SHALL chọn đúng một môi trường, dev hoặc prod, trước khi dựng:
- nhánh `releases` là prod; nhánh khác là dev;
- tag là prod khi commit của tag đã có trên nhánh `releases`, kể cả khi commit đó cũng có trên `dev`; tag khác là dev.

Bản dựng MUST dùng cấu hình của môi trường được chọn: địa chỉ máy chủ, client ID trong Hydra, `1.root.json` của TUF và tài khoản Blob. Bản dựng MUST NOT trộn cấu hình của hai môi trường. Bản prod MUST chờ người duyệt trước khi được tải lên Blob. Lần chạy trên nhánh `dev` MUST NOT cần tài nguyên của prod.

#### Scenario: Tag chỉ có trên dev
- **GIVEN** commit chỉ có trên nhánh `dev`
- **WHEN** đẩy tag `v1.2.3.launcher` lên commit đó
- **THEN** lần chạy là dev: launcher trỏ tới máy chủ dev và tải lên Blob của dev, không chờ duyệt

#### Scenario: Tag trên commit của releases
- **GIVEN** nhánh `releases` đã được đẩy và chứa commit
- **WHEN** đẩy tag `v1.2.4.launcher` lên commit đó (kể cả khi commit cũng có trên `dev`)
- **THEN** lần chạy là prod: launcher dùng địa chỉ máy chủ, client ID và root TUF của prod
- **AND** bản prod chỉ được tải lên Blob của prod sau khi người duyệt đồng ý

#### Scenario: Đẩy tag trước nhánh releases
- **GIVEN** commit chưa có trên nhánh `releases`
- **WHEN** đẩy tag lên commit đó
- **THEN** lần chạy là dev

#### Scenario: Nhánh
- **WHEN** pipeline chạy trên nhánh `releases`
- **THEN** lần chạy là prod
- **WHEN** pipeline chạy trên nhánh `dev` hoặc nhánh khác
- **THEN** lần chạy là dev và không nhắc tới tài nguyên của prod
