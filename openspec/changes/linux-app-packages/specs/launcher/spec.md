## ADDED Requirements

### Requirement: Quyền chạy của app trên Linux
Trên Linux và macOS, VietLauncher SHALL bảo đảm tệp chạy chính của app có quyền chạy sau khi giải nén gói, kể cả khi zip không mang quyền Unix (ví dụ zip tạo trên Windows). Launcher MUST không cấp quyền ghi cho nhóm hay người khác.

#### Scenario: Zip không mang quyền Unix
- **GIVEN** gói `linux-x64` được nén trên Windows, tệp chạy không có quyền chạy trong zip
- **WHEN** launcher trên Linux cài app
- **THEN** tệp chạy chính có quyền `0755` và mở được app
