## ADDED Requirements

### Requirement: Mã app con nằm ngoài repo V-Eco
Repo V-Eco SHALL chỉ giữ phần cần để kiểm duyệt và phân phối app con: commit ghim, mã băm gói ghim, cấu hình và kết quả quét, script dựng từ mã nguồn tại commit ghim hoặc lấy gói của tác giả, cấu hình chạy máy chủ của app khi thử, README và NOTICE trong `integrations/<app>/`. Mã nguồn, bản vá và cấu hình sửa app con MUST nằm ở repo của app hoặc repo đi kèm (ví dụ Mentor-VEco), không trong repo V-Eco. CI MUST kiểm điều này bằng `scripts/check-integrations.sh`.

#### Scenario: Thêm bản vá app con vào V-Eco
- **WHEN** một thay đổi thêm `integrations/mentor/mentor-app.patch` vào repo V-Eco
- **THEN** `scripts/check-integrations.sh` trong job CI `spec` thất bại và chỉ ra tệp đó

#### Scenario: Thư mục tích hợp hợp lệ
- **GIVEN** `integrations/` chỉ có tệp `*.md`, `*.sh`, `*.toml`, `compose*.yml` và tệp ghim như `MENTOR_COMMIT`, `DESKTOP_PACKAGE`
- **WHEN** `scripts/check-integrations.sh` chạy
- **THEN** script thành công

### Requirement: CI và bản phát hành V-Eco không dựng app con
CI của V-Eco MUST không dựng hay chạy test của app con; app con SHALL vẫn được quét ở commit ghim mỗi lần CI chạy và mỗi tuần (job `integration-scan`). Bản phát hành V-Eco MUST chỉ gồm thành phần của nền tảng (VietLauncher, máy chủ, công cụ dev, V-SDK, app di động); app con SHALL đến người dùng qua Cửa hàng. V-Eco MUST chạy và qua toàn bộ test khi không có app con nào trong kho.

#### Scenario: Bản phát hành không kèm Mentor
- **WHEN** workflow `release` chạy cho một tag `v*`
- **THEN** bản phát hành có gói V-Eco và app di động, không có `mentor-*-windows-x64.zip`

#### Scenario: V-Eco không cần app con
- **GIVEN** máy dev không có mã hay gói app con nào
- **WHEN** chạy `cargo test --workspace` với E2E
- **THEN** mọi test qua
