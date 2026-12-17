# Design

## M1. Chỉ đổi giá trị mặc định

Không thêm công tắc mới: `DEFAULT_HIDDEN_APPS` trong `feco-config` thêm `mentor`. Máy chủ đã đặt
`FECO_HIDDEN_APPS` thì giữ giá trị của mình (máy chủ muốn ẩn Mentor phải thêm `mentor` vào danh sách).
Middleware `hidden::gate`, việc lọc danh sách và trường `hidden_apps` của `/v1/catalog` đã có từ thay đổi
`hide-local-ai-and-binhai`, nên VietLauncher và app di động ẩn Mentor ngay khi đồng bộ danh mục.

## M2. Không thu hồi gói

Mentor không bị thu hồi trong kho TUF: người đã cài vẫn còn gói trên máy (chỉ không thấy trong Thư viện), và
bỏ ẩn thì app hiện lại ngay. Thu hồi hay gỡ là quyết định riêng (QUESTIONS.md 220).
