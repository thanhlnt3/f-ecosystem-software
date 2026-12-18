//! Biểu tượng vẽ bằng `egui::Painter` (thay đổi launcher-windows-and-web-profile, design L1).
//!
//! Không dùng phông biểu tượng hay ảnh: mọi icon là nét vẽ đơn giản theo màu chữ hiện hành, nên
//! đổi phong cách hay chủ đề là icon đổi màu theo, và không phát sinh giấy phép tài sản nào. Mọi nút
//! chỉ có icon đều kèm tooltip (đã dịch) để người dùng biết nút làm gì.

use eframe::egui::{
    self, pos2, vec2, Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Library,
    Bell,
    Gear,
    Grid,
    List,
    Sync,
    SignIn,
    SignOut,
    Close,
    ChevronLeft,
    ChevronRight,
    Download,
    Play,
    More,
    Code,
    Globe,
    Shield,
    Trash,
    Undo,
    ArrowUp,
    /// Ví V-Coin.
    Wallet,
    /// Đồng V-Coin (nút Mua).
    Coin,
    /// Ba gạch: mở rộng thanh bên.
    Menu,
    /// Khung có cột bên trái: thu gọn thanh bên.
    PanelLeft,
    /// Bong bóng hội thoại: trang Tin nhắn.
    Chat,
    /// Máy bay giấy: gửi tin.
    Send,
    /// La bàn: trang Khám phá.
    Compass,
    /// Kính lúp: ô tìm.
    Search,
    /// Dấu tích: thông báo đã xong.
    Check,
    /// Hai vạch: tạm dừng trình chiếu.
    Pause,
}

#[cfg(test)]
impl Icon {
    pub const ALL: [Icon; 30] = [
        Icon::Pause,
        Icon::Check,
        Icon::Compass,
        Icon::Search,
        Icon::Chat,
        Icon::Send,
        Icon::Menu,
        Icon::PanelLeft,
        Icon::Wallet,
        Icon::Coin,
        Icon::Library,
        Icon::Bell,
        Icon::Gear,
        Icon::Grid,
        Icon::List,
        Icon::Sync,
        Icon::SignIn,
        Icon::SignOut,
        Icon::Close,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::Download,
        Icon::Play,
        Icon::More,
        Icon::Code,
        Icon::Globe,
        Icon::Shield,
        Icon::Trash,
        Icon::Undo,
        Icon::ArrowUp,
    ];
}

/// Điểm trong hệ tọa độ 0..1 của ô vẽ.
fn at(r: Rect, x: f32, y: f32) -> Pos2 {
    pos2(r.left() + r.width() * x, r.top() + r.height() * y)
}

fn line(p: &Painter, r: Rect, s: Stroke, pts: &[(f32, f32)]) {
    let pts: Vec<Pos2> = pts.iter().map(|(x, y)| at(r, *x, *y)).collect();
    p.add(Shape::line(pts, s));
}

fn arc(p: &Painter, c: Pos2, radius: f32, from: f32, to: f32, s: Stroke) {
    let n = 20;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = from + (to - from) * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * radius
        })
        .collect();
    p.add(Shape::line(pts, s));
}

