//! Token design system VietSoft (chủ đề sáng) cho giao diện egui của VietLauncher.
//!
//! Nền, chữ, viền, badge trạng thái và bo góc lấy từ bộ token VietSoft (`templates/base.html`, bản
//! đồng bộ 09/12/2026); màu nhấn xanh ngọc lấy từ trang "Kiểu App Store" của canvas thiết kế
//! "V-Launcher — layout desktop" (chủ dự án chọn bản này ngày 16/12/2026). Thay đổi vietsoft-design-system: bỏ phong cách và màu nhấn tự chọn, dùng một giao
//! diện duy nhất. Chủ đề tối làm sau; trong lúc đó launcher luôn dùng chủ đề sáng.
//!
//! Chỉ là dữ liệu và cách vẽ: không đổi hành vi của launcher.

use eframe::egui::{self, Color32, CornerRadius, Stroke};

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// `vs-bg`: nền cửa sổ, nền ô nhập.
pub const BG: Color32 = hex(0xF5F5F7);
/// `vs-card`: nền thẻ, panel, vùng nội dung.
pub const CARD: Color32 = hex(0xFFFFFF);
/// `vs-heading`: chữ tiêu đề và chữ nhấn.
pub const HEADING: Color32 = hex(0x1D1D1F);
/// `vs-fg`: chữ thân.
pub const FG: Color32 = hex(0x3A3A3C);
/// `vs-muted`: nền phụ (nút phụ, đường kẻ nhạt giữa hàng).
pub const MUTED: Color32 = hex(0xEFEFF2);
/// `vs-muted-fg`: chữ phụ.
pub const MUTED_FG: Color32 = hex(0x626267);
/// `vs-border`: viền 1px chia khối.
pub const BORDER: Color32 = hex(0xE0E0E5);
/// Màu nhấn xanh ngọc (bản "Kiểu App Store"): chữ link, nền nút chính, huy hiệu số, chữ trên
/// nút dạng viên thuốc.
pub const ACCENT: Color32 = hex(0x0F766E);
/// Nút chính khi rê chuột.
pub const ACCENT_HOVER: Color32 = hex(0x0B5F58);
/// Chữ trên `ACCENT`.
pub const ON_ACCENT: Color32 = Color32::WHITE;
/// Nền xanh ngọc nhạt: mục đang chọn, nút dạng viên thuốc, badge "Sắp ra mắt".
pub const ACCENT_SOFT: Color32 = hex(0xE3F4F1);
/// `ACCENT_SOFT` khi rê chuột.
pub const ACCENT_SOFT_HOVER: Color32 = hex(0xCDEBE5);
/// Chữ đậm trên `ACCENT_SOFT` (badge, chữ cái đầu của tài khoản).
pub const ACCENT_INK: Color32 = hex(0x134E4A);
/// Vòng focus bàn phím.
pub const RING: Color32 = hex(0x0D9488);
/// `vs-danger`: nền nút xóa/gỡ (chữ trắng).
pub const DANGER: Color32 = hex(0xDC2626);
/// `vs-danger-fg`: chữ lỗi.
pub const DANGER_FG: Color32 = hex(0xB91C1C);
/// `vs-wait-bg` / `vs-wait-fg`: badge chờ, có bản cập nhật, cảnh báo.
pub const WAIT_BG: Color32 = hex(0xFDF3DC);
pub const WAIT_FG: Color32 = hex(0x8A4B08);
/// `vs-bad-bg` / `vs-bad-fg`: badge lỗi, bị thu hồi.
pub const BAD_BG: Color32 = hex(0xFDECEC);
pub const BAD_FG: Color32 = hex(0x991B1B);
/// `vs-green`: chấm "Đã kết nối".
pub const GREEN: Color32 = hex(0x2F9E5B);

