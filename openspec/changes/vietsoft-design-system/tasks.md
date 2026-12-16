# Tasks

## 1. Chuẩn bị và câu hỏi mở

- [ ] 1.1 Ghi vào `QUESTIONS.md` các câu hỏi trong design "Open Questions":
  - tên thành phần, email và văn bản pháp lý dùng tên nào;
  - hướng dẫn thương hiệu của cổng thanh toán;
  - logo VietSoft chính thức.

  Xác minh bằng diff `QUESTIONS.md`.
- [ ] 1.2 Đưa tài sản vào repo:
  - logo `assets/logos/vietsoft.svg` (+ PNG 128, 256);
  - phông Space Grotesk, DM Sans, JetBrains Mono (`woff2` subset Latin + Vietnamese cho web, `ttf` cho egui và Flutter) cùng `OFL.txt`;
  - sprite Lucide với các icon cần dùng, kèm `LICENSE`.

  Xác minh bằng `veco-license-check` nhận đủ 4 mục mới và `THIRD_PARTY_NOTICES` có license của chúng.
- [ ] 1.3 Kiểm từng phông có đủ glyph tiếng Việt có dấu. Xác minh bằng test đọc bảng cmap với chuỗi mẫu, scenario "Chữ tiếng Việt đủ dấu".

## 2. Token trong `feco-core`

- [ ] 2.1 Thêm token VietSoft sáng và tối vào `ui_palette.rs`: màu, bo góc, khoảng cách, thời lượng chuyển động (design D1). Xác minh bằng unit test giá trị token khớp bảng trong design.
- [ ] 2.2 Test tương phản trên token (chữ, chữ mờ, nút, viền và focus). Xác minh bằng scenario "Kiểm tra tương phản".
- [ ] 2.3 Xuất token ra JSON (`feco-core` bin hoặc test sinh tệp) cho ứng dụng điện thoại. Xác minh bằng test so tệp sinh ra với tệp đã commit.

## 3. Nền móng design system trên web

- [ ] 3.1 Sinh `/ui.css` từ token VietSoft, thêm `vietsoft.css` (component chuyển từ `styles.css`, `pages.css`, `flat.css`) và `/ui.js` (stagger reveal, toast), phục vụ cùng `/fonts/*`, `/icons.svg`, logo, có cache dài. Xác minh bằng test route trả đúng content-type và scenario "CSS khớp token".
- [ ] 3.2 Macro Askama trong `templates/ui/`:
  - nút, chip, chip trạng thái, ô nhập;
  - tile, panel, note, stepper, tab;
  - bảng, dialog, breadcrumb.

  Xác minh bằng test render từng macro.
- [ ] 3.3 `base.html` mới: thanh điều hướng có menu mobile, nút đổi chủ đề dạng form POST, chân trang, logo và tiêu đề VietSoft. Xác minh bằng scenario "Tiêu đề trang" và test HTML không có tài nguyên ngoài nguồn ("Không gọi máy chủ bên ngoài").
- [ ] 3.4 Trang `/ui/kit` chỉ ở dev. Xác minh bằng scenario "Trang mẫu component chỉ có ở dev" và ảnh chụp sáng và tối.

## 4. Màn công khai và tài khoản

- [ ] 4.1 Trang chào (`/` khi chưa đăng nhập) theo `index.html`, bỏ phần trang trí không cần: lưới chuyển động, khối hình học, tim yêu thích (design non-goals). Xác minh bằng ảnh chụp 375px và 1280px, sáng và tối, scenario "Giảm chuyển động".
- [ ] 4.2 Đăng nhập, đăng ký, khôi phục, xác minh, cài đặt (`flow.html`) theo `login.html`. Xác minh bằng e2e `e2e_auth` qua và ảnh chụp.
- [ ] 4.3 Trang hồ sơ, Giao diện (bỏ phong cách và màu nhấn), phiên đăng nhập, ứng dụng đã kết nối, màn đồng ý, xuất và xóa dữ liệu, trạng thái, chính sách. Xác minh bằng scenario "Đổi sang chủ đề tối", "Cookie cũ có phong cách và màu nhấn", "Cookie hỏng".

## 5. Store và thư viện

