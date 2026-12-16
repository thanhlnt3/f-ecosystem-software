# Tasks

## 1. Manifest và kiểm tra gói

- [x] 1.1 `feco-manifest`: `OS` nhận `linux`; unit test manifest Linux hợp lệ và os lạ vẫn bị từ chối
  - Xác minh: `cargo test -p feco-manifest` (12 test): `linux_platforms_are_accepted` (linux-arm64, entry `bin/soundlab`); os lạ (`freebsd`) vẫn bị từ chối với "chỉ nhận windows, macos hoặc linux".
- [x] 1.2 `scan.rs`: kiến trúc ELF (x86-64, AArch64, x86, cả hai thứ tự byte); scenario "Kiến trúc Linux không khớp", "Tệp chạy Linux không phải ELF"
  - Xác minh: unit test `architectures_and_packers` (ELF x86-64, AArch64, big-endian; ET_REL không phải tệp chạy) và `linux_package_reports`: scenario "Kiến trúc Linux không khớp" ("… khai báo linux-arm64 nhưng bin/soundlab là x64"), "Tệp chạy Linux không phải ELF" ("bin/soundlab không phải tệp chạy của linux-x64").
- [x] 1.3 `developer.rs` `inspect_package`: gói Linux không kiểm chữ ký; scenario "Nộp gói Linux"
  - Xác minh: unit test `packages_must_be_code_signed` (gói Linux không ký được nhận, thiếu tệp chạy vẫn bị từ chối); E2E `linux_package_is_submitted`: gói ELF không ký nộp qua hộp thoại, 1.0.0 `pending_review`, `app_packages` = linux-x64, kiểm tra tự động không có vấn đề và không từ chối (scenario "Nộp gói Linux").

## 2. Cổng nhà phát triển

- [x] 2.1 Hộp thoại "Nộp app" và trang app: ô gói `linux-x64`, `linux-arm64`; repo liên kết nhận tệp release Linux; scenario "Hộp thoại có ô gói Linux"
  - Xác minh: E2E `submit_app_dialog` có `#sub-package-linux-x64`, `#sub-package-linux-arm64` (scenario "Hộp thoại có ô gói Linux"); repo liên kết khớp tệp release theo nền tảng trong manifest nên nhận gói Linux không cần đổi mã.
- [x] 2.2 `v-dev publish` nhận gói Linux
  - Xác minh: `cargo test -p f-dev linux_package_is_packed_with_exec_bit`: manifest Linux đóng gói thành `dist/linux-x64.zip`, tệp chạy quyền 0755.
- [x] 2.3 Trang tài liệu nhà phát triển, i18n (vi, en, fr, ja)
  - Xác minh: `/developer/docs` mẫu f-app.toml có nền tảng Linux; `dev.docs_repo_pattern_note` (vi, en, fr, ja) liệt kê linux-x64, linux-arm64; `cargo test -p feco-server --lib` 217 test xanh (gồm kiểm đủ khóa i18n).

## 3. Launcher và cửa hàng

- [x] 3.1 VietLauncher: đặt quyền `0755` cho tệp chạy chính sau khi giải nén; scenario "Zip không mang quyền Unix"
  - Xác minh: `cargo test -p feco-launcher --test launcher entry_gets_exec_bit_when_zip_has_none` trên Linux (WSL): zip 0644, sau khi cài tệp chạy 0755, README giữ 0644 (scenario "Zip không mang quyền Unix"); 24 test launcher xanh.
- [x] 3.2 Cửa hàng web: bộ lọc "Linux", nhãn nền tảng; scenario "Lọc app Linux"
  - Xác minh: E2E `catalog_search_detail_reviews_reports_and_removal`: `/v1/catalog?os=linux` chỉ trả app có gói linux-x64, `/store?os=linux` chọn sẵn "Linux", trang app ghi "Linux (x64)" (scenario "Lọc app Linux"); unit test `platform_label`.

## 4. Tài liệu

- [x] 4.1 Hướng dẫn tích hợp, README hai thứ tiếng, CHANGELOG
  - Xác minh: `docs/integration-guide.md` và bản tiếng Anh (manifest, cấu trúc gói, ký mã, danh sách kiểm tra), README hai thứ tiếng (bước nộp), CHANGELOG "Chưa phát hành"; `scripts/check-docs-i18n.py` chỉ còn lỗi cũ của MASTER.md.
