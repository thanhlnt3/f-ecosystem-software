# Design

## D1. Một công tắc, ở máy chủ

`FECO_FCOIN` đọc trong `feco-config` (`PaymentsConfig::fcoin_enabled`), giá trị khác `true`/`false`/`1`/`0`/rỗng là lỗi cấu hình. Mặc định `false` vì yêu cầu là ẩn ngay trên mọi bản đang chạy. `AppState::fcoin_enabled` giữ giá trị này.

Client không có công tắc riêng: VietLauncher và app di động đọc `"fcoin"` trong `GET /v1/catalog`, nên bật lại chỉ cần đổi biến môi trường của máy chủ, không phải phát hành client mới.

## D2. Web: đánh dấu trong template, lọc ở middleware

Template đánh dấu phần chỉ hiện khi bật bằng `<!--fcoin-->...<!--/fcoin-->` và phần chỉ hiện khi ẩn bằng `<!--nofcoin-->...<!--/nofcoin-->`. Middleware `fcoin::gate` (cùng cách với `chat_web::nav_badge`):

- chặn đường dẫn của V-Coin bằng 404 trước khi tới handler khi ẩn;
- với trang `text/html`, bỏ phần của trạng thái kia và các dấu chú thích.

Làm vậy để không phải thêm trường `fcoin` vào hàng chục struct trang. Trang lỗi 404 dùng trang lỗi chung của máy chủ.

## D3. Đường dẫn bị chặn khi ẩn

`/wallet`, `/wallet/*`, `/store/{id}/buy`, `/projects/{id}/fund`, `/developer/apps/{id}/price`, `POST /v1/wallet/purchases`. Không chặn: `/v1/wallet` (client cần danh sách app đã mua), `/admin/wallet*` (admin Tài chính xử lý việc đang treo), callback và IPN của cổng thanh toán, `/projects/{id}/accept` (dự án đã ký quỹ trước đó vẫn nghiệm thu và trả tiền được).

## D4. Client

- VietLauncher: `View::fcoin` lấy từ `/v1/catalog`. Trước lần hỏi đầu tiên là `false`; thiếu trường là `true`. Khi `false`: `acquire` trả `Acquire::NotForSale` cho app có giá chưa mua; ẩn nút ví ở thanh bên, thanh trên và mục Ví trong menu.
- Di động: `Backend.fcoin` (bản thật đọc từ `/v1/catalog`, bản mẫu `DemoBackend(fcoin: ...)`, mặc định `false`). Khi `false`: bỏ tab Ví, nút Mua thành nhãn "Chưa mở bán" không bấm được.
