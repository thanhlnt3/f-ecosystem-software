# Design

## D1. Lịch sử thanh toán gồm lệnh nạp

`payments::history` nối `payment_requests` với `orders` hoặc `wallet_topups` (LEFT JOIN cả hai), lọc theo `orders.customer` hoặc `wallet_topups.subject`. Mỗi dòng có:

- mã (mã đơn hoặc mã lệnh nạp);
- nội dung ("Mốc N", lý do của yêu cầu, hoặc "Nạp N F-Coin");
- liên kết: `/orders/{id}` cho đơn, `/wallet` cho lệnh nạp.

Lệnh hoàn của lệnh rút gắn với giao dịch nạp nên hiện dưới giao dịch đó, như hoàn tiền của đơn.

## D2. Hóa đơn điều chỉnh

`adjustment_invoice` dừng khi giao dịch không có hóa đơn gốc (`invoices.kind = 'original'`). Hiện chỉ lệnh nạp không có hóa đơn gốc (QUESTIONS.md 85). Khi có mẫu hóa đơn cho lệnh nạp, điều chỉnh tự có lại.

## D3. Lệnh hoàn chưa rõ kết quả

Trạng thái lệnh hoàn không đổi: `pending_approval → processing → succeeded | failed`.

- `GatewayError::NotConfigured` khi gửi lệnh: chưa có gì tới cổng, nên `finish_refund(Failed)` ngay.
- Các lỗi còn lại (đường truyền, chữ ký phản hồi, cổng trả lỗi không rõ) giữ `processing` như trước: không được coi là thất bại, vì trả F-Coin về ví khi cổng đã hoàn là trả hai lần.
- `payments::resolve_refund(id, admin, outcome, note)`:
  - chỉ lệnh `processing`;
  - `outcome = refunded`: cần mã hoàn của cổng (ghi vào `gateway_refund_id`; không ghi vào `gateway_ref` vì cột này UNIQUE và là mã F-Eco gửi cổng), gọi `finish_refund(Succeeded)`;
  - `outcome = not_refunded`: cần lý do, gọi `finish_refund(Failed(lý do))`;
  - người kết thúc không được là chủ lệnh rút (`own_withdrawal`);
  - ghi kiểm toán `payment.refund_resolve`.
- Trang `/admin/refunds` (Tài chính): dòng "Đang xử lý" có biểu mẫu đối chiếu: chọn "Cổng đã hoàn" hoặc "Cổng không hoàn", ô mã hoàn hoặc lý do. Dòng có ghi chú "chưa rõ kết quả" hiện ghi chú đó.
- `feco-catalog refund-resolve <id> refunded|not_refunded <ghi chú>` cho máy không có bảng quản trị.

Một người Tài chính là đủ, kể cả lệnh từ 10.000.000 ₫: hai người đã duyệt việc hoàn; bước này chỉ ghi lại điều cổng đã làm. Cần chủ dự án xác nhận (QUESTIONS.md).

VNPAY mã 94 (yêu cầu trùng trong 5 phút) giữ `processing` và đợi đối chiếu. Truy vấn kết quả hoàn của VNPAY cần thử với sandbox thật trước khi viết (QUESTIONS.md 65).

## D4. Lệnh rút kẹt ở "Đã duyệt"

`payments::process_due` (mỗi phút) gọi `wallet::resume_approved_withdrawals`: lệnh `approved`, cách nhận `source`, chưa có `refund_id`, quyết định cách đây hơn 1 phút → `start_source_refund` với danh sách người duyệt đã lưu. `start_source_refund` khóa dòng lệnh rút và kiểm `status = 'approved'`, nên chạy trùng với lần duyệt không tạo hai lệnh hoàn.

## D5. Mua app

- Trong giao dịch CSDL của bút toán: kiểm đã mua bằng `SELECT … FOR UPDATE` trên dòng ví của người mua (khóa đã có trong `post`), ghi `app_purchases`, ghi `entitlements` (cùng câu lệnh với `entitlements::grant`). Sau khi commit mới gửi webhook (`entitlements::notify_granted`).
- `post` trả `duplicate = true` khi khóa idempotency đã có: trả `409 already_owned`.
- `expected_price` thành bắt buộc: API thiếu trường thì `400 invalid_request`; biểu mẫu web thiếu thì cũng `invalid_request`.
- Lỗi `insufficient_funds` mang số còn thiếu (`OrderError::Problem` thêm `extra: Option<Value>`). API trả `{error, message, message_vi, request_id, shortfall, topup_url}`. Web chuyển về `/store/{id}?buy=insufficient_funds&short=N`, trang app ghi "Còn thiếu N F-Coin" kèm liên kết `/wallet`.

## D6. Lệnh nạp quá hạn

`process_due` chuyển `wallet_topups` `pending` tạo trước 30 phút (cùng hạn với `topup_expired`) sang `cancelled`, cùng `payment_requests` của nó, và chỉ khi yêu cầu không có giao dịch `succeeded`. Callback đến muộn cho giao dịch đã trả vẫn được ghi nhận: `settle` cộng F-Coin theo giao dịch, không theo trạng thái lệnh nạp (giữ như hiện tại, có test).

## D7. Thống kê

Tổng theo nhóm thêm "wallet.cat.transfers" vào cả hai phía. Hoàn ký quỹ vẫn trừ vào nhóm chi "Dự án" như mã hiện tại: F-Coin ký quỹ trả về là tiền của chính người dùng, tính là thu sẽ làm cả chi và thu cùng phình ra. `fcoin-wallet-and-marketplace/design.md` R9 ghi "Thu: … hoàn ký quỹ" được sửa theo.

## D8. Đối soát

Lỗi truy vấn một giao dịch: thêm `Mismatch { kind: "query_failed" }`, đi tiếp. Lần chạy vẫn lưu `reconciliation_runs` và cảnh báo. Ngày có `query_failed` được tính là đã chạy; quản trị viên chạy lại bằng `feco-catalog reconcile <ngày>` sau khi xử lý.
