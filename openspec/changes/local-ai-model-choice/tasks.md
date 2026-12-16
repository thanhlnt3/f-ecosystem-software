# Tasks

## 1. Đổi tên

- [x] 1.1 `veco-tuf set-listing` (`Repo::set_listing`, `set_icon` dùng chung); `scripts/dev-apps.sh` đổi tên, mô tả khi phiên bản đã có; xác minh bằng scenario "Đổi tên gói đã phát hành"
  - Đã xác minh 16/12/2026: test `listing_changes_keep_the_signed_file` (tên mới, hash và độ dài giữ nguyên, trường `version` bị từ chối). Trên kho dev, `veco-local-ai-0.1.0-windows-x64.zip` có `title` "Local AI", SHA-256 vẫn `82e03391…` như tệp đã tải lên hôm 15/12; `/store/veco-local-ai` hiện "Local AI".
- [x] 1.2 Đổi "VietLauncher AI" thành "Local AI" trong VietLauncher (Việt, Anh, Pháp, Nhật), V-SDK Rust và TypeScript, chuỗi của máy chủ, README, hướng dẫn tích hợp
  - Đã xác minh 16/12/2026: `git grep 'VietLauncher AI'` chỉ còn mục CHANGELOG cũ và chú thích test; test i18n của launcher (bảng tiếng Nhật đủ) qua.

## 2. Mô hình

- [x] 2.1 Tải Qwen3.5 4B và Ministral 3 8B (Q4_K_M), ghim SHA-256 trong README của VietAI; thử bằng llama.cpp đã ghim
  - Đã xác minh 16/12/2026: SHA-256 của hai tệp tải về khớp `X-Linked-ETag` của Hugging Face ở commit ghim; `llama-server` (llama.cpp `v1.1.1`) nạp cả hai và trả lời đúng "Thủ đô của Việt Nam là gì?" (Hà Nội).
- [x] 2.2 `scripts/package-model.sh` (VietAI) và `scripts/dev-apps.sh local-ai-model`; đăng hai gói lên kho dev
  - Đã xác minh 16/12/2026: `package-model.sh` kiểm SHA-256 rồi sắp gói; kho dev có `veco-local-ai-qwen3.5-4b` 0.1.0 và `veco-local-ai-ministral-3-8b` 0.1.0; `/store/<mã>` trả 200. VietAI commit `5599b0f`.
- [x] 2.3 Local AI đọc nhiều gói, mô hình ưu tiên, `Prefs.local_ai_model`, danh sách chọn trong Cài đặt; xác minh bằng scenario "Gói mô hình khi chưa cài Local AI", "Chọn mô hình đã cài", "Mô hình đã chọn không chạy được trên máy"
  - Đã xác minh 16/12/2026: test `model_packages_need_the_local_ai_runtime`, `uses_the_chosen_model_when_the_machine_can_run_it`; `cargo test --workspace --locked` 510 qua, 2 bỏ qua. Chưa thử cài gói mô hình và chọn mô hình trên giao diện VietLauncher.

## 3. Tài liệu

- [x] 3.1 README (Việt, Anh), CHANGELOG; xác minh bằng `python -I scripts/check-docs-i18n.py` và `openspec validate local-ai-model-choice --strict`
  - Đã xác minh 16/12/2026: 8 cặp tài liệu đủ phần; change hợp lệ.
