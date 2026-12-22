# Design

## H1. Công tắc ở máy chủ, client làm theo

`FECO_LOCAL_AI` và `FECO_HIDDEN_APPS` đọc trong `feco-config` (`FeaturesConfig`). `FECO_LOCAL_AI` nhận `true`/`false`/`1`/`0`/rỗng, giá trị khác là lỗi cấu hình; mặc định `false` vì yêu cầu là ẩn ngay. `FECO_HIDDEN_APPS` không đặt thì là `binhai-office`, `none` là không ẩn app nào (biến rỗng được coi như không đặt); mỗi mục phải là mã app hợp lệ (chữ thường, số, `-`, `.`), có thể kết thúc bằng `*`.

`AppState` giữ `local_ai_enabled` và danh sách mẫu đã gộp: `FECO_HIDDEN_APPS`, cộng `veco-local-ai` và `veco-local-ai-*` khi Local AI ẩn. `AppState::app_hidden(id)` so mã app với các mẫu.

VietLauncher và app di động đọc `local_ai`, `hidden_apps` trong `GET /v1/catalog` (cùng lần hỏi với `fcoin`), nên bật lại chỉ cần đổi biến môi trường của máy chủ, không phải phát hành client mới.

## H2. Web và API của máy chủ

- Middleware `hidden::gate` (đặt cạnh `fcoin::gate`): khi ẩn, `/store/{id}` và `/store/{id}/...` của app bị ẩn trả 404, `/v1/catalog/{id}` và `/v1/catalog/{id}/...` trả `404 app_hidden`; khi Local AI ẩn, `/account/ai` trả 404 và trang HTML bỏ phần `<!--localai-->...<!--/localai-->`.
- Handler danh sách (`/store`, `/v1/catalog`, `/library`, `/v1/library`, `/v1/catalog/private`) lọc app bị ẩn sau khi đọc từ CSDL, nên bộ nhớ đệm danh mục và câu truy vấn giữ nguyên.
- `ai::effective_mode`: khi Local AI ẩn luôn là `Mode::Cloud`, bất kể lựa chọn đã lưu. Mọi chỗ đọc nơi chạy AI dùng hàm này, nên lựa chọn "trên máy này" cũ quay lại khi bật lại công tắc.

## H3. VietLauncher

- `State::hidden_apps` (lưu như `private_apps`, để mở lại khi ngoại tuyến vẫn ẩn); `Launcher::set_hidden_apps`, `Launcher::is_hidden`. `catalog_latest` và `my_apps` bỏ app bị ẩn; app đã cài vẫn nằm trên đĩa.
- `Shared::local_ai_shown`: `false` tới khi hỏi được `/v1/catalog`; thiếu trường là `true`. Khi `false`: không vẽ mục "AI cho app" trong Cài đặt, `LocalAi` tắt, app con được báo `ai_mode = "cloud"`, không đẩy lựa chọn AI lên máy chủ.

## H4. Di động

`Backend.localAi` (bản thật đọc `local_ai` của `/v1/catalog`, thiếu là `true`; bản mẫu `DemoBackend(localAi: ...)`, mặc định `false`). Khi `false`: bỏ mục chọn nơi chạy AI. Bản mẫu cũng bỏ app trong `hiddenApps` (mặc định `binhai-office`) khỏi danh sách như máy chủ.
