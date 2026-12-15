# Spec Delta

## Purpose

Bổ sung cho capability `fcoin-wallet`: khi V-Coin tạm ẩn, bảng quản trị cũng không có chức năng V-Coin.

## ADDED Requirements

### Requirement: Ẩn Ví V-Coin trong bảng quản trị
Khi máy chủ chạy với `FECO_FCOIN=false`, bảng quản trị MUST NOT có mục "Ví V-Coin" với bất kỳ vai trò nào, `GET /v1/account/role` MUST NOT có mục `wallet` trong `admin_sections`, và `/admin/wallet` cùng mọi đường dẫn con MUST trả 404. Dữ liệu ví, lệnh rút và lệnh cấp V-Coin đang chờ MUST được giữ nguyên.

#### Scenario: Admin Tài chính khi ẩn
- **GIVEN** máy chủ chạy với `FECO_FCOIN=false` và một admin Tài chính đã đăng nhập bằng passkey
- **WHEN** admin mở bảng quản trị
- **THEN** thanh điều hướng không có mục "Ví V-Coin", và `GET /admin/wallet`, `POST /admin/wallet/rate` trả 404

#### Scenario: Admin Tài chính khi bật
- **GIVEN** máy chủ chạy với `FECO_FCOIN=true`
- **WHEN** admin Tài chính mở bảng quản trị
- **THEN** thanh điều hướng có mục "Ví V-Coin" dẫn tới `/admin/wallet`
