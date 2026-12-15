# Proposal

## Why

Chủ dự án yêu cầu (10/12/2026) tạm ẩn tính năng V-Coin trên toàn hệ thống: web, VietLauncher (máy tính) và VietLauncher di động, rồi dựng lại. Dữ liệu ví, lịch sử và app đã mua giữ nguyên để bật lại sau.

## What Changes

- **Công tắc máy chủ** `FECO_FCOIN` (`true`/`false`), mặc định `false`: V-Coin bị ẩn. Đặt `FECO_FCOIN=true` để bật lại như bản 1.23.0.
- **Khi ẩn, web**:
  - mất các lối vào ví: mục "Ví V-Coin" trên thanh trên cùng, liên kết ở Trang chủ, Ứng dụng của tôi, Dự án, trang vai trò;
  - `/wallet`, `/wallet/...`, `/store/{id}/buy`, `/projects/{id}/fund`, `/developer/apps/{id}/price` trả 404;
  - app có giá hiện "Chưa mở bán", không có giá hay nút Mua; người đã mua vẫn thấy "Đã mua" và cài được;
  - bộ lọc giá Miễn phí/Có giá và ô đặt giá trong Cổng nhà phát triển bị ẩn;
  - Dự án giữ nguyên tìm người, thương lượng, hợp đồng, nhắn tin, bàn giao; phần ký quỹ (số tiền ký quỹ, số dư, thẻ "Ký quỹ") bị ẩn và thay bằng ghi chú "Ký quỹ đang tạm đóng".
- **Khi ẩn, API**:
  - `GET /v1/catalog` và `GET /v1/wallet` có thêm trường `"fcoin": false`; `/v1/wallet` vẫn trả danh sách app đã mua;
  - `POST /v1/wallet/purchases` trả `404 fcoin_hidden`.
- **VietLauncher (máy tính) và di động**: đọc trường `fcoin` của `/v1/catalog`. Khi ẩn thì bỏ nút ví, tab Ví, số dư; app có giá chưa mua hiện "Chưa mở bán" thay cho nút Mua. Máy chủ cũ không có trường này thì coi như V-Coin bật.
- **Không đổi**:
  - callback và IPN của cổng thanh toán, việc hết hạn lệnh nạp, lệnh rút đang chờ, bản ghi app đã mua;
  - trang quản trị Ví V-Coin cho admin Tài chính, để xử lý nốt lệnh rút và lệnh hoàn đang treo (QUESTIONS.md).

## Capabilities

### Modified Capabilities
- `fcoin-wallet`: thêm trạng thái tạm ẩn V-Coin.

## Impact

- Người dùng không nạp, rút, mua app hay ký quỹ dự án mới được cho đến khi bật lại.
- Không thêm thư viện. Không đổi cơ sở dữ liệu.
- Test E2E của ví bật V-Coin trong trạng thái máy chủ test (`fcoin_enabled: true`); thêm test cho trạng thái ẩn.
