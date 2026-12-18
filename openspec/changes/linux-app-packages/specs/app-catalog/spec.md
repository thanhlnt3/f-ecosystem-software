## ADDED Requirements

### Requirement: Nền tảng Linux trong cửa hàng
Cửa hàng web SHALL hiển thị nền tảng Linux của app ("Linux (x64)", "Linux (arm64)") và bộ lọc hệ điều hành SHALL có lựa chọn "Linux".

#### Scenario: Lọc app Linux
- **GIVEN** SoundLab có gói `linux-x64`, NoteApp chỉ có gói Windows
- **WHEN** người dùng chọn hệ điều hành "Linux" trong cửa hàng
- **THEN** danh sách có SoundLab, không có NoteApp, và SoundLab ghi "Linux (x64)"
