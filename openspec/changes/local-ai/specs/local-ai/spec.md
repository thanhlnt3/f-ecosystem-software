# Spec Delta

## Purpose

Capability `local-ai`: mô hình AI mở trọng số chạy tại chỗ (trên máy người dùng hoặc máy chủ V-Eco) cho app con, không gửi dữ liệu ra dịch vụ AI đám mây.

## ADDED Requirements

### Requirement: Chọn AI tại chỗ trước
App con dùng V-SDK MUST được trỏ tới AI trên máy người dùng khi VietLauncher có AI tại chỗ đang dùng được, và tới API AI của máy chủ V-Eco trong các trường hợp còn lại. Hệ thống MUST NOT chuyển yêu cầu AI tới dịch vụ AI đám mây.

#### Scenario: App desktop trên máy có GPU
- **GIVEN** người dùng đã đăng nhập VietLauncher trên máy có GPU 24 GB và đã đồng ý scope `ai` cho một app desktop
- **WHEN** người dùng mở app đó và app gọi `ai()` của V-SDK
- **THEN** app nhận địa chỉ `127.0.0.1` của AI tại chỗ và câu trả lời đến từ Muse Glimmer chạy trên máy

#### Scenario: Máy không đủ mạnh
- **GIVEN** máy không có GPU đủ cho mô hình nhỏ nhất
- **WHEN** app desktop gọi `ai()`
- **THEN** app được trỏ tới API AI của máy chủ V-Eco bằng token của người dùng

#### Scenario: App web hoặc di động
- **GIVEN** người dùng đã đăng nhập trên web hoặc app di động và đã đồng ý scope `ai`
- **WHEN** app gọi `POST /v1/ai/chat/completions`
- **THEN** máy chủ trả câu trả lời từ máy suy luận tự host

### Requirement: API AI của máy chủ
Máy chủ MUST có `POST /v1/ai/chat/completions` (dạng OpenAI, có stream) và `GET /v1/ai/models`, chỉ nhận token OAuth có scope `ai`, giới hạn theo người dùng, và trả `503 ai_busy` khi máy suy luận bận hoặc không có. Máy chủ MUST NOT lưu nội dung câu hỏi và câu trả lời.

#### Scenario: Thiếu scope
- **GIVEN** token của app không có scope `ai`
- **WHEN** app gọi `POST /v1/ai/chat/completions`
- **THEN** máy chủ trả `403 insufficient_scope`

#### Scenario: Máy suy luận bận
- **GIVEN** máy suy luận không trả lời hoặc đã đủ số yêu cầu đồng thời
- **WHEN** app gọi API AI
- **THEN** máy chủ trả `503 ai_busy` có `Retry-After`, không chuyển yêu cầu đi nơi khác

### Requirement: AI tại chỗ trong VietLauncher
VietLauncher MUST tải runtime và mô hình qua kho TUF (chữ ký, hash, độ dài), chỉ nghe ở `127.0.0.1`, cấp khóa riêng cho mỗi lần mở app, và cho người dùng tắt AI tại chỗ.

#### Scenario: Gói mô hình bị sửa
- **GIVEN** tệp mô hình tải về không khớp hash trong metadata TUF
- **WHEN** VietLauncher cài AI tại chỗ
- **THEN** VietLauncher từ chối, xóa tệp tải dở và app dùng API máy chủ

#### Scenario: App dùng khóa của app khác
- **GIVEN** hai app desktop đang mở, mỗi app có `FECO_AI_KEY` riêng
- **WHEN** một app gọi AI tại chỗ bằng khóa sai
- **THEN** VietLauncher trả `401` và không chuyển yêu cầu tới mô hình
