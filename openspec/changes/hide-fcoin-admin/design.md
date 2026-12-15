# Design

## D1. Mục điều hướng

`admin::sections(roles, fcoin)` là nguồn chung cho thanh điều hướng của bảng quản trị và `GET /v1/account/role` (admin-list-tools, design L4). Thêm tham số `fcoin`; mục `wallet` chỉ có khi `fcoin` bật. `Admin` mang trường `fcoin` lấy từ `AppState::fcoin_enabled` lúc `admin::gate`, để `admin::nav` không phải đổi chữ ký ở các trang gọi nó.

## D2. Chặn đường dẫn

Thêm `/admin/wallet` và `/admin/wallet/*` vào `fcoin::blocked`, cùng chỗ với các đường dẫn khác của V-Coin (hide-fcoin, design D3). Middleware `fcoin::gate` trả 404 trước khi tới handler, trước cả bước kiểm tra phiên quản trị, nên người lạ và admin đều nhận 404 như nhau.

## D3. Việc đang treo

Không tự xử lý lệnh rút hay lệnh cấp V-Coin đang chờ: tiền và V-Coin vẫn được giữ như trước. Bật lại `FECO_FCOIN=true` thì trang quản trị hiện lại đủ để xử lý.
