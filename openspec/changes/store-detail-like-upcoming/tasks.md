# Tasks

## 1. Logo
- [x] 1.1 `launch_in`: không có logo thì dùng logo PNG đã thiết kế; test scenario "Ra mắt không kèm logo"
  - Xác minh (18/12/2026): `upcoming_db::launch_without_icon_uses_the_designed_logo`.
- [x] 1.2 Thẻ và trang Store ưu tiên logo SVG đã thiết kế
  - Xác minh (18/12/2026): `store_web::tests::detail_page_matches_the_upcoming_page`; xem `/store/vietword` trên máy dev.

## 2. Sửa thông tin từng phần
- [x] 2.1 `add-app` gộp với thông tin đang có; `launch_in` giữ `category`; test scenario "Chỉ đổi mô tả"
  - Xác minh (18/12/2026): `upcoming_db::add_app_updates_only_the_given_fields`, `launch_without_icon_uses_the_designed_logo`.

## 3. Trang chi tiết
- [x] 3.1 Tách khu ảnh thành `shots_gallery.html`, dùng ở trang sắp ra mắt và trang Store
  - Xác minh (18/12/2026): 14 test `upcoming` và test trang chi tiết; `tuf_queue` 12 test.
- [x] 3.2 Mô tả theo quy ước hiện thành tính năng; test scenario "VietWord sau khi ra mắt"
  - Xác minh (18/12/2026): `store_web::tests::detail_page_matches_the_upcoming_page`; `cargo test -p feco-server --lib` 282 test.

- [x] 3.3 Phần đầu trang Store cùng khung với trang sắp ra mắt; màu đã thiết kế; test scenario "Phần đầu trang chi tiết"
  - Xác minh (18/12/2026): `store_web::tests::detail_page_matches_the_upcoming_page`; chụp `/store/vietword` sáng, tối, 390 px (không tràn ngang); bản dịch fr, ja đủ khóa (`cargo test -p feco-server --lib` 283 test).

- [x] 3.4 Một nút cài duy nhất; bảng thông tin ở khung cài đặt dễ đọc (nhãn trái, giá trị phải, giá trị dài xuống dòng); nhãn "Giấy phép"
  - Xác minh (18/12/2026): test trang chi tiết (một `open-launcher-btn`, dòng chính sách "—"); chụp khung cài đặt sáng, tối.

## 4. Tài liệu
- [x] 4.1 `docs/ops/deployment.md` (vi, en), CHANGELOG; `openspec validate store-detail-like-upcoming --strict`
  - Xác minh (18/12/2026): `check-docs-i18n.py` đủ 9 cặp; OpenSpec hợp lệ.
