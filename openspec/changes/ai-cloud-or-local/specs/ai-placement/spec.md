# ai-placement

## Purpose

Người dùng chọn nơi chạy AI cho mọi app con của V-Eco: đám mây (mặc định) hoặc trên máy tính của họ. Mọi app con, trên mọi thiết bị, dùng cùng một mô hình theo lựa chọn đó.

## ADDED Requirements

### Requirement: Lựa chọn nơi chạy AI theo tài khoản

Mỗi tài khoản SHALL có một lựa chọn nơi chạy AI, `cloud` hoặc `local`, mặc định `cloud`. Lựa chọn SHALL được lưu ở máy chủ, đổi được trên trang web `/account/ai`, trong Cài đặt của VietLauncher và ở tab Tài khoản của app di động, và SHALL bị xóa khi xóa tài khoản. App con SHALL đọc được lựa chọn (scope `ai`) nhưng không đổi được.

#### Scenario: Tài khoản mới
- **WHEN** người dùng vừa đăng ký và đăng nhập
- **THEN** lựa chọn là `cloud` và app con dùng AI đám mây của V-Eco

#### Scenario: Đổi trên web
- **WHEN** người dùng chọn "Trên máy này" ở `/account/ai`
- **THEN** `GET /v1/ai/preference` trả `local` cho mọi app của người đó, VietLauncher và app di động hiện cùng lựa chọn

#### Scenario: App con muốn đổi lựa chọn
- **WHEN** app con gửi `PUT /v1/ai/preference` bằng token của nó
- **THEN** máy chủ trả 403 và lựa chọn không đổi

### Requirement: Không tự chuyển nơi chạy

Khi tài khoản chọn `local`, máy chủ SHALL NOT trả lời yêu cầu AI của người dùng đó (`409 ai_local_only`) và SHALL NOT gửi yêu cầu tới máy suy luận. Khi AI tại chỗ chưa sẵn sàng hoặc bận, V-SDK SHALL báo `ai_busy` thay vì gửi câu hỏi lên máy chủ. Khi tài khoản chọn `cloud`, VietLauncher SHALL NOT cấp AI tại chỗ cho app.

#### Scenario: Chọn trên máy, app gọi API máy chủ
- **WHEN** tài khoản chọn `local` và một app gọi `POST /v1/ai/chat/completions`
- **THEN** máy chủ trả `409 ai_local_only` và máy suy luận không nhận yêu cầu nào

#### Scenario: Chọn trên máy nhưng chưa cài gói AI
- **WHEN** tài khoản chọn `local`, máy chưa cài "VietLauncher AI" và app desktop gọi `ai()`
- **THEN** `ai()` báo `ai_busy` và không có yêu cầu nào tới máy chủ

#### Scenario: Chọn đám mây trên máy có AI tại chỗ
- **WHEN** tài khoản chọn `cloud` và VietLauncher mở một app desktop
- **THEN** app nhận `FECO_AI_MODE=cloud`, không nhận `FECO_AI_URL` hay `FECO_AI_KEY`, và `ai()` dùng máy chủ V-Eco

### Requirement: Cùng một mô hình cho mọi app

AI đám mây và AI tại chỗ SHALL dùng cùng runtime và cùng tệp mô hình (cùng tên mô hình). `GET /v1/ai/preference` SHALL trả tên mô hình mà app sẽ nhận.

#### Scenario: Hai app trên hai thiết bị
- **WHEN** một app trên điện thoại và một app desktop của cùng người dùng hỏi AI với lựa chọn `cloud`
- **THEN** cả hai nhận câu trả lời từ cùng mô hình, tên mô hình trong câu trả lời giống nhau
