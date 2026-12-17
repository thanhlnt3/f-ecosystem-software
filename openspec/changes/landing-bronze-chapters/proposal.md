# Proposal

## Why

Trang chào hiện tại bị chê là có khoảng trắng hai bên trên màn rộng, phần sản phẩm chìm (một dải thẻ nhỏ giữa trang), và chưa có chất "phần mềm của người Việt". Chủ dự án đã xem 5 phương án HTML (`docs/design/landing-variants/`) và duyệt **phương án C "Bản sắc Việt"** (`c-ban-sac.html`, 15/12/2026), kèm các chỉnh sửa:
- sản phẩm chạy dạng carousel, 2 giây mỗi slide, chạy thành vòng, dừng khi rê chuột vào sản phẩm, không có thanh tiến trình;
- slide có bóng mờ sau chữ để đặt được ảnh sản phẩm thật làm nền;
- hiệu ứng khi cuộn tới từng chương.

Chủ dự án cũng chọn đổi màu nhấn của **toàn bộ web** từ chàm sang cam (#C7520B cho nút, #B44A08 cho chữ), như đã chọn cho design system VietSoft.

## What Changes

- **Màu nhấn cam cho toàn bộ web** (`templates/base.html`, token `--vs-*`):
  - sáng: nút `#C7520B` chữ trắng (WCAG 4.53:1), di chuột `#AE4609`, chữ/link `#B44A08`, trang trí `#F37021`, nền nhẹ `#FFE8D9` chữ `#7A3205`;
  - tối: nút `#C7520B`, chữ/link `#FF9A57`, nền nhẹ `#3A1E0C` chữ `#FFC9A3`;
  - logo VietSoft giữ màu chàm (chưa có quyết định đổi).
- **Trang chào khi chưa đăng nhập** theo phương án C:
  - màn đầu cao bằng màn hình: trống đồng màu đồng lớn ở giữa, tiêu đề rất lớn, ô tìm kiếm, chip nhóm app;
  - dải vành trống (răng cưa, chấm tròn) ngăn các chương;
  - Chương 01 "Ứng dụng nổi bật": carousel mỗi app một slide lớn, slide kế ló ở mép phải, hàng logo để nhảy tới app, bộ đếm, nút tạm dừng/trước/sau; slide cuối "App của bạn ở đây";
  - Chương 02 "Phần mềm tự chủ của người Việt" (6 điểm đánh số), 03 "Ba bước" (số viền đồng), 04 "Hệ sinh thái", 05 "Đặt làm riêng" (30% đặt cọc, 4 mốc), khối nhà phát triển nền tối với `f-app.toml`;
  - hiệu ứng khi cuộn tới chương: số chương đếm lên, tiêu đề và các mục hiện lần lượt, đường kẻ tự kẻ, vành trống tự vẽ.
- **Ảnh sản phẩm làm nền slide**: app sắp ra mắt có ảnh chụp ở vị trí 0 (`catalog_upcoming_shots`) thì slide dùng ảnh đó (`/upcoming/{id}/shots/0`) làm nền, có bóng mờ sau chữ; app chưa có ảnh dùng nền đồng có hoa văn trống. Không thêm bảng hay cột mới.
- Trang hồ sơ (đã đăng nhập) giữ nguyên bố cục, chỉ đổi màu nhấn.

## Capabilities

### Modified Capabilities
- `platform-support`: thêm yêu cầu "Trang chào theo bố cục chương" và "Màu nhấn cam của web".

## Impact

- `services/feco-server/templates/base.html` (token màu, CSS trang chào), `templates/home.html`, `src/store_web.rs` (`Card.shot`), i18n (vi, en, fr, ja).
- Bản thiết kế tham chiếu: `docs/design/landing-variants/c-ban-sac.html`.
- Không đổi API, cơ sở dữ liệu hay VietLauncher.
