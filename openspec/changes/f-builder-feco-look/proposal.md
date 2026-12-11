# Proposal

## Why

Chủ dự án yêu cầu (27/11/2026) chỉnh giao diện V-Builder cho tương thích với V-Launcher, và sửa lỗi phông chữ tiếng Việt.

- **Phông chữ**: V-Builder dùng DM Sans nhúng sẵn. Bản DM Sans trong `assets/fonts` thiếu 70 chữ tiếng Việt có dấu (ả, ạ, ằ, ơ, ư, ự…) và mũi tên (→ ← ↑ ↓). Bản dựng không có bộ phông tùy chọn `F_BUILDER_FONTS_DIR`, như bản dựng trên máy dev, lấy các chữ đó từ phông mặc định của egui (khác nét, khác độ cao) hoặc hiện ô vuông, ví dụ "Settings □ AI".
- **Giao diện**: V-Builder dùng giao diện "Studio" tối, màu than chì, nút chính tô màu chữ. V-Launcher dùng:
  - phông hệ thống (Segoe UI trên Windows);
  - nền sáng xanh nhạt, thanh bên trắng;
  - phong cách Trang nhã bo góc lớn, nút chính tô màu nhấn xanh lục lam.

  Mở V-Builder từ V-Launcher trông như hai sản phẩm khác nhau.

## What Changes

- **Phông chữ hệ thống như V-Launcher**:
  - V-Builder đọc phông giao diện của hệ điều hành theo cùng danh sách với V-Launcher: Segoe UI, Arial, Tahoma trên Windows; Arial trên macOS; Noto Sans, DejaVu Sans trên Linux. Nếu có, V-Builder đọc thêm bản đậm của cùng họ phông.
  - V-Builder chỉ nhận phông đọc được và có đủ chữ tiếng Việt; phông hỏng thì bỏ qua, không làm app dừng.
  - `F_BUILDER_UI_FONT=<đường dẫn .ttf>` chọn phông khác.
  - DM Sans và bộ phông tùy chọn vẫn là phông dự phòng.
- **Bảng màu và hình khối theo V-Launcher**:
  - Giao diện sáng và tối lấy bảng màu "Chân phương/Trang nhã" của V-Launcher: nền, thanh bên, thẻ, chữ, viền.
  - Bo góc theo phong cách Trang nhã.
  - Màu nhấn là màu V-Eco `#0f6b5c`.
  - Nút chính tô màu nhấn với chữ trắng, như nút "Mở" của V-Launcher.
- **Mặc định giao diện sáng**, như V-Launcher. Người đã chọn giao diện giữ lựa chọn của mình.

## Capabilities

### Modified Capabilities
- `app-builder`: thêm requirement "Giao diện V-Builder đồng bộ với V-Launcher".

## Impact

- `clients/f-builder/crates/ui-egui`: `theme.rs` (bảng màu, phông), `widgets.rs` (nút chính).
- `clients/f-builder/crates/engine`: `settings.rs` (giao diện mặc định).
- `skrifa` (đã có trong `Cargo.lock` qua egui, MIT OR Apache-2.0) thành phụ thuộc trực tiếp của `ui-egui` để kiểm phông trước khi nạp.
- V-Builder không kèm phông hệ thống trong gói, chỉ đọc phông có sẵn trên máy, như V-Launcher.
