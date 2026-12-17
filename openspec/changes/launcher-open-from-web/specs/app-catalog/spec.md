## ADDED Requirements

### Requirement: Cài app từ web qua VietLauncher
Trang `/store/{id}` của app cài được SHALL có nút "Mở trong VietLauncher" trỏ tới `vn.feco.launcher://store/{id}` và liên kết tải VietLauncher (`/download?app={id}`). Web MUST không phục vụ gói cài của app cho trình duyệt; cài đặt chỉ qua VietLauncher.

Sau khi người dùng bấm "Mở trong VietLauncher", nếu sau 2 giây trang vẫn được xem (VietLauncher không mở), trang SHALL hiện khung gợi ý tải VietLauncher. Không có JavaScript thì liên kết tải VietLauncher vẫn hiện sẵn.

#### Scenario: Nút mở VietLauncher
- **WHEN** người dùng mở `/store/soundlab`
- **THEN** trang có liên kết `vn.feco.launcher://store/soundlab` ghi "Mở trong VietLauncher" và liên kết `/download?app=soundlab`, không có nút tải gói app

#### Scenario: Không tải gói app trên web
- **WHEN** trình duyệt gọi `GET /store/soundlab/download?platform=windows-x64`
- **THEN** máy chủ trả `404`

#### Scenario: Chưa cài VietLauncher
- **GIVEN** máy chưa có VietLauncher
- **WHEN** người dùng bấm "Mở trong VietLauncher" và trang vẫn được xem sau 2 giây
- **THEN** trang hiện "Chưa có VietLauncher?" kèm nút tải VietLauncher

### Requirement: Trang tải VietLauncher
Trang `/download` SHALL cho tải VietLauncher cho Windows, macOS và Linux, chọn sẵn hệ điều hành của người xem theo `Sec-CH-UA-Platform` hoặc `User-Agent`. Hệ điều hành không có bản nào thì trang SHALL hiện "Chưa có bản cho hệ điều hành này" và vẫn liệt kê các bản đang có.

#### Scenario: Chọn sẵn Windows
- **GIVEN** kho TUF có bản VietLauncher cho cả ba nền tảng
- **WHEN** người dùng Windows mở `/download`
- **THEN** nút chính là tải VietLauncher cho Windows (x64), hai nền tảng còn lại là liên kết phụ

#### Scenario: Chưa cấu hình
- **GIVEN** kho TUF chưa có bản VietLauncher `linux-x64`
- **WHEN** người dùng Linux mở `/download`
- **THEN** trang báo "Chưa có bản cho hệ điều hành này" và vẫn có liên kết cho Windows, macOS nếu có bản

### Requirement: Tệp VietLauncher lấy từ kho TUF
Tệp tải của mỗi nền tảng SHALL là bản `custom.app = feco-launcher` mới nhất (semver) trong kho TUF của máy chủ, không riêng tư, chưa thu hồi, tải qua `/tuf/targets/{sha256}.{tên target}`. Máy chủ MUST đọc kho qua `tough` (xác minh chữ ký), không tự phân tích metadata, và MUST không có cấu hình địa chỉ tải riêng (QUESTIONS 213).

#### Scenario: Bản mới nhất trong kho phân phối
- **GIVEN** kho TUF có VietLauncher `0.0.9` và `0.0.10` cho `windows-x64`
- **WHEN** người dùng mở `/download/windows`
- **THEN** trang tải `/tuf/targets/{sha256}.{tên}` của bản `0.0.10`; phát hành bản mới hơn thì lần mở sau tải bản đó, không cần đổi cấu hình hay khởi động lại máy chủ

### Requirement: Danh sách bản theo loại máy
Dưới nút chính, trang SHALL liệt kê mọi bản VietLauncher khác trong kho TUF (`windows-*`, `macos-*`, `linux-*`), ghi rõ loại máy: `Windows (x64)`, `macOS (Apple Silicon)`, `macOS (Intel)`, `Linux (x64)`, nền tảng khác là `{Hệ điều hành} ({kiến trúc})`. Bấm một bản SHALL tải đúng bản đó qua `/download/{nền tảng}`. Nút chính là `windows-x64`, `macos-arm64`, `linux-x64`; không có thì lấy bản đầu tiên của hệ điều hành đó.

