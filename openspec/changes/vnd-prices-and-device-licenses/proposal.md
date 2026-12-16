# Proposal

## Why

Chủ dự án yêu cầu (10/12/2026):

1. giá app (nếu có) tính bằng Việt Nam Đồng;
2. tải và cài app từ kho chỉ làm được khi đã đăng nhập;
3. bản cài chỉ có giá trị trên máy đã cài: chép sang máy khác thì không dùng được.

Chủ dự án chọn: mua app trả thẳng bằng ₫ qua cổng thanh toán (ZaloPay, VNPAY, MoMo); khóa bản cài bằng giấy phép theo máy; không giới hạn số máy.

## What Changes

- **Giá bằng ₫**:
  - V-Store, trang app, VietLauncher, app di động và Cổng nhà phát triển ghi giá bằng ₫ (`price_vnd`);
  - nhà phát triển đặt giá bằng ₫ (0 = miễn phí, tới 100.000.000 ₫);
  - giá V-Coin, khi V-Coin bật, vẫn suy ra từ giá ₫ như trước.
- **Mua app bằng ₫**:
  - trang app trên web có ô Mua: chọn cổng, trả tiền, cổng xác nhận thì người mua có app (bản ghi đã mua và quyền `license`) và nhận email;
  - mỗi lần mua là một **đơn mua app** (mã `MUA-000001`), thanh toán qua cùng luồng với đơn xây app và lệnh nạp: liên kết có hạn, callback và IPN có chữ ký, truy vấn chủ động, đối soát, lịch sử thanh toán;
  - trả hai lần cho cùng một app thì lần sau được hoàn tự động;
  - VietLauncher và app di động: nút "Mua · 49.000 ₫" mở trang app trên web để trả tiền;
  - máy chủ chưa cấu hình cổng nào thì app có giá hiện "Chưa mở bán".
- **Cài chỉ khi đã đăng nhập**: VietLauncher chỉ cho cài, cập nhật khi đã đăng nhập; trước khi tải gói, VietLauncher xin máy chủ giấy phép cài cho máy này. Chưa đăng nhập thì nút chính là "Đăng nhập để cài".
- **Giấy phép theo máy**:
  - `POST /v1/licenses` (chỉ token của VietLauncher) cấp giấy phép ký Ed25519 gồm người dùng, app, mã máy, thời điểm cấp; app có giá thì người dùng phải đã mua;
  - mã máy là băm SHA-256 của mã do hệ điều hành cấp: `MachineGuid` (Windows), `/etc/machine-id` (Linux), `IOPlatformUUID` (macOS); máy chủ không nhận mã gốc;
  - VietLauncher không mở, không cập nhật app khi giấy phép thiếu, sai chữ ký hoặc thuộc máy khác; khi đó hiện "Bản cài này không thuộc máy này" và nút Cài lại;
  - máy chủ chỉ cấp mã khởi chạy cho app desktop trong danh mục khi máy gửi yêu cầu có giấy phép còn hiệu lực;
  - trang Ứng dụng của tôi trên web liệt kê các máy đã cài và cho gỡ một máy: giấy phép của máy đó hết hiệu lực.
- **Bản cài cũ** (cài trước thay đổi này, chưa có giấy phép): lần đầu đồng bộ khi đã đăng nhập, VietLauncher xin giấy phép cho máy hiện tại.

## Capabilities

### Modified Capabilities
- `app-catalog`: giá bằng ₫, mua app bằng ₫ qua cổng thanh toán.
- `payments`: đơn mua app là một loại khoản phải thu.
- `launcher`: cài cần đăng nhập, giấy phép theo máy.

## Impact

- Migration `0027`: cột `developer_apps.price_vnd`, bảng `app_orders`, `install_licenses`, cột `payment_requests.app_order_id`, `app_purchases.price_vnd`.
- Thêm phụ thuộc trực tiếp `ring` 0.17 (đã có trong `Cargo.lock` qua `tough`, giấy phép Apache-2.0 AND ISC), không tải thêm.
- Giới hạn: chạy thẳng tệp chương trình đã chép sang máy khác, không qua VietLauncher, thì V-Eco không chặn được nếu app không dùng V-SDK; app dùng V-SDK sẽ không đăng nhập được vì không có mã khởi chạy (QUESTIONS.md).
- Gói cài trong kho TUF vẫn tải công khai được bằng đường dẫn trực tiếp (gói có chữ ký nhưng không bí mật); VietLauncher chỉ tải khi đã có giấy phép.
