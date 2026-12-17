# Design

## Context

- **Bản thiết kế đã duyệt** (`docs/design/template/`) là một bản mẫu HTML tĩnh gồm 9 trang:
  - trang chào, danh mục app, chi tiết app, đăng nhập, đăng app;
  - thanh toán, cổng thử, kết quả thanh toán, lịch sử thanh toán.

  Tệp nguồn:
  - token và component nằm ở `styles.css`, `pages.css` và `flat.css` (bản flat đã duyệt, nạp sau cùng);
  - `design-system/vietsoft/MASTER.md` mô tả quy tắc chung: tương phản ≥ 4,5:1, nút ≥ 44px, focus luôn thấy, tôn trọng `prefers-reduced-motion`.
- **Web**:
  - `ui_prefs.rs` đọc cookie `feco_ui` (theme, accent, style, density, size), gắn `data-theme`, `data-style`, `data-density` vào `<html>`, và sinh `/ui.css` từ `feco_core::ui_palette` (10 phong cách);
  - CSS chính nội tuyến trong `base.html`;
  - CSP hiện chỉ có `frame-ancestors`, `base-uri`, `object-src`.
- **VietLauncher**: `style.rs` và `prefs.rs` dùng cùng `ui_palette`. `settings.json` có `style` và `accent`.
- **VietBuilder**: `ui-egui/src/theme.rs` lấy màu và bo góc theo Trang nhã, màu nhấn cố định `#0f6b5c`.
- **Ứng dụng điện thoại** (Flutter): `lib/ui.dart` có một `ThemeData` sáng và một tối, màu thương hiệu riêng, không có phong cách.

## Goals / Non-Goals

**Goals**
- Một bộ token, một bộ component cho mọi bề mặt, khớp bản thiết kế đã duyệt.
- Bỏ phong cách và màu nhấn mà không làm hỏng cài đặt cũ.
- Web vẫn không cần JavaScript để hiện đúng giao diện từ lần vẽ đầu.
- Không tải tài nguyên từ bên thứ ba lúc chạy.

**Non-Goals**
- Viết lại web bằng React hay framework phía trình duyệt.
- Đổi tên thành phần, email, văn bản pháp lý, tên miền.
- Hiệu ứng trang trí của trang chào khi mã không cần: lưới chuyển động, khối hình học. Có thể thêm sau nếu chủ dự án muốn.
- Giống từng điểm ảnh trên VietLauncher và VietBuilder (egui). Hai ứng dụng này chỉ theo token: màu, chữ, khoảng cách, bo góc.

## Decisions

### D1. Token sống trong `feco-core`, CSS sinh từ token

- `ui_palette.rs` thay 10 bảng màu bằng hai bộ token VietSoft (sáng, tối).

  Màu lấy từ `styles.css` của bản thiết kế:

  | Token | Sáng | Tối |
  |---|---|---|
  | nền | `#EEF2FF` | `#0E0C29` |
  | thẻ | `#FFFFFF` | `#1A1846` |
  | chữ | `#312E81` | `#C7D2FE` |
  | tiêu đề | `#1E1B4B` | `#EEF2FF` |
  | chữ mờ | `#475569` | `#A5B4FC` |
  | viền | `#C7D2FE` | `#34318A` |

  Các token màu còn lại:
  - `primary`: `#6366F1` (tối `#818CF8`);
  - `primary-strong`: `#4F46E5` (tối `#6366F1`);
  - `cta`: `#15803D`, khi rê chuột `#166534`;
  - `destructive`: `#DC2626`;
  - 4 màu trạng thái lấy từ `chip-s`: ok, chờ, lỗi, thông tin.

  Token không phải màu:
  - bo góc: 8, 12, 20, 28;
  - khoảng cách: 4 tới 96;
  - thời lượng chuyển động: 150, 220, 400ms.

  Bản flat đặt mọi bóng đổ bằng `none`, trừ icon app nằm trên ảnh chụp màn hình.
- **CSS của web**:
  - `/ui.css` sinh từ token, như hiện nay;
  - tệp `vietsoft.css` chứa component (chuyển từ `styles.css`, `pages.css`, `flat.css`, bỏ phần riêng của bản mẫu);
  - cả hai được nhúng vào binary bằng `include_str!` và phục vụ với cache dài kèm số phiên bản.
