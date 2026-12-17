# Tasks

## 1. Máy chủ

- [x] 1.1 Xóa app trên cổng nhà phát triển xếp `REMOVE_APP` vào hàng đợi TUF; scenario "App bị xóa trên web"
  - Xác minh: e2e `developer_portal_end_to_end` (e2e_auth): sau khi Chủ sở hữu xóa app, chạy `tuf_queue::process` rồi đồng bộ TUF thì targets không còn gói nào của app.
- [x] 1.2 `GET /v1/upcoming` và logo PNG 128 px; scenario "Launcher đọc danh sách sắp ra mắt"
  - Xác minh: test đơn vị `upcoming::tests::api_entry_for_the_launcher` (liên kết tuyệt đối, logo PNG 128 × 128); test DB `upcoming_apps_are_listed_in_order_and_kept_out_of_the_store` gọi `/v1/upcoming` qua router, đọc bằng `feco_launcher::auth::parse_upcoming`, đúng thứ tự, câu giới thiệu, màu và liên kết `/upcoming/{mã}`. Phần mềm sắp ra mắt vẫn không có trong `catalog::search` và trang chi tiết.

## 2. VietLauncher

- [x] 2.1 Đọc `/v1/upcoming` khi đồng bộ, lưu vào trạng thái cục bộ; scenario "Liên kết lạ bị bỏ"
  - Xác minh: test `auth::notification_tests::upcoming_list_from_the_server`: bỏ mục thiếu mã hoặc tên, bỏ liên kết `javascript:` và liên kết tới máy chủ khác, màu sai dạng dùng màu mặc định. `LocalState.upcoming` có `serde(default)` nên trạng thái cũ vẫn đọc được.
- [x] 2.2 Store hiện phần mềm sắp ra mắt sau app đã phát hành, nhãn "Sắp ra mắt", bấm mở trang giới thiệu, ẩn khi lọc nhóm; scenario "Phần mềm sắp ra mắt trong launcher"
  - Xác minh: test `library::tests::search_keeps_order` (tìm kiếm giữ thứ tự máy chủ); `cargo clippy -p feco-launcher --all-targets` không có cảnh báo mới; chuỗi mới có bản en, fr, ja.

## 3. Tài liệu và triển khai

- [x] 3.1 CHANGELOG, `assets/logos/README.md`
  - Xác minh: mục "Chưa phát hành" của CHANGELOG; dòng logo sắp ra mắt trong README nhắc bản 128 px.
- [x] 3.2 Gỡ VietBuilder (đã xóa trước thay đổi này) khỏi TUF của dev bằng `veco-catalog tuf-enqueue remove`
  - Xác minh: chủ dự án tự gỡ trên dev (09/12/2026).
- [ ] 3.3 Triển khai máy chủ lên dev, dựng launcher mới, kiểm tra Store trong launcher khớp web
