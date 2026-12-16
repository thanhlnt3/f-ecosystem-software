# Tasks

## 1. Máy chủ

- [x] 1.1 Công tắc `FECO_FCOIN` trong `feco-config` và `AppState`; middleware `fcoin::gate` chặn đường dẫn và lọc dấu trong HTML; trường `fcoin` trong `/v1/catalog`, `/v1/wallet`; xác minh bằng test đơn vị và E2E, scenario "Thanh trên cùng khi ẩn", "App có giá khi ẩn", "App đã mua khi ẩn", "Dự án khi ẩn", "Bật lại"
  - Xác minh (10/12/2026): test đơn vị `fcoin::tests` (đường dẫn bị chặn, lọc dấu, dấu thiếu đóng, nhiều đoạn); `veco-server --lib` 193 test và `feco-config` 28 test qua. E2E `fcoin_hidden_end_to_end` dựng máy chủ thứ hai với V-Coin ẩn: Trang chủ không có `nav-wallet`, `/wallet` và `/wallet/stats` trả 404, V-Store không có bộ lọc giá, app có giá hiện "Chưa mở bán" và `/store/{id}/buy` trả 404, `POST /v1/wallet/purchases` trả `404 fcoin_hidden`, `/v1/catalog` có `"fcoin": false`, app đã mua vẫn "Đã mua", dự án đã thống nhất có `fund-paused` và không có ký quỹ, số dư, `/projects/{id}/fund` trả 404; máy chủ kiểm thử chính (`FECO_FCOIN=true`) vẫn hiện ví, nút Mua, thẻ ký quỹ. Cả bộ E2E: 46 qua, 1 bỏ qua (như trước). Kratos chạy với Mailpit.
- [x] 1.2 Đánh dấu template: thanh trên cùng, Trang chủ, Ứng dụng của tôi, Dự án, trang vai trò, V-Store, trang app, Cổng nhà phát triển; xác minh bằng E2E
  - Xác minh: như 1.1; `developer_sets_app_price` và các test ví, dự án khác vẫn qua khi bật. Chuỗi mới `store.not_for_sale`, `proj.fund_paused` có đủ tiếng Việt, Anh, Pháp, Nhật (test `every_key_has_both_languages`).

## 2. Client

- [x] 2.1 VietLauncher: `View::fcoin`, `Acquire::NotForSale`, ẩn nút ví; xác minh bằng test đơn vị của launcher
  - Xác minh: test `paid_app_not_for_sale_while_fcoin_hidden` (chưa mua thì "Chưa mở bán", đã mua thì Cài, máy chủ cũ không có trường `fcoin` coi như bật); toàn bộ test `feco-launcher` qua; clippy `-D warnings` sạch.
- [x] 2.2 Di động: `Backend.fcoin`, bỏ tab Ví, nhãn "Chưa mở bán"; xác minh bằng `flutter analyze`, `flutter test`
  - Xác minh: `flutter analyze` không có lỗi; `flutter test` 33 test qua, gồm `scenario_f_coin_an` (năm tab, không có nút Mua, có `not-for-sale-so-tay-pro`). Test tích hợp (chạy trên emulator trong CI) sửa theo bản mẫu mặc định ẩn V-Coin; chưa chạy trên máy dev vì không có Android SDK.

## 3. Tài liệu và dựng lại

- [x] 3.1 README hai thứ tiếng, CHANGELOG, QUESTIONS.md; xác minh bằng `scripts/check-docs-i18n.py` và `openspec validate hide-fcoin --strict`
  - Xác minh: `check-docs-i18n.py`: đủ 8 cặp tài liệu Việt - Anh; QUESTIONS.md 145–147.
- [x] 3.2 Dựng lại bản release (máy chủ, VietLauncher, VietBuilder, bản web di động), chép vào `C:\t\feco-run`, mở VietLauncher và VietBuilder
  - Xác minh: xem CHANGELOG và báo cáo phiên làm việc; APK, iOS do `release.yml` dựng.
