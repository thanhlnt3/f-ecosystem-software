## MODIFIED Requirements

### Requirement: Dựng app desktop Mentor
Bản vá đăng nhập V-Eco của Mentor (`mentor-gateway.patch`, `mentor-app.patch`), `tauri.feco.conf.json` và `build-desktop.sh` SHALL nằm ở repo Mentor-VEco, không trong repo V-Eco. `build-desktop.sh` SHALL tải Mentor đúng commit trong `MENTOR_COMMIT`, áp bản vá, chạy test của Mentor, rồi dựng app desktop Windows bằng Tauri với trình tự cập nhật của Mentor đã tắt; khi có bản checkout V-Eco (`FECO_ROOT`) MUST quét Mentor bằng `scripts/scan-integration.sh` trước khi dựng. Bản phát hành V-Eco MUST không đính kèm gói Mentor; gói đến người dùng qua Cửa hàng.

#### Scenario: Bản vá còn áp được
- **WHEN** người duy trì chạy `build-desktop.sh` của Mentor-VEco
- **THEN** bản vá áp sạch lên commit đã ghi, pytest và vitest của Mentor qua, và có `Mentor.exe`

#### Scenario: V-Eco không có bản vá Mentor
- **WHEN** liệt kê tệp trong `integrations/mentor/` của V-Eco
- **THEN** không có `*.patch`, `build-desktop.sh` hay `tauri.feco.conf.json`
