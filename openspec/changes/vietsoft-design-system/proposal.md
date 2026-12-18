# Proposal

## Why

Cổng web, VietLauncher và VietBuilder hiện có 10 phong cách giao diện (Chân phương, Trang nhã và 8 phong cách bảng màu) cùng 6 màu nhấn cho người dùng tự chọn. Mỗi màn phải đúng ở 10 phong cách × 2 chủ đề × 6 màu nhấn, nên kiểm thử giao diện tốn công. Giao diện cũng không có một dáng vẻ thống nhất.

Chủ dự án đã duyệt một bản thiết kế HTML (`docs/design/template/`, thương hiệu VietSoft, bản "flat", có chủ đề sáng và tối). Chủ dự án quyết định (01/12/2026):
- bỏ 10 phong cách và màu nhấn tự chọn;
- dùng một design system duy nhất lấy từ bản thiết kế, cho cả web, VietLauncher và ứng dụng điện thoại;
- hiển thị thương hiệu VietSoft;
- web vẫn dựng bằng Askama.

## What Changes

- **Design system VietSoft** (`crates/feco-core`, CSS của web):
  - token màu sáng và tối, chữ, khoảng cách, bo góc, chuyển động, lấy từ `docs/design/template/styles.css` và `flat.css`;
  - component dùng chung: nút, chip, badge, chip trạng thái, ô nhập, ô chọn dạng tile, panel, note, stepper, tab, bảng (thành thẻ trên điện thoại), dialog, toast, breadcrumb, thanh điều hướng, chân trang.
- **BREAKING (giao diện)**: bỏ 10 phong cách và màu nhấn trên web, VietLauncher và VietBuilder.
  - Còn lại: chủ đề (theo hệ thống, sáng, tối), cỡ chữ, mật độ, cùng các tùy chọn bố cục của launcher.
  - Cookie `feco_ui` và `settings.json` cũ có `style` hay `accent` vẫn đọc được: hai trường này bị bỏ qua, các trường khác giữ nguyên.
- **Thương hiệu VietSoft** ở khung giao diện: logo, tên ở thanh trên, tiêu đề trang, chân trang, cửa sổ VietLauncher, ứng dụng điện thoại. Chân trang ghi nền tảng là V-EcoSystem-Software.
- **Phông chữ**: Space Grotesk (tiêu đề), DM Sans (nội dung), JetBrains Mono (mã), license OFL 1.1.
  - Web tự phục vụ tệp phông, không gọi Google Fonts.
  - VietLauncher, VietBuilder và ứng dụng điện thoại nhúng tệp phông, và vẫn rơi về phông hệ thống khi thiếu chữ.
- **Icon**: dùng Lucide (ISC) thay sprite tự vẽ của bản thiết kế. Hệ điều hành (Windows, macOS, Linux) hiện bằng chữ kèm icon chung, không dùng logo của hãng.
- **Cổng thanh toán**: hiện tên phương thức bằng chữ (VNPAY, ZaloPay, MoMo, VietQR, thẻ quốc tế), không dùng logo, cho tới khi có hướng dẫn thương hiệu của từng cổng.
- **Áp dần theo nhóm màn web**:
  - màn có trong bản thiết kế theo đúng bản thiết kế: trang chào, Store, chi tiết app, đăng nhập/đăng ký, đăng app, thanh toán;
  - màn khác ghép từ component, không tạo kiểu mới.
- **Trang mẫu component** `/ui/kit`, chỉ bật ở môi trường dev, để so với bản thiết kế.

## Capabilities

### New Capabilities

Không có.

### Modified Capabilities

- `platform-support`:
  - "Tùy chỉnh giao diện web" bỏ phong cách và màu nhấn;
  - "Bảng màu chung và đọc được" chuyển sang token VietSoft;
  - thêm yêu cầu về design system, thương hiệu, phông chữ, icon.
- `launcher`:
  - "Phong cách giao diện" thay bằng giao diện VietSoft duy nhất;
  - "Cài đặt giao diện của launcher" và "Lưu cài đặt giao diện trên máy" bỏ màu nhấn;
  - bỏ "Tên phong cách phổ thông", "Phong cách đọc được và không sao chép tác phẩm".
- `mobile-launcher`: thêm yêu cầu giao diện theo design system VietSoft.
- `app-builder`: "Giao diện VietBuilder đồng bộ với VietLauncher" theo token VietSoft.

## Impact

- **Mã**:
  - `crates/feco-core/src/ui_palette.rs`: thay 10 bảng màu bằng token VietSoft;
  - `services/feco-server`: `src/ui_prefs.rs`, `templates/base.html` và 42 template, route tệp tĩnh cho phông, logo, icon;
  - `clients/feco-launcher`: `src/style.rs`, `src/prefs.rs`, `src/i18n*.rs`;
  - `clients/f-builder/crates/ui-egui/src/theme.rs`;
  - `clients/feco-mobile/lib/ui.dart`.
- **Tài sản mới**:
  - tệp phông OFL kèm license;
  - icon Lucide kèm license;
  - logo VietSoft từ `docs/design/template/assets/`.

  Thêm tất cả vào `THIRD_PARTY_NOTICES` và kiểm bằng `veco-license-check`.
- **Người dùng**: ai đang dùng phong cách khác Trang nhã hoặc màu nhấn khác mặc định sẽ thấy giao diện đổi sau khi cập nhật. Ghi trong CHANGELOG.
- **Ngoài phạm vi**:
  - đổi tên thành phần (VietLauncher, Store, VietBuilder, V-SDK, V-Coin);
  - đổi tên trong email, văn bản pháp lý, tên miền, client OAuth;
  - logo cổng thanh toán.

  Các mục này ghi câu hỏi vào `QUESTIONS.md`.
