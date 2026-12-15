# Spec Delta

## Purpose

Bổ sung cho capability `fcoin-wallet`: tạm ẩn V-Coin trên toàn hệ thống bằng một công tắc của máy chủ.

## ADDED Requirements

### Requirement: Tạm ẩn V-Coin
Máy chủ MUST đọc công tắc `FECO_FCOIN`, mặc định `false`. Khi `false`, web, VietLauncher và VietLauncher di động MUST NOT hiện ví, số dư, giá app hay nút mua; các đường dẫn nạp, rút, mua app, ký quỹ dự án và đặt giá app MUST trả 404. `GET /v1/catalog` và `GET /v1/wallet` MUST có trường `fcoin` cho biết trạng thái. Dữ liệu ví và app đã mua MUST được giữ nguyên, người đã mua vẫn cài được app.

#### Scenario: Thanh trên cùng khi ẩn
- **GIVEN** máy chủ chạy với `FECO_FCOIN=false`
- **WHEN** người dùng đã đăng nhập mở Trang chủ
- **THEN** trang không có mục "Ví V-Coin" và `GET /wallet` trả 404

#### Scenario: App có giá khi ẩn
- **GIVEN** V-Coin bị ẩn và app giá 49 V-Coin mà người dùng chưa mua
- **WHEN** người dùng mở trang app trên web, VietLauncher hoặc app di động
- **THEN** app hiện "Chưa mở bán", không có giá và nút Mua, và `POST /v1/wallet/purchases` trả `404 fcoin_hidden`

#### Scenario: App đã mua khi ẩn
- **GIVEN** V-Coin bị ẩn và người dùng đã mua app có giá trước đó
- **WHEN** người dùng mở trang app
- **THEN** app hiện "Đã mua" và cài được

#### Scenario: Dự án khi ẩn
- **GIVEN** V-Coin bị ẩn và dự án ở trạng thái đã thống nhất
- **WHEN** khách hàng mở trang dự án
- **THEN** trang không có thẻ ký quỹ, số ký quỹ hay số dư, có ghi chú "Ký quỹ đang tạm đóng", và `POST /projects/{id}/fund` trả 404

#### Scenario: Bật lại
- **GIVEN** máy chủ chạy với `FECO_FCOIN=true`
- **WHEN** người dùng mở Trang chủ và trang app có giá
- **THEN** mục "Ví V-Coin", giá và nút Mua hiện như bản 1.23.0