- [ ] 5.1 `/store` theo `apps.html`: tìm kiếm, bộ lọc (phía máy chủ), lưới thẻ. Xác minh bằng scenario "Không cần JavaScript" và test lọc hiện có.
- [ ] 5.2 `/store/{id}` theo `product.html`: ảnh chụp màn hình, hộp mua, tab, đánh giá, báo cáo. Nền tảng hiện bằng chữ, không dùng logo hãng. Xác minh bằng test render và ảnh chụp.
- [ ] 5.3 `/library`. Xác minh bằng ảnh chụp.

## 6. Nhà phát triển

- [ ] 6.1 `/developer` và `/developer/apps/{id}` theo `upload.html`: stepper, form, tổng hợp lỗi, xem trước thẻ app. Xác minh bằng test cổng nhà phát triển hiện có và ảnh chụp.
- [ ] 6.2 `/developer/docs`. Xác minh bằng ảnh chụp.

## 7. Thanh toán, ví, đơn hàng, dự án, tin nhắn, thông báo

- [ ] 7.1 Chọn phương thức và kết quả thanh toán theo `checkout.html` và `payment-result.html`, tên cổng bằng chữ. Lịch sử theo `payments.html`. Xác minh bằng scenario "Phương thức thanh toán không dùng logo", "Bảng thành thẻ trên điện thoại", test sandbox ZaloPay và MoMo.
- [ ] 7.2 Ví V-Coin và thống kê. Xác minh bằng ảnh chụp.
- [ ] 7.3 Đơn xây app, dự án, tin nhắn (`chat.js` giữ hành vi), thông báo, hủy đăng ký. Xác minh bằng `e2e_chat` và ảnh chụp.

## 8. Bảng quản trị

- [ ] 8.1 `/admin` và các trang con (người dùng, vai trò, duyệt app, đơn, hoàn tiền, ví, dự án, báo cáo chat) ghép từ panel, bảng, thanh lọc, dialog. Xác minh bằng test quản trị hiện có và ảnh chụp.

## 9. Dọn phần cũ trên web

- [ ] 9.1 Bỏ đọc và ghi `style`, `accent` trong `ui_prefs.rs`, bỏ `data-style`, xóa CSS nội tuyến cũ trong `base.html` và lớp CSS không còn dùng. Xác minh bằng test quét template không còn lớp CSS đã xóa, và test trong spec về cookie.
- [ ] 9.2 Xóa chuỗi dịch phong cách và màu nhấn ở 4 ngôn ngữ. Xác minh bằng test đủ khóa dịch hiện có.

## 10. VietLauncher và VietBuilder

- [ ] 10.1 `style.rs` dùng token VietSoft. Nạp phông DM Sans và Space Grotesk vào egui, phông hệ thống làm dự phòng (CJK cho tiếng Nhật). Tiêu đề cửa sổ và logo VietSoft. Xác minh bằng scenario "Giao diện mặc định", "Đổi chủ đề tối" và ảnh chụp trên Windows.
- [ ] 10.2 `prefs.rs`: bỏ `style` và `accent` khỏi Cài đặt và khi lưu, vẫn đọc tệp cũ. Xác minh bằng scenario "Cài đặt cũ có phong cách", "Khôi phục mặc định", "File cài đặt hỏng".
- [ ] 10.3 Xóa 10 bảng màu cũ khỏi `ui_palette.rs` và chuỗi dịch phong cách của launcher. Xác minh bằng `cargo clippy --all-targets -D warnings` và test tương phản trên token.
- [ ] 10.4 VietBuilder `theme.rs` theo token VietSoft và DM Sans. Đóng câu hỏi 139 trong `QUESTIONS.md`. Xác minh bằng scenario "Giống VietLauncher", "Phông chỉ định bị hỏng".

## 11. Ứng dụng điện thoại

- [ ] 11.1 `ui.dart` dựng `ThemeData` từ tệp token (task 2.3), đóng gói phông, hiện tên VietSoft. Xác minh bằng scenario "Màu khớp token" (`flutter test`) và "Chủ đề tối theo hệ thống".

## 12. Tài liệu và phát hành

- [ ] 12.1 README hai thứ tiếng (ảnh chụp, phần Giao diện), CHANGELOG ghi rõ thay đổi giao diện và việc bỏ phong cách/màu nhấn, `docs/design/README.md` chỉ tới bản thiết kế và `/ui/kit`. Xác minh bằng `scripts/check-docs-i18n.py`.
- [ ] 12.2 Kiểm ngưỡng hiệu năng trang sau khi thêm phông. Xác minh bằng số đo thời gian tải `/store` so với trước khi đổi.
