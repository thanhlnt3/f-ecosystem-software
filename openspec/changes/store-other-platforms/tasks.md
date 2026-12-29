# Tasks

- [x] 1. `catalog::other_platforms`, lưu trong `LocalState`, `Launcher::other_platforms` theo quy tắc ẩn và riêng tư; từ chối cài gói sai nền tảng.
- [x] 2. Cửa hàng: trang Khám phá, Ứng dụng, tìm kiếm và trang giới thiệu hiện app chưa có bản cho máy này; câu báo khi trống; dịch Anh, Pháp, Nhật.
- [x] 3. Test: `apps_for_other_platforms_are_listed_but_not_installable`, `platform_labels_and_dates` (tên hệ điều hành, loại chip), test dịch.
- [x] 4. Xem trên giao diện thật với `FECO_LAUNCHER_PLATFORM=macos-arm64`.
- [x] 5. README hai ngôn ngữ, CHANGELOG.

Đã kiểm ngày 29/12/2026: `cargo test -p feco-launcher` 138 đạt, 0 lỗi; clippy không cảnh báo. Xem giao diện trên Windows với `FECO_LAUNCHER_PLATFORM=macos-arm64` và `macos-x64`, đọc danh mục công khai của máy chủ prod: trang Khám phá, Ứng dụng và trang giới thiệu VietPDF. Chưa chạy trên máy Mac thật.
