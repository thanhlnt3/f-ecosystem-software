# Tasks

## 1. Màu nhấn

- [x] 1.1 Token `--vs-*` trong `base.html` sang cam (sáng, tối theo hệ thống, tối chọn tay); scenario "Nút chính màu cam"
  - Xác minh: unit test `auth::tests::web_accent_is_orange`; thêm `--vs-btn` (#C7520B chữ trắng ở cả hai chủ đề) cho nút mặc định, chip đang chọn, số bước, nút phụ khi di chuột, vì chữ trắng trên `--vs-primary-strong` tối (#FF9A57) chỉ đạt ~2:1. axe-core 4.10 (WCAG 2 A/AA) trên `/developer`, `/upcoming` sáng và tối: 0 vi phạm. `/store` còn 1 vi phạm cũ: số thứ tự trên thẻ VietBrowser (nền từ màu logo `#46A085`, 3.16:1), có từ trước thay đổi này.

## 2. Trang chào

- [x] 2.1 `home.html` (chưa đăng nhập) theo `c-ban-sac.html`: màn đầu, vành trống, chương 01–05, khối nhà phát triển; i18n (vi, en, fr, ja)
  - Xác minh: khóa mới `home.chapter`, `home.carousel_pause`, `home.carousel_play`, `home.carousel_keys` có đủ 4 ngôn ngữ (`every_key_has_*` xanh). Ảnh chụp 1920px, 390px, sáng và tối đã xem. `HomePage.upcoming` bỏ vì app sắp ra mắt đã vào carousel qua `featured`.
- [x] 2.2 Carousel ứng dụng nổi bật: 2 giây, chạy vòng, dừng khi rê chuột vào slide hoặc có tiêu điểm, nút tạm dừng/trước/sau, phím mũi tên, hàng logo; scenario "Carousel tự chuyển và chạy vòng", "Rê chuột vào sản phẩm thì dừng"
  - Xác minh: `src/landing.js` phục vụ ở `/landing.js`; unit test `auth::tests::landing_script_settings`. Chrome thật qua DevTools Protocol trên máy chủ dev: bộ đếm 01→09→01 trong 20 giây, đúng một lần nhảy tức thì từ bản sao về slide 01 thật, không cuộn ngược; "trước" ở 01 ra 09, "sau" ở 09 ra 01. Không có JS: thanh điều khiển ẩn, dải slide cuộn tay, mỗi slide là liên kết thường.
- [x] 2.3 `Card.shot`: ảnh vị trí 0 của phần mềm sắp ra mắt làm nền slide, bóng mờ sau chữ; scenario "Ảnh sản phẩm làm nền slide"
  - Xác minh: unit test `auth::tests::landing_slides_use_the_first_screenshot_as_background`. Trên dev: ảnh minh họa VietCalendar nạp vào `catalog_upcoming_shots` (vị trí 0) hiện làm nền slide 06, chữ đọc rõ (ảnh chụp đã xem).
- [x] 2.4 Hiệu ứng khi cuộn tới chương; tắt khi giảm chuyển động hoặc không có JavaScript; scenario "Giảm chuyển động"
  - Xác minh: lớp `.lp-reveal` chỉ được JS thêm khi không giảm chuyển động; Chrome thật: chụp ở 150ms/350ms/1100ms sau khi cuộn tới chương thấy số chương đếm, mục hiện lần lượt, đường kẻ tự kẻ. Ảnh chụp với `prefers-reduced-motion: reduce` hiện đủ mọi chương.
- [x] 2.5 Kiểm tra 375px không cuộn ngang, sáng/tối, `cargo test -p feco-server --lib`
  - Xác minh: `cargo test -p feco-server --lib` 231 test xanh. axe-core 4.10 trên trang chào ở 1440px và 390px, sáng và tối: 0 vi phạm (đã sửa: slide không đang xem làm tối nền thay vì giảm độ mờ cả slide; dải slide đổi từ `ul` sang `div` cho đúng mẫu carousel; số đỏ ở chủ đề tối dùng `#F2625A` 6.67:1). Ảnh chụp toàn trang 390px không cuộn ngang.
