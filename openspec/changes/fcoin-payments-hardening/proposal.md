# Proposal

## Why

Chủ dự án yêu cầu (05/12/2026) rà soát lại nhóm thanh toán và V-Coin rồi hoàn thiện tiếp. Mọi task của `add-f-ecosystem-platform` nhóm 13 và `fcoin-wallet-and-marketplace` đã có test cho từng scenario. Phần còn mở (13.2 sandbox thật VNPAY/MoMo, 13.4 MISA, pháp lý V-Coin ở QUESTIONS.md 85–90) chờ tài khoản và luật sư.

Rà soát từng câu SHALL/MUST của spec với mã máy chủ tìm thấy các chỗ lệch:

- **Lịch sử thanh toán bỏ sót lệnh nạp V-Coin.** `payments::history` nối bắt buộc với `orders`, nên giao dịch nạp và lệnh hoàn của lệnh rút không hiện ở `/payments`. Spec yêu cầu khách xem được "mọi giao dịch, hoàn tiền và hóa đơn".
- **Hóa đơn điều chỉnh không có hóa đơn gốc.** Lệnh nạp không xuất hóa đơn (QUESTIONS.md 85), nhưng hoàn tiền của lệnh rút vẫn lập "Hóa đơn điều chỉnh đơn NAP-…" số âm và gửi email.
- **Lệnh hoàn có thể kẹt mãi ở "Đang xử lý".**
  - Gửi lệnh hoàn bị lỗi đường truyền hay chữ ký thì lệnh giữ "Đang xử lý" và không có mã của cổng. Đây là chủ ý, vì cổng có thể đã nhận lệnh. Nhưng worker chỉ hỏi lại lệnh có mã cổng, và không có cách nào kết thúc lệnh. Với lệnh rút, V-Coin bị giữ mãi.
  - VNPAY trả mã 94 cũng giữ "Đang xử lý" mãi, vì chưa có truy vấn kết quả hoàn của VNPAY.
  - Cổng chưa cấu hình (chưa gửi gì) cũng rơi vào nhánh "chưa rõ kết quả".
- **Lệnh rút có thể kẹt ở "Đã duyệt".** Duyệt lệnh rút và tạo lệnh hoàn về giao dịch nạp nằm trong hai giao dịch CSDL. Lỗi giữa hai bước làm lệnh không đi tiếp được, và không có gì thử lại.
- **Mua app:**
  - Quyền `license` được cấp sau khi bút toán đã ghi. Cấp quyền lỗi thì người mua mất V-Coin mà không có quyền, và không mua lại được.
  - `expected_price` không bắt buộc. Yêu cầu không gửi giá thì mua theo giá hiện tại, trái spec "giá đã đổi thì từ chối".
  - Hai yêu cầu mua cùng lúc: yêu cầu thứ hai trả 201 thay vì `409 already_owned` (không trừ hai lần).
  - `402 insufficient_funds` chỉ ghi số còn thiếu trong câu chữ, không có trường riêng và lối tắt nạp; trang app trên web không ghi số còn thiếu.
- **Lệnh nạp quá hạn vẫn "Chờ thanh toán"** ở trang ví, kèm liên kết trả tiền trả 410.
- **Thống kê:** tổng theo nhóm bỏ qua V-Coin quản trị viên chuyển hoặc cấp, nên tổng theo nhóm không khớp biểu đồ tháng. Bộ lọc loại ở lịch sử ví có hai dòng "Chuyển".
- **Ví bị khóa** nạp trên web nhận `400` thay vì `423 wallet_frozen`.
- **Đối soát dừng cả ngày vì một giao dịch.** Cổng trả lỗi cho một giao dịch thì cả lần đối soát dừng, không lưu kết quả, không cảnh báo, và giờ sau lại dừng ở đúng giao dịch đó.

## What Changes

- **Lịch sử thanh toán** gồm lệnh nạp V-Coin: mã lệnh nạp, số V-Coin, liên kết về trang ví, kèm lệnh hoàn của các lệnh rút về giao dịch đó.
- **Hóa đơn điều chỉnh chỉ lập khi có hóa đơn gốc** của giao dịch.
- **Lệnh hoàn chưa rõ kết quả:**
  - Cổng chưa cấu hình thì lệnh hoàn thất bại ngay (chưa gửi gì tới cổng); lệnh rút trả V-Coin về ví.
  - Quản trị viên Tài chính đối chiếu với trang của cổng rồi kết thúc lệnh đang xử lý: "Cổng đã hoàn" (kèm mã hoàn của cổng) hoặc "Cổng không hoàn" (kèm lý do). Mỗi lần ghi nhật ký kiểm toán. Kết quả đi qua cùng đường với kết quả từ cổng: lệnh rút được trả hoặc trả V-Coin về ví, khách nhận email.
  - Quản trị viên không kết thúc được lệnh hoàn của lệnh rút của chính mình.
- **Lệnh rút đã duyệt nhưng chưa có lệnh hoàn** được worker mỗi phút gửi tiếp.
- **Mua app:**
  - Ghi quyền `license` trong cùng giao dịch CSDL với bút toán; webhook `entitlement.changed` gửi sau khi ghi xong.
  - `expected_price` bắt buộc ở API và biểu mẫu web; thiếu thì `400 invalid_request`.
  - Yêu cầu mua trùng (kể cả hai yêu cầu cùng lúc) trả `409 already_owned`.
  - `402 insufficient_funds` có thêm `shortfall` (số V-Coin còn thiếu) và `topup_url` (trang ví); trang app trên web ghi "Còn thiếu N V-Coin" kèm liên kết "Nạp V-Coin".
- **Lệnh nạp quá hạn** (30 phút, như quy tắc hiện có) được worker chuyển sang "Đã hủy", không còn liên kết trả tiền.
- **Thống kê:** tổng theo nhóm gồm nhóm "Chuyển" (thu và chi), nên tổng các nhóm bằng tổng của biểu đồ. Bộ lọc loại không còn dòng trùng.
- **Ví bị khóa** nạp trên web nhận `423`.
- **Đối soát** ghi giao dịch cổng không trả lời được thành chênh lệch `query_failed`, đi tiếp các giao dịch còn lại, lưu kết quả và cảnh báo quản trị viên.

Không đổi: giới hạn đổi tỷ giá 20% mỗi lần (quyết định của `production-readiness`), hoàn ký quỹ trừ vào nhóm chi "Dự án" thay vì tính là thu (xem design).

## Capabilities

### Modified Capabilities
- `payments`: lịch sử thanh toán gồm lệnh nạp; hóa đơn điều chỉnh chỉ khi có hóa đơn gốc; kết thúc lệnh hoàn chưa rõ kết quả; đối soát không dừng vì một giao dịch.
- `fcoin-wallet`: mua app trọn vẹn; số V-Coin còn thiếu; lệnh nạp và lệnh rút không bị treo; thống kê khớp; ví bị khóa trên web.

## Impact

- `services/feco-server`: `payments.rs`, `payments_web.rs`, `wallet.rs`, `wallet_web.rs`, `store_web.rs`, `entitlements.rs`, `admin.rs`, `i18n*.rs`, `templates/` (lịch sử thanh toán, trang hoàn tiền, trang app), `errors.rs`.
- API: `POST /v1/wallet/purchases` bắt buộc `expected_price` (VietLauncher và app di động đã gửi từ 1.6.0); `402` có thêm hai trường. Tài liệu `/developer/docs` và `design.md` R10 cập nhật.
- Không có migration mới, không thêm thư viện.
