# Spec Delta

## Purpose

Tạm ẩn Local AI và các app trong danh sách ẩn (mặc định BinhAI Office) trên web, VietLauncher và VietLauncher di động bằng công tắc của máy chủ.

## ADDED Requirements

### Requirement: Tạm ẩn app khỏi Cửa hàng
Máy chủ MUST đọc `FECO_HIDDEN_APPS` (mặc định `binhai-office`). App khớp một mẫu trong danh sách MUST NOT xuất hiện ở V-Store, kết quả tìm, "Ứng dụng nổi bật" và "Sắp ra mắt" trên trang chủ, "Ứng dụng của tôi", `GET /v1/catalog`, `GET /v1/library`, `GET /v1/catalog/private`, Cửa hàng và Thư viện của VietLauncher, và app di động. Trang và API chi tiết của app đó MUST trả 404. Bản ghi cài đặt, app đã mua và gói đã ký MUST được giữ nguyên.

#### Scenario: BinhAI Office bị ẩn
- **GIVEN** máy chủ chạy với `FECO_HIDDEN_APPS` không đặt
- **WHEN** người dùng mở V-Store trên web hoặc Cửa hàng trong VietLauncher
- **THEN** danh sách không có BinhAI Office, `GET /store/binhai-office` trả 404 và `GET /v1/catalog` có `"hidden_apps"` chứa `binhai-office`

#### Scenario: Ứng dụng nổi bật trên trang chủ
- **GIVEN** máy chủ chạy với `FECO_HIDDEN_APPS` và `FECO_LOCAL_AI` không đặt
- **WHEN** khách mở trang chủ web
- **THEN** "Ứng dụng nổi bật" không có BinhAI Office, Mentor, Local AI hay mô hình Local AI (Ministral 3 8B, Qwen 3.5 4B), và vẫn đủ 8 app khác nếu danh mục có đủ

#### Scenario: App đã cài bị ẩn
- **GIVEN** BinhAI Office đã cài trên máy và bị ẩn
- **WHEN** người dùng mở Thư viện của VietLauncher hoặc "Ứng dụng của tôi" trên web
- **THEN** BinhAI Office không có trong danh sách

#### Scenario: Bỏ ẩn app
- **GIVEN** máy chủ chạy với `FECO_HIDDEN_APPS=none`
- **WHEN** người dùng mở V-Store
- **THEN** BinhAI Office hiện như trước

### Requirement: Tạm ẩn Local AI trên máy chủ
Máy chủ MUST đọc `FECO_LOCAL_AI`, mặc định `false`. Khi `false`, gói `veco-local-ai` và `veco-local-ai-*` MUST bị ẩn như app trong danh sách ẩn, web MUST NOT có liên kết "AI cho app", `/account/ai` MUST trả 404, và nơi chạy AI của mọi tài khoản MUST được coi là đám mây. Lựa chọn đã lưu MUST được giữ nguyên.

#### Scenario: Trang Tài khoản khi ẩn
- **GIVEN** máy chủ chạy với `FECO_LOCAL_AI=false`
- **WHEN** người dùng đã đăng nhập mở Trang chủ
- **THEN** trang không có liên kết "AI cho app" và `GET /account/ai` trả 404

#### Scenario: Tài khoản đã chọn AI trên máy
- **GIVEN** tài khoản đã chọn "Trên máy này" trước khi Local AI bị ẩn
- **WHEN** app con hỏi `GET /v1/ai/preference` hoặc gọi `POST /v1/ai/chat/completions`
- **THEN** máy chủ trả `"mode": "cloud"` và trả lời bằng AI đám mây, không trả `409 ai_local_only`

#### Scenario: Chọn AI trên máy khi ẩn
- **GIVEN** Local AI bị ẩn
- **WHEN** VietLauncher gửi `PUT /v1/ai/preference` với `"mode": "local"`
- **THEN** máy chủ trả `404 local_ai_hidden` và không đổi lựa chọn đã lưu

#### Scenario: Bật lại Local AI
- **GIVEN** máy chủ chạy với `FECO_LOCAL_AI=true` và tài khoản đã chọn "Trên máy này"
- **WHEN** người dùng mở `/account/ai`
- **THEN** trang hiện lựa chọn "Trên máy này" như trước khi ẩn

### Requirement: Tạm ẩn Local AI trên client
`GET /v1/catalog` MUST có trường `local_ai`. Khi `local_ai` là `false`, VietLauncher MUST NOT hiện mục "AI cho app" hay chạy runtime AI tại chỗ, và app di động MUST NOT hiện lựa chọn nơi chạy AI. Thiếu trường này (máy chủ cũ) thì client MUST coi Local AI là đang hiện.

#### Scenario: VietLauncher khi ẩn
- **GIVEN** `/v1/catalog` trả `"local_ai": false`
- **WHEN** người dùng mở Cài đặt của VietLauncher
- **THEN** không có mục "AI cho app", runtime AI tại chỗ không chạy, và Cửa hàng không có Local AI hay mô hình của nó

#### Scenario: Di động khi ẩn
- **GIVEN** `/v1/catalog` trả `"local_ai": false`
- **WHEN** người dùng mở phần Tài khoản của app di động
- **THEN** không có lựa chọn nơi chạy AI