#### Scenario: Chọn bản cho loại máy khác
- **GIVEN** kho TUF có VietLauncher `windows-x64`, `macos-arm64` và `macos-x64`
- **WHEN** người dùng Windows mở `/download`
- **THEN** dưới nút chính có "macOS (Apple Silicon)" trỏ tới `/download/macos-arm64` và "macOS (Intel)" trỏ tới `/download/macos-x64`; mở `/download/macos-x64` thì tải đúng bản Intel

### Requirement: Ghi chú bản macOS cho chip Apple
Khi kho có bản `macos-arm64` mà không có bản macOS nào khác, trang `/download` và trang "Đang tải" của macOS SHALL ghi chú rằng bản macOS chỉ chạy trên Mac dùng chip Apple (M1 trở lên) (QUESTIONS 217).

#### Scenario: Bản macOS chỉ cho chip Apple
- **GIVEN** kho TUF chỉ có bản macOS `macos-arm64`
- **WHEN** người dùng mở `/download` hoặc `/download/macos`
- **THEN** trang ghi chú bản macOS chỉ chạy trên Mac dùng chip Apple (M1 trở lên)

### Requirement: Tệp tải về mang tên gốc
Target tải qua `/tuf/targets/{sha256}.{tên}` SHALL có `Content-Disposition: attachment; filename="{tên}"` để trình duyệt lưu bằng tên gốc, không kèm mã băm; metadata MUST không có header này.

#### Scenario: Tệp tải về mang tên gốc
- **WHEN** trình duyệt tải `/tuf/targets/{sha256}.f-launcher-0.0.5-windows-x64.zip`
- **THEN** phản hồi có `Content-Disposition: attachment; filename="f-launcher-0.0.5-windows-x64.zip"`

### Requirement: Bấm tải là tải ngay
Nút tải VietLauncher (header, trang app, `/download`) SHALL trỏ tới `/download/{os}` với `{os}` là `windows`, `macos`, `linux`, `auto` (máy chủ nhận diện hệ điều hành) hoặc một nền tảng đang có (ví dụ `macos-x64`). Khi có bản, trang SHALL bắt đầu tải bằng `<meta http-equiv="refresh">` (không cần JavaScript), có liên kết "Tải lại" và các bước cài riêng cho hệ điều hành đó.

#### Scenario: Bấm tải là tải ngay
- **GIVEN** kho TUF có bản VietLauncher `windows-x64`
- **WHEN** người dùng Windows bấm "Tải VietLauncher" trên header (`/download/auto`)
- **THEN** trình duyệt bắt đầu tải tệp Windows và trang hiện "Đang tải VietLauncher" cùng các bước cài cho Windows

### Requirement: Về trang chọn khi chưa có bản
Không nhận ra hệ điều hành, `{os}` lạ hoặc chưa có bản thì `/download/{os}` MUST chuyển hướng (303) về `/download`, giữ `?app={id}` khi mã hợp lệ (QUESTIONS 213).

#### Scenario: Bấm tải nhưng chưa có bản
- **GIVEN** người xem dùng điện thoại, hoặc chưa có bản VietLauncher `linux-x64`
- **WHEN** người dùng mở `/download/auto` (hoặc `/download/linux`)
- **THEN** máy chủ chuyển hướng về `/download`

### Requirement: Mở lại app sau khi tải VietLauncher
Khi `/download` có `?app={id}` mà `{id}` đúng dạng mã danh mục `^[a-z0-9][a-z0-9._-]{0,62}$` (không chứa `..`), đang hiện trong Store và không phải app web, trang SHALL thêm khối "Đã cài và mở VietLauncher?" với nút "Mở trong VietLauncher · {tên app}" trỏ tới `vn.feco.launcher://store/{id}` (QUESTIONS 215). Mã sai dạng, không có trong Store hoặc là app web thì trang MUST bỏ qua tham số và hiện như `/download`, không báo lỗi.

#### Scenario: Mở lại app sau khi tải VietLauncher
- **GIVEN** app `soundlab` đang hiện trong Store
- **WHEN** người dùng mở `/download?app=soundlab`
- **THEN** trang có nút trỏ tới `vn.feco.launcher://store/soundlab` kèm tên app, cùng các nút tải VietLauncher như thường

#### Scenario: Mã app sai dạng trên trang tải
- **WHEN** người dùng mở `/download?app=../x` hoặc `/download?app=khong-co`
- **THEN** trang tải hiện bình thường, không có nút mở app
