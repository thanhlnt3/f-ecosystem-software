# Proposal

## Why

Chủ dự án yêu cầu (15/12/2026) đổi tên V-Launcher thành VietLauncher và V-Builder thành VietBuilder trên bản desktop, web và app di động, rồi dựng lại và mở lại các ứng dụng. Chủ dự án chọn phạm vi "tên hiển thị + tên file chạy", như lần đổi tên `rename-to-v-eco`.

## What Changes

- **Tên hiển thị**: VietLauncher (cả "VietLauncher di động") và VietBuilder thay cho V-Launcher, V-Builder trên web (template, bản dịch vi/en/fr/ja), giao diện VietLauncher và VietBuilder (mọi bản dịch), app di động, email, tiêu đề cửa sổ, gói cài (MSI, DMG), README VI/EN, tài liệu, spec OpenSpec và QUESTIONS.md.
- **Tên file chạy**: `v-launcher` → `vietlauncher`, `v-builder` → `vietbuilder`, `v-builder-cli` → `vietbuilder-cli`, `v-builder-web` → `vietbuilder-web`; script chạy, đóng gói, CI, tài liệu và test dùng tên mới.
- **Dấu bản nháp** `app/f-app.toml` của VietBuilder: `# VIETBUILDER-DRAFT`; bản nháp có dấu cũ (`# V-BUILDER-DRAFT`, `# F-BUILDER-DRAFT`) vẫn bị chặn nộp.
- **Không đổi**:
  - tên khác của hệ sinh thái (V-Eco, V-Store, V-Coin, V-SDK, `v-dev`, `veco-*`);
  - biến môi trường `FECO_*`, `F_BUILDER_*`; tên crate, gói Cargo và thư mục mã nguồn (`feco-launcher`, `f-builder`);
  - mã app trong kho TUF (`feco-launcher`), client ID, bundle id, `applicationId`, scheme `vn.feco.launcher`;
  - kho khóa "F-Eco Launcher", thư mục dữ liệu `F-Eco\Launcher`, thư mục dự án `Documents\F-Builder`, tên máy chủ MCP `f-builder`;
  - CHANGELOG của các bản đã phát hành, thay đổi `rename-to-v-eco` (lịch sử), migration SQL, tệp LICENSE của VietBuilder.
- VietBuilder vẫn nhận mục cấu hình MCP cũ trỏ tới `v-builder-cli` hoặc `f-builder-cli` là của mình, nên `setup` cập nhật được sang `vietbuilder-cli`.

## Capabilities

### Modified Capabilities
- `branding`: tên VietLauncher, VietBuilder và tệp chương trình của chúng.

## Impact

- Gói Cargo có `[[bin]]` mới (`vietlauncher`, `vietbuilder`, `vietbuilder-cli`, `vietbuilder-web`).
- Người đang dùng bản cũ: VietLauncher tự cập nhật chép bản mới vào đúng tệp đang chạy, nên máy đã cài giữ tên tệp `v-launcher.exe`; đăng nhập, app đã cài và dự án VietBuilder giữ nguyên. Gói cài VietBuilder mới cài vào `Program Files\VietBuilder`.
- Client OAuth của launcher (desktop và di động) đã đăng ký trong Hydra giữ tên cũ cho đến khi được sửa; máy dev đã đổi bằng API quản trị Hydra, môi trường khác cần làm tương tự (QUESTIONS.md 174).