/// Vẽ `icon` trong hình vuông `rect` với màu `color`.
pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let r = Rect::from_center_size(
        rect.center(),
        egui::Vec2::splat(rect.width().min(rect.height())),
    );
    let w = (r.width() / 11.0).max(1.4);
    let s = Stroke::new(w, color);
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    match icon {
        Icon::Library => library(p, r, s, BOOK_REST),
        Icon::Compass => {
            let c = r.center();
            p.circle_stroke(c, r.width() * 0.38, s);
            p.add(Shape::convex_polygon(
                vec![
                    at(r, 0.66, 0.34),
                    at(r, 0.56, 0.56),
                    at(r, 0.34, 0.66),
                    at(r, 0.44, 0.44),
                ],
                Color32::TRANSPARENT,
                s,
            ));
        }
        Icon::Pause => {
            line(p, r, s, &[(0.36, 0.24), (0.36, 0.76)]);
            line(p, r, s, &[(0.64, 0.24), (0.64, 0.76)]);
        }
        Icon::Check => {
            line(p, r, s, &[(0.2, 0.52), (0.42, 0.72), (0.8, 0.3)]);
        }
        Icon::Search => {
            p.circle_stroke(at(r, 0.44, 0.44), r.width() * 0.26, s);
            line(p, r, s, &[(0.63, 0.63), (0.84, 0.84)]);
        }
        Icon::Bell => {
            arc(p, at(r, 0.5, 0.46), r.width() * 0.24, PI, TAU, s);
            line(
                p,
                r,
                s,
                &[
                    (0.26, 0.46),
                    (0.26, 0.66),
                    (0.16, 0.74),
                    (0.84, 0.74),
                    (0.74, 0.66),
                    (0.74, 0.46),
                ],
            );
            line(p, r, s, &[(0.44, 0.84), (0.56, 0.84)]);
        }
        Icon::Gear => {
            let c = r.center();
            let outer = r.width() * 0.4;
            let inner = r.width() * 0.29;
            let teeth = 8;
            let mut pts = Vec::new();
            for i in 0..teeth * 4 {
                let a = i as f32 / (teeth * 4) as f32 * TAU;
                let rad = if (i / 2usize).is_multiple_of(2) {
                    outer
                } else {
                    inner
                };
                pts.push(c + vec2(a.cos(), a.sin()) * rad);
            }
            pts.push(pts[0]);
            p.add(Shape::line(pts, s));
            p.circle_stroke(c, r.width() * 0.12, s);
        }
        Icon::Grid => {
            // Bốn ô vuông tô đặc: ở cỡ nhỏ, ô chỉ có viền bo góc trông như hình tròn.
            for (x, y) in [(0.14, 0.14), (0.56, 0.14), (0.14, 0.56), (0.56, 0.56)] {
                p.rect_filled(
                    Rect::from_min_max(at(r, x, y), at(r, x + 0.3, y + 0.3)),
                    1.0,
                    color,
                );
            }
        }
        Icon::List => {
            for y in [0.24, 0.5, 0.76] {
                p.circle_filled(at(r, 0.2, y), w * 0.9, color);
                line(p, r, s, &[(0.36, y), (0.86, y)]);
            }
        }
        Icon::Sync => {
            let c = r.center();
            let rad = r.width() * 0.32;
            arc(p, c, rad, -PI * 0.9, -PI * 0.1, s);
            arc(p, c, rad, PI * 0.1, PI * 0.9, s);
            // Đầu mũi tên.
            let tip = c + vec2((-PI * 0.1).cos(), (-PI * 0.1).sin()) * rad;
            p.add(Shape::line(
                vec![
                    tip + vec2(-w * 2.6, -w * 0.6),
                    tip,
                    tip + vec2(-w * 0.2, -w * 2.6),
                ],
                s,
            ));
            let tip = c + vec2((PI * 0.9).cos(), (PI * 0.9).sin()) * rad;
            p.add(Shape::line(
                vec![
                    tip + vec2(w * 2.6, w * 0.6),
                    tip,
                    tip + vec2(w * 0.2, w * 2.6),
                ],
                s,
            ));
        }
        Icon::SignIn | Icon::SignOut => {
            // Khung cửa bên phải, mũi tên vào (đăng nhập) hoặc ra (đăng xuất).
            line(
                p,
                r,
                s,
                &[(0.52, 0.16), (0.84, 0.16), (0.84, 0.84), (0.52, 0.84)],
            );
            if icon == Icon::SignIn {
                line(p, r, s, &[(0.14, 0.5), (0.64, 0.5)]);
                line(p, r, s, &[(0.48, 0.34), (0.64, 0.5), (0.48, 0.66)]);
            } else {
                line(p, r, s, &[(0.66, 0.5), (0.14, 0.5)]);
                line(p, r, s, &[(0.3, 0.34), (0.14, 0.5), (0.3, 0.66)]);
            }
        }
        Icon::Close => {
            line(p, r, s, &[(0.24, 0.24), (0.76, 0.76)]);
            line(p, r, s, &[(0.76, 0.24), (0.24, 0.76)]);
        }
        Icon::ChevronLeft => line(p, r, s, &[(0.62, 0.2), (0.32, 0.5), (0.62, 0.8)]),
        Icon::ChevronRight => line(p, r, s, &[(0.38, 0.2), (0.68, 0.5), (0.38, 0.8)]),
        Icon::Menu => {
            for y in [0.28, 0.5, 0.72] {
                line(p, r, s, &[(0.18, y), (0.82, y)]);
            }
        }
        Icon::PanelLeft => {
            p.rect_stroke(
                Rect::from_min_max(at(r, 0.14, 0.2), at(r, 0.86, 0.8)),
                r.width() * 0.08,
                s,
                egui::StrokeKind::Middle,
            );
            line(p, r, s, &[(0.4, 0.2), (0.4, 0.8)]);
            line(p, r, s, &[(0.68, 0.38), (0.56, 0.5), (0.68, 0.62)]);
        }
        Icon::Download => {
            line(p, r, s, &[(0.5, 0.14), (0.5, 0.62)]);
            line(p, r, s, &[(0.3, 0.44), (0.5, 0.64), (0.7, 0.44)]);
            line(
                p,
                r,
                s,
                &[(0.18, 0.66), (0.18, 0.84), (0.82, 0.84), (0.82, 0.66)],
            );
        }
        Icon::Wallet => {
            // Thân ví và nắp cài có chấm tròn.
            p.rect_stroke(
                Rect::from_min_max(at(r, 0.14, 0.26), at(r, 0.86, 0.82)),
                2.0,
                s,
                egui::StrokeKind::Middle,
            );
            p.rect_stroke(
                Rect::from_min_max(at(r, 0.56, 0.44), at(r, 0.86, 0.64)),
                1.0,
                s,
                egui::StrokeKind::Middle,
            );
            p.circle_filled(at(r, 0.68, 0.54), r.width() * 0.035, color);
            line(p, r, s, &[(0.22, 0.26), (0.66, 0.14), (0.72, 0.26)]);
        }
        Icon::Coin => {
            // Đồng xu: vòng ngoài, vòng trong và chữ F.
            p.circle_stroke(at(r, 0.5, 0.5), r.width() * 0.36, s);
            p.circle_stroke(
                at(r, 0.5, 0.5),
                r.width() * 0.25,
                Stroke::new(w * 0.6, color),
            );
            line(p, r, s, &[(0.56, 0.37), (0.45, 0.37), (0.45, 0.64)]);
            line(p, r, s, &[(0.45, 0.5), (0.54, 0.5)]);
        }
        Icon::ArrowUp => {
            line(p, r, s, &[(0.5, 0.84), (0.5, 0.2)]);
            line(p, r, s, &[(0.28, 0.42), (0.5, 0.2), (0.72, 0.42)]);
        }
        Icon::Play => {
            p.add(Shape::convex_polygon(
                vec![at(r, 0.3, 0.18), at(r, 0.82, 0.5), at(r, 0.3, 0.82)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::More => {
            for x in [0.24, 0.5, 0.76] {
                p.circle_filled(at(r, x, 0.5), w * 1.1, color);
            }
        }
        Icon::Code => {
            line(p, r, s, &[(0.32, 0.26), (0.1, 0.5), (0.32, 0.74)]);
            line(p, r, s, &[(0.68, 0.26), (0.9, 0.5), (0.68, 0.74)]);
            line(p, r, s, &[(0.58, 0.18), (0.42, 0.82)]);
        }
        Icon::Globe => {
            let c = r.center();
            let rad = r.width() * 0.38;
            p.circle_stroke(c, rad, s);
            line(p, r, s, &[(0.12, 0.5), (0.88, 0.5)]);
            // Kinh tuyến: một hình elip hẹp.
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24.0 * TAU;
                    c + vec2(a.cos() * rad * 0.42, a.sin() * rad)
                })
                .collect();
            p.add(Shape::line(pts, s));
        }
        Icon::Shield => {
            line(
                p,
                r,
                s,
                &[
                    (0.5, 0.12),
                    (0.82, 0.24),
                    (0.78, 0.56),
                    (0.5, 0.88),
                    (0.22, 0.56),
                    (0.18, 0.24),
                    (0.5, 0.12),
                ],
            );
            line(p, r, s, &[(0.36, 0.5), (0.47, 0.62), (0.66, 0.38)]);
        }
        Icon::Trash => {
            line(p, r, s, &[(0.16, 0.26), (0.84, 0.26)]);
            line(
                p,
                r,
                s,
                &[(0.4, 0.26), (0.4, 0.16), (0.6, 0.16), (0.6, 0.26)],
            );
            line(
                p,
                r,
                s,
                &[(0.24, 0.26), (0.3, 0.86), (0.7, 0.86), (0.76, 0.26)],
            );
        }
        Icon::Chat => {
            // Bong bóng bo góc có đuôi ở dưới bên trái, ba chấm bên trong.
            p.rect_stroke(
                Rect::from_min_max(at(r, 0.14, 0.18), at(r, 0.86, 0.66)),
                r.width() * 0.1,
                s,
                egui::StrokeKind::Middle,
            );
            line(p, r, s, &[(0.3, 0.66), (0.26, 0.86), (0.48, 0.66)]);
            for x in [0.34, 0.5, 0.66] {
                p.circle_filled(at(r, x, 0.42), w * 0.7, color);
            }
        }
        Icon::Send => {
            line(
                p,
                r,
                s,
                &[
                    (0.12, 0.46),
                    (0.88, 0.14),
                    (0.6, 0.86),
                    (0.46, 0.56),
                    (0.12, 0.46),
                ],
            );
            line(p, r, s, &[(0.46, 0.56), (0.88, 0.14)]);
        }
        Icon::Undo => {
            let c = at(r, 0.52, 0.56);
            arc(p, c, r.width() * 0.28, PI, TAU + FRAC_PI_2 * 0.6, s);
            let tip = c + vec2(-r.width() * 0.28, 0.0);
            p.add(Shape::line(
                vec![
                    tip + vec2(-w * 2.0, -w * 2.4),
                    tip,
                    tip + vec2(w * 2.4, -w * 1.6),
                ],
                s,
            ));
        }
    }
}

/// Góc nghiêng (radian) của quyển sách ngoài cùng khi đứng yên: hơi nghiêng về bên trái.
const BOOK_REST: f32 = -0.23;
/// Góc khi quyển sách tựa hẳn vào hai quyển bên trái.
const BOOK_LEAN: f32 = -0.37;

/// Icon Thư viện: hai gáy sách đứng và quyển ngoài cùng xoay góc `angle` quanh góc chân trái (âm là
/// nghiêng về bên trái).
fn library(p: &Painter, r: Rect, s: Stroke, angle: f32) {
    for x in [0.2, 0.38] {
        p.rect_stroke(
            Rect::from_min_max(at(r, x, 0.18), at(r, x + 0.13, 0.84)),
            1.0,
            s,
            egui::StrokeKind::Middle,
        );
    }
    let pivot = at(r, 0.74, 0.84);
    let (bw, bh) = (r.width() * 0.14, r.height() * 0.62);
    let mut pts: Vec<Pos2> = [(0.0, 0.0), (bw, 0.0), (bw, -bh), (0.0, -bh), (0.0, 0.0)]
        .iter()
        .map(|(x, y)| rotate(pivot + vec2(*x, *y), pivot, angle))
        .collect();
    pts.dedup();
    p.add(Shape::line(pts, s));
}

/// Góc của quyển sách theo tiến độ `t` (0..1): dựng thẳng, dừng, ngã tựa vào hai quyển bên trái
/// (nảy nhẹ khi chạm), rồi về góc đứng yên.
fn book_angle(t: f32) -> f32 {
    let ease_out = |x: f32| 1.0 - (1.0 - x).powi(3);
    let ease_in = |x: f32| x * x;
    let span = |a: f32, b: f32| ((t - a) / (b - a)).clamp(0.0, 1.0);
    if t < 0.25 {
        BOOK_REST * (1.0 - ease_out(span(0.0, 0.25)))
    } else if t < 0.35 {
        0.0
    } else if t < 0.6 {
        BOOK_LEAN * ease_in(span(0.35, 0.6))
    } else if t < 0.75 {
        // Chạm vào sách bên trái: bật ra một chút rồi tựa lại.
        BOOK_LEAN + 0.05 * (std::f32::consts::PI * span(0.6, 0.75)).sin()
    } else {
        let k = span(0.75, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        BOOK_LEAN + (BOOK_REST - BOOK_LEAN) * k
    }
}

/// Thời gian chuyển động (giây) của icon khi bấm: quyển sách cần lâu hơn để kịp dựng thẳng rồi tựa.
pub fn anim_duration(icon: Icon) -> f64 {
    match icon {
        Icon::Library => 1.1,
        _ => 0.6,
    }
}

/// Tiến độ đã làm mượt: chậm dần khi tới nơi, có vượt nhẹ rồi về (ease-out-back).
fn ease_out_back(t: f32) -> f32 {
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

/// Dao động tắt dần: `n` nửa chu kỳ trong 0..1, biên độ giảm về 0.
fn wobble(t: f32, n: f32) -> f32 {
    (t * std::f32::consts::PI * n).sin() * (1.0 - t)
}

/// Xoay điểm `q` quanh `c` một góc `a` (radian).
fn rotate(q: Pos2, c: Pos2, a: f32) -> Pos2 {
    let (s, co) = a.sin_cos();
    let d = q - c;
    c + vec2(d.x * co - d.y * s, d.x * s + d.y * co)
}

/// Vẽ icon kèm chuyển động riêng khi vừa được bấm (`t`: tiến độ 0..1; từ 1 trở lên là icon tĩnh):
/// la bàn quay kim, lưới bốn ô nảy lần lượt, mũi tên tải xuống rơi rồi bật lên, sách lắc, bong
/// bóng tin nhắn nảy và ba chấm nhấp nháy, chuông lắc, bánh răng quay nửa vòng.
pub fn paint_animated(p: &Painter, rect: Rect, icon: Icon, color: Color32, t: f32) {
    if t >= 1.0 {
        paint(p, rect, icon, color);
        return;
    }
    let t = t.max(0.0);
    let r = Rect::from_center_size(
        rect.center(),
        egui::Vec2::splat(rect.width().min(rect.height())),
    );
    let w = (r.width() / 11.0).max(1.4);
    let s = Stroke::new(w, color);
    use std::f32::consts::{PI, TAU};
    match icon {
        Icon::Compass => {
            let c = r.center();
            p.circle_stroke(c, r.width() * 0.38, s);
            let a = TAU * ease_out_back(t);
            let pts = [(0.66, 0.34), (0.56, 0.56), (0.34, 0.66), (0.44, 0.44)]
                .iter()
                .map(|(x, y)| rotate(at(r, *x, *y), c, a))
                .collect();
            p.add(Shape::convex_polygon(pts, Color32::TRANSPARENT, s));
        }
        Icon::Grid => {
            for (i, (x, y)) in [(0.14, 0.14), (0.56, 0.14), (0.56, 0.56), (0.14, 0.56)]
                .into_iter()
                .enumerate()
            {
                let local = ((t - i as f32 * 0.12) / 0.5).clamp(0.0, 1.0);
                let scale = 1.0 + 0.38 * (PI * local).sin();
                let cell = Rect::from_min_max(at(r, x, y), at(r, x + 0.3, y + 0.3));
                p.rect_filled(
                    Rect::from_center_size(cell.center(), cell.size() * scale),
                    1.0,
                    color,
                );
            }
        }
        Icon::Download => {
            let dy = r.height() * 0.16 * wobble(t, 3.0);
            let shift = |pts: &[(f32, f32)]| -> Vec<Pos2> {
                pts.iter()
                    .map(|(x, y)| at(r, *x, *y) + vec2(0.0, dy))
                    .collect()
            };
            p.add(Shape::line(shift(&[(0.5, 0.14), (0.5, 0.62)]), s));
            p.add(Shape::line(
                shift(&[(0.3, 0.44), (0.5, 0.64), (0.7, 0.44)]),
                s,
            ));
            line(
                p,
                r,
                s,
                &[(0.18, 0.66), (0.18, 0.84), (0.82, 0.84), (0.82, 0.66)],
            );
        }
        Icon::Library => library(p, r, s, book_angle(t)),
        Icon::Chat => {
            let dy = -r.height() * 0.18 * (t * PI * 2.0).sin().abs() * (1.0 - t);
            let rr = r.translate(vec2(0.0, dy));
            p.rect_stroke(
                Rect::from_min_max(at(rr, 0.14, 0.18), at(rr, 0.86, 0.66)),
                rr.width() * 0.1,
                s,
                egui::StrokeKind::Middle,
            );
            line(p, rr, s, &[(0.3, 0.66), (0.26, 0.86), (0.48, 0.66)]);
            for (i, x) in [0.34, 0.5, 0.66].into_iter().enumerate() {
                let local = ((t - i as f32 * 0.15) / 0.45).clamp(0.0, 1.0);
                let grow = 1.0 + 0.8 * (PI * local).sin();
                p.circle_filled(at(rr, x, 0.42), w * 0.7 * grow, color);
            }
        }
        Icon::Bell => {
            let pivot = at(r, 0.5, 0.16);
            let a = 0.5 * wobble(t, 5.0);
            let rot = |q: Pos2| rotate(q, pivot, a);
            let c = at(r, 0.5, 0.46);
            let rad = r.width() * 0.24;
            let dome: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let ang = PI + PI * i as f32 / 20.0;
                    rot(c + vec2(ang.cos(), ang.sin()) * rad)
                })
                .collect();
            p.add(Shape::line(dome, s));
            let body: Vec<Pos2> = [
                (0.26, 0.46),
                (0.26, 0.66),
                (0.16, 0.74),
                (0.84, 0.74),
                (0.74, 0.66),
                (0.74, 0.46),
            ]
            .iter()
            .map(|(x, y)| rot(at(r, *x, *y)))
            .collect();
            p.add(Shape::line(body, s));
            // Quả lắc chuông lệch ngược chiều một chút.
            let clap = rotate(at(r, 0.5, 0.84), pivot, -a * 0.6);
            p.add(Shape::line(
                vec![
                    clap - vec2(r.width() * 0.06, 0.0),
                    clap + vec2(r.width() * 0.06, 0.0),
                ],
                s,
            ));
        }
        Icon::Gear => {
            let c = r.center();
            let a0 = PI * (1.0 - (1.0 - t).powi(3));
            let outer = r.width() * 0.4;
            let inner = r.width() * 0.29;
            let teeth = 8;
            let mut pts = Vec::new();
            for i in 0..teeth * 4 {
                let a = a0 + i as f32 / (teeth * 4) as f32 * TAU;
                let rad = if (i / 2usize).is_multiple_of(2) {
                    outer
                } else {
                    inner
                };
                pts.push(c + vec2(a.cos(), a.sin()) * rad);
            }
            pts.push(pts[0]);
            p.add(Shape::line(pts, s));
            p.circle_stroke(c, r.width() * 0.12, s);
        }
        _ => paint(p, rect, icon, color),
    }
}

/// Nút chỉ có icon, cỡ `size`, kèm tooltip. `selected` tô nền như mục đang chọn.
pub fn button(ui: &mut Ui, icon: Icon, tooltip: &str, selected: bool, enabled: bool) -> Response {
    let size = ui.spacing().interact_size.y.max(28.0);
    let response = ui
        .add_enabled(
            enabled,
            egui::Button::selectable(selected, "").min_size(vec2(size, size)),
        )
        .on_hover_text(tooltip)
        .on_disabled_hover_text(tooltip);
    let color = if enabled {
        ui.style()
            .interact_selectable(&response, selected)
            .fg_stroke
            .color
    } else {
        ui.visuals().weak_text_color()
    };
    let icon_rect = Rect::from_center_size(response.rect.center(), vec2(size * 0.6, size * 0.6));
    paint(ui.painter(), icon_rect, icon, color);
    response
}

/// Mục điều hướng của thanh bên thu gọn: ô vuông 44 px, icon 24 px cùng màu với [`nav_item`]
/// (xám khi thường, xanh khi đang chọn) để thu gọn/mở rộng không đổi màu icon.
pub fn nav_icon(ui: &mut Ui, icon: Icon, tooltip: &str, selected: bool, anim: f32) -> Response {
    use crate::vs;
    let (rect, response) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
    let response = response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered() || response.has_focus();
        let fill = if selected {
            Some(vs::ACCENT_SOFT)
        } else if hovered {
            Some(vs::BG)
        } else {
            None
        };
        if let Some(fill) = fill {
            ui.painter().rect_filled(rect, vs::R_SM, fill);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                vs::R_SM,
                Stroke::new(2.0, vs::RING),
                egui::StrokeKind::Inside,
            );
        }
        let color = if selected { vs::RING } else { vs::MUTED_FG };
        let icon_rect = Rect::from_center_size(rect.center(), vec2(24.0, 24.0));
        paint_animated(ui.painter(), icon_rect, icon, color, anim);
    }
    response
}

