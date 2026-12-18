## ADDED Requirements

### Requirement: Không trùng phần mềm sắp ra mắt với app đã phát hành
Store trong VietLauncher MUST NOT hiện thẻ "Sắp ra mắt" của một phần mềm khi danh mục cài đặt (metadata TUF đã ký) đã có app cùng mã. Quy tắc này SHALL áp dụng cả khi danh sách sắp ra mắt là bản lưu từ lần đồng bộ trước (ngoại tuyến).

#### Scenario: Danh sách sắp ra mắt cũ sau khi ra mắt
- **GIVEN** VietLauncher lưu danh sách sắp ra mắt có VietWord, và danh mục TUF vừa đồng bộ có app `vietword`
- **WHEN** người dùng mở Store hoặc tìm "VietWord"
- **THEN** Store hiện một thẻ VietWord cài được, không có thẻ "Sắp ra mắt" của VietWord
