# Proposal

## Why

Chủ dự án yêu cầu (16/12/2026): đổi tên app con "VietLauncher AI" thành "Local AI" và cho người dùng chọn giữa nhiều mô hình AI trọng số mở. Gói `veco-local-ai` chỉ có Qwen3.5 9B và VietLauncher tự chọn theo phần cứng; máy 8 GB RAM không chạy được mô hình nào, người dùng không đổi được mô hình.

## What Changes

- **Đổi tên** gói `veco-local-ai` thành "Local AI" trong Cửa hàng, VietLauncher, V-SDK (thông báo AI chưa sẵn sàng), trang tài khoản của máy chủ, tài liệu. Mã app giữ nguyên `veco-local-ai` để máy đã cài không phải cài lại.
- **Đổi tên không tải lại**: lệnh `veco-tuf set-listing` đổi tên, mô tả, tính năng của mọi phiên bản đã ký mà không đổi tệp (hash, độ dài giữ nguyên). `scripts/dev-apps.sh` dùng lệnh này khi phiên bản đã có trong kho.
- **Gói mô hình thêm** `veco-local-ai-<mã>`: chỉ có tệp GGUF, giấy phép và `local-ai.json` không có runtime; chạy bằng runtime của gói Local AI. Người dùng chỉ tải mô hình mình chọn. Hai mô hình đầu (chủ dự án duyệt tải ngày 16/12/2026): Qwen3.5 4B (Apache-2.0, 2,7 GB, 8 GB RAM) và Ministral 3 8B Instruct (Apache-2.0, 5,2 GB, 12 GB RAM). Sắp gói bằng `scripts/package-model.sh` của repo VietAI, đăng bằng `scripts/dev-apps.sh local-ai-model`.
- **Chọn mô hình** trong Cài đặt → AI cho app của VietLauncher: "Tự động theo phần cứng" (mặc định) hoặc một mô hình đã cài; mô hình máy không đủ RAM hay GPU thì không chọn được. Lựa chọn lưu theo máy (`settings.json`, `local_ai_model`).

## Impact

- `clients/feco-launcher`: `local_ai.rs` (nhiều gói, mô hình ưu tiên), `prefs.rs`, `main.rs` (Cài đặt, ảnh chụp trạng thái, mở gói), `i18n*.rs`.
- `crates/feco-tuf`: `Repo::set_listing`, lệnh `set-listing`.
- `scripts/dev-apps.sh`; `sdk/rust`, `sdk/typescript`, `services/feco-server` (chuỗi hiển thị); README, hướng dẫn tích hợp.
- Repo VietAI (`E:\F-Eco\VietAI`): `scripts/package-model.sh`, README (ghim hai mô hình mới).
