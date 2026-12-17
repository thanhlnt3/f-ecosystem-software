# Spec Delta

## Purpose

Capability `local-ai-models`: người dùng chọn mô hình AI trọng số mở cho Local AI (AI chạy trên máy trong VietLauncher), mô hình thêm cài riêng từ Cửa hàng.

## ADDED Requirements

### Requirement: Tên gói Local AI
Gói AI tại chỗ `veco-local-ai` MUST hiện tên "Local AI" trong Cửa hàng, VietLauncher, V-SDK và trang tài khoản. Đổi tên MUST NOT bắt máy đã cài tải lại gói.

#### Scenario: Đổi tên gói đã phát hành
- **GIVEN** máy đã cài `veco-local-ai` 0.1.0 với tên cũ
- **WHEN** nhà phát hành đổi tên bằng `veco-tuf set-listing`
- **THEN** launcher thấy tên "Local AI" sau lần đồng bộ kế tiếp, còn hash và độ dài của gói không đổi nên không có bản cập nhật

### Requirement: Gói mô hình thêm
Mô hình trọng số mở ngoài mô hình mặc định MUST là gói riêng `veco-local-ai-<mã>` trong kho TUF, chỉ có tệp mô hình, giấy phép và `local-ai.json` không có runtime. VietLauncher MUST chạy gói mô hình bằng runtime của gói Local AI và MUST NOT mở gói mô hình như app.

#### Scenario: Gói mô hình khi chưa cài Local AI
- **GIVEN** máy đã cài gói mô hình `veco-local-ai-qwen3.5-4b` nhưng chưa cài `veco-local-ai`
- **WHEN** app desktop mở từ VietLauncher
- **THEN** AI tại chỗ ở trạng thái chưa cài và app không nhận `FECO_AI_URL`, `FECO_AI_KEY`

### Requirement: Chọn mô hình
Cài đặt của VietLauncher MUST cho chọn "Tự động theo phần cứng" hoặc một mô hình đã cài; mô hình máy không đủ RAM hoặc GPU MUST NOT chọn được. Mô hình đã chọn MUST được dùng khi đã cài và máy chạy được; không thì VietLauncher chọn mô hình lớn nhất máy chạy được. Đổi mô hình MUST có hiệu lực từ câu hỏi tiếp theo.

#### Scenario: Chọn mô hình đã cài
- **GIVEN** máy 16 GB RAM đã cài Local AI (Qwen3.5 9B), Qwen3.5 4B và Ministral 3 8B
- **WHEN** người dùng chọn Ministral 3 8B trong Cài đặt
- **THEN** runtime của gói Local AI chạy tệp mô hình trong gói Ministral, còn khi để "Tự động" thì chạy Qwen3.5 9B

#### Scenario: Mô hình đã chọn không chạy được trên máy
- **GIVEN** người dùng đã chọn Ministral 3 8B (cần 12 GB RAM)
- **WHEN** VietLauncher chạy trên máy 8 GB RAM có Qwen3.5 4B
- **THEN** Ministral bị khóa trong danh sách và AI tại chỗ dùng Qwen3.5 4B
