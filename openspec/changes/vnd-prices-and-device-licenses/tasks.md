# Tasks

## 1. Máy chủ

- [x] 1.1 Migration 0023; giá ₫ trong danh mục, V-Store, trang app, Cổng nhà phát triển; xác minh bằng E2E, scenario "Nhà phát triển đặt giá bằng ₫"
  Đã xác minh: E2E `developer_sets_app_price` (99.000 ₫ → `price_vnd` 99000, `price_coin` 99, trang app "99.000 ₫"), `vnd_purchase_and_device_licenses` (danh sách, trang app, `/v1/catalog` có `price_vnd`, bộ lọc giá), `fcoin_hidden_end_to_end` (bộ lọc giá vẫn hiện khi ẩn V-Coin).
- [x] 1.2 Đơn mua app: tạo đơn, thanh toán qua cổng, ghi đã mua khi cổng xác nhận, hoàn khi trả hai lần, lịch sử thanh toán; xác minh bằng E2E với cổng giả ZaloPay, scenario "Mua qua cổng", "Chưa trả xong thì chưa có app", "Trả hai lần", "Lịch sử thanh toán có đơn mua app"
  Đã xác minh: E2E `vnd_purchase_and_device_licenses` với ZaloPay giả (402 trước khi trả, dùng lại đơn đang chờ, callback ghi `app_purchases` 49.000 ₫ và quyền `vnd:MUA-…`, email "Đã mua", Lịch sử thanh toán có mã MUA và liên kết `/store/{id}`, trang kết quả "Về trang app", trả hai lần thì có lệnh hoàn); `fcoin_hidden_end_to_end` (không có cổng thì "Chưa mở bán").
- [x] 1.3 Giấy phép: khóa ký, `POST/GET /v1/licenses`, `/v1/licenses/key`, kiểm tra ở mã khởi chạy, gỡ máy trên web; xác minh bằng test đơn vị và E2E, scenario "Xin giấy phép khi chưa mua", "Mã khởi chạy cho máy không có giấy phép", "Gỡ máy trên web", "Cài trên máy thứ hai"
  Đã xác minh: test đơn vị `licenses::tests` (định dạng mã máy, chữ ký, sửa nội dung, khóa dẫn xuất ổn định); E2E `vnd_purchase_and_device_licenses` (chữ ký đúng với `/v1/licenses/key`, 403 `license_required` khi thiếu hoặc sai máy, 200 với máy có giấy phép, máy thứ hai được cấp, gỡ máy A trên `/library` thì máy A bị chặn còn máy B không, cài lại thì mở được) và `developer_portal_end_to_end`, `child_app_integration_end_to_end` (mở app sau khi có giấy phép).

## 2. Client

- [x] 2.1 VietLauncher: mã máy, giấy phép trong `state.json`, cài cần đăng nhập, chặn mở và cập nhật khi giấy phép không hợp lệ, giá ₫ và nút Mua mở web; xác minh bằng test đơn vị, scenario "Chưa đăng nhập", "Chép bản cài sang máy khác"
  Đã xác minh: `cargo test -p feco-launcher` (`license::tests` đọc mã máy Windows/macOS, băm, chữ ký; `install_license_binds_to_machine` gắn máy, chép sang máy khác, lưu lại, gỡ máy, gỡ app; `vnd_price_buys_on_web_and_install_needs_sign_in`); clippy `-D warnings` sạch.
- [x] 2.2 Di động: giá ₫, nút Mua mở trang app trên web; xác minh bằng `flutter analyze`, `flutter test`
  Đã xác minh: `flutter analyze` không lỗi, `flutter test` 33 test qua (`scenario_f_coin_an` có giá 49.000 ₫ và nút Mua mở `store/so-tay-pro`).

## 3. Tài liệu và dựng lại

- [x] 3.1 README hai thứ tiếng, CHANGELOG, QUESTIONS.md; xác minh bằng `scripts/check-docs-i18n.py`, `openspec validate vnd-prices-and-device-licenses --strict`
  Đã xác minh: `python -I scripts/check-docs-i18n.py` (đủ 8 cặp), `openspec validate vnd-prices-and-device-licenses --strict` hợp lệ; QUESTIONS.md 148–152.
- [x] 3.2 Dựng lại bản release, chép vào `C:\t\feco-run`, mở VietLauncher và VietBuilder
  Đã xác minh: bản release veco-server, veco-catalog, feco-launcher chép vào `C:\t\feco-run` ngày 10/12/2026; máy chủ chạy (healthz 1.23.0, migration 0023, `/v1/licenses/key` 200); VietLauncher và VietBuilder đã mở; bản web di động dựng lại.
