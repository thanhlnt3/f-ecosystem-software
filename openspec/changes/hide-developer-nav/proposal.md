# Tạm ẩn các lối dẫn tới Cổng nhà phát triển trên web

## Why

Chủ dự án yêu cầu (18/12/2026) ẩn mục "Nhà phát triển" trên menu web, rồi ẩn mọi phần dẫn sang trang nhà
phát triển.

## What Changes

Web không còn liên kết tới `/developer` hay `/developer/docs` ở:
- thanh trên cùng (máy tính) và menu thu gọn (điện thoại), cho cả khách lẫn người đã đăng nhập;
- chân trang: bỏ cột "Nhà phát triển"; "Chính sách nội dung" chuyển sang cột Hỗ trợ;
- Trang chủ: slide "App của bạn ở đây" trong Ứng dụng nổi bật (bộ đếm còn số app nổi bật), mục VietBuilder
  trong phần hệ sinh thái, phần "Bán ứng dụng" ở cuối trang;
- trang tài khoản (`/account`): lối tắt Cổng nhà phát triển của Lập trình viên và Quản trị viên. Yêu cầu này
  tạm thay cho scenario "Lập trình viên thấy lối tắt Cổng nhà phát triển" (thay đổi
  `launcher-windows-and-web-profile`, capability `account-identity`);
- trang Sắp ra mắt: lời mời "Dành cho nhà phát triển";
- trang Chính sách nội dung: liên kết "Tài liệu cho nhà phát triển".

Không đổi:
- `/developer`, `/developer/docs` và mọi trang con vẫn mở được bằng địa chỉ; liên kết qua lại giữa các trang đó giữ nguyên;
- thông báo gửi riêng cho nhà phát triển (cấp vai trò Lập trình viên, kết quả kiểm duyệt, liên kết repo, đề xuất
  tích hợp) vẫn dẫn tới trang của họ;
- vai trò, quyền và API của nhà phát triển; VietLauncher và app di động.

## Capabilities

### Modified Capabilities
- `hidden-features`: thêm yêu cầu tạm ẩn lối dẫn tới Cổng nhà phát triển.

## Impact

- `services/feco-server/templates/` (`base.html`, `home.html`, `upcoming_index.html`, `policy.html`). Không
  thêm thư viện, không đổi cơ sở dữ liệu hay API.
- Bật lại bằng cách khôi phục các phần đã bỏ (ghi chú `hide-developer-nav` đánh dấu từng chỗ).
