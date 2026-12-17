# Spec Delta

## Purpose

Bổ sung cho capability `platform-support`: bản dựng desktop (VietLauncher, VietBuilder, V-Devkit) cho môi trường dev và prod.

## ADDED Requirements

### Requirement: Môi trường của bản dựng desktop
Mỗi lần chạy pipeline desktop SHALL dựng và tải lên môi trường dev trước. Lần chạy từ tag SHALL đi tiếp tới prod: chờ người duyệt, rồi dựng lại với cấu hình của prod và tải lên Blob của prod.

- Bước duyệt prod MUST chỉ bắt đầu khi bản dev đã được tải lên thành công.
- Bản prod MUST NOT được dựng khi chưa có người duyệt đồng ý.
- Lần chạy không từ tag MUST NOT cần tài nguyên của prod.

#### Scenario: Dev thất bại
- **WHEN** bản dev của một tag dựng hoặc tải lên không thành công
- **THEN** không có yêu cầu duyệt và không dựng bản prod

#### Scenario: Không được duyệt
- **WHEN** người duyệt từ chối, hoặc hết thời hạn duyệt
- **THEN** bản prod không được dựng; bản dev vẫn đã tải lên

#### Scenario: Lần chạy không từ tag
- **WHEN** pipeline chạy trên nhánh `releases`, hoặc chạy tay trên `dev`
- **THEN** chỉ dựng và tải lên dev, không nhắc tới tài nguyên của prod

### Requirement: Cấu hình theo môi trường của bản dựng desktop
Bản dựng desktop của dev và prod SHALL tách cấu hình nhưng chung phiên bản.

- Mỗi bản dựng MUST dùng cấu hình của đúng môi trường của nó: địa chỉ máy chủ, client ID trong Hydra, `1.root.json` của TUF và tài khoản Blob. Bản dựng MUST NOT trộn cấu hình của hai môi trường.
- Một tag SHALL phát hành cùng phiên bản cho cả dev và prod.

#### Scenario: Tag được duyệt
- **WHEN** đẩy tag `v1.2.3.launcher`
- **THEN** launcher 1.2.3 được dựng với cấu hình dev và tải lên Blob của dev
- **AND** lần chạy chờ người duyệt; khi được duyệt, launcher 1.2.3 được dựng lại với địa chỉ máy chủ, client ID và root TUF của prod và tải lên Blob của prod
