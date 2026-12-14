# Tasks

## 1. Thanh toán

- [x] 1.1 Lịch sử thanh toán gồm lệnh nạp V-Coin và lệnh hoàn của lệnh rút; hóa đơn điều chỉnh chỉ khi có hóa đơn gốc; xác minh bằng E2E scenario "Lệnh nạp trong lịch sử thanh toán", "Rút V-Coin về giao dịch nạp chưa có hóa đơn"
  - `payments::history` đọc thêm `wallet_topups`; `adjustment_invoice` bỏ qua giao dịch không có hóa đơn gốc, chỉ cảnh báo quản trị viên với đơn xây app. E2E `fcoin_payments_hardening_end_to_end`: dòng `tr.payment.topup` có mã lệnh nạp, "Nạp V-Coin · 100 V-Coin", 100.000 ₫ và lệnh hoàn 20.000 ₫; người khác không thấy; không có hóa đơn cho giao dịch nạp (05/12/2026).
- [x] 1.2 Lệnh hoàn: cổng chưa cấu hình thì thất bại ngay; Tài chính kết thúc lệnh đang xử lý ("Cổng đã hoàn", "Cổng không hoàn") ở `/admin/refunds` và `veco-catalog refund-resolve`; xác minh bằng E2E scenario "Cổng chưa cấu hình", "Đối chiếu: cổng đã hoàn", "Đối chiếu: cổng không hoàn", "Hỗ trợ không kết thúc được lệnh hoàn"
  - Cổng ZaloPay giả có `refund_outage` (trả HTTP 500, có hoặc không hoàn). E2E: lệnh hoàn giữ "Đang xử lý" với ghi chú "chưa rõ kết quả", worker không đổi; Hỗ trợ nhận 403; Tài chính ghi "Cổng đã hoàn" → lệnh rút `paid`, kiểm toán `payment.refund_resolve`; "Cổng không hoàn" → lệnh rút `failed`, 20 V-Coin về ví, có thông báo; ghi lại lần nữa → `not_processing`; máy chủ không cấu hình ZaloPay → lệnh rút `failed`, V-Coin về ví (05/12/2026).
- [x] 1.3 Đối soát ghi `query_failed` và đi tiếp; xác minh bằng E2E scenario "Cổng không trả lời một giao dịch"
  - Cổng giả có `break_query`. E2E: giao dịch lỗi có chênh lệch `query_failed`, giao dịch sau vẫn được ghi nhận (`missing_webhook`, ví +20 V-Coin), `reconciliation_runs` lưu cả hai, quản trị viên nhận email "Đối soát ngày …" (05/12/2026).

## 2. Ví V-Coin

- [x] 2.1 Mua app trọn vẹn: quyền `license` trong cùng giao dịch CSDL, `expected_price` bắt buộc, mua trùng trả 409, `402` có `shortfall` và `topup_url`, trang app ghi số còn thiếu; xác minh bằng E2E scenario "Hai yêu cầu mua cùng lúc", "Thiếu giá đã thấy", "Số V-Coin còn thiếu"
  - `entitlements::grant_in` dùng chung giao dịch với bút toán mua. E2E: thiếu `expected_price` → 400 `invalid_request`, số dư giữ nguyên; hai yêu cầu song song → {201, 409 `already_owned`}, ví 120 → 71, một quyền `license`; ví 10 mua app 49 → 402, `shortfall` 39, `topup_url` kết thúc `/wallet#topup`; trang app ghi "Còn thiếu 39 V-Coin" và liên kết nạp, người đã mua không thấy dòng này (05/12/2026).
- [x] 2.2 Worker hủy lệnh nạp quá hạn và gửi tiếp lệnh rút đã duyệt chưa có lệnh hoàn; xác minh bằng E2E scenario "Lệnh nạp quá hạn", "Lệnh rút đã duyệt nhưng chưa có lệnh hoàn"
  - `wallet::expire_topups` và `wallet::resume_approved_withdrawals` chạy trong `payments::process_due`. E2E: lệnh nạp 31 phút → `cancelled`, trang ví không còn liên kết trả tiền; lệnh rút `approved` không có lệnh hoàn → `paid`, cổng nhận đúng một lệnh hoàn 20.000 ₫ (05/12/2026).
- [x] 2.3 Thống kê gồm nhóm Chuyển, bộ lọc không trùng, ví bị khóa trên web trả 423; xác minh bằng unit test và E2E scenario "Nhận V-Coin từ quản trị viên", "Nạp khi ví bị khóa"
  - Unit test `totals_by_category_match_the_monthly_chart`. E2E: nạp 100 + cấp 30 → "Thu" 130 V-Coin, nhóm Nạp 100 và Chuyển khoản 30; bộ lọc không có `admin_grant`, `withdrawal_paid`; lọc `admin_transfer` có 30 V-Coin được cấp; ví bị khóa nạp trên web → 423 "đang bị khóa", không tạo lệnh nạp (05/12/2026).

## 3. Tài liệu và phát hành

- [x] 3.1 Tài liệu API (`/developer/docs`, mã lỗi), `fcoin-wallet-and-marketplace/design.md` R9 và R10, README hai thứ tiếng, CHANGELOG, QUESTIONS.md; phát hành 1.23.0
  - Mã lỗi `insufficient_funds` ghi `shortfall`, `topup_url`; R9 (nhóm thống kê, hoàn ký quỹ) và R10 (`expected_price` bắt buộc, thân lỗi 402) đã sửa; README Việt và Anh mục 12 và phiên bản 1.23.0 (`check-docs-i18n.py` đạt); CHANGELOG 1.23.0; QUESTIONS.md 140, 141 (05/12/2026).
