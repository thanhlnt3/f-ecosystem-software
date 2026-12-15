# Design

## D1. Một API dạng OpenAI, hai nơi chạy

App con chỉ biết một giao diện: `POST {base}/chat/completions` và `GET {base}/models` theo dạng OpenAI (thư viện sẵn có dùng được). `base` là AI tại chỗ (`FECO_AI_URL`, ví dụ `http://127.0.0.1:47310/v1`) hoặc máy chủ (`{FECO_SERVER_URL}v1/ai`). V-SDK `ai()` trả `base` và khóa: có `FECO_AI_URL` và AI tại chỗ trả lời `GET /models` thì dùng nó, không thì dùng máy chủ với token OAuth của người dùng. Không có đường nào tới dịch vụ AI đám mây.

## D2. Máy chủ: proxy tới máy suy luận tự host

`veco-server` không tự chạy mô hình: chuyển yêu cầu tới `FECO_AI_UPSTREAM` (một `llama-server` hoặc máy suy luận dạng OpenAI trên mạng nội bộ), thay tên mô hình bằng tên đã cấu hình, chuyển nguyên luồng stream. Kiểm tra token có scope `ai`, giới hạn số yêu cầu đồng thời và số yêu cầu mỗi phút theo người dùng (`FECO_AI_USER_RPM`, `FECO_AI_MAX_CONCURRENT`). Máy suy luận lỗi, quá tải hoặc chưa cấu hình: `503 ai_busy` kèm `Retry-After`. Ghi `ai_usage` (người dùng, app, số token, thời điểm), không ghi nội dung.

## D3. VietLauncher: AI tại chỗ là một gói TUF

`veco-local-ai` (runtime) và `veco-ai-model-<tên>` (GGUF) là target trong kho TUF, ký như app khác; VietLauncher tải, kiểm hash, giải nén vào thư mục dữ liệu của mình, không cần quyền quản trị. Runtime dựng trong CI từ llama.cpp ở commit ghim, quét bằng `veco-codescan` và OSV như các tích hợp khác. Chọn mô hình theo VRAM đọc từ thông tin GPU (DXGI trên Windows); người dùng đổi được trong Cài đặt. Runtime chạy khi có app cần AI, nghe ở `127.0.0.1` cổng ngẫu nhiên với `--api-key` sinh mới; tắt sau 10 phút rảnh; dùng `process` có giới hạn thời gian như mọi chương trình ngoài.

## D4. Khóa cho mỗi lần mở app

Khi mở app desktop, VietLauncher đặt `FECO_AI_URL` và `FECO_AI_KEY` (khóa ngẫu nhiên 256 bit, sống bằng phiên chạy của app). Proxy nhỏ trong VietLauncher kiểm khóa và ghi số lượt theo app rồi chuyển tới `llama-server`, nên app không biết khóa của runtime và một app không dùng khóa của app khác.

## D5. Đồng ý và quyền riêng tư

Scope `ai` thêm vào danh sách scope với mục đích hiển thị; app phải xin scope này mới dùng được API máy chủ. Với AI tại chỗ, VietLauncher cấp `FECO_AI_*` cho mọi app desktop nó mở (launcher không có danh sách scope đã đồng ý của từng app khi offline); câu hỏi không rời khỏi máy, mỗi lần mở có khóa riêng, và người dùng tắt được trong Cài đặt. Scope `ai` chỉ gác API của máy chủ. Không lưu câu hỏi, câu trả lời ở máy chủ hay VietLauncher.

## D6. Giấy phép mô hình

Chỉ phát hành mô hình có giấy phép trong danh sách cho phép (Apache-2.0, MIT...). Muse Spark Open (Muse Model License) cần chủ dự án duyệt riêng và máy chủ đủ lớn; chưa thuộc thay đổi này.
