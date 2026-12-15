# Tasks

## 1. Máy chủ

- [x] 1.1 `admin::sections(roles, fcoin)`, trường `Admin::fcoin`, `/v1/account/role` theo công tắc; `fcoin::blocked` chặn `/admin/wallet*`; xác minh bằng test đơn vị và E2E, scenario "Admin Tài chính khi ẩn", "Admin Tài chính khi bật"
  - Xác minh (15/12/2026): test đơn vị `admin::tests::wallet_section_only_while_fcoin_shown` (Tài chính, Quản trị hệ thống chỉ có mục `wallet` khi bật; các mục khác không đổi) và `fcoin::tests::blocks_fcoin_paths_only` (`/admin/wallet`, `/admin/wallet/rate`, `/admin/wallet/withdrawals/3/approve`, `/admin/wallet/grants/3/reject` bị chặn; `/admin`, `/admin/projects`, `/admin/walletx` không). `veco-server --lib` 204 test qua, clippy `-D warnings` sạch. E2E `fcoin_hidden_end_to_end`: admin Tài chính có passkey mở `/admin` trên máy chủ ẩn V-Coin thì không có liên kết `/admin/wallet`, `GET /admin/wallet` và `POST /admin/wallet/rate` trả 404; trên máy chủ chính (bật) có `href="/admin/wallet"`. Cả bộ E2E: 47 qua, 1 bỏ qua (như trước). Kratos chạy với Mailpit.

## 2. Tài liệu và dựng lại

- [x] 2.1 README hai thứ tiếng, CHANGELOG, QUESTIONS.md; xác minh bằng `scripts/check-docs-i18n.py` và `openspec validate hide-fcoin-admin --strict`
  - Xác minh: `check-docs-i18n.py`: đủ 8 cặp tài liệu Việt - Anh; `openspec validate hide-fcoin-admin --strict` hợp lệ; QUESTIONS.md 145 đã trả lời, thêm 173. Dựng lại `veco-server` bản release và khởi động lại máy chủ dev.
