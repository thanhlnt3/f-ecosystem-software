# Design

## Context

Thay đổi `local-ai` đã có: API AI của máy chủ (`/v1/ai/*`, scope `ai`, proxy tới `FECO_AI_UPSTREAM`), AI tại chỗ trong VietLauncher (gói `veco-local-ai`, proxy `127.0.0.1` có khóa theo lần mở app), `ai()` trong V-SDK. Nơi chạy do máy quyết định: có AI tại chỗ thì dùng. Thay đổi này đưa quyết định về tài khoản.

## Decisions

### A1. Lựa chọn lưu ở máy chủ, theo tài khoản

Bảng `ai_preferences (user_id, mode, updated_at)`, `mode ∈ {cloud, local}`. Không có dòng nghĩa là `cloud`. Lưu ở máy chủ để web, VietLauncher và app di động thấy cùng một lựa chọn. Xóa trong `delete_account` cùng `ai_usage`. Mỗi lần đổi ghi audit `ai.mode_changed` (giá trị mới và nơi đổi: `web` hoặc client ID của VietLauncher).

### A2. Ai đọc, ai đổi

- `GET /v1/ai/preference`: token có scope `ai` (app con cần biết để chọn) hoặc token của VietLauncher (desktop, di động). Trả `{"mode", "model"}`.
- `PUT /v1/ai/preference`: chỉ VietLauncher (`AppState::is_launcher_client`). App con không đổi được lựa chọn của người dùng.
- Trang `/account/ai`: phiên web, có CSRF.

VietLauncher không cần thêm scope `ai`: nó là app bên thứ nhất và đã được gọi API dành cho launcher.

### A3. Máy chủ tôn trọng lựa chọn `local`

`POST /v1/ai/chat/completions` đọc lựa chọn sau khi kiểm token. `local` thì trả `409 ai_local_only` và không gọi máy suy luận. Người chọn `local` thường muốn câu hỏi không rời khỏi máy; máy chủ không được trả lời thay, kể cả khi app gọi thẳng API. App trên web và điện thoại vì vậy không dùng AI khi tài khoản chọn `local`; trang `/account/ai` và app di động nói rõ điều này.

### A4. VietLauncher

- `Prefs.local_ai` mặc định `false` (đám mây). Khi đăng nhập hoặc khôi phục phiên, VietLauncher đọc `GET /v1/ai/preference` và đặt AI tại chỗ theo đó; cài đặt trên máy giữ giá trị này cho lần mở sau và khi chưa đăng nhập.
- Cài đặt có hai lựa chọn: "Đám mây (mặc định)" và "Trên máy này". Đổi khi đã đăng nhập thì gửi `PUT /v1/ai/preference`; lỗi thì báo, giá trị trên máy vẫn đổi.
- Ảnh chụp trạng thái cũ hơn lần bấm đổi bị bỏ qua (so với giá trị hiện tại của `LocalAi`), để kết quả của tác vụ trước không ghi đè lựa chọn vừa bấm.
- Mở app desktop: luôn đặt `FECO_AI_MODE`. `local` và AI tại chỗ dùng được thì thêm `FECO_AI_URL`, `FECO_AI_KEY` như trước; `cloud` thì không cấp khóa AI tại chỗ.
- Chưa đăng nhập: AI đám mây không dùng được (cần token); chỉ AI tại chỗ.

### A5. V-SDK

`ai(session)`:

1. Nơi chạy: `FECO_AI_MODE` nếu có; không có mà có phiên thì `GET /v1/ai/preference` (lỗi thì `cloud`); không có phiên thì `local`.
2. `local`: thăm dò `FECO_AI_URL/models` bằng `FECO_AI_KEY`; được thì dùng; không thì lỗi `ai_busy` (503). Không bao giờ chuyển lên máy chủ.
3. `cloud`: cần phiên (không có thì lỗi cấu hình); dùng `/v1/ai/` của máy chủ với access token.

Python và C đi qua thư viện Rust nên cùng hành vi; TypeScript viết lại cùng logic. Rust và TypeScript có thêm `ai_mode(session)` / `aiMode(session)`.

### A6. Cùng một mô hình

Máy suy luận đám mây chạy `scripts/serve-cloud.sh` của repo VietAI: cùng `llama-server` và cùng tệp GGUF với gói `veco-local-ai`, alias là `id` trong `local-ai.json` (`qwen3.5-9b`). Máy chủ đặt `FECO_AI_MODEL` bằng tên đó. Khóa của máy suy luận tạo ở lần chạy đầu (`.secrets/upstream-key`, không in ra) và chỉ máy chủ V-Eco biết.

### A7. Repo VietAI trên ổ E

Như VietShield (`E:\F-Eco\VietShield`), phần AI mở trọng số thành repo riêng `E:\F-Eco\VietAI` (git cục bộ, chưa có remote): script và README trong git; `third_party/`, `models/`, `runtime/`, `dist/`, `build/`, `.secrets/` bị bỏ qua. Thư mục làm việc của `build.sh` nằm trong repo trên ổ E, không dùng thư mục tạm của ổ C. Tệp trên ổ C (`C:\t\local-ai`, `~/.feco-dev-ext/local-ai`) đã được chuyển hoặc xóa. Gói đã ký trong kho TUF dev (`.dev/tuf`) vẫn ở ổ C vì kho phục vụ mọi app.

## Risks / Trade-offs

- Người chọn `local` mất AI trên web và điện thoại. Đây là chủ ý (A3); có thể thêm lựa chọn "trên máy, đám mây khi đang ở điện thoại" nếu chủ dự án muốn (QUESTIONS.md).
- App con không do VietLauncher mở và không có phiên: chỉ AI tại chỗ (nếu biết `FECO_AI_URL`), thường là không có.
