# Proposal

## Why

Chủ dự án yêu cầu (16/12/2026): các ứng dụng con trong Cửa hàng phải có mã độc lập với V-Eco. Rà soát phần mã app con đã đưa vào nhánh chính, tách ra và bỏ khỏi nhánh chính những phần tách được an toàn, miễn là V-Eco vẫn chạy bình thường.

Rà soát cho thấy:

- VietPDF, VietCalendar, BinhAI Office và sáu app VietSoft đã lấy mã từ repo của app tại commit ghim; repo V-Eco chỉ có README, NOTICE, SCAN, cấu hình quét và script dựng hoặc lấy gói.
- Mã server, VietLauncher, app di động và V-SDK chỉ nhắc tên app con trong dữ liệu mẫu và test, không phụ thuộc app con nào.
- VietBuilder (`clients/f-builder`) là công cụ của nền tảng (capability VietBuilder), không phải app trong Cửa hàng: giữ nguyên.
- Còn lại trong V-Eco: **bản vá Mentor** (`mentor-gateway.patch`, `mentor-app.patch`, khoảng 1.400 dòng sửa mã gateway và app của Mentor), `tauri.feco.conf.json`, `build-desktop.sh`; **CI của V-Eco dựng ba app con** (job `binhai-office`, `vietpdf`, `mentor-desktop`); **bản phát hành V-Eco đính kèm gói desktop Mentor** (job `mentor` của `release.yml`).

## What Changes

- **Repo Mentor-VEco** ở `E:\F-Eco\Mentor-VEco` (git riêng, như VietAI): nhận nguyên vẹn hai bản vá, `tauri.feco.conf.json`, `build-desktop.sh`, `MENTOR_COMMIT`, cùng README về luồng đăng nhập, vai trò giáo viên và kiểm thử. `build-desktop.sh` quét bằng V-Eco khi đặt `FECO_ROOT`.
- **`integrations/mentor/`** của V-Eco chỉ còn commit ghim (`MENTOR_COMMIT`, `DESKTOP_PACKAGE`), `fetch-desktop.sh`, cấu hình và kết quả quét, README, NOTICE.
- **CI của V-Eco** bỏ job `binhai-office`, `vietpdf`, `mentor-desktop`; job `integration-scan` (quét app con ở commit ghim) giữ nguyên. Thêm `scripts/check-integrations.sh` vào job `spec`: `integrations/` chỉ được có tài liệu, script, cấu hình và tệp ghim.
- **Bản phát hành V-Eco** bỏ job `mentor`; gói desktop Mentor đến người dùng qua Cửa hàng (kho TUF).
- Kiểm tra bản dựng BinhAI Office trùng bản của tác giả (`build.sh --verify-dist`) vẫn chạy khi đưa vào kho (`scripts/dev-apps.sh binhai`).

## Capabilities

### New Capabilities
- `subapp-independence`: repo, CI và bản phát hành V-Eco không chứa, không dựng và không đính kèm app con.

### Modified Capabilities
- `mentor`: bản vá và việc dựng app desktop Mentor chuyển sang repo Mentor-VEco.
- `app-catalog`: kiểm BinhAI Office và gói desktop ghim mã băm chạy khi đưa vào kho, không trong CI hay bản phát hành của V-Eco.

## Impact

- Bản phát hành V-Eco kế tiếp không còn `mentor-<phiên bản>-windows-x64.zip`; người dùng cài Mentor từ Cửa hàng như mọi app con.
- Người duy trì bản vá Mentor làm việc trong `E:\F-Eco\Mentor-VEco` (chưa có remote, QUESTIONS.md 194).
- Không đổi mã server, VietLauncher, app di động hay V-SDK.
