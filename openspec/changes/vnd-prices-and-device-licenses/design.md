# Design

## D1. Giá

`catalog_apps.price_vnd` đã có từ đầu. Nhà phát triển đặt giá vào `developer_apps.price_vnd` (mới), và lần niêm yết sau lấy giá này thay cho giá trong manifest. `price_coin` vẫn tính bằng `ceil(price_vnd / 1000)` khi nhà phát triển chưa đặt giá V-Coin riêng. Migration chép giá V-Coin đã đặt sang ₫ (`price_coin × 1000`).

Nhãn giá dùng `orders::vnd` (ví dụ `49.000 ₫`). Bộ lọc Miễn phí/Có giá của V-Store dựa trên `price_vnd`.

## D2. Đơn mua app

Bảng `app_orders` gồm mã `MUA-000001`, app, người mua, email, giá ₫, người bán, trạng thái `pending`/`paid`/`cancelled`. `payment_requests.app_order_id` là chủ thứ ba của khoản phải thu, cạnh `order_id` và `topup_id`; ràng buộc `num_nonnulls(...) = 1`.

- `apps_buy::create(state, buyer, email, app)`:
  - từ chối app miễn phí, app của chính mình, app đã mua;
  - đơn đang chờ cùng giá thì dùng lại.
- `payments::start` dùng như lệnh nạp. Mô tả gửi cổng là `V-Eco - MUA-000001 - Mua app <tên>`, không có email.
- `payments::settle`:
  - với đơn mua app gọi `apps_buy::settled`: trong một giao dịch, đánh dấu `paid`, ghi `app_purchases` (`price_vnd`, `app_order_id`, `txn_id` rỗng) và quyền `license`; rồi báo webhook và gửi email;
  - người mua đã có app (trả hai lần qua hai đơn) thì giao dịch sau được hoàn tự động như khoản đã thu.
- Hóa đơn điện tử cho bán app chưa có mẫu, nên chưa xuất (QUESTIONS.md), như lệnh nạp.
- Trang quay về sau thanh toán dẫn về trang app.

## D3. Mã máy

VietLauncher đọc mã của hệ điều hành:

- Windows: `MachineGuid` trong `HKLM\SOFTWARE\Microsoft\Cryptography`, qua `reg query`;
- Linux: `/etc/machine-id`, rồi `/var/lib/dbus/machine-id`;
- macOS: `IOPlatformUUID` từ `ioreg -rd1 -c IOPlatformExpertDevice`.

Mã máy là 32 ký tự hex đầu của `SHA-256("feco-device-v1:" + mã gốc)`. Không đọc được mã gốc thì không cài được, và VietLauncher báo lỗi rõ ràng: không dùng mã ngẫu nhiên, vì mã ngẫu nhiên chép theo được cùng `state.json`.

## D4. Giấy phép

- **Khóa ký:** Ed25519 (`ring`). Hạt giống là `HMAC-SHA256(FECO_DATA_KEY, "feco-install-license-v1")`, nên không cần thêm biến cấu hình; đổi khóa dữ liệu thì VietLauncher xin lại giấy phép ở lần đồng bộ sau.
- **Nội dung:** JSON `{"v":1,"sub","app","device","issued_at"}`, gửi kèm chữ ký base64. `GET /v1/licenses/key` trả khóa công khai.
- **`POST /v1/licenses {app_id, device, device_name}`:**
  - token phải của VietLauncher;
  - app phải có trong danh mục; app có giá thì người dùng phải đã mua;
  - ghi hoặc cập nhật `install_licenses (subject, app_id, device)` (bỏ thu hồi nếu có), rồi trả giấy phép.
- **`GET /v1/licenses?device=`:** các app có giấy phép còn hiệu lực của máy này. VietLauncher dùng để biết máy đã bị gỡ trên web.
- **Kiểm tra trong VietLauncher:** giấy phép lưu trong `state.json`. Trước khi mở hay cập nhật, VietLauncher kiểm tra: có giấy phép; `device` trùng mã máy hiện tại; chữ ký đúng với khóa công khai đã lưu (khi đã biết khóa); máy chủ không báo đã thu hồi.
- **Mã khởi chạy:** `POST /v1/launch-codes` nhận thêm `device`. App có `client_id` trùng một app desktop trong danh mục thì cần giấy phép còn hiệu lực cho `(sub, app, device)`; thiếu thì trả `403 license_required`.

## D5. Gỡ máy trên web

Trang `/library` có bảng "Máy đã cài": tên máy, số app, lần dùng gần nhất. `POST /library/devices/{device}/revoke` đặt `revoked_at` cho mọi giấy phép của máy đó.