/// Nền nút phụ khi rê chuột và khi bấm (đậm dần từ `vs-muted`).
const MUTED_HOVER: Color32 = hex(0xE5E5EA);
const MUTED_ACTIVE: Color32 = hex(0xDCDCE1);

/// `r-sm`: nút, ô nhập, mục menu.
pub const R_SM: u8 = 8;
/// `r`: menu thả, ảnh.
pub const R: u8 = 12;
/// `r-lg`: thẻ, panel, cửa sổ.
pub const R_LG: u8 = 20;

/// Bộ màu egui theo token VietSoft sáng.
pub fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::light();
    v.window_fill = CARD;
    v.panel_fill = CARD;
    v.faint_bg_color = BG;
    v.extreme_bg_color = BG;
    v.text_edit_bg_color = Some(BG);
    v.code_bg_color = MUTED;
    v.weak_text_color = Some(MUTED_FG);
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = WAIT_FG;
    v.error_fg_color = DANGER_FG;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(R_LG);
    v.menu_corner_radius = CornerRadius::same(R);
    // `vs-shadow`: một lớp bóng mờ duy nhất.
    let shadow = egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(18),
    };
    v.window_shadow = shadow;
    v.popup_shadow = shadow;
    v.selection.bg_fill = ACCENT_SOFT;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.text_cursor.stroke = Stroke::new(2.0, HEADING);
    let r = CornerRadius::same(R_SM);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = CARD;
    w.noninteractive.weak_bg_fill = BG;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, FG);
    for (state, fill, stroke) in [
        (&mut w.inactive, MUTED, Stroke::NONE),
        (&mut w.hovered, MUTED_HOVER, Stroke::new(1.0, BORDER)),
        (&mut w.active, MUTED_ACTIVE, Stroke::new(1.0, BORDER)),
        (&mut w.open, MUTED_HOVER, Stroke::new(1.0, BORDER)),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = stroke;
        state.fg_stroke = Stroke::new(1.5, HEADING);
    }
    for state in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        state.corner_radius = r;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use feco_launcher::style::contrast;

    fn rgb(c: Color32) -> [u8; 3] {
        [c.r(), c.g(), c.b()]
    }

    /// Thay test tương phản của 10 bảng màu cũ (spec launcher, "Phong cách đọc được ..." đã bỏ;
    /// tương phản chạy trên token VietSoft).
    #[test]
    fn tokens_are_readable() {
        for bg in [BG, CARD] {
            assert!(contrast(rgb(HEADING), rgb(bg)) >= 4.5);
            assert!(contrast(rgb(FG), rgb(bg)) >= 4.5);
            assert!(contrast(rgb(MUTED_FG), rgb(bg)) >= 4.5);
            assert!(contrast(rgb(ACCENT), rgb(bg)) >= 4.5);
            assert!(contrast(rgb(DANGER_FG), rgb(bg)) >= 4.5);
            assert!(contrast(rgb(WAIT_FG), rgb(bg)) >= 4.5);
        }
        assert!(contrast(rgb(ON_ACCENT), rgb(ACCENT)) >= 4.5);
        assert!(contrast([255, 255, 255], rgb(DANGER)) >= 4.5);
        assert!(contrast(rgb(ON_ACCENT), rgb(ACCENT_HOVER)) >= 4.5);
        assert!(contrast(rgb(ACCENT), rgb(ACCENT_SOFT)) >= 4.5);
        assert!(contrast(rgb(ACCENT_INK), rgb(ACCENT_SOFT)) >= 4.5);
        assert!(contrast(rgb(WAIT_FG), rgb(WAIT_BG)) >= 4.5);
        assert!(contrast(rgb(BAD_FG), rgb(BAD_BG)) >= 4.5);
        assert!(contrast(rgb(HEADING), rgb(MUTED_ACTIVE)) >= 4.5);
        // Vòng focus và icon mục chọn: tối thiểu 3:1 với nền.
        assert!(contrast(rgb(RING), rgb(CARD)) >= 3.0);
    }
}