- **Lý do**: giữ một nguồn màu cho web, launcher, VietBuilder như yêu cầu hiện có. Test so CSS với token vẫn dùng được.
- **Phương án đã cân nhắc**: chép nguyên `styles.css` vào web. Cách này bị loại vì launcher và VietBuilder không đọc được CSS, và hai nguồn sẽ lệch nhau.

### D2. Bỏ phong cách và màu nhấn, giữ tương thích cài đặt cũ

- **Cookie** `feco_ui` còn `theme`, `density`, `size`. Khi đọc, `style` và `accent` bị bỏ qua. Khi ghi, không ghi hai trường này nữa.
- **`settings.json` của launcher**:
  - `style` và `accent` vẫn đọc được (serde bỏ qua trường lạ, hoặc giữ trường nhưng không dùng), không gây lỗi;
  - lần lưu sau không ghi lại hai trường này;
  - các trường khác giữ nguyên.
- **Thuộc tính `data-style`** không còn được gắn vào `<html>`.
- **Trang Giao diện** (`/preferences`) và Cài đặt launcher bỏ phần chọn phong cách và màu nhấn, kèm chuỗi dịch tương ứng.

### D3. Component là partial và macro Askama

- **Macro** trong `templates/ui/` (`button`, `field`, `status_chip`, `panel`, `table`…) nhận tham số và sinh đúng lớp CSS của design system.
- **Template cũ** chuyển dần sang macro theo nhóm màn (tasks nhóm 4–8). Trong lúc chuyển, lớp CSS cũ còn dùng ở template chưa chuyển được giữ lại. Lớp nào hết người dùng thì xóa.
- **`/ui/kit`** hiện mọi component ở cả sáng và tối. Trang này chỉ có route khi `FECO_ENV=dev`.

### D4. Hành vi của bản mẫu chuyển sang máy chủ

- **Chủ đề**: bản mẫu lưu trong `localStorage`. Web dùng cookie `feco_ui` qua trang Giao diện. Nút đổi chủ đề trên thanh trên cùng là một form POST nhỏ, nên không cần JavaScript.
- **Tìm, lọc, sắp xếp ở Store**: chạy phía máy chủ bằng query string như hiện nay. Không dùng dữ liệu mẫu `data.js`.
- **Hiệu ứng xuất hiện lần lượt** (stagger reveal) và **toast**: chỉ là JavaScript tăng cường nhỏ, nạp từ tệp riêng (`/ui.js`), không nội tuyến. Trang vẫn dùng được khi tắt JavaScript.
- **Yêu thích (tim)** và **giỏ**: bản mẫu có, V-Eco chưa có tính năng tương ứng. Không làm trong change này.

### D5. Phông chữ tự phục vụ

- **Web**:
  - tệp `woff2` (subset Latin + Vietnamese) của Space Grotesk, DM Sans, JetBrains Mono nằm trong `assets/fonts/`, kèm `OFL.txt`;
  - phục vụ ở `/fonts/...`, có `font-display: swap`;
  - chuỗi phông có `system-ui` làm dự phòng.
- **VietLauncher, VietBuilder**: nạp tệp `ttf` vào egui làm phông đầu danh sách. Phông hệ thống đứng sau để có chữ còn thiếu (CJK cho tiếng Nhật). Phông hỏng thì bỏ qua như yêu cầu VietBuilder hiện có.
- **Ứng dụng điện thoại**: khai báo phông trong `pubspec.yaml`.
- **Trước khi chốt**: phải kiểm mỗi phông có đủ chữ tiếng Việt có dấu, bằng test vẽ chuỗi mẫu. Phông nào thiếu thì dùng phông dự phòng cho kiểu đó và ghi vào `QUESTIONS.md`.
- **Lý do**: không gửi IP người dùng tới Google, CSP không phải mở thêm nguồn, chạy được khi ngoại tuyến. OFL cho phép nhúng và phân phối lại.

### D6. Icon Lucide