/// Chữ của huy hiệu số (nằm trong thư viện để kiểm thử cùng lần đồng bộ số chưa đọc).
pub use feco_launcher::library::badge_text;

/// Vẽ huy hiệu số ở góc trên bên phải của `rect` (icon ở thanh bên thu gọn).
pub fn badge(ui: &Ui, rect: Rect, n: usize, fill: Color32) {
    let Some(text) = badge_text(n) else {
        return;
    };
    let font = egui::FontId::proportional(9.5);
    let galley = ui.painter().layout_no_wrap(text, font, Color32::WHITE);
    let h = 14.0;
    let w = (galley.size().x + 7.0).max(h);
    let center = pos2(rect.right() - w / 2.0 + 2.0, rect.top() + h / 2.0 - 2.0);
    let pill = Rect::from_center_size(center, vec2(w, h));
    ui.painter().rect_filled(pill, h / 2.0, fill);
    ui.painter()
        .galley(center - galley.size() / 2.0, galley, Color32::WHITE);
}

/// Nút hành động chính: nền `fill` (`hover` khi rê chuột), icon và chữ màu `fg`. Bo góc theo
/// `widgets.inactive` của giao diện hiện hành (8 px, hoặc dạng viên thuốc trong thẻ app).
pub fn filled(
    ui: &mut Ui,
    icon: Option<Icon>,
    text: &str,
    [fill, hover, fg]: [Color32; 3],
    enabled: bool,
    min_width: f32,
) -> Response {
    let h = ui.spacing().interact_size.y.max(28.0);
    let icon_side = if icon.is_some() { h * 0.5 } else { 0.0 };
    let galley =
        egui::WidgetText::from(egui::RichText::new(text).color(fg).font(crate::bold(14.0)))
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Button,
            );
    let content = if icon.is_some() {
        12.0 + icon_side + 6.0 + galley.size().x + 14.0
    } else {
        // Nút chữ dạng viên thuốc: rộng tối thiểu 72 px (bố cục kiểu kho ứng dụng).
        (galley.size().x + 32.0).max(72.0)
    };
    let width = content.max(min_width);
    // Nút rộng hơn nội dung: canh giữa icon và chữ.
    let inset = (width - content) / 2.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, h), sense);
    if ui.is_rect_visible(rect) {
        let radius = ui.visuals().widgets.inactive.corner_radius;
        let mut bg = fill;
        let mut color = fg;
        if !enabled {
            bg = bg.gamma_multiply(0.45);
            color = color.gamma_multiply(0.7);
        } else if response.hovered() {
            bg = hover;
        }
        ui.painter().rect_filled(rect, radius, bg);
        let icon_rect = Rect::from_center_size(
            pos2(
                rect.left() + inset + 12.0 + icon_side / 2.0,
                rect.center().y,
            ),
            vec2(icon_side, icon_side),
        );
        let pos = match icon {
            Some(icon) => {
                paint(ui.painter(), icon_rect, icon, color);
                pos2(
                    icon_rect.right() + 6.0,
                    rect.center().y - galley.size().y / 2.0,
                )
            }
            None => rect.center() - galley.size() / 2.0,
        };
        ui.painter().galley(pos, galley, color);
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Mục ở thanh bên: icon, tên, và huy hiệu số ở bên phải (bản cập nhật, tin chưa đọc). Mục đang
/// chọn có nền cam nhạt và icon cam (design system VietSoft).
pub fn nav_item(
    ui: &mut Ui,
    icon: Icon,
    text: &str,
    selected: bool,
    width: f32,
    count: usize,
    anim: f32,
) -> Response {
    use crate::vs;
    // Mục menu cao 44 px (vùng bấm khuyến nghị), icon 24 px, chữ 16 px.
    let h = 44.0;
    let icon_side = 24.0;
    let pad = 12.0 + icon_side + 14.0;
    let badge = badge_text(count).map(|n| {
        ui.painter()
            .layout_no_wrap(n, crate::bold(12.0), Color32::WHITE)
    });
    let badge_w = badge
        .as_ref()
        .map_or(0.0, |g| (g.size().x + 12.0).max(20.0) + 8.0);
    let font = if selected {
        crate::bold(16.0)
    } else {
        egui::FontId::proportional(16.0)
    };
    let galley = egui::WidgetText::from(egui::RichText::new(text).font(font)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        (width - pad - badge_w - 8.0).max(0.0),
        egui::TextStyle::Button,
    );
    let (rect, response) = ui.allocate_exact_size(vec2(width, h), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered() || response.has_focus();
        let fill = if selected {
            Some(vs::ACCENT_SOFT)
        } else if hovered {
            Some(vs::BG)
        } else {
            None
        };
        if let Some(fill) = fill {
            ui.painter().rect_filled(rect, vs::R_SM, fill);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                vs::R_SM,
                Stroke::new(2.0, vs::RING),
                egui::StrokeKind::Inside,
            );
        }
        let icon_rect = Rect::from_center_size(
            pos2(rect.left() + 12.0 + icon_side / 2.0, rect.center().y),
            vec2(icon_side, icon_side),
        );
        let icon_color = if selected { vs::RING } else { vs::MUTED_FG };
        paint_animated(ui.painter(), icon_rect, icon, icon_color, anim);
        let text_color = if selected { vs::HEADING } else { vs::FG };
        let text_pos = pos2(rect.left() + pad, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(text_pos, galley, text_color);
        if let Some(g) = badge {
            let w = (g.size().x + 12.0).max(20.0);
            let pill = Rect::from_center_size(
                pos2(rect.right() - 8.0 - w / 2.0, rect.center().y),
                vec2(w, 20.0),
            );
            ui.painter().rect_filled(pill, 10.0, vs::ACCENT);
            ui.painter()
                .galley(pill.center() - g.size() / 2.0, g, vs::ON_ACCENT);
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scenario "Huy hiệu thông báo": 12 thông báo chưa đọc thì huy hiệu ghi "9+".
    #[test]
    fn badge_counts() {
        assert_eq!(badge_text(0), None);
        assert_eq!(badge_text(3).as_deref(), Some("3"));
        assert_eq!(badge_text(9).as_deref(), Some("9"));
        assert_eq!(badge_text(12).as_deref(), Some("9+"));
    }

    /// Chuyển động khi bấm: ở mọi thời điểm, mọi icon vẫn vẽ ra hình và không ra ngoài ô quá vài
    /// điểm ảnh (lưới nảy, chuông lắc, mũi tên rơi).
    #[test]
    fn animated_icons_stay_near_their_box() {
        // Quyển sách: bắt đầu và kết thúc ở góc đứng yên, giữa chừng có lúc thẳng đứng và lúc
        // tựa hẳn sang trái.
        assert!((book_angle(0.0) - BOOK_REST).abs() < 1e-5);
        assert!((book_angle(1.0) - BOOK_REST).abs() < 1e-5);
        assert_eq!(book_angle(0.3), 0.0);
        assert!((book_angle(0.6) - BOOK_LEAN).abs() < 1e-5);
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(24.0, 24.0));
        for icon in Icon::ALL {
            for t in [0.0, 0.1, 0.25, 0.5, 0.75, 0.99, 1.0] {
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    paint_animated(ui.painter(), rect, icon, Color32::RED, t)
                });
                out.textures_delta.clear();
                assert!(!out.shapes.is_empty(), "{icon:?} t={t} không vẽ gì");
                for clipped in &out.shapes {
                    let bounds = clipped.shape.visual_bounding_rect();
                    assert!(
                        rect.expand(7.0).contains_rect(bounds),
                        "{icon:?} t={t} vẽ ra ngoài ô: {bounds:?}"
                    );
                }
            }
        }
        assert!((ease_out_back(1.0) - 1.0).abs() < 1e-5);
        assert_eq!(wobble(1.0, 3.0), 0.0);
    }

    /// Mọi icon vẽ được, tạo hình trong ô và theo đúng màu được truyền vào.
    #[test]
    fn every_icon_paints_inside_its_box() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(24.0, 24.0));
        for icon in Icon::ALL {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                paint(ui.painter(), rect, icon, Color32::RED)
            });
            out.textures_delta.clear();
            assert!(!out.shapes.is_empty(), "{icon:?} không vẽ gì");
            for clipped in &out.shapes {
                let bounds = clipped.shape.visual_bounding_rect();
                assert!(
                    rect.expand(3.0).contains_rect(bounds),
                    "{icon:?} vẽ ra ngoài ô: {bounds:?}"
                );
            }
        }
    }
}
