# Spec Delta

## Purpose

Bổ sung cho capability `launcher`: bản VietLauncher tải từ trang web của máy dev chạy được ngay.

## ADDED Requirements

### Requirement: Bản tải từ trang web máy dev có cấu hình đóng gói sẵn
Gói VietLauncher mà môi trường dev ký vào kho dev SHALL được dựng với cấu hình máy dev đóng gói sẵn (máy chủ, Hydra, client ID, `root.json` của kho dev), để tệp tải từ trang `/download` của máy dev chạy được mà không cần biến môi trường. Cấu hình đóng gói sẵn SHALL nhận địa chỉ Hydra riêng khi Hydra khác địa chỉ máy chủ; không có thì Hydra cùng địa chỉ máy chủ. Địa chỉ Hydra đóng gói sẵn MUST là HTTPS, trừ khi trỏ vào máy này.

#### Scenario: Bản tải từ web máy dev chạy được ngay
- **GIVEN** kho dev có gói VietLauncher do `publish-self` ký
- **WHEN** người dùng Windows tải tệp từ `/download/auto` của máy dev, giải nén và chạy, không đặt biến môi trường nào
- **THEN** VietLauncher mở và đồng bộ kho qua `http://127.0.0.1:8080/tuf/`, đăng nhập qua Hydra `http://127.0.0.1:4444/`

#### Scenario: Hydra đóng gói sẵn phải dùng HTTPS
- **GIVEN** bản dựng đóng gói sẵn Hydra `http://auth.vietsoft.example`
- **WHEN** VietLauncher khởi động
- **THEN** VietLauncher báo `FECO_LAUNCHER_HYDRA` phải dùng HTTPS
