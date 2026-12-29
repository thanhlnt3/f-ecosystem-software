# Proposal

## Why

Chủ dự án báo (29/12/2026) VietLauncher trên macOS "chưa hiện ứng dụng con nào". Danh mục đã ký trên máy chủ gần như chỉ có gói Windows: tới sáng 29/12/2026 chưa app con nào có gói macOS. VietLauncher bỏ qua gói không đúng nền tảng của máy, nên Cửa hàng trống và chỉ ghi "Không có app nào khớp", trông như lỗi.

## What Changes

- Khi đồng bộ, VietLauncher lập thêm danh sách app đang phát hành nhưng không có gói cho máy này lẫn bản web. Danh sách tách khỏi danh mục cài đặt.
- Cửa hàng hiện các app đó sau app cài được, với nhãn "Chưa có bản macOS" (tên hệ điều hành của máy) thay cho nút Cài, và các nền tảng app đang có.
- Khi chưa app nào có bản cho máy này, trang Khám phá và Ứng dụng ghi rõ điều đó.
- Từ chối cài gói không đúng nền tảng, trước khi tải.

## Capabilities

### Modified Capabilities
- `launcher`: Cửa hàng hiện app chỉ có trên hệ điều hành khác.

## Impact

- `clients/feco-launcher`: `catalog.rs`, `state.rs`, `install.rs`, `library.rs`, `main.rs`, `i18n.rs`, `i18n_ja.rs`.
- Không đổi máy chủ hay định dạng metadata. Launcher cũ không bị ảnh hưởng.
- Không tạo ra gói macOS nào: muốn cài được, nhóm phát triển app con phải phát hành gói macOS.
