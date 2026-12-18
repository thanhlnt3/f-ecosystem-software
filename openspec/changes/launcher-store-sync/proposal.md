# Proposal

## Why

Chủ dự án báo (09/12/2026) Store trong VietLauncher khác Store trên web:

1. **App đã xóa vẫn còn trong launcher.** Chủ sở hữu xóa VietBuilder trên cổng nhà phát triển; web không còn hiện, nhưng launcher vẫn hiện. Launcher chỉ dựng danh mục từ metadata TUF đã ký, mà xóa app trên cổng chỉ đổi `catalog_apps.status` thành `removed`, không xếp lệnh gỡ khỏi TUF. Gỡ khỏi TUF trước đây chỉ làm được bằng lệnh `veco-catalog tuf-enqueue remove`.
2. **Launcher không có phần mềm sắp ra mắt.** Store trên web hiện 8 phần mềm sắp ra mắt (VietWord, VietCell, ...) sau các app đã phát hành; launcher không hiện.

## What Changes

- Xóa app trên cổng nhà phát triển xếp thêm lệnh `REMOVE_APP` vào hàng đợi TUF, nên app biến khỏi metadata đã ký và khỏi Store của launcher ở lần đồng bộ kế tiếp.
- API mới `GET /v1/upcoming` (công khai, không cần đăng nhập) trả danh sách phần mềm sắp ra mắt theo thứ tự ưu tiên: mã, tên, nhà phát triển, câu giới thiệu, màu logo, liên kết tới trang giới thiệu, logo PNG 128 px (base64).
- Logo PNG 128 px của 8 phần mềm sắp ra mắt, dựng từ SVG có sẵn trong `assets/logos/upcoming`.
- VietLauncher đọc `/v1/upcoming` khi đồng bộ, lưu vào trạng thái cục bộ (xem được khi ngoại tuyến), và hiện chúng trong Store sau các app đã phát hành, kèm nhãn "Sắp ra mắt". Bấm vào mở trang giới thiệu trên web. Không có trang chi tiết, không mua hay cài được. Khi lọc theo nhóm, phần mềm sắp ra mắt không hiện, giống web.

## Capabilities

### Modified Capabilities
- `app-catalog`: phần mềm sắp ra mắt có API riêng cho launcher; xóa app trên cổng gỡ app khỏi TUF.
- `launcher`: Store trong launcher hiện phần mềm sắp ra mắt.

## Impact

- `services/feco-server`: `upcoming.rs` (API, logo PNG), `developer.rs` (xếp `REMOVE_APP`), `lib.rs` (route).
- `clients/feco-launcher`: `auth.rs`, `state.rs`, `install.rs`, `library.rs`, `main.rs`, `i18n.rs`, `i18n_ja.rs`.
- `assets/logos/upcoming/*-128.png` (mới).
- App đã xóa trước thay đổi này (VietBuilder trên dev) vẫn còn trong TUF; cần gỡ một lần bằng `veco-catalog tuf-enqueue remove`.
- Launcher cũ bỏ qua API mới; cần dựng launcher mới để thấy phần mềm sắp ra mắt.
