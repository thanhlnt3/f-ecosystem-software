# Proposal

## Why

Chủ dự án yêu cầu (15/12/2026) ẩn cả chức năng V-Coin trong bảng quản trị, trả lời câu hỏi 145 của QUESTIONS.md. Thay đổi `hide-fcoin` đã ẩn V-Coin với người dùng nhưng để lại mục "Ví V-Coin" và trang `/admin/wallet` cho admin Tài chính.

## What Changes

- Khi `FECO_FCOIN=false` (mặc định):
  - bảng quản trị không có mục "Ví V-Coin" trong thanh điều hướng, kể cả với admin Tài chính và Quản trị hệ thống;
  - `GET /v1/account/role` không có mục `wallet` trong `admin_sections`, nên VietLauncher và app di động cũng không hiện mục này;
  - `/admin/wallet` và mọi đường dẫn con (`/admin/wallet/{action}`, `/admin/wallet/withdrawals/...`, `/admin/wallet/grants/...`) trả 404.
- Khi `FECO_FCOIN=true`: như cũ.
- Không đổi: dữ liệu ví, lệnh rút, lệnh cấp V-Coin đang chờ giữ nguyên. Muốn xử lý chúng thì bật lại `FECO_FCOIN=true`.

## Capabilities

### Modified Capabilities
- `fcoin-wallet`: trang quản trị Ví V-Coin cũng ẩn theo công tắc.

## Impact

- Lệnh rút và lệnh cấp V-Coin đang chờ (nếu có) không được xử lý cho đến khi bật lại V-Coin (QUESTIONS.md 173).
- Không thêm thư viện. Không đổi cơ sở dữ liệu. Client không cần phát hành lại.
