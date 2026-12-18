# Trang chi tiết app giống trang phần mềm sắp ra mắt; sửa thông tin app từng phần

## Why

Chủ dự án thử chuyển VietWord sang đã lên kệ (18/12/2026) và thấy trang `/store/vietword` khác hẳn trang sắp ra
mắt: mất logo đã thiết kế (chỉ còn chữ "V"), ảnh thành một hàng to không phóng to được, mô tả in nguyên ký hiệu
`##`, `-`. Chủ dự án yêu cầu: thông tin nối sang khi ra mắt, người quản trị điền thêm thì dùng giá trị mới, và
trang chi tiết đồng bộ với trang sắp ra mắt.

## What Changes

- **Logo**: khi ra mắt mà `app.json` không có `icon_file`, máy chủ dùng logo PNG đã thiết kế của phần mềm
  (`assets/logos/upcoming/<id>-128.png`). Trang và thẻ Store ưu tiên logo SVG đã thiết kế, rồi logo PNG, cuối
  cùng mới là chữ cái đầu.
- **Sửa thông tin từng phần**: `veco-catalog add-app` với app đã có chỉ đổi các trường có trong tệp và không
  rỗng; trường không có hoặc chuỗi rỗng giữ giá trị đang có. Khi ra mắt, `category` rỗng cũng giữ giá trị đang có.
- **Trang chi tiết `/store/<id>`**: phần đầu trang cùng khung với trang sắp ra mắt (logo lớn theo màu đã thiết
  kế, câu giới thiệu, đoạn giới thiệu; nút cài chỉ ở khung cài đặt); bảng thông tin ở khung cài đặt kẻ từng dòng,
  giá trị dài xuống dòng dưới nhãn; khu ảnh dùng chung với trang sắp ra mắt (3 ảnh mỗi trang, phóng to, chú
  thích); mô tả viết theo quy ước `## Nhóm` / `- Tính năng: mô tả` hiện thành đoạn giới thiệu và danh sách tính
  năng; mô tả không theo quy ước hiện như trước. Giữ nguyên khung mua và cài, quyền dữ liệu, lịch sử phiên bản,
  đánh giá.

## Capabilities

### Modified Capabilities
- `app-catalog`: thêm yêu cầu về logo khi ra mắt, sửa thông tin từng phần và nội dung trang chi tiết app.

## Impact

- `services/feco-server` (`catalog.rs`, `upcoming.rs`, `store_web.rs`, `bin/veco-catalog.rs`, template
  `store_app.html`, `upcoming.html`, mẫu mới `shots_gallery.html`), `docs/ops/deployment.md`.
- `add-app` không còn xóa trường bằng cách bỏ trống; muốn đổi một trường thì ghi giá trị mới.
- Không đổi API, CSDL hay VietLauncher.
