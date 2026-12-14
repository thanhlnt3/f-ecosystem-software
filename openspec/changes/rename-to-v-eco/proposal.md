# Proposal

## Why

Chủ dự án yêu cầu (11/12/2026): đổi tên hệ sinh thái từ F-Eco sang V-Eco, các ứng dụng con đổi tiền tố "F-" thành "V-", rồi cập nhật mã nguồn, biên dịch lại và mở các ứng dụng desktop.

Chủ dự án chọn phạm vi "Hiển thị + tên file chạy": đổi mọi tên người dùng nhìn thấy và tên tệp chương trình; giữ biến môi trường `FECO_*` và tên crate/gói.

## What Changes

- **Tên hiển thị**: V-EcoSystem-Software, V-Eco, V-Launcher, V-Builder, V-Store, V-Coin, V-SDK thay cho các tên F- trên web (template, bản dịch vi/en/fr/ja), V-Launcher, V-Builder (giao diện và mọi bản dịch), app di động (tên trên Android, iOS, web), email, tiêu đề cửa sổ, Kratos (`display_name`, `from_name`), client OAuth mẫu, README VI/EN, tài liệu, spec OpenSpec và CHANGELOG.
- **Tên file chạy**:
  - `feco-server` → `veco-server`, `feco-catalog` → `veco-catalog`, `feco-tuf` → `veco-tuf`, `feco-codescan` → `veco-codescan`, `feco-license-check` → `veco-license-check`, `feco-sbom` → `veco-sbom`, `feco-demo-app` → `veco-demo-app`;
  - `feco-launcher` → `v-launcher`, `f-dev` → `v-dev`;
  - `f-builder` → `v-builder`, `f-builder-cli` → `v-builder-cli`, `f-builder-web` → `v-builder-web`;
  - script chạy, đóng gói (`package-release.sh`, gói Windows MSI/zip, macOS DMG), CI, tài liệu và test dùng tên mới.
- **Không đổi** (để dữ liệu và cấu hình đang dùng vẫn chạy):
  - biến môi trường `FECO_*`, `F_BUILDER_*`; tên crate và gói Cargo (`cargo run -p feco-server`), tên thư mục mã nguồn;
  - mã app trong kho TUF và danh mục (`feco-launcher` cho gói tự cập nhật, `feco-demo-app`), client ID, bundle id, `applicationId`;
  - thư mục dữ liệu `%LOCALAPPDATA%\F-Eco\Launcher`, tên dịch vụ trong kho khóa "F-Eco Launcher" (phiên đăng nhập đã lưu), thư mục dự án `Documents\F-Builder` và bộ nhớ đệm của V-Builder;
  - tên máy chủ MCP `f-builder` trong cấu hình của các ứng dụng coding agent, tiêu đề `X-F-Builder-Stand-In`, tên tệp `f-builder.json`;
  - migration SQL đã chạy (sqlx kiểm tra checksum); tên kho GitHub `f-ecosystem-software`.
- V-Builder vẫn nhận mục cấu hình MCP cũ trỏ tới `f-builder-cli` là của mình, nên `setup` cập nhật được sang `v-builder-cli`.

## Impact

- Mọi gói Cargo có `[[bin]]` mới; `feco-server` có `default-run = "veco-server"`.
- Người đang dùng bản cũ: V-Launcher tự cập nhật thay tệp đang chạy bằng `v-launcher.exe` trong gói mới; đăng nhập, app đã cài và dự án V-Builder giữ nguyên.
- Các câu hỏi còn mở (tên kho, tên miền, thư mục dữ liệu) ghi ở QUESTIONS.md 153–156.
