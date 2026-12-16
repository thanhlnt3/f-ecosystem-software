# Design

## M1. Mỗi mô hình thêm là một gói riêng

Gộp mọi mô hình vào gói Local AI thì người dùng phải tải hàng chục GB dù chỉ dùng một mô hình. Mỗi mô hình thêm là app `veco-local-ai-<mã>` trong kho TUF: cài, cập nhật, gỡ, thu hồi như mọi app, không cần cơ chế tải mới. Gói mô hình có `local-ai.json` chỉ có `models` (không có `runtime`). VietLauncher gom mô hình từ gói Local AI (đứng đầu) và mọi gói mô hình đã cài; trùng mã thì lấy gói đứng trước.

Gói mô hình không chạy được một mình: chưa cài Local AI thì trạng thái vẫn là "chưa cài", app con không nhận `FECO_AI_*`. Nút Mở của gói mô hình chỉ báo AI chạy tự động và chỉ chỗ chọn mô hình.

## M2. Chọn mô hình

- `Prefs.local_ai_model`: mã mô hình hoặc rỗng (tự động). Lưu theo máy, không theo tài khoản, vì mô hình cài trên từng máy và máy khác có thể không chạy được.
- Mô hình người dùng chọn được dùng khi đã cài và máy chạy được; không thì chọn như cũ (mô hình lớn nhất máy chạy được, bằng nhau thì mô hình đứng trước, tức Qwen3.5 9B của gói Local AI).
- Đổi mô hình: runtime đang chạy mô hình cũ bị tắt; câu hỏi tiếp theo khởi động runtime với mô hình mới.
- Danh sách trong Cài đặt hiện tên, giấy phép, RAM hoặc GPU cần; mô hình máy không chạy được bị khóa.

## M3. Đổi tên không làm máy đã cài tải lại

Tên, mô tả, tính năng nằm trong trường `custom` của target TUF. `Repo::set_listing` thay các trường hiển thị (`title`, `summary`, `description`, `features`, `icon`) của mọi phiên bản một app rồi ký lại targets, snapshot, timestamp; hash và độ dài không đổi nên launcher không coi là bản mới. Trường khác (phiên bản, file chạy, client) bị từ chối. `set_icon` dùng chung hàm này.

## M4. Giấy phép

Hai mô hình mới dùng Apache-2.0 (có trong danh sách cho phép). Kho của Ministral 3 8B không có tệp `LICENSE` (giấy phép ghi trong thẻ mô hình), nên VietAI ghi nguồn rồi chép nguyên văn Apache License 2.0 vào `LICENSE-Ministral-3-8B.txt`. Tệp GGUF ghim SHA-256 trong README của VietAI; `package-model.sh` kiểm trước khi sắp gói.