- **Cách nhúng**: chép các icon cần dùng từ Lucide (ISC) vào một sprite SVG `assets/icons/lucide.svg`, kèm `LICENSE` của Lucide. Mỗi icon trong bản mẫu ánh xạ sang tên Lucide tương đương (`i-search` → `search`, `i-wallet` → `wallet`…).
- **Icon nhãn hiệu**: `i-win`, `i-apple`, `i-linux` là logo của hãng nên bị bỏ. Nền tảng hiện bằng chữ kèm icon `monitor` hoặc `laptop`.
- **Launcher và VietBuilder** giữ cách vẽ icon hiện có (`icons.rs`), chỉ đổi màu theo token. Thay bộ icon của launcher không thuộc change này.

### D7. Thương hiệu VietSoft

- **Logo**: `docs/design/template/assets/vietsoft.svg` chép sang `assets/logos/vietsoft.svg`, kèm bản PNG 128 và 256.
- **Web**: thanh trên cùng, tiêu đề trang (`… · VietSoft`), favicon, chân trang ("VietSoft. Nền tảng V-EcoSystem-Software").
- **Launcher**: tiêu đề cửa sổ và logo ở thanh bên.
- **Ứng dụng điện thoại**: tên hiển thị trong ứng dụng.
- **Không đổi**: tên gói và bundle id, tên thành phần (VietLauncher, Store…), email, văn bản pháp lý (ngoài phạm vi, xem proposal).
- **Chuỗi dịch**: chuỗi có chữ "V-Eco" chỉ đổi ở những chỗ thuộc khung giao diện nêu trên.

### D8. Cổng thanh toán hiện bằng chữ

- **Ô chọn phương thức** dùng `tile` với icon chung (`credit-card`, `qr-code`, `wallet`) và tên phương thức. Không dùng tệp logo trong `assets/pay/` của bản mẫu.
- **Câu hỏi về hướng dẫn thương hiệu** của VNPAY, ZaloPay, MoMo, VietQR, Visa ghi vào `QUESTIONS.md`.

## Risks / Trade-offs

- **Người dùng quen phong cách cũ thấy giao diện đổi.**
  → Ghi CHANGELOG. Trang Giao diện có một dòng giải thích trong một phiên bản.
- **Chuyển 42 template một lượt dễ sót.**
  → Chuyển theo nhóm. Mỗi nhóm có ảnh chụp sáng và tối trên 375px và 1280px. Test render từng trang kiểm không còn lớp CSS cũ đã xóa.
- **egui không làm được mọi chi tiết CSS** (viền 2px theo trạng thái, `color-mix`).
  → Chỉ cam kết token. Chênh lệch nhỏ chấp nhận được.
- **Kích thước tải trang tăng vì phông** (khoảng 150–250 KB lần đầu).
  → Subset Latin + Vietnamese, `woff2`, cache dài. Kiểm ngưỡng hiệu năng của `platform-support` sau khi áp.
- **Tương phản**: một số cặp màu của bản mẫu chỉ đạt ngưỡng khi dùng đúng biến thể, ví dụ chữ trắng trên `#6366F1` chỉ 4,5:1 ở cỡ lớn.
  → Test tương phản chạy trên token. Cặp nào dưới ngưỡng thì dùng biến thể đậm như bản mẫu đã làm (`primary-strong`, `cta`).

## Migration Plan

1. **Token và component**: thêm token VietSoft, `vietsoft.css` và `/ui/kit` song song với CSS cũ. Chưa đổi màn nào.
2. **Chuyển template web theo nhóm** (tasks 4–8). Mỗi nhóm là một bước có thể phát hành.
3. **Dọn phần cũ**: bỏ phong cách, màu nhấn và 10 bảng màu trên web, launcher, VietBuilder, rồi xóa CSS cũ.
4. **Ứng dụng điện thoại.**
5. **Rollback**: mỗi bước là một commit riêng. Quay lại bước trước bằng revert. Cookie và `settings.json` vẫn tương thích, vì trường cũ chỉ bị bỏ qua.

## Open Questions

Ghi vào `QUESTIONS.md` khi bắt đầu thực hiện:
- Có đổi tên thành phần (VietLauncher, Store, VietBuilder, V-Coin) sang tên gắn VietSoft không? Email và văn bản pháp lý ghi tên nào?
- Hướng dẫn thương hiệu của các cổng thanh toán, để đưa logo vào sau.
- Bản thiết kế có 5 biến thể logo (`assets/logo/mark-*.svg`). Bản nào là bản chính thức? Tạm dùng `assets/vietsoft.svg` mà các trang mẫu đang dùng.
