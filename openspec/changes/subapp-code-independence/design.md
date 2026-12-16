# Design

## Context

Repo V-Eco là nền tảng: máy chủ, VietLauncher (desktop, di động), V-SDK, VietBuilder, công cụ dev. App con (Mentor, BinhAI Office, VietPDF, VietCalendar, VietSlide, VietMail, VietMeet, VietNotion, VietCell, VietWord) vào Cửa hàng qua `scripts/dev-apps.sh`, ký bằng TUF. Thay đổi `remove-store-apps` và `replace-vpdf-with-vietpdf` đã bỏ `integrations/thesisai`, `integrations/vpdf`; thay đổi `ai-cloud-or-local` đã đưa AI tại chỗ sang repo VietAI.

## Decisions

### S1. Ranh giới: V-Eco giữ gì về app con

V-Eco giữ phần cần để **kiểm duyệt và phân phối**: commit ghim, SHA-256 gói ghim, cấu hình và kết quả quét (`scan-allow.toml`, `SCAN.md`), script dựng từ mã nguồn tại commit ghim hoặc lấy gói của tác giả (`build.sh`, `fetch-desktop.sh`), cấu hình chạy máy chủ của app khi thử (`compose*.yml`), README, NOTICE. Mã, bản vá và cấu hình sửa app thuộc repo của app (hoặc repo đi kèm như Mentor-VEco).

`scripts/check-integrations.sh` kiểm bằng danh sách tệp được phép (`*.md`, `*.sh`, `*.toml`, `compose*.yml`, tệp ghim không đuôi viết hoa), nên một bản vá hay tệp mã mới làm CI thất bại.

### S2. Bản vá Mentor sang repo riêng trên ổ E

Mentor gốc chưa có đăng nhập V-Eco và repo của tác giả không thuộc chủ dự án. Bản vá chuyển nguyên vẹn (so từng byte) sang `E:\F-Eco\Mentor-VEco`, như repo VietAI: chưa có remote, chủ dự án quyết định có đưa lên GitHub (fork Mentor hay repo riêng) hay đề nghị tác giả nhận bản vá (QUESTIONS.md 194). `MENTOR_COMMIT` có ở cả hai repo: V-Eco cần để quét bản web, Mentor-VEco cần để áp bản vá.

### S3. CI và bản phát hành chỉ cho V-Eco

Dựng app con trong CI của V-Eco làm V-Eco phụ thuộc Node, pnpm, uv, Tauri và mã của bên khác; lỗi của app con làm đỏ CI của V-Eco. Việc dựng thuộc repo của app; V-Eco chỉ quét (`integration-scan`, mỗi lần CI chạy và mỗi tuần) và dựng hoặc kiểm khi đưa vào kho (`dev-apps.sh`). Bản phát hành V-Eco gồm VietLauncher, máy chủ, công cụ dev, V-SDK và app di động; gói desktop Mentor (do tác giả dựng, ghim mã băm) đi qua Cửa hàng như app con khác.

### S4. VietBuilder giữ trong repo

`clients/f-builder` là công cụ tự xây app của nền tảng (README dòng đầu, capability VietBuilder, máy chủ có dự án VietBuilder), không phân phối qua Cửa hàng. Không thuộc phạm vi tách.

## Risks

- Không còn job CI kiểm bản vá Mentor còn áp được: `build-desktop.sh` của Mentor-VEco làm việc này khi người duy trì chạy.
- Bản phát hành V-Eco cũ (tới 1.25.3) vẫn có gói Mentor; người dùng đã tải giữ được.
