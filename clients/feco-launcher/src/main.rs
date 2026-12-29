//! Giao diện VietLauncher (egui). Mọi logic nằm trong thư viện `feco_launcher`; tệp này chỉ vẽ
//! giao diện và chạy các thao tác trên một runtime tokio riêng để giao diện không bị treo.
//!
//! Bố cục: thanh bên (Thư viện, Cửa hàng, Tin nhắn, Thông báo, Cài đặt, tài khoản) và vùng chính. Thư viện
//! và Cửa hàng xem theo lưới hoặc danh sách, có tìm, lọc nhóm, sắp xếp; cài đặt giao diện lưu
//! trong `settings.json` (spec launcher của thay đổi improve-launcher-experience).
//!
//! Cài đặt và trang chi tiết app mở trong cửa sổ riêng của hệ điều hành; nút công cụ dùng icon
//! kèm tooltip; ô lưới cùng kích thước (thay đổi launcher-windows-and-web-profile).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod icons;
mod vs;

use eframe::egui;
use feco_launcher::auth::{
    Auth, AuthError, KeyringStore, LicenseError, PurchaseError, Session, UpcomingApp, WalletInfo,
};
use feco_launcher::broker::{Broker, Issuer};
use feco_launcher::chat::{self, ChatError, Conversation, Due, Message, Thread};
use feco_launcher::i18n::{self, t, tf, Language};
use feco_launcher::launch::{command, LaunchEnv};
use feco_launcher::library::{self, SortKey};
use feco_launcher::prefs::{Layout, Prefs, StartPage, TileSize};
use feco_launcher::{
    AppStatus, CatalogEntry, Config, Launcher, LauncherError, MyApp, Paths, TrustedRoot,
    ISOLATION_NOTICE,
};
use icons::Icon;
use jiff::Timestamp;
use std::future::Future;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// Đồng bộ lại mỗi giờ khi có mạng (thu hồi tới launcher trong 1 giờ), mỗi 5 phút khi ngoại tuyến.
const SYNC_ONLINE: Duration = Duration::from_secs(60 * 60);
const SYNC_OFFLINE: Duration = Duration::from_secs(5 * 60);

/// Thời điểm tiến trình bắt đầu, để đo thời gian khởi động (tasks.md 15.2).
static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// Logo của VietLauncher (assets/logos), nhúng trong tệp chạy.
const LAUNCHER_LOGO: &[u8] = include_bytes!("../../../assets/logos/f-launcher-256.png");

/// Ảnh PNG giải mã thành RGBA 8 bit: (rộng, cao, điểm ảnh). Ảnh lớn hơn
/// [`feco_tuf::repo::MAX_ICON_PX`] mỗi chiều bị bỏ qua (logo khai kích thước khổng lồ làm cạn bộ
/// nhớ khi khởi động).
fn decode_png(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    const MAX_PX: u32 = feco_tuf::repo::MAX_ICON_PX;
    let limits = png::Limits {
        bytes: 16 * 1024 * 1024,
    };
    let mut decoder = png::Decoder::new_with_limits(std::io::Cursor::new(bytes), limits);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let (width, height) = reader.info().size();
    if !(1..=MAX_PX).contains(&width) || !(1..=MAX_PX).contains(&height) {
        return None;
    }
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let px = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => px.to_vec(),
        png::ColorType::Rgb => px.chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => px
            .chunks(2)
            .flat_map(|c| [c[0], c[0], c[0], c[1]])
            .collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    (rgba.len() == (info.width * info.height * 4) as usize).then_some((
        info.width,
        info.height,
        rgba,
    ))
}

/// Biểu tượng cửa sổ (thanh tác vụ, Alt+Tab) từ logo VietLauncher.
fn window_icon() -> Option<Arc<egui::IconData>> {
    let (width, height, rgba) = decode_png(LAUNCHER_LOGO)?;
    Some(Arc::new(egui::IconData {
        rgba,
        width,
        height,
    }))
}

/// Ảnh logo theo mã app (PNG). Logo app lấy từ metadata TUF đã ký khi đồng bộ.
fn icon_sources() -> &'static std::sync::Mutex<std::collections::HashMap<String, Arc<Vec<u8>>>> {
    static SOURCES: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, Arc<Vec<u8>>>>,
    > = std::sync::OnceLock::new();
    SOURCES.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        m.insert("f-launcher".to_owned(), Arc::new(LAUNCHER_LOGO.to_vec()));
        std::sync::Mutex::new(m)
    })
}

/// Ghi nhận logo của các app trong danh mục (base64 trong metadata TUF).
fn register_icons(entries: &[CatalogEntry]) {
    use base64::Engine;
    let mut sources = icon_sources().lock().expect("khóa");
    for e in entries {
        if sources.contains_key(&e.app) {
            continue;
        }
        if let Some(bytes) = e
            .info
            .icon
            .as_deref()
            .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
        {
            sources.insert(e.app.clone(), Arc::new(bytes));
        }
    }
}

/// Texture logo của app (giải mã một lần, giữ trong bộ nhớ của egui).
fn icon_texture(ctx: &egui::Context, app_id: &str) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("app-icon", app_id));
    if let Some(cached) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return cached;
    }
    let bytes = icon_sources().lock().expect("khóa").get(app_id).cloned()?;
    let texture = decode_png(&bytes).map(|(w, h, rgba)| {
        let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        ctx.load_texture(
            format!("app-icon-{app_id}"),
            image,
            egui::TextureOptions::LINEAR,
        )
    });
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

fn main() -> eframe::Result {
    STARTED.get_or_init(Instant::now);
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("VietLauncher: {e}");
            // Bản phát hành không có cửa sổ console: hiện lỗi thay vì thoát im lặng.
            show_startup_error(e);
            std::process::exit(2);
        }
    };
    // Cài bản VietLauncher đã tải xong (thay đổi launcher-self-update, design S3) rồi chạy bản mới.
    if let Ok(exe) = std::env::current_exe() {
        let dir = Paths::new(&config.data_dir).self_update();
        match feco_launcher::selfupdate::apply_pending(&dir, &exe, env!("CARGO_PKG_VERSION")) {
            Ok(Some(version)) => {
                eprintln!("đã cài VietLauncher {version}, đang chạy bản mới");
                match std::process::Command::new(&exe)
                    .args(std::env::args_os().skip(1))
                    .spawn()
                {
                    Ok(_) => std::process::exit(0),
                    Err(e) => eprintln!("không chạy được bản mới: {e}"),
                }
            }
            Ok(None) => {}
            Err(e) => eprintln!("không cài được bản VietLauncher mới (vẫn dùng bản cũ): {e}"),
        }
    }
    // Mở từ đường dẫn web `vn.feco.launcher://store/{id}` (thay đổi launcher-open-from-web): VietLauncher
    // đang chạy thì chuyển mã app cho nó rồi thoát, không mở cửa sổ thứ hai.
    let link = feco_launcher::deeplink::from_args(std::env::args_os().skip(1));
    if let Some(id) = &link {
        if feco_launcher::deeplink::forward(id) {
            std::process::exit(0);
        }
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("VietLauncher")
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([720.0, 480.0])
        // Không dùng thanh tiêu đề của hệ điều hành: header của app là thanh tiêu đề (kéo để di
        // chuyển, nút thu nhỏ/phóng to/đóng, kéo mép để đổi cỡ).
        .with_decorations(false)
        .with_resizable(true);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    // Cửa sổ chính xuất hiện ở giữa màn hình.
    let options = window_options(viewport);
    eframe::run_native(
        "VietLauncher",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx)?;
            // Lỗi lúc mở (ví dụ root.json hỏng) hiện trong cửa sổ, không thoát im lặng.
            let app: Box<dyn eframe::App> =
                match LauncherApp::new(cc.egui_ctx.clone(), config, link) {
                    Ok(app) => Box::new(app),
                    Err(e) => {
                        eprintln!("VietLauncher: {e}");
                        Box::new(StartupError(e))
                    }
                };
            Ok(app)
        }),
    )
}

/// Cửa sổ báo lỗi khởi động. Bản phát hành chạy không có console (`windows_subsystem`), nên
/// thiếu cấu hình mà chỉ in ra stderr thì người dùng không thấy gì.
struct StartupError(String);

impl eframe::App for StartupError {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading(t("VietLauncher không khởi động được"));
            ui.add_space(8.0);
            ui.label(self.0.as_str());
            ui.add_space(8.0);
            ui.label(t(
                "Bản VietLauncher này thiếu cấu hình. Hãy tải bản mới, hoặc báo cho quản trị viên.",
            ));
        });
    }
}

/// Tùy chọn cửa sổ, ở giữa màn hình. Windows: chỉ khởi động DX12 (gồm WARP, trình vẽ phần mềm
/// của Windows). Khởi động Vulkan nạp driver Vulkan của Intel (igvk64.dll), driver cũ làm sập
/// cả chương trình trước khi có cửa sổ (0xC0000005, không có thông báo nào); GL cũng vậy với
/// ig9icd64.dll. VietBuilder gặp và sửa cùng lỗi (#196, #394). `WGPU_BACKEND` vẫn chọn được
/// backend khác. Trình biên dịch shader DX12 là FXC có sẵn trong Windows, trừ khi
/// `WGPU_DX12_COMPILER` chọn khác (DXC lấy từ PATH có thể thiếu dxil.dll, VietBuilder #522).
fn window_options(viewport: egui::ViewportBuilder) -> eframe::NativeOptions {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    #[cfg(windows)]
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = windows_backends(eframe::wgpu::Backends::from_env());
        setup
            .instance_descriptor
            .backend_options
            .dx12
            .shader_compiler =
            eframe::wgpu::Dx12Compiler::from_env().unwrap_or(eframe::wgpu::Dx12Compiler::Fxc);
    }
    options
}

/// Windows: backend đồ họa được khởi động. `WGPU_BACKEND` quyết định khi có; mặc định chỉ DX12.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn windows_backends(from_env: Option<eframe::wgpu::Backends>) -> eframe::wgpu::Backends {
    from_env.unwrap_or(eframe::wgpu::Backends::DX12)
}

/// Mở cửa sổ [`StartupError`] trước khi có cửa sổ chính (lỗi cấu hình), chờ người dùng đóng.
fn show_startup_error(message: String) {
    let options = window_options(
        egui::ViewportBuilder::default()
            .with_title("VietLauncher")
            .with_inner_size([560.0, 240.0]),
    );
    let shown = eframe::run_native(
        "VietLauncher",
        options,
        Box::new(move |cc| {
            // Không có phông hệ thống thì vẫn hiện lỗi bằng phông mặc định của egui.
            let _ = install_fonts(&cc.egui_ctx);
            Ok(Box::new(StartupError(message)))
        }),
    );
    if let Err(e) = shown {
        eprintln!("VietLauncher: không mở được cửa sổ báo lỗi: {e}");
    }
}

/// Họ phông đậm cho tiêu đề (design system VietSoft: tiêu đề, nút, tên app).
const BOLD_FAMILY: &str = "bold";

/// Phông Inter (SIL OFL 1.1, `assets/fonts/inter`), phông chữ của design system VietSoft, nhúng vào
/// chương trình: ba tập con Latin, Latin mở rộng và tiếng Việt của độ đậm 400 và 700 (chuyển từ
/// `woff2` sang `ttf` vì egui chỉ đọc `ttf`/`otf`).
const INTER_REGULAR: [(&str, &[u8]); 3] = [
    (
        "inter-400-latin",
        include_bytes!("../../../assets/fonts/inter/inter-latin-400-normal.ttf"),
    ),
    (
        "inter-400-latin-ext",
        include_bytes!("../../../assets/fonts/inter/inter-latin-ext-400-normal.ttf"),
    ),
    (
        "inter-400-vietnamese",
        include_bytes!("../../../assets/fonts/inter/inter-vietnamese-400-normal.ttf"),
    ),
];
const INTER_BOLD: [(&str, &[u8]); 3] = [
    (
        "inter-700-latin",
        include_bytes!("../../../assets/fonts/inter/inter-latin-700-normal.ttf"),
    ),
    (
        "inter-700-latin-ext",
        include_bytes!("../../../assets/fonts/inter/inter-latin-ext-700-normal.ttf"),
    ),
    (
        "inter-700-vietnamese",
        include_bytes!("../../../assets/fonts/inter/inter-vietnamese-700-normal.ttf"),
    ),
];

/// Bộ phông của launcher: Inter (nhúng sẵn) trước, rồi phông hệ thống làm dự phòng cho ký tự Inter
/// không có (ví dụ chữ Nhật, mũi tên). `custom` là phông người dùng chỉ định
/// (`FECO_LAUNCHER_FONT`), đứng trước Inter.
/// Độ cao phần trên chữ (ascent, bảng `hhea`) theo em của phông TrueType/OpenType, kể cả tập
/// phông `.ttc` (phông đầu tiên). `None` nếu không đọc được.
fn font_ascent(bytes: &[u8]) -> Option<f32> {
    let u16_at = |o: usize| Some(u16::from_be_bytes([*bytes.get(o)?, *bytes.get(o + 1)?]));
    let u32_at = |o: usize| {
        Some(u32::from_be_bytes([
            *bytes.get(o)?,
            *bytes.get(o + 1)?,
            *bytes.get(o + 2)?,
            *bytes.get(o + 3)?,
        ]))
    };
    let dir = if bytes.get(0..4)? == b"ttcf" {
        u32_at(12)? as usize
    } else {
        0
    };
    let tables = u16_at(dir + 4)? as usize;
    let mut head = None;
    let mut hhea = None;
    for i in 0..tables {
        let rec = dir + 12 + i * 16;
        let tag = bytes.get(rec..rec + 4)?;
        let offset = u32_at(rec + 8)? as usize;
        match tag {
            b"head" => head = Some(offset),
            b"hhea" => hhea = Some(offset),
            _ => {}
        }
    }
    let upem = f32::from(u16_at(head? + 18)?);
    let ascent = f32::from(u16_at(hhea? + 4)? as i16);
    (upem > 0.0).then_some(ascent / upem)
}

/// Phông dự phòng (phông hệ thống, phông tiếng Nhật): dịch chữ xuống cho cùng đường chân chữ với
/// Inter. egui đặt đường chân chữ theo ascent của từng phông, nên phông có ascent nhỏ hơn Inter
/// (Yu Gothic 0,88 em so với 0,97 em) bị nhô lên trên dòng.
/// `extra`: dịch thêm (em), cho chữ CJK vốn canh giữa khung chữ nên trông cao hơn chữ Latin.
fn fallback_font(bytes: Vec<u8>, extra: f32) -> egui::FontData {
    let shift = baseline_shift(&bytes, extra);
    let mut data = egui::FontData::from_owned(bytes);
    data.tweak.y_offset_factor = shift;
    data
}

/// Như [`fallback_font`], cho phông nhúng sẵn.
fn fallback_static(bytes: &'static [u8], extra: f32) -> egui::FontData {
    let mut data = egui::FontData::from_static(bytes);
    data.tweak.y_offset_factor = baseline_shift(bytes, extra);
    data
}

/// Độ dịch xuống (em) để phông có cùng đường chân chữ với Inter.
fn baseline_shift(bytes: &[u8], extra: f32) -> f32 {
    let inter = font_ascent(INTER_REGULAR[0].1).unwrap_or(0.969);
    let own = font_ascent(bytes).unwrap_or(inter);
    inter - own + extra
}

/// Noto Sans JP (SIL OFL 1.1, `assets/fonts/noto-sans-jp`), phông chữ Nhật nhúng sẵn: chữ Nhật giống
/// nhau trên mọi máy, không phụ thuộc Yu Gothic hay Meiryo của hệ điều hành.
const NOTO_JP_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/noto-sans-jp/NotoSansJP-Regular.ttf");
const NOTO_JP_BOLD: &[u8] =
    include_bytes!("../../../assets/fonts/noto-sans-jp/NotoSansJP-Bold.ttf");

/// Dịch thêm cho phông tiếng Nhật (đo trên Yu Gothic cạnh Inter ở cỡ 13–15 px).
const CJK_SHIFT: f32 = 0.05;

fn font_definitions(
    custom: Option<Vec<u8>>,
    system: Option<Vec<u8>>,
    japanese: Option<Vec<u8>>,
    japanese_bold: Option<Vec<u8>>,
) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::empty();
    let add = |fonts: &mut egui::FontDefinitions, name: &str, data: egui::FontData| {
        fonts.font_data.insert(name.into(), Arc::new(data));
        name.to_owned()
    };
    let mut regular: Vec<String> = Vec::new();
    if let Some(bytes) = custom {
        regular.push(add(&mut fonts, "custom", egui::FontData::from_owned(bytes)));
    }
    for (name, bytes) in INTER_REGULAR {
        regular.push(add(&mut fonts, name, egui::FontData::from_static(bytes)));
    }
    let mut fallback: Vec<String> = Vec::new();
    if let Some(bytes) = system {
        fallback.push(add(&mut fonts, "ui", fallback_font(bytes, 0.0)));
    }
    // Chữ Nhật: phông người dùng chỉ định (FECO_LAUNCHER_JA_FONT) nếu có, không thì Noto Sans JP.
    let ja = match japanese {
        Some(bytes) => fallback_font(bytes, CJK_SHIFT),
        None => fallback_static(NOTO_JP_REGULAR, CJK_SHIFT),
    };
    fallback.push(add(&mut fonts, "ja", ja));
    let mut bold: Vec<String> = INTER_BOLD
        .iter()
        .map(|(name, bytes)| add(&mut fonts, name, egui::FontData::from_static(bytes)))
        .collect();
    // Chữ Nhật in đậm: phông đậm của hệ điều hành (Yu Gothic Bold), trước phông thường.
    let ja_bold = match japanese_bold {
        Some(bytes) => fallback_font(bytes, CJK_SHIFT),
        None => fallback_static(NOTO_JP_BOLD, CJK_SHIFT),
    };
    bold.push(add(&mut fonts, "ja-bold", ja_bold));
    regular.extend(fallback.iter().cloned());
    bold.extend(regular.iter().cloned());
    // Chữ đơn cách (mã, đường dẫn): phông hệ thống trước nếu có.
    let mut mono = fallback;
    mono.extend(regular.iter().cloned());
    fonts
        .families
        .insert(egui::FontFamily::Name(BOLD_FAMILY.into()), bold);
    fonts
        .families
        .insert(egui::FontFamily::Proportional, regular);
    fonts.families.insert(egui::FontFamily::Monospace, mono);
    fonts
}

/// Nạp phông: Inter nhúng sẵn, phông hệ thống (có dấu tiếng Việt) và phông tiếng Nhật làm dự phòng.
fn install_fonts(ctx: &egui::Context) -> Result<(), String> {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let custom = std::env::var("FECO_LAUNCHER_FONT")
        .ok()
        .and_then(|p| std::fs::read(p).ok());
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    for name in ["segoeui.ttf", "arial.ttf", "tahoma.ttf"] {
        candidates.push(std::path::Path::new(&windir).join("Fonts").join(name));
    }
    for p in [
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/Library/Fonts/Arial Unicode.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    ] {
        candidates.push(p.into());
    }
    let system = candidates.iter().find_map(|p| std::fs::read(p).ok());
    // Chữ tiếng Nhật: Noto Sans JP nhúng sẵn; `FECO_LAUNCHER_JA_FONT` thay được bản thường.
    let japanese = std::env::var("FECO_LAUNCHER_JA_FONT")
        .ok()
        .and_then(|p| std::fs::read(p).ok());
    ctx.set_fonts(font_definitions(custom, system, japanese, None));
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SignIn {
    Unknown,
    SignedOut,
    SignedIn,
    /// Có phiên đã lưu nhưng chưa xác nhận được vì ngoại tuyến.
    Offline,
}

/// Phiên đăng nhập, dùng chung giữa giao diện và API cục bộ.
struct Identity {
    auth: Auth,
    session: tokio::sync::Mutex<Option<Session>>,
    sign_in: std::sync::Mutex<SignIn>,
}

impl Identity {
    fn set(&self, s: SignIn) {
        *self.sign_in.lock().expect("khóa") = s;
    }

    /// Access token còn hạn (tự làm mới bằng refresh token khi cần).
    async fn access_token(&self) -> Result<String, AuthError> {
        let mut session = self.session.lock().await;
        if let Some(s) = session.as_ref().filter(|s| s.is_fresh(Timestamp::now())) {
            return Ok(s.access_token.clone());
        }
        match self.auth.restore().await? {
            Some(s) => {
                let token = s.access_token.clone();
                *session = Some(s);
                self.set(SignIn::SignedIn);
                Ok(token)
            }
            None => {
                self.set(SignIn::SignedOut);
                Err(AuthError::Expired)
            }
        }
    }
}

struct Shared {
    /// Trung tâm thông báo (lấy từ máy chủ khi đồng bộ).
    notifications: std::sync::Mutex<Vec<feco_launcher::auth::Notification>>,
    /// Ví V-Coin của người đang đăng nhập (fcoin-wallet-and-marketplace).
    wallet: std::sync::Mutex<Option<WalletInfo>>,
    /// Giá V-Coin của app có giá (danh mục công khai).
    prices: std::sync::Mutex<std::collections::HashMap<String, i64>>,
    /// V-Coin có bật trên máy chủ (hide-fcoin); `false` tới khi hỏi được `/v1/catalog`.
    fcoin: std::sync::atomic::AtomicBool,
    /// Local AI có hiện trên máy chủ (hide-local-ai-and-binhai); `false` tới khi hỏi được
    /// `/v1/catalog`. Khi ẩn: không có mục "AI cho app", app con luôn dùng AI đám mây.
    local_ai_shown: std::sync::atomic::AtomicBool,
    /// Giá bằng ₫ của app có giá (vnd-prices-and-device-licenses).
    prices_vnd: std::sync::Mutex<std::collections::HashMap<String, i64>>,
    /// Mã máy này (giấy phép cài theo máy); `None` khi không đọc được.
    device: Option<String>,
    config: Config,
    launcher: tokio::sync::Mutex<Launcher>,
    identity: Arc<Identity>,
    broker: Broker,
    broker_url: String,
    /// AI tại chỗ cho app con (spec local-ai) và địa chỉ proxy của nó (`None` khi không mở được).
    local_ai: feco_launcher::local_ai::LocalAi,
    local_ai_url: Option<String>,
    /// Phiên bản người dùng đã "Bỏ qua bản này" (bản sao của `prefs.skipped_updates` cho việc chạy
    /// nền: cập nhật tất cả, tự cập nhật; thay đổi app-update-notices design U4).
    skipped: std::sync::Mutex<std::collections::BTreeMap<String, String>>,
    /// App đang chạy (số tiến trình mở từ launcher): không chuyển phiên bản khi app đang chạy
    /// (thay đổi repo-linked-submission, scenario "App đang chạy").
    running: std::sync::Mutex<std::collections::BTreeMap<String, usize>>,
    /// Một app vừa đóng: kiểm tra lại việc chuyển phiên bản đang chờ.
    app_exited: std::sync::atomic::AtomicBool,
}

#[derive(Clone, Default)]
struct View {
    online: bool,
    /// Metadata phân phối bị từ chối dù kết nối được máy chủ (distribution-upkeep-and-real-email).
    distribution_error: Option<&'static str>,
    /// Bản VietLauncher đã tải, chờ khởi động lại để cài (launcher-self-update).
    self_update_ready: Option<String>,
    my_apps: Vec<MyApp>,
    catalog: Vec<CatalogEntry>,
    auto_update: bool,
    user: Option<String>,
    /// Vai trò nền tảng (platform-roles).
    role: Option<feco_launcher::auth::AccountRole>,
    sign_in: Option<SignIn>,
    last_sync: Option<Timestamp>,
    notifications: Vec<feco_launcher::auth::Notification>,
    wallet: Option<WalletInfo>,
    prices: std::collections::HashMap<String, i64>,
    /// V-Coin có bật trên máy chủ (hide-fcoin): `false` thì ẩn ví, giá, nút Mua.
    fcoin: bool,
    /// Giá bằng ₫ của app có giá.
    prices_vnd: std::collections::HashMap<String, i64>,
    /// App đã cài không có giấy phép hợp lệ cho máy này.
    unlicensed: std::collections::BTreeSet<String>,
    /// Trạng thái có từ trước giấy phép theo máy (chưa ghi mã máy): đăng nhập để kích hoạt.
    legacy: bool,
    /// AI tại chỗ: trạng thái, phần cứng, số lượt theo app (spec local-ai).
    ai_status: feco_launcher::local_ai::Status,
    ai_hardware: feco_launcher::local_ai::Hardware,
    ai_usage: Vec<(String, u64)>,
    /// Đang chọn chạy AI trên máy này (thay đổi ai-cloud-or-local).
    ai_local: bool,
    /// Phần mềm sắp ra mắt (launcher-store-sync).
    upcoming: Vec<UpcomingApp>,
    /// App đã phát hành nhưng chưa có bản cho máy này (store-other-platforms): chỉ để hiện.
    elsewhere: Vec<CatalogEntry>,
    /// Mô hình Local AI đã cài, để chọn trong Cài đặt (thay đổi local-ai-model-choice).
    ai_models: Vec<feco_launcher::local_ai::ModelChoice>,
    /// Local AI có hiện (hide-local-ai-and-binhai): `false` thì ẩn mục "AI cho app".
    ai_shown: bool,
}

impl View {
    /// App trong Cửa hàng theo mã, kể cả app chưa có bản cho máy này.
    fn store_entry(&self, app: &str) -> Option<&CatalogEntry> {
        self.catalog
            .iter()
            .chain(&self.elsewhere)
            .find(|e| e.app == app)
    }
}

async fn snapshot(shared: &Shared) -> View {
    let l = shared.launcher.lock().await;
    // Gói Local AI đã cài (và chưa bị thu hồi) là bản hiện tại của app `veco-local-ai`; gói mô
    // hình là app `veco-local-ai-<mô hình>` (thay đổi local-ai-model-choice).
    let dir = |app: &str| {
        l.prepare_launch(app)
            .ok()
            .filter(|p| p.web_url.is_none())
            .map(|p| p.working_dir)
    };
    let model_dirs = l
        .installed()
        .into_iter()
        .map(|(a, _)| a)
        .filter(|a| a.starts_with(feco_launcher::local_ai::MODEL_APP_PREFIX))
        .filter_map(|a| dir(&a))
        .collect();
    shared
        .local_ai
        .set_bundles(dir(feco_launcher::local_ai::APP_ID), model_dirs);
    let catalog: Vec<_> = l.catalog_latest().into_iter().cloned().collect();
    // Bỏ phần mềm đã ra mắt (đã có trong danh mục TUF), launch-upcoming-app D6.
    let elsewhere: Vec<_> = l.other_platforms().into_iter().cloned().collect();
    let released: Vec<_> = catalog.iter().chain(&elsewhere).cloned().collect();
    let upcoming = library::not_yet_released(&l.state().upcoming, &released);
    View {
        online: l.is_online(),
        distribution_error: l.distribution_error(),
        self_update_ready: l.pending_self_update(),
        my_apps: l.my_apps(),
        catalog,
        auto_update: l.state().auto_update,
        user: l.state().user_name.clone(),
        role: l.state().account_role.clone(),
        sign_in: Some(*shared.identity.sign_in.lock().expect("khóa")),
        last_sync: l.state().last_sync,
        notifications: shared.notifications.lock().expect("khóa").clone(),
        wallet: shared.wallet.lock().expect("khóa").clone(),
        prices: shared.prices.lock().expect("khóa").clone(),
        fcoin: shared.fcoin.load(std::sync::atomic::Ordering::Relaxed),
        prices_vnd: shared.prices_vnd.lock().expect("khóa").clone(),
        unlicensed: match &shared.device {
            Some(d) => l.unlicensed(d).into_iter().collect(),
            None => l.installed().into_iter().map(|(a, _)| a).collect(),
        },
        legacy: l.machine().is_none(),
        ai_status: shared.local_ai.status(),
        ai_hardware: shared.local_ai.hardware(),
        ai_usage: shared.local_ai.usage(),
        ai_local: shared.local_ai.is_enabled(),
        upcoming,
        elsewhere,
        ai_models: shared.local_ai.models(),
        ai_shown: shared
            .local_ai_shown
            .load(std::sync::atomic::Ordering::Relaxed),
    }
}

/// Nút chính cho app chưa cài (fcoin-wallet-and-marketplace, "Mua app trước khi cài").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Acquire {
    /// Miễn phí hoặc đã mua.
    Install,
    /// App có giá, chưa mua.
    Buy(i64),
    /// App có giá, chưa đăng nhập.
    SignInToBuy(i64),
    /// App có giá, chưa mua, khi V-Coin đang ẩn (hide-fcoin) và chưa có giá bằng ₫.
    NotForSale,
    /// App có giá bằng ₫, chưa mua: mua trên trang V-Store (vnd-prices-and-device-licenses).
    BuyVnd(i64),
    /// Miễn phí hoặc đã mua, nhưng chưa đăng nhập: cài app cần đăng nhập.
    SignInToInstall,
}

fn acquire(view: &View, app: &str) -> Acquire {
    let signed_in = matches!(view.sign_in, Some(SignIn::SignedIn) | Some(SignIn::Offline));
    let price = view
        .wallet
        .as_ref()
        .map(|w| w.price(app))
        .filter(|p| *p > 0)
        .or_else(|| view.prices.get(app).copied())
        .unwrap_or(0);
    let vnd = view.prices_vnd.get(app).copied().unwrap_or(0);
    let install = if signed_in {
        Acquire::Install
    } else {
        Acquire::SignInToInstall
    };
    if price <= 0 && vnd <= 0 {
        return install;
    }
    match &view.wallet {
        Some(w) if w.owns(app) => install,
        _ if view.fcoin && price > 0 && signed_in => Acquire::Buy(price),
        _ if view.fcoin && price > 0 && vnd <= 0 => Acquire::SignInToBuy(price),
        _ if vnd > 0 => Acquire::BuyVnd(vnd),
        _ => Acquire::NotForSale,
    }
}

/// Một bản cập nhật nên gợi ý cho người dùng.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UpdateSuggestion {
    app: String,
    title: String,
    from: String,
    to: String,
    notes: Option<String>,
}

impl UpdateSuggestion {
    fn key(&self) -> String {
        format!("{}@{}", self.app, self.to)
    }
}

/// App đã cài có bản mới hơn trong danh mục, trừ phiên bản người dùng đã bỏ qua.
fn update_suggestions(
    apps: &[MyApp],
    skipped: &std::collections::BTreeMap<String, String>,
) -> Vec<UpdateSuggestion> {
    let mut out: Vec<UpdateSuggestion> = apps
        .iter()
        .filter_map(|a| {
            let u = a.update.as_ref()?;
            if skipped.get(&a.app) == Some(&u.version) {
                return None;
            }
            Some(UpdateSuggestion {
                app: a.app.clone(),
                title: a.title.clone(),
                from: a.version.clone(),
                to: u.version.clone(),
                notes: u.info.release_notes.clone(),
            })
        })
        .collect();
    out.sort_by_key(|a| a.title.to_lowercase());
    out
}

/// Nhãn của một mục quản trị theo khóa máy chủ gửi (khóa lạ thì hiện nguyên khóa).
fn admin_section_label(key: &str) -> &str {
    match key {
        "reviews" => t("Hàng chờ duyệt app"),
        "users" => t("Hỗ trợ người dùng"),
        "orders" => t("Đơn xây app"),
        "refunds" => t("Hoàn tiền"),
        "members" => t("Phân quyền"),
        "wallet" => t("Ví V-Coin"),
        "projects" => t("Dự án phần mềm"),
        "chat-reports" => t("Báo cáo tin nhắn"),
        other => other,
    }
}

/// Số V-Coin còn thiếu để mua (None: đủ).
fn shortfall(balance: i64, price: i64) -> Option<i64> {
    (balance < price).then_some(price - balance)
}

/// "1.250 V-Coin" theo ngôn ngữ giao diện.
fn coins(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let sep = if i18n::language() == Language::Vi {
        '.'
    } else {
        ','
    };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    format!("{}{out} V-Coin", if n < 0 { "-" } else { "" })
}

struct Done {
    result: Result<String, String>,
    view: View,
    synced: bool,
}

/// Kết quả một lời gọi `/v1/chat` chạy nền (không chặn giao diện, không chiếm `busy`).
enum ChatDone {
    Unread(Result<usize, ChatError>),
    Conversations(Result<Vec<Conversation>, ChatError>),
    /// Tin sau mốc `poll_after` của hội thoại (lần tải đầu: mọi tin).
    Messages {
        conversation: String,
        result: Result<Vec<Message>, ChatError>,
    },
    Sent {
        conversation: String,
        /// Nội dung đã gửi (trả lại ô soạn tin khi gửi không được).
        body: String,
        result: Result<Message, ChatError>,
    },
    Read {
        conversation: String,
        result: Result<(), ChatError>,
    },
}

/// Trang Tin nhắn (thay đổi chat-and-source-scan).
#[derive(Default)]
struct ChatState {
    /// Tổng tin chưa đọc (huy hiệu ở thanh bên).
    unread: usize,
    conversations: Vec<Conversation>,
    /// Đã tải danh sách ít nhất một lần.
    listed: bool,
    listing: bool,
    selected: Option<String>,
    thread: Option<Thread>,
    draft: String,
    sending: bool,
    error: Option<String>,
    schedule: chat::Schedule,
}

impl ChatState {
    fn selected_conversation(&self) -> Option<&Conversation> {
        let id = self.selected.as_deref()?;
        self.conversations.iter().find(|c| c.id == id)
    }

    fn has_data(&self) -> bool {
        self.unread > 0 || !self.conversations.is_empty() || self.selected.is_some()
    }

    /// Dòng cuối của hội thoại trong danh sách theo tin mới nhất trong luồng.
    fn touch(&mut self, conversation: &str) {
        let Some(last) = self
            .thread
            .as_ref()
            .filter(|t| t.conversation == conversation)
            .and_then(|t| t.messages.last())
        else {
            return;
        };
        let (body, at) = (last.body.chars().take(120).collect(), last.at.clone());
        if let Some(c) = self.conversations.iter_mut().find(|c| c.id == conversation) {
            c.last_message = Some(body);
            c.last_message_at = at;
        }
    }
}

enum Action {
    Login,
    Logout,
    /// Khởi động lại để cài bản VietLauncher đã tải (launcher-self-update).
    RestartForUpdate,
    Sync,
    AskInstall(Box<CatalogEntry>),
    Install(Box<CatalogEntry>),
    /// Hỏi xác nhận mua app có giá (giá V-Coin).
    AskBuy(Box<CatalogEntry>, i64),
    /// Mua bằng V-Coin rồi cài ngay.
    Buy(Box<CatalogEntry>, i64),
    /// Không gợi ý phiên bản này của app nữa.
    SkipUpdate(String, String),
    Update(String),
    UpdateAll,
    Rollback(String),
    AskUninstall(Box<MyApp>),
    Uninstall(String, bool),
    Open(String),
    OpenLink(String),
    SetAutoUpdate(bool),
    CloseDialog,
    /// Mở cửa sổ chi tiết của app (kèm thứ tự đang hiển thị để chuyển trước/sau).
    ShowDetail(Detail),
    /// Chuyển cửa sổ chi tiết `key` sang app khác trong cùng thứ tự.
    MoveDetail(String),
    CloseDetail,
    /// Mở (hoặc đưa lên trước) cửa sổ Cài đặt.
    OpenSettings,
    /// Thu gọn hoặc mở rộng thanh bên (lưu vào cài đặt).
    ToggleSidebar,
}

/// Độ rộng thanh bên đầy đủ và thu gọn; cửa sổ hẹp hơn [`NARROW_WINDOW`] thì thanh bên thu gọn.
const SIDEBAR_FULL: f32 = 236.0;
// 72: tâm icon (36 px) trùng với icon của thanh bên đầy đủ (lề 12 + 12 + 12), nên lúc thu gọn hay
// mở rộng icon không xê dịch.
const SIDEBAR_COMPACT: f32 = 72.0;
const NARROW_WINDOW: f32 = 840.0;

/// Thanh bên đang thu gọn: người dùng đã chọn, hoặc cửa sổ hẹp (không đổi lựa chọn đã lưu).
fn sidebar_collapsed(saved: bool, window_width: f32) -> bool {
    saved || window_width < NARROW_WINDOW
}

fn sidebar_width(collapsed: bool) -> f32 {
    if collapsed {
        SIDEBAR_COMPACT
    } else {
        SIDEBAR_FULL
    }
}

struct LauncherApp {
    rt: tokio::runtime::Runtime,
    shared: Arc<Shared>,
    tx: mpsc::Sender<Done>,
    rx: mpsc::Receiver<Done>,
    ctx: egui::Context,
    view: View,
    page: Page,
    prefs: Prefs,
    prefs_path: std::path::PathBuf,
    library_filter: Filter,
    store_filter: Filter,
    /// Thư viện chỉ hiện app có bản mới (bộ lọc "Có bản mới").
    updates_only: bool,
    /// Các cửa sổ chi tiết app đang mở.
    /// Trang giới thiệu app đang mở trong vùng chính (thay cho cửa sổ chi tiết riêng).
    detail: Option<Detail>,
    /// Trang giới thiệu vừa mở hoặc vừa chuyển app: khung hình kế tiếp cuộn về đầu trang.
    detail_scroll_top: bool,
    /// Ảnh chụp màn hình theo app (tải khi mở trang giới thiệu).
    shots: std::collections::HashMap<String, Shots>,
    shots_tx: mpsc::Sender<(String, Result<Vec<feco_launcher::shots::Decoded>, String>)>,
    shots_rx: mpsc::Receiver<(String, Result<Vec<feco_launcher::shots::Decoded>, String>)>,
    /// Trình chiếu ở đầu trang Khám phá.
    hero: Hero,
    /// Icon menu vừa bấm và thời điểm bấm (chuyển động riêng của từng icon).
    nav_anim: Option<(Icon, f64)>,
    /// Ảnh đang xem lớn: mã app và vị trí ảnh.
    lightbox: Option<(String, usize)>,
    settings_open: bool,
    /// Cửa sổ hiện hộp thoại xác nhận (cài, gỡ): cửa sổ nơi người dùng bấm nút.
    dialog_viewport: egui::ViewportId,
    busy: Option<String>,
    notice: Option<(bool, String)>,
    /// Thông báo đang hiện dạng toast và lúc nó bắt đầu hiện (để tự ẩn thông báo thường).
    toast_since: Option<(String, Instant)>,
    confirm_install: Option<CatalogEntry>,
    /// Hộp thoại gợi ý cập nhật đang mở.
    update_prompt: bool,
    /// Bản cập nhật đã gợi ý trong phiên này (`app@phiên bản`), để không hỏi lại mỗi lần đồng bộ.
    prompted: std::collections::BTreeSet<String>,
    /// Hộp thoại mua app (app, giá V-Coin).
    confirm_buy: Option<(CatalogEntry, i64)>,
    confirm_uninstall: Option<(MyApp, bool)>,
    next_sync: Instant,
    /// Đã vẽ khung hình đầu tiên.
    probed: bool,
    chat: ChatState,
    chat_tx: mpsc::Sender<ChatDone>,
    chat_rx: mpsc::Receiver<ChatDone>,
    /// App cần mở từ đường dẫn web, chờ danh mục (thay đổi launcher-open-from-web).
    pending_link: Option<String>,
    /// Mã app do tiến trình VietLauncher mới chuyển sang.
    link_rx: mpsc::Receiver<String>,
    /// Đã đồng bộ danh mục ít nhất một lần trong phiên này.
    synced_once: bool,
}

impl LauncherApp {
    fn new(ctx: egui::Context, config: Config, link: Option<String>) -> Result<Self, String> {
        let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        let paths = Paths::new(&config.data_dir);
        let prefs_path = paths.settings_file();
        let (prefs, prefs_note) = Prefs::load(&prefs_path);
        if let Some(note) = &prefs_note {
            eprintln!("{note}");
        }
        apply_prefs(&ctx, &prefs);
        let root = match &config.trusted_root {
            TrustedRoot::File(path) => std::fs::read(path).map_err(|e| {
                tf(
                    "không đọc được root.json tin cậy {}: {}",
                    &[&path.display(), &e],
                )
            })?,
            TrustedRoot::Builtin(bytes) => bytes.to_vec(),
        };
        let tuf = feco_tuf::Client::new(
            root,
            config.tuf_metadata.clone(),
            config.tuf_targets.clone(),
            paths.tuf_datastore(),
        );
        let launcher =
            Launcher::open(paths, tuf, config.platform.clone()).map_err(|e| e.to_string())?;
        let events = launcher.events().clone();
        let identity = Arc::new(Identity {
            auth: Auth::new(
                config.hydra.clone(),
                config.server.clone(),
                config.client_id.clone(),
                feco_launcher::auth::REDIRECT_PORT,
                Arc::new(KeyringStore::for_client(&config.client_id)),
            ),
            session: tokio::sync::Mutex::new(None),
            sign_in: std::sync::Mutex::new(SignIn::Unknown),
        });
        let device = match feco_launcher::license::machine_id() {
            Ok(d) => Some(d),
            Err(e) => {
                eprintln!("không đọc được mã máy: {e}");
                None
            }
        };
        let issuer_identity = identity.clone();
        let issuer_device = device.clone();
        let issuer: Issuer = Arc::new(move |client_id: String| {
            let identity = issuer_identity.clone();
            let device = issuer_device.clone();
            Box::pin(async move {
                let token = identity.access_token().await.map_err(|e| e.to_string())?;
                identity
                    .auth
                    .launch_code(&token, &client_id, device.as_deref())
                    .await
                    .map_err(|e| e.to_string())
            })
        });
        let local_ai = feco_launcher::local_ai::LocalAi::new(
            Paths::new(&config.data_dir).root().join("local-ai"),
            feco_launcher::local_ai::Hardware::default(),
            prefs.local_ai,
            events.clone(),
        );
        local_ai.set_preferred(Some(prefs.local_ai_model.clone()));
        let local_ai_url = match rt.block_on(local_ai.serve()) {
            Ok(a) => Some(format!("http://{a}/v1")),
            Err(e) => {
                eprintln!("không mở được proxy AI tại chỗ: {e}");
                None
            }
        };
        {
            // Đọc RAM, VRAM ngoài luồng giao diện (không làm chậm lúc mở launcher).
            let ai = local_ai.clone();
            rt.spawn(async move {
                let hw = tokio::task::spawn_blocking(feco_launcher::local_ai::detect_hardware)
                    .await
                    .unwrap_or_default();
                ai.set_hardware(hw);
            });
        }
        let broker = Broker::new(issuer, events);
        let addr = rt
            .block_on(broker.serve())
            .map_err(|e| tf("không mở được API cục bộ: {}", &[&e]))?;
        let shared = Arc::new(Shared {
            notifications: std::sync::Mutex::new(Vec::new()),
            wallet: std::sync::Mutex::new(None),
            prices: std::sync::Mutex::new(Default::default()),
            fcoin: std::sync::atomic::AtomicBool::new(false),
            local_ai_shown: std::sync::atomic::AtomicBool::new(false),
            prices_vnd: std::sync::Mutex::new(Default::default()),
            device,
            config,
            launcher: tokio::sync::Mutex::new(launcher),
            identity,
            broker,
            broker_url: format!("http://{addr}/"),
            local_ai,
            local_ai_url,
            skipped: std::sync::Mutex::new(prefs.skipped_updates.clone()),
            running: Default::default(),
            app_exited: Default::default(),
        });
        let view = rt.block_on(snapshot(&shared));
        register_icons(&view.catalog);
        register_icons(&view.elsewhere);
        register_upcoming_icons(&view.upcoming);
        let (tx, rx) = mpsc::channel();
        let (chat_tx, chat_rx) = mpsc::channel();
        let (shots_tx, shots_rx) = mpsc::channel();
        // Đường dẫn web: đăng ký scheme (nền, không chặn khởi động) và nhận mã app từ tiến trình mới.
        std::thread::spawn(|| {
            if let Err(e) = feco_launcher::deeplink::register() {
                let scheme = feco_launcher::deeplink::SCHEME;
                eprintln!("không đăng ký được đường dẫn {scheme}: {e}");
            }
        });
        let (link_tx, link_rx) = mpsc::channel();
        let link_ctx = ctx.clone();
        if let Err(e) = feco_launcher::deeplink::listen(move |id| {
            let _ = link_tx.send(id);
            link_ctx.request_repaint();
        }) {
            eprintln!("không mở được cổng nhận đường dẫn: {e}");
        }
        let mut app = Self {
            rt,
            shared,
            tx,
            rx,
            ctx,
            view,
            page: match prefs.start_page {
                StartPage::Library => Page::Library,
                StartPage::Store => Page::Discover,
            },
            prefs,
            prefs_path,
            library_filter: Filter::default(),
            store_filter: Filter::default(),
            updates_only: false,
            detail: None,
            detail_scroll_top: false,
            shots: std::collections::HashMap::new(),
            shots_tx,
            shots_rx,
            lightbox: None,
            hero: Hero::default(),
            nav_anim: None,
            settings_open: false,
            dialog_viewport: egui::ViewportId::ROOT,
            busy: None,
            notice: None,
            toast_since: None,
            confirm_install: None,
            confirm_buy: None,
            update_prompt: false,
            prompted: Default::default(),
            confirm_uninstall: None,
            next_sync: Instant::now() + SYNC_OFFLINE,
            probed: false,
            chat: ChatState::default(),
            chat_tx,
            chat_rx,
            pending_link: link,
            link_rx,
            synced_once: false,
        };
        app.run(t("Đang đăng nhập lại và đồng bộ..."), true, startup);
        Ok(app)
    }

    fn run<F, Fut>(&mut self, label: &str, sync: bool, f: F)
    where
        F: FnOnce(Arc<Shared>) -> Fut,
        Fut: Future<Output = Result<String, String>> + Send + 'static,
    {
        self.busy = Some(label.to_owned());
        let shared = self.shared.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let fut = f(shared.clone());
        self.rt.spawn(async move {
            let result = fut.await;
            let view = snapshot(&shared).await;
            let _ = tx.send(Done {
                result,
                view,
                synced: sync,
            });
            ctx.request_repaint();
        });
    }

    /// Đường dẫn web `vn.feco.launcher://store/{id}`: đưa cửa sổ chính lên trước và mở trang chi
    /// tiết app khi danh mục đã có app đó. Chỉ mở trang, không cài hay mua (spec launcher, "Mở app
    /// từ đường dẫn web").
    fn poll_links(&mut self, ctx: &egui::Context) -> Option<Action> {
        while let Ok(id) = self.link_rx.try_recv() {
            self.pending_link = Some(id);
            ctx.send_viewport_cmd_to(
                egui::ViewportId::ROOT,
                egui::ViewportCommand::Minimized(false),
            );
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        }
        let id = self.pending_link.clone()?;
        if self.view.store_entry(&id).is_some() {
            self.pending_link = None;
            self.page = Page::Discover;
            return Some(Action::ShowDetail(Detail {
                app: id.clone(),
                order: vec![id],
            }));
        }
        // Chưa đồng bộ xong (hoặc đang ngoại tuyến): giữ lại, mở khi có danh mục.
        if self.synced_once && self.view.online {
            self.pending_link = None;
            self.page = Page::Discover;
            self.notice = Some((true, t("Không tìm thấy app trong Cửa hàng").to_owned()));
        }
        None
    }

    fn drain(&mut self) {
        while let Ok(done) = self.rx.try_recv() {
            self.busy = None;
            // Vừa đồng bộ hoặc vừa đăng nhập: cập nhật số tin chưa đọc ngay.
            if done.synced || done.view.sign_in != self.view.sign_in {
                self.chat.schedule.refresh_unread_now(Instant::now());
            }
            self.view = done.view;
            register_icons(&self.view.catalog);
            register_icons(&self.view.elsewhere);
            self.adopt_ai_mode();
            register_upcoming_icons(&self.view.upcoming);
            match done.result {
                Ok(text) if text.is_empty() => {}
                Ok(text) => self.notice = Some((false, text)),
                Err(text) => self.notice = Some((true, text)),
            }
            if done.synced {
                self.synced_once = true;
                self.next_sync = Instant::now()
                    + if self.view.online {
                        SYNC_ONLINE
                    } else {
                        SYNC_OFFLINE
                    };
                self.maybe_prompt_updates();
            }
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Login => self.run(
                t("Đang chờ đăng nhập trong trình duyệt..."),
                false,
                |s| async move {
                    let session = s
                        .identity
                        .auth
                        .login(|url| open::that(url.as_str()).map_err(|e| e.to_string()))
                        .await
                        .map_err(|e| e.to_string())?;
                    let name = session.name.clone();
                    if let Some(mode) = &session.ai_mode {
                        s.local_ai.set_enabled(mode == "local");
                    }
                    *s.identity.session.lock().await = Some(session);
                    s.identity.set(SignIn::SignedIn);
                    s.launcher
                        .lock()
                        .await
                        .set_user_name(name.clone())
                        .map_err(|e| e.to_string())?;
                    Ok(tf("Xin chào {}", &[&name.unwrap_or_default()]))
                },
            ),
            Action::RestartForUpdate => {
                // Tiến trình mới cài bản chờ lúc khởi động (selfupdate::apply_pending).
                match std::env::current_exe().and_then(|exe| {
                    std::process::Command::new(exe)
                        .args(std::env::args_os().skip(1))
                        .spawn()
                }) {
                    Ok(_) => std::process::exit(0),
                    Err(e) => {
                        self.notice = Some((true, tf("Không khởi động lại được: {}", &[&e])));
                    }
                }
            }
            Action::Logout => self.run(t("Đang đăng xuất..."), false, |s| async move {
                s.identity.auth.logout().await.map_err(|e| e.to_string())?;
                *s.identity.session.lock().await = None;
                s.identity.set(SignIn::SignedOut);
                *s.wallet.lock().expect("khóa") = None;
                s.launcher
                    .lock()
                    .await
                    .set_user_name(None)
                    .map_err(|e| e.to_string())?;
                Ok(t("Đã đăng xuất").into())
            }),
            Action::Sync => self.run(t("Đang đồng bộ..."), true, sync),
            Action::AskInstall(entry) => self.confirm_install = Some(*entry),
            Action::AskBuy(entry, price) => self.confirm_buy = Some((*entry, price)),
            Action::Buy(entry, price) => {
                self.confirm_buy = None;
                self.run(
                    &tf("Đang mua {}...", &[&entry.title]),
                    false,
                    move |s| async move {
                        let token = s.identity.access_token().await.map_err(|e| e.to_string())?;
                        let balance = s
                            .identity
                            .auth
                            .purchase(&token, &entry.app, price)
                            .await
                            .map_err(|e| match e {
                                PurchaseError::Api { code, .. } if code == "insufficient_funds" => {
                                    t("Không đủ V-Coin. Hãy nạp thêm trong Ví V-Coin.").to_owned()
                                }
                                PurchaseError::Api { code, .. } if code == "price_changed" => {
                                    t("Giá app vừa thay đổi. Hãy đồng bộ rồi thử lại.").to_owned()
                                }
                                PurchaseError::Api { code, .. } if code == "wallet_frozen" => {
                                    t("Ví V-Coin của bạn đang bị khóa.").to_owned()
                                }
                                other => other.to_string(),
                            })?;
                        if let Some(w) = s.wallet.lock().expect("khóa").as_mut() {
                            w.balance = balance;
                            if !w.owns(&entry.app) {
                                w.owned.push(entry.app.clone());
                            }
                        }
                        obtain_license(&s, &entry).await?;
                        s.launcher
                            .lock()
                            .await
                            .install(&entry, Timestamp::now())
                            .await
                            .map_err(|e| e.to_string())?;
                        report_install(&s, &entry.app, &entry.version).await;
                        Ok(tf(
                            "Đã mua và cài {} {}. Số dư: {}",
                            &[&entry.title, &entry.version, &coins(balance)],
                        ))
                    },
                )
            }
            Action::Install(entry) => {
                self.confirm_install = None;
                self.run(
                    &tf("Đang cài {} {}...", &[&entry.title, &entry.version]),
                    false,
                    move |s| async move {
                        obtain_license(&s, &entry).await?;
                        s.launcher
                            .lock()
                            .await
                            .install(&entry, Timestamp::now())
                            .await
                            .map_err(|e| e.to_string())?;
                        report_install(&s, &entry.app, &entry.version).await;
                        Ok(tf("Đã cài {} {}", &[&entry.title, &entry.version]))
                    },
                )
            }
            Action::Update(app) => self.run(t("Đang cập nhật..."), false, move |s| async move {
                let mut l = s.launcher.lock().await;
                check_license(&s, &l, &app)?;
                let entry = l
                    .update_for(&app)
                    .cloned()
                    .ok_or(t("không có bản cập nhật"))?;
                l.install(&entry, Timestamp::now())
                    .await
                    .map_err(|e| e.to_string())?;
                drop(l);
                report_install(&s, &entry.app, &entry.version).await;
                Ok(tf("Đã cập nhật {} lên {}", &[&entry.title, &entry.version]))
            }),
            Action::UpdateAll => self.run(t("Đang cập nhật tất cả..."), false, |s| async move {
                let mut l = s.launcher.lock().await;
                let skipped = skip_unlicensed(&s, &l);
                let results = l.update_all(Timestamp::now(), &skipped).await;
                let installed = l.installed();
                drop(l);
                report_updates(&s, &results, &installed).await;
                summarize(&results)
            }),
            Action::Rollback(app) => self.run(
                t("Đang quay lại bản trước..."),
                false,
                move |s| async move {
                    let mut l = s.launcher.lock().await;
                    l.rollback(&app).map_err(|e| e.to_string())?;
                    let plan = l.prepare_launch(&app).map_err(|e| e.to_string())?;
                    drop(l);
                    report_install(&s, &app, &plan.version).await;
                    Ok(tf("Đã quay lại {} {}", &[&plan.title, &plan.version]))
                },
            ),
            Action::AskUninstall(app) => self.confirm_uninstall = Some((*app, false)),
            Action::Uninstall(app, delete_data) => {
                self.confirm_uninstall = None;
                self.run(t("Đang gỡ..."), false, move |s| async move {
                    s.launcher
                        .lock()
                        .await
                        .uninstall(&app, delete_data)
                        .map_err(|e| e.to_string())?;
                    report_uninstall(&s, &app).await;
                    Ok(tf("Đã gỡ {}. Quyền dữ liệu bạn đã cấp cho app vẫn còn; thu hồi ở trang \"Ứng dụng đã kết nối\".", &[&app]))
                })
            }
            Action::ToggleSidebar => {
                let prefs = Prefs {
                    sidebar_collapsed: !self.prefs.sidebar_collapsed,
                    ..self.prefs.clone()
                };
                self.set_prefs(prefs);
            }
            Action::OpenLink(url) => {
                if let Err(e) = open::that(&url) {
                    self.notice = Some((true, tf("Không mở được trình duyệt: {}", &[&e])));
                }
            }
            Action::Open(app) => self.run(t("Đang mở..."), false, move |s| async move {
                open_app(&s, &app).await
            }),
            Action::SetAutoUpdate(on) => self.run("", false, move |s| async move {
                s.launcher
                    .lock()
                    .await
                    .set_auto_update(on)
                    .map_err(|e| e.to_string())?;
                Ok(String::new())
            }),
            Action::ShowDetail(detail) => {
                self.lightbox = None;
                self.detail = Some(detail);
                self.detail_scroll_top = true;
            }
            Action::MoveDetail(app) => {
                self.lightbox = None;
                if let Some(d) = &mut self.detail {
                    d.app = app;
                    self.detail_scroll_top = true;
                }
            }
            Action::CloseDetail => {
                self.lightbox = None;
                self.detail = None;
            }
            Action::OpenSettings => self.settings_open = true,
            Action::CloseDialog => {
                self.confirm_install = None;
                self.confirm_buy = None;
                self.confirm_uninstall = None;
                self.update_prompt = false;
            }
            Action::SkipUpdate(app, version) => {
                self.prefs.skipped_updates.insert(app, version);
                *self.shared.skipped.lock().expect("khóa") = self.prefs.skipped_updates.clone();
                if let Err(e) = self.prefs.save(&self.prefs_path) {
                    self.notice = Some((true, e.to_string()));
                }
                if update_suggestions(&self.view.my_apps, &self.prefs.skipped_updates).is_empty() {
                    self.update_prompt = false;
                }
            }
        }
    }

    /// Trung tâm thông báo: bấm "Mở" để mở đúng màn hình trên web (ví dụ trang báo giá).
    fn notifications(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let empty = self.view.notifications.is_empty();
        page_pad(ui, |ui| {
            ui.label(
                egui::RichText::new(t("Thông báo"))
                    .font(bold(34.0))
                    .color(vs::HEADING),
            );
            ui.add_space(6.0);
            if empty {
                ui.label(t("Chưa có thông báo nào. Đăng nhập để nhận thông báo về đơn hàng, thanh toán, cập nhật app."));
            }
        });
        if empty {
            return;
        }
        egui::ScrollArea::vertical()
            .content_margin(page_margin())
            .show(ui, |ui| {
                for n in &self.view.notifications {
                    card_frame(ui).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if n.read {
                                ui.label(&n.title);
                            } else {
                                ui.strong(&n.title);
                            }
                            // Máy chủ trả thời điểm UTC (RFC 3339): hiện theo giờ của máy.
                            let when = n
                                .created_at
                                .parse::<Timestamp>()
                                .map(|t| {
                                    t.to_zoned(jiff::tz::TimeZone::system())
                                        .strftime("%H:%M %d/%m/%Y")
                                        .to_string()
                                })
                                .unwrap_or_else(|_| n.created_at.chars().take(16).collect());
                            ui.weak(when);
                        });
                        ui.label(&n.body);
                        if !n.link.is_empty() && ui.button(t("Mở")).clicked() {
                            actions.push(Action::OpenLink(n.link.clone()));
                        }
                    });
                    ui.add_space(6.0);
                }
            });
    }

    /// Sau mỗi lần đồng bộ: có bản mới chưa gợi ý thì mở hộp thoại gợi ý cập nhật (trừ khi đang
    /// bật tự động cập nhật, khi đó launcher tự cập nhật).
    fn maybe_prompt_updates(&mut self) {
        if self.view.auto_update {
            return;
        }
        let suggestions = update_suggestions(&self.view.my_apps, &self.prefs.skipped_updates);
        let fresh = suggestions
            .iter()
            .any(|s| !self.prompted.contains(&s.key()));
        if fresh {
            self.update_prompt = true;
            self.prompted
                .extend(suggestions.iter().map(UpdateSuggestion::key));
        }
    }

    /// Hộp thoại "Có bản cập nhật mới".
    fn update_dialog(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if !self.update_prompt || self.settings_open {
            return;
        }
        let suggestions = update_suggestions(&self.view.my_apps, &self.prefs.skipped_updates);
        if suggestions.is_empty() {
            self.update_prompt = false;
            return;
        }
        let idle = self.busy.is_none() && self.view.online;
        let response = modal(ctx, "update-suggestions", 560.0, |ui| {
            if modal_header(
                ui,
                None,
                t("Có bản cập nhật mới"),
                Some(t(
                    "Bản mới được V-Eco ký và kiểm tra trước khi cài. Dữ liệu của app được giữ nguyên.",
                )),
            ) {
                actions.push(Action::CloseDialog);
            }
            modal_body(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(360.0)
                    .show(ui, |ui| {
                        for (n, s) in suggestions.iter().enumerate() {
                            if n > 0 {
                                section_rule(ui);
                            }
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                app_icon(ui, &s.app, &s.title, 44.0);
                                let text_w = (ui.available_width() - 230.0).max(120.0);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(text_w, 44.0),
                                    egui::Layout::top_down(egui::Align::Min)
                                        .with_main_align(egui::Align::Center),
                                    |ui| {
                                        ui.set_width(text_w);
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.add(egui::Label::new(tile_title(&s.title)).truncate());
                                        ui.label(
                                            egui::RichText::new(tf("{} → {}", &[&s.from, &s.to]))
                                                .size(12.5)
                                                .color(vs::MUTED_FG),
                                        );
                                    },
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        tonal(ui, |ui| {
                                            if primary_button(
                                                ui,
                                                idle,
                                                Icon::ArrowUp,
                                                t("Cập nhật"),
                                            ) {
                                                actions.push(Action::Update(s.app.clone()));
                                            }
                                        });
                                        if text_button(ui, t("Bỏ qua bản này"), vs::MUTED_FG, true)
                                        {
                                            actions.push(Action::SkipUpdate(
                                                s.app.clone(),
                                                s.to.clone(),
                                            ));
                                        }
                                    },
                                );
                            });
                            if let Some(notes) = &s.notes {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(notes).size(12.5).color(vs::FG),
                                    )
                                    .wrap(),
                                );
                            }
                            ui.add_space(10.0);
                        }
                    });
            });
            modal_footer(ui, |ui| {
                if suggestions.len() > 1
                    && primary_button(
                        ui,
                        idle,
                        Icon::ArrowUp,
                        &tf("Cập nhật tất cả ({})", &[&suggestions.len()]),
                    )
                {
                    actions.push(Action::UpdateAll);
                }
                if secondary_button(ui, t("Để sau"), true) {
                    actions.push(Action::CloseDialog);
                }
            });
        });
        if response.should_close() {
            actions.push(Action::CloseDialog);
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if let Some(entry) = &self.confirm_install {
            let response = modal(ctx, "confirm-install", 480.0, |ui| {
                let title = if entry.is_web() {
                    tf("Thêm {} vào Thư viện?", &[&entry.title])
                } else {
                    tf("Cài {}?", &[&entry.title])
                };
                if modal_header(
                    ui,
                    Some((&entry.app, &entry.title)),
                    &title,
                    entry.info.summary.as_deref(),
                ) {
                    actions.push(Action::CloseDialog);
                }
                modal_body(ui, |ui| {
                    let mut rows: Vec<(&str, String)> = vec![
                        (t("Phiên bản"), entry.version.clone()),
                        (t("Nhà phát triển"), byline(&entry.info)),
                    ];
                    match entry.info.web_url.as_deref().filter(|_| entry.is_web()) {
                        Some(url) => rows.push((t("App web"), url.to_owned())),
                        None => {
                            rows.push((t("Dung lượng tải về"), size_mb(entry.length)));
                            rows.push((t("Bảo mật"), t("Kiểm trước khi cài").to_owned()));
                        }
                    }
                    info_rows(ui, &rows);
                    if let Some(source) = &entry.info.source {
                        ui.add_space(8.0);
                        ui.hyperlink_to(
                            egui::RichText::new(format!("{} ›", t("Mã nguồn")))
                                .font(bold(13.0))
                                .color(vs::ACCENT),
                            source,
                        );
                    }
                    ui.add_space(12.0);
                    if let Some(url) = entry.info.web_url.as_deref().filter(|_| entry.is_web()) {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(tf(
                                    "App web mở bằng trình duyệt tại {} và đăng nhập bằng tài khoản V-Eco.",
                                    &[&url],
                                ))
                                .size(12.5)
                                .color(vs::MUTED_FG),
                            )
                            .wrap(),
                        );
                    } else {
                        notice_box(ui, t(ISOLATION_NOTICE));
                    }
                });
                modal_footer(ui, |ui| {
                    if primary_button(ui, true, Icon::Download, install_label(entry)) {
                        actions.push(Action::Install(Box::new(entry.clone())));
                    }
                    if secondary_button(ui, t("Hủy"), true) {
                        actions.push(Action::CloseDialog);
                    }
                });
            });
            if response.should_close() {
                actions.push(Action::CloseDialog);
            }
        }
        if let Some((entry, price)) = &self.confirm_buy {
            let balance = self.view.wallet.as_ref().map(|w| w.balance).unwrap_or(0);
            let wallet_url = self
                .view
                .wallet
                .as_ref()
                .and_then(|w| w.wallet_url.clone())
                .unwrap_or_else(|| {
                    self.shared
                        .config
                        .server
                        .join("wallet")
                        .map(|u| u.to_string())
                        .unwrap_or_default()
                });
            let response = modal(ctx, "confirm-buy", 460.0, |ui| {
                if modal_header(
                    ui,
                    Some((&entry.app, &entry.title)),
                    &tf("Mua {}?", &[&entry.title]),
                    entry.info.summary.as_deref(),
                ) {
                    actions.push(Action::CloseDialog);
                }
                let short = shortfall(balance, *price);
                modal_body(ui, |ui| {
                    let mut rows: Vec<(&str, String)> = vec![
                        (t("Giá"), coins(*price)),
                        (t("Số dư hiện tại"), coins(balance)),
                    ];
                    if short.is_none() {
                        rows.push((t("Số dư sau khi mua"), coins(balance - price)));
                    }
                    info_rows(ui, &rows);
                    ui.add_space(12.0);
                    match short {
                        Some(short) => {
                            notice_box(ui, &tf("Còn thiếu {}", &[&coins(short)]));
                        }
                        None => {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(t(
                                        "Mua xong, app được cài ngay. Quyền sử dụng gắn với tài khoản của bạn.",
                                    ))
                                    .size(12.5)
                                    .color(vs::MUTED_FG),
                                )
                                .wrap(),
                            );
                        }
                    }
                });
                modal_footer(ui, |ui| {
                    match short {
                        Some(_) => {
                            if primary_button(ui, true, Icon::Wallet, t("Nạp V-Coin")) {
                                actions.push(Action::OpenLink(wallet_url.clone()));
                            }
                        }
                        None => {
                            if primary_button(ui, true, Icon::Coin, t("Mua")) {
                                actions.push(Action::Buy(Box::new(entry.clone()), *price));
                            }
                        }
                    }
                    if secondary_button(ui, t("Hủy"), true) {
                        actions.push(Action::CloseDialog);
                    }
                });
            });
            if response.should_close() {
                actions.push(Action::CloseDialog);
            }
        }
        let server = self.shared.config.server.clone();
        if let Some((app, delete_data)) = &mut self.confirm_uninstall {
            let response = modal(ctx, "confirm-uninstall", 460.0, |ui| {
                if modal_header(
                    ui,
                    Some((&app.app, &app.title)),
                    &tf("Gỡ {}?", &[&app.title]),
                    None,
                ) {
                    actions.push(Action::CloseDialog);
                }
                modal_body(ui, |ui| {
                    // Lựa chọn xóa dữ liệu: dòng có công tắc trên nền xám nhạt.
                    egui::Frame::new()
                        .fill(vs::BG)
                        .corner_radius(f32::from(vs::R))
                        .inner_margin(egui::Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let w = (ui.available_width() - 56.0).max(80.0);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(w, 24.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(w);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(t(
                                                    "Xóa cả dữ liệu cục bộ của app trên máy này",
                                                ))
                                                .color(vs::HEADING),
                                            )
                                            .wrap(),
                                        );
                                    },
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        toggle(ui, delete_data);
                                    },
                                );
                            });
                        });
                    ui.add_space(12.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(t(
                                "Gỡ app không thu hồi quyền dữ liệu bạn đã cấp cho app.",
                            ))
                            .size(12.5)
                            .color(vs::MUTED_FG),
                        )
                        .wrap(),
                    );
                    ui.hyperlink_to(
                        egui::RichText::new(t("Quản lý quyền ở trang Ứng dụng đã kết nối"))
                            .font(bold(13.0))
                            .color(vs::ACCENT),
                        server
                            .join("apps")
                            .map(|u| u.to_string())
                            .unwrap_or_default(),
                    );
                });
                modal_footer(ui, |ui| {
                    if danger_button(ui, t("Gỡ")) {
                        actions.push(Action::Uninstall(app.app.clone(), *delete_data));
                    }
                    if secondary_button(ui, t("Hủy"), true) {
                        actions.push(Action::CloseDialog);
                    }
                });
            });
            if response.should_close() {
                actions.push(Action::CloseDialog);
            }
        }
    }
}

impl eframe::App for LauncherApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain();
        self.drain_shots(ctx);
        if let Some(action) = self.poll_links(ctx) {
            self.apply(action);
        }
        if self.busy.is_none() && Instant::now() >= self.next_sync {
            self.next_sync = Instant::now() + SYNC_OFFLINE;
            self.run(t("Đang đồng bộ..."), true, sync);
        } else if self.busy.is_none()
            && self
                .shared
                .app_exited
                .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            // App vừa đóng: chuyển về bản quản trị chỉ định nếu đang chờ.
            self.run("", false, |s| async move {
                let notices = apply_downgrades(&s).await;
                Ok(notices.join("\n"))
            });
        }
        let wake = self.chat_tick().unwrap_or(Duration::MAX);
        ctx.request_repaint_after(wake.min(Duration::from_secs(30)));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Đầu dò khởi động: in thời gian từ lúc chạy tới khung hình đầu tiên rồi thoát
        // (scripts/measure-launcher-startup.ps1).
        if !self.probed {
            self.probed = true;
            // Bản phát hành trên Windows không có console, nên kết quả ghi vào tệp được chỉ định.
            if let Some(out) = std::env::var_os("FECO_LAUNCHER_STARTUP_PROBE") {
                let ms = STARTED.get().map_or(0, |t| t.elapsed().as_millis());
                eprintln!("startup_ms={ms}");
                let _ = std::fs::write(out, format!("{ms}\n"));
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        let mut actions = Vec::new();
        // Ctrl+B (Cmd+B trên macOS): ẩn/hiện chữ ở thanh bên.
        if ui.input_mut(|i| {
            i.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::B,
            ))
        }) {
            actions.push(Action::ToggleSidebar);
        }
        let collapsed = sidebar_collapsed(
            self.prefs.sidebar_collapsed,
            ui.ctx().content_rect().width(),
        );
        // Header trên cùng (ui-ux-pro-max: search-accessible, nav-hierarchy): logo và nút thu gọn
        // thanh bên, ô tìm ở giữa, trạng thái kết nối và tài khoản bên phải.
        egui::Panel::top("header")
            .exact_size(60.0)
            .resizable(false)
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .fill(vs::CARD)
                    .stroke(egui::Stroke::NONE)
                    .inner_margin(egui::Margin {
                        left: 14,
                        right: 0,
                        top: 0,
                        bottom: 0,
                    }),
            )
            .show(ui, |ui| self.header(ui, collapsed, &mut actions));
        window_resize_handles(ui.ctx());
        // Thu gọn/mở rộng có hiệu ứng: bề rộng chạy giữa hai cỡ trong 220 ms (ease-in-out); trong lúc
        // chạy, thanh bên đầy đủ được vẽ và cắt theo bề rộng hiện tại nên chữ lộ dần/khuất dần.
        let open = ui.ctx().animate_bool_with_time_and_easing(
            egui::Id::unique("sidebar-open"),
            !collapsed,
            if MOTION.load(std::sync::atomic::Ordering::Relaxed) {
                0.22
            } else {
                0.0
            },
            egui::emath::easing::cubic_in_out,
        );
        let nav_width = SIDEBAR_COMPACT + (SIDEBAR_FULL - SIDEBAR_COMPACT) * open;
        let mut nav = egui::Panel::left("nav")
            .exact_size(nav_width)
            .resizable(false);
        // Chỉ một vạch mảnh ở cạnh phải (đường phân cách của panel), không viền bốn cạnh.
        nav = nav.frame(
            egui::Frame::side_top_panel(ui.style())
                .fill(vs::CARD)
                .stroke(egui::Stroke::NONE)
                .inner_margin(egui::Margin::symmetric(12, 14)),
        );
        nav.show(ui, |ui| {
            if open <= 0.0 {
                self.sidebar_compact(ui, &mut actions)
            } else if open >= 1.0 {
                self.sidebar(ui, &mut actions)
            } else {
                let clip = ui
                    .clip_rect()
                    .intersect(ui.max_rect().expand2(egui::vec2(12.0, 14.0)));
                let full = egui::Rect::from_min_size(
                    ui.max_rect().min,
                    egui::vec2(SIDEBAR_FULL - 24.0, ui.max_rect().height()),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(full), |ui| {
                    ui.set_clip_rect(clip);
                    self.sidebar(ui, &mut actions)
                });
            }
        });
        // Không có lề trái/phải: vùng cuộn phủ hết vùng chính (lăn chuột ở đâu cũng cuộn được, thanh
        // cuộn sát mép cửa sổ); lề của nội dung nằm trong vùng cuộn (`page_margin`, `page_pad`).
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(vs::CARD)
                    .inner_margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: 32,
                        bottom: 0,
                    }),
            )
            .show(ui, |ui| match self.page {
                // Trang giới thiệu app (mở từ mọi danh sách) nằm trên trang đang chọn.
                _ if self.detail.is_some() => {
                    if let Some(detail) = self.detail.clone() {
                        self.detail_page(ui, &detail, &mut actions);
                    }
                }
                // Ô tìm ở thanh bên đang có chữ: hiện kết quả tìm thay cho trang đang chọn.
                _ if self.searching() => self.search_page(ui, &mut actions),
                Page::Discover => self.discover_page(ui, &mut actions),
                Page::Categories => self.categories_page(ui, &mut actions),
                Page::Updates => self.updates_page(ui, &mut actions),
                Page::Library => self.library_page(ui, &mut actions),
                Page::Messages => {
                    page_pad(ui, |ui| self.messages_page(ui, &mut actions));
                }
                Page::Notifications => self.notifications(ui, &mut actions),
            });
        let ctx = ui.ctx().clone();
        self.route_dialogs(egui::ViewportId::ROOT, &actions);
        if self.dialog_viewport == egui::ViewportId::ROOT {
            self.dialogs(&ctx, &mut actions);
        }
        self.update_dialog(&ctx, &mut actions);
        self.lightbox_modal(&ctx);
        self.toasts(&ctx);
        self.settings_window(&ctx, &mut actions);
        // Thao tác có thể mở hoặc đóng cửa sổ: vẽ lại ngay, không chờ sự kiện tiếp theo.
        if !actions.is_empty() {
            ctx.request_repaint();
        }
        for action in actions {
            self.apply(action);
        }
    }
}

impl LauncherApp {
    /// Toast ở góc phải dưới cửa sổ chính, thay thanh trạng thái (ui-ux-pro-max: toast-dismiss,
    /// persistent-errors, toast-accessibility). Việc đang làm: vòng xoay, hiện tới khi xong.
    /// Thông báo thường: tự ẩn sau [`TOAST_SECONDS`] giây. Lỗi: giữ tới khi người dùng đóng.
    /// Toast không nhận focus bàn phím.
    fn toasts(&mut self, ctx: &egui::Context) {
        let busy = self.busy.clone().filter(|l| !l.is_empty());
        let notice = self
            .notice
            .clone()
            .filter(|(_, text)| !text.trim().is_empty());
        // Thông báo mới: ghi lúc bắt đầu hiện.
        match &notice {
            Some((_, text)) if self.toast_since.as_ref().map(|(t, _)| t) != Some(text) => {
                self.toast_since = Some((text.clone(), Instant::now()));
            }
            None => self.toast_since = None,
            _ => {}
        }
        let mut dismiss = false;
        if let (Some((false, _)), Some((_, since))) = (&notice, &self.toast_since) {
            let shown = since.elapsed();
            let limit = Duration::from_secs(TOAST_SECONDS);
            if shown >= limit {
                dismiss = true;
            } else {
                ctx.request_repaint_after(limit - shown);
            }
        }
        if dismiss {
            self.notice = None;
            self.toast_since = None;
            return;
        }
        if busy.is_none() && notice.is_none() {
            return;
        }
        egui::Area::new(egui::Id::unique("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-20.0, -20.0))
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                if let Some(label) = &busy {
                    toast_card(ui, ToastKind::Busy, label);
                }
                if let Some((error, text)) = &notice {
                    let kind = if *error {
                        ToastKind::Error
                    } else {
                        ToastKind::Done
                    };
                    if toast_card(ui, kind, text) {
                        self.notice = None;
                        self.toast_since = None;
                    }
                }
            });
    }

    /// Hộp thoại xác nhận hiện ở cửa sổ nơi người dùng bấm Cài hoặc Gỡ.
    fn route_dialogs(&mut self, viewport: egui::ViewportId, actions: &[Action]) {
        if actions.iter().any(|a| {
            matches!(
                a,
                Action::AskInstall(_) | Action::AskBuy(..) | Action::AskUninstall(_)
            )
        }) {
            self.dialog_viewport = viewport;
        }
    }

    /// Cài đặt: hộp thoại ngay trong cửa sổ chính (không mở cửa sổ thứ hai). Đầu hộp thoại cố
    /// định (tiêu đề, mô tả, nút đóng), nội dung cuộn; Esc hoặc bấm ra ngoài để đóng.
    fn settings_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if !self.settings_open {
            return;
        }
        let screen = ctx.content_rect().size();
        let width = (screen.x - 80.0).clamp(420.0, 760.0);
        let height = (screen.y - 120.0).clamp(320.0, 760.0);
        let mut close = false;
        let mut local = Vec::new();
        let response = egui::Modal::new(egui::Id::unique("settings"))
            .backdrop_color(egui::Color32::from_black_alpha(90))
            .frame(
                egui::Frame::new()
                    .fill(vs::BG)
                    .corner_radius(f32::from(vs::R_LG))
                    .shadow(egui::Shadow {
                        offset: [0, 12],
                        blur: 32,
                        spread: 0,
                        color: egui::Color32::from_black_alpha(36),
                    }),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.0;
                let r = vs::R_LG;
                egui::Frame::new()
                    .fill(vs::CARD)
                    .corner_radius(egui::CornerRadius {
                        nw: r,
                        ne: r,
                        sw: 0,
                        se: 0,
                    })
                    .inner_margin(egui::Margin {
                        left: 24,
                        right: 16,
                        top: 18,
                        bottom: 14,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(
                                    egui::RichText::new(t("Cài đặt"))
                                        .font(bold(22.0))
                                        .color(vs::HEADING),
                                );
                                ui.label(
                                    egui::RichText::new(t(
                                        "Cài đặt giao diện lưu trên máy này, không gửi lên máy chủ.",
                                    ))
                                    .size(13.0)
                                    .color(vs::MUTED_FG),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                                ui.spacing_mut().interact_size.y = 32.0;
                                close = icons::button(ui, Icon::Close, "Esc", false, true).clicked();
                            });
                        });
                    });
                let (line, _) =
                    ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
                ui.painter()
                    .hline(line.x_range(), line.center().y, egui::Stroke::new(1.0, vs::BORDER));
                ui.allocate_ui(egui::vec2(width, height), |ui| {
                    ui.set_height(height);
                    self.settings_page(ui, &mut local);
                });
            });
        if close || response.should_close() {
            self.settings_open = false;
        }
        actions.extend(local);
    }
}

// ---- Giao diện (spec launcher: "Bố cục lưới và danh sách", "Tìm, lọc và sắp xếp app",
// ---- "Cài đặt giao diện của launcher", "Thông tin hiển thị của app").

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    /// Khám phá (Cửa hàng): app nổi bật, từng nhóm, sắp ra mắt.
    Discover,
    /// Ứng dụng: mọi app, lọc theo nhóm (sau này có thể thêm trang Trò chơi ngang hàng).
    Categories,
    /// Cập nhật: bản mới cho app đã cài.
    Updates,
    Library,
    Messages,
    Notifications,
}

/// Ô tìm và bộ lọc nhóm của một trang (kiểu sắp xếp nằm trong [`Prefs`] để được nhớ).
#[derive(Default)]
struct Filter {
    text: String,
    category: Option<String>,
}

/// Tên vai trò nền tảng (đã dịch).
fn role_label(role: &str) -> &'static str {
    match role {
        "admin" => t("Quản trị viên"),
        "developer" => t("Lập trình viên cá nhân"),
        "dev_company" => t("Công ty phát triển phần mềm"),
        "customer" => t("Khách hàng cá nhân"),
        "business_customer" => t("Khách hàng doanh nghiệp"),
        _ => t("Người dùng phổ thông"),
    }
}

/// Màu cảnh báo (`vs-wait-fg`), đọc được trên nền thẻ và nền trang.
fn warn_color(_ui: &egui::Ui) -> egui::Color32 {
    vs::WAIT_FG
}

/// Màu lỗi (`vs-danger-fg`).
fn danger_color(_ui: &egui::Ui) -> egui::Color32 {
    vs::DANGER_FG
}

/// Bật hiệu ứng chuyển động (cài đặt "Hiệu ứng chuyển động"); đặt khi áp cài đặt.
static MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Có chạy hiệu ứng chuyển động không.
fn motion() -> bool {
    MOTION.load(std::sync::atomic::Ordering::Relaxed)
}

/// Phông đậm cho tiêu đề (nạp trong `install_fonts`; thiếu tệp thì là phông thường).
fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(BOLD_FAMILY.into()))
}

/// Áp ngôn ngữ, cỡ chữ và chế độ gọn (có hiệu lực ngay). Giao diện là VietSoft duy nhất, chủ đề
/// sáng (thay đổi vietsoft-design-system; chủ đề tối làm sau): phong cách, màu nhấn và chủ đề trong
/// `settings.json` không còn ảnh hưởng tới giao diện.
fn apply_prefs(ctx: &egui::Context, prefs: &Prefs) {
    i18n::set_language(prefs.language);
    MOTION.store(prefs.motion, std::sync::atomic::Ordering::Relaxed);
    ctx.set_theme(egui::ThemePreference::Light);
    ctx.set_zoom_factor(prefs.font_scale);
    let mut style = egui::Style {
        visuals: vs::visuals(),
        ..egui::Style::default()
    };
    if prefs.compact {
        style.spacing.item_spacing = egui::vec2(6.0, 3.0);
        style.spacing.button_padding = egui::vec2(8.0, 2.0);
    } else {
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(14.0, 7.0);
    }
    // Menu thả: lề 6 px quanh các mục để nền của mục đang rê chuột không chạm viền menu.
    style.spacing.menu_margin = egui::Margin::same(6);
    // `control-desktop`: nút, ô nhập, mục thanh bên cao 36 px.
    style.spacing.interact_size = egui::vec2(40.0, 36.0);
    style
        .text_styles
        .insert(egui::TextStyle::Heading, bold(26.0));
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.5));
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_style_of(theme, style.clone());
    }
}

/// Pha màu `a` với `b` theo tỉ lệ `t` (0: `a`, 1: `b`).
fn mix(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let m = |x: u8, y: u8| (f32::from(x) * (1.0 - t) + f32::from(y) * t).round() as u8;
    egui::Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Lề trái/phải của nội dung trang.
const PAGE_PAD_X: i8 = 40;

/// Lề nội dung trong vùng cuộn của một trang (vùng cuộn phủ hết vùng chính).
fn page_margin() -> egui::Margin {
    egui::Margin {
        left: PAGE_PAD_X,
        right: PAGE_PAD_X,
        top: 0,
        bottom: 24,
    }
}

/// Phần không cuộn của trang (đầu trang, thanh quay lại): cùng lề trái/phải với nội dung cuộn.
fn page_pad<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(PAGE_PAD_X, 0))
        .show(ui, add)
        .inner
}

/// Tiêu đề trang: chữ đậm 34 px.
fn page_title(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(bold(34.0))
            .color(vs::HEADING),
    );
}

/// Tiêu đề trang và dòng mô tả.
fn page_header(ui: &mut egui::Ui, title: &str, subtitle: Option<&str>) {
    page_title(ui, title);
    if let Some(s) = subtitle {
        ui.label(egui::RichText::new(s).color(vs::MUTED_FG));
    }
    ui.add_space(24.0);
}

/// Vạch mảnh dưới tiêu đề mục.
fn section_rule(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let (line, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(
        line.x_range(),
        line.center().y,
        egui::Stroke::new(1.0, vs::MUTED),
    );
}

/// Tiêu đề mục (chữ đậm 20 px) với liên kết "Xem tất cả" bên phải; trả `true` khi bấm liên kết.
fn section_header(ui: &mut egui::Ui, title: &str, link: Option<&str>) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(bold(20.0))
                .color(vs::HEADING),
        );
        if let Some(link) = link {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let response = ui
                    .add(
                        egui::Label::new(
                            egui::RichText::new(format!("{link} ›"))
                                .font(bold(14.0))
                                .color(vs::ACCENT),
                        )
                        .sense(egui::Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                clicked = response.clicked();
            });
        }
    });
    section_rule(ui);
    clicked
}

/// Nút chọn dạng viên thuốc (nhóm app): đang chọn thì nền xanh ngọc chữ trắng.
fn chip(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    chip_response(ui, label, selected, false).clicked()
}

/// Các chip nhóm hiện trên một hàng (theo thứ tự `widths`, đã xếp theo số app giảm dần): lấy lần
/// lượt khi còn chỗ, chừa chỗ cho chip "Thêm" nếu còn nhóm bị ẩn; nhóm đang chọn (`selected`)
/// luôn hiện, thay cho nhóm cuối cùng vừa hàng. `used`: bề rộng đã dùng (Tất cả, Sắp ra mắt).
fn visible_chips(
    widths: &[f32],
    mut used: f32,
    more: impl Fn(usize) -> f32,
    row: f32,
    selected: Option<usize>,
) -> Vec<usize> {
    let mut shown = Vec::new();
    for (k, w) in widths.iter().enumerate() {
        let rest = widths.len() - k - 1;
        let reserve = if rest > 0 { more(rest) } else { 0.0 };
        if used + w + reserve > row {
            break;
        }
        used += w;
        shown.push(k);
    }
    if let Some(sel) = selected.filter(|s| !shown.contains(s) && *s < widths.len()) {
        shown.pop();
        shown.push(sel);
    }
    shown
}

/// Bề rộng của một chip (đo bằng chữ đậm để chip không đổi cỡ khi được chọn).
fn chip_width(ui: &egui::Ui, label: &str, chevron: bool) -> f32 {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), bold(14.0), egui::Color32::PLACEHOLDER);
    galley.size().x + 28.0 + if chevron { 18.0 } else { 0.0 }
}

/// Chip lọc; `chevron`: có mũi tên xuống (chip mở danh sách).
fn chip_response(ui: &mut egui::Ui, label: &str, selected: bool, chevron: bool) -> egui::Response {
    let font = if selected {
        bold(14.0)
    } else {
        egui::FontId::proportional(14.0)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, egui::Color32::PLACEHOLDER);
    let extra = if chevron { 18.0 } else { 0.0 };
    let size = egui::vec2(galley.size().x + 28.0 + extra, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let (fill, text) = if selected {
        (vs::ACCENT, vs::ON_ACCENT)
    } else if response.hovered() {
        (vs::MUTED, vs::FG)
    } else {
        (vs::BG, vs::FG)
    };
    ui.painter().rect_filled(rect, 16.0, fill);
    let text_pos = egui::pos2(rect.left() + 14.0, rect.center().y - galley.size().y / 2.0);
    if chevron {
        // Mũi tên xuống nhỏ bên phải chữ.
        let c = egui::pos2(rect.right() - 18.0, rect.center().y);
        ui.painter().add(egui::Shape::line(
            vec![
                c + egui::vec2(-4.0, -2.0),
                c + egui::vec2(0.0, 2.0),
                c + egui::vec2(4.0, -2.0),
            ],
            egui::Stroke::new(1.6, text),
        ));
    }
    ui.painter().galley(text_pos, galley, text);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Bộ lọc dạng nút liền nhau trên nền xám nhạt; trả chỉ số được bấm.
fn segmented(ui: &mut egui::Ui, labels: &[String], selected: usize) -> Option<usize> {
    let mut clicked = None;
    egui::Frame::new()
        .fill(vs::BG)
        .corner_radius(18.0)
        .inner_margin(3.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                // Trong hàng phải-sang-trái (đầu trang) thì vẽ ngược để thứ tự đọc vẫn trái sang phải.
                let ltr = !ui.layout().prefer_right_to_left();
                let order: Vec<usize> = if ltr {
                    (0..labels.len()).collect()
                } else {
                    (0..labels.len()).rev().collect()
                };
                for i in order {
                    let label = &labels[i];
                    let on = i == selected;
                    let font = if on {
                        bold(14.0)
                    } else {
                        egui::FontId::proportional(14.0)
                    };
                    let galley = ui.painter().layout_no_wrap(
                        label.clone(),
                        font,
                        egui::Color32::PLACEHOLDER,
                    );
                    let size = egui::vec2(galley.size().x + 28.0, 32.0);
                    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
                    if on {
                        ui.painter().add(
                            egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: egui::Color32::from_black_alpha(26),
                            }
                            .as_shape(rect, 16.0),
                        );
                        ui.painter().rect_filled(rect, 16.0, vs::CARD);
                    } else if response.hovered() {
                        ui.painter().rect_filled(rect, 16.0, vs::MUTED);
                    }
                    ui.painter()
                        .galley(rect.center() - galley.size() / 2.0, galley, vs::HEADING);
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        clicked = Some(i);
                    }
                }
            });
        });
    clicked
}

/// Ô chọn kiểu sắp xếp (nền xám nhạt, viền 1px).
fn sort_menu(ui: &mut egui::Ui, id: &str, sort: &mut SortKey, choices: &[SortKey]) {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        w.inactive.bg_stroke = egui::Stroke::new(1.0, vs::BORDER);
        w.inactive.weak_bg_fill = vs::CARD;
        w.inactive.bg_fill = vs::CARD;
        egui::ComboBox::from_id_salt(id)
            .selected_text(tf("Sắp xếp: {}", &[&sort.label()]))
            .show_ui(ui, |ui| {
                for key in choices {
                    ui.selectable_value(sort, *key, key.label());
                }
            });
    });
}

/// Công tắc bật/tắt (40 × 24 px).
fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(40.0, 24.0), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let track = if *on {
        vs::ACCENT
    } else {
        egui::Color32::from_rgb(0xC7, 0xC7, 0xCC)
    };
    ui.painter().rect_filled(rect, 12.0, track);
    let x = if *on {
        rect.right() - 12.0
    } else {
        rect.left() + 12.0
    };
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 9.0, egui::Color32::WHITE);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(3.0),
            15.0,
            egui::Stroke::new(2.0, vs::RING),
            egui::StrokeKind::Outside,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Hộp cảnh báo (`vs-wait-bg`).
fn notice_box(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(vs::WAIT_BG)
        .corner_radius(f32::from(vs::R))
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(text).color(vs::WAIT_FG));
        });
}

/// Vẽ biểu tượng app trong `rect` (logo, hoặc chữ cái đầu trên màu của app).
fn icon_in(ui: &mut egui::Ui, rect: egui::Rect, id: &str, title: &str) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    app_icon(&mut child, id, title, rect.width());
}

// ---- Khu nổi bật đầu trang Khám phá: trình chiếu tự chuyển bên trái, ba ô bên phải.

/// Số slide tối đa của trình chiếu.
const HERO_SLIDES: usize = 6;
/// Thời gian mỗi slide đứng yên trước khi tự chuyển.
const HERO_DWELL: f64 = 6.0;
/// Thời gian chuyển slide (token `dur-slow` của design system; ease-out).
const HERO_TRANSITION: f64 = 0.45;

/// Trạng thái trình chiếu: slide hiện tại, slide trước (khi đang chuyển), chiều chuyển, mốc thời
/// gian, tạm dừng bởi người dùng.
#[derive(Default)]
struct Hero {
    index: usize,
    from: Option<usize>,
    dir: f32,
    started: f64,
    paused: bool,
}

impl Hero {
    /// Chuyển tới slide `to` (trong `count` slide) theo chiều `dir` (1: sang trái, -1: sang phải).
    fn go(&mut self, to: usize, count: usize, dir: f32, now: f64) {
        if count == 0 || to == self.index {
            return;
        }
        self.from = Some(self.index);
        self.index = to % count;
        self.dir = dir;
        self.started = now;
    }

    /// Tiến độ chuyển đã làm mượt (0..1), dạng chậm dần khi tới nơi (ease-out bậc ba).
    fn progress(&self, now: f64) -> f32 {
        let t = ((now - self.started) / HERO_TRANSITION).clamp(0.0, 1.0) as f32;
        1.0 - (1.0 - t).powi(3)
    }
}

/// Màu riêng của một mục (logo hoặc màu sắp ra mắt).
fn item_tint(item: &StoreItem) -> egui::Color32 {
    use library::Listed;
    let rgb = match item {
        StoreItem::App(e) => library::tile_color(&e.app),
        StoreItem::Upcoming { app, .. } => app.tint_rgb(),
    };
    // Màu quá sáng (ví dụ logo nền trắng) thì nền pha ra gần như trắng: dùng màu ổn định theo mã app.
    let rgb = if feco_launcher::style::luminance(rgb) > 0.7 {
        library::tile_color(item.app_id())
    } else {
        rgb
    };
    let [r, g, b] = rgb;
    egui::Color32::from_rgb(r, g, b)
}

/// Nhãn nhỏ phía trên tên trong slide và ô.
fn item_kicker(item: &StoreItem) -> &'static str {
    match item {
        StoreItem::App(_) => t("Nổi bật"),
        StoreItem::Upcoming { .. } => t("Sắp ra mắt"),
    }
}

/// Vẽ một slide vào `rect`: nền màu nhạt của app, vòng trang trí, logo lớn bên phải, nhãn, tên,
/// mô tả và nút "Xem chi tiết" bên trái. Trả `true` khi bấm nút.
fn hero_slide(ui: &mut egui::Ui, rect: egui::Rect, clip: egui::Rect, item: &StoreItem) -> bool {
    use library::Listed;
    // Chỉ vẽ trong phần slide đang thấy được (giao với vùng cuộn), để khi cuộn trang slide không
    // tràn lên trên.
    let clip = clip.intersect(ui.clip_rect());
    let tint = item_tint(item);
    let painter = ui.painter().with_clip_rect(clip);
    painter.rect_filled(rect, f32::from(vs::R_LG), mix(vs::CARD, tint, 0.2));
    let logo_c = egui::pos2(rect.right() - rect.width() * 0.24, rect.center().y);
    for (k, a) in [(1.55, 0.10), (1.15, 0.14)] {
        painter.circle_filled(
            logo_c,
            rect.height() * 0.5 * k,
            egui::Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), (a * 255.0) as u8),
        );
    }
    let logo = (rect.height() * 0.46).min(176.0);
    let mut icon_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_center_size(logo_c, egui::vec2(logo, logo))),
    );
    icon_ui.set_clip_rect(clip);
    app_icon(&mut icon_ui, item.app_id(), item.title(), logo);
    // Khối chữ canh giữa theo chiều dọc: dùng chiều cao đo được ở khung hình trước.
    let measured = egui::Id::unique(("hero-text-height", item.app_id()));
    let text_h: f32 = ui.ctx().data(|d| d.get_temp(measured)).unwrap_or(0.0);
    let top = (rect.center().y - text_h / 2.0).max(rect.top() + 28.0);
    let text = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 36.0, top),
        egui::pos2(rect.left() + rect.width() * 0.52, rect.bottom() - 28.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("hero-slide", item.app_id()))
            .max_rect(text)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(clip);
    child.style_mut().interaction.selectable_labels = false;
    child.spacing_mut().item_spacing.y = 8.0;
    child.label(
        egui::RichText::new(item_kicker(item).to_uppercase())
            .font(bold(12.0))
            .color(vs::ACCENT),
    );
    child.add(
        egui::Label::new(
            egui::RichText::new(item.title())
                .font(bold(32.0))
                .color(vs::HEADING),
        )
        .wrap(),
    );
    let sub = item
        .info()
        .summary
        .clone()
        .unwrap_or_else(|| byline(item.info()));
    if !sub.is_empty() {
        child.add(egui::Label::new(egui::RichText::new(sub).size(15.0).color(vs::FG)).wrap());
    }
    child.add_space(4.0);
    let clicked = primary_button(&mut child, true, Icon::ChevronRight, t("Xem chi tiết"));
    let height = child.min_rect().height();
    if (height - text_h).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(measured, height));
        ui.ctx().request_repaint();
    }
    clicked
}

/// Ô nhỏ bên phải khu nổi bật: nền màu nhạt, logo, nhãn và tên ở góc dưới. Trả `true` khi bấm.
fn hero_tile(ui: &mut egui::Ui, rect: egui::Rect, item: &StoreItem) -> bool {
    use library::Listed;
    let id = ui.scope_id().with(("hero-tile", item.app_id()));
    let response = ui.interact(rect, id, egui::Sense::click());
    let tint = item_tint(item);
    let fill = mix(vs::CARD, tint, if response.hovered() { 0.26 } else { 0.18 });
    ui.painter().rect_filled(rect, f32::from(vs::R_LG), fill);
    if response.hovered() || response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            f32::from(vs::R_LG),
            egui::Stroke::new(1.5, vs::ACCENT),
            egui::StrokeKind::Inside,
        );
    }
    let logo = (rect.height() * 0.42).clamp(40.0, 96.0);
    icon_in(
        ui,
        egui::Rect::from_center_size(
            egui::pos2(
                rect.right() - logo * 0.5 - 20.0,
                rect.top() + logo * 0.5 + 18.0,
            ),
            egui::vec2(logo, logo),
        ),
        item.app_id(),
        item.title(),
    );
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let name = painter.layout(
        item.title().to_owned(),
        bold(17.0),
        vs::HEADING,
        rect.width() - 36.0,
    );
    let name_pos = egui::pos2(rect.left() + 18.0, rect.bottom() - 16.0 - name.size().y);
    let kicker = painter.layout_no_wrap(item_kicker(item).to_uppercase(), bold(11.0), vs::ACCENT);
    painter.galley(
        egui::pos2(name_pos.x, name_pos.y - kicker.size().y - 2.0),
        kicker,
        vs::ACCENT,
    );
    painter.galley(name_pos, name, vs::HEADING);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(t("Xem chi tiết"))
        .clicked()
}

// ---- Panel và hàng thẻ có lật trang ở trang Khám phá.

/// Số hàng trong một trang của panel nhóm app.
const PANEL_ROWS: usize = 2;
/// Thời gian mỗi trang của hàng thẻ đứng yên trước khi tự chuyển.
const SHELF_DWELL: f64 = 5.0;

/// Bề rộng mong muốn của một thẻ trong hàng thẻ.
const SHELF_TILE: f32 = 300.0;

/// Trạng thái lật trang của một panel hoặc hàng thẻ (lưu trong bộ nhớ tạm của egui).
#[derive(Clone, Default)]
struct Pager {
    page: usize,
    from: Option<usize>,
    started: f64,
    /// Chuyển tới (trang mới trượt vào từ bên phải), kể cả khi tự quay từ trang cuối về trang đầu.
    forward: bool,
}

/// Tiêu đề hàng có lật trang và nút ‹ › bên phải khi có nhiều trang. `link`: tiêu đề có dấu › và
/// bấm được (mở danh sách đầy đủ). Trả `true` khi bấm tiêu đề.
fn shelf_header(ui: &mut egui::Ui, title: &str, id: egui::Id, pages: usize, link: bool) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        if link {
            let response = ui
                .add(
                    egui::Label::new(
                        egui::RichText::new(format!("{title} ›"))
                            .font(bold(20.0))
                            .color(vs::HEADING),
                    )
                    .sense(egui::Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t("Xem tất cả"));
            clicked = response.clicked();
        } else {
            ui.label(
                egui::RichText::new(title)
                    .font(bold(20.0))
                    .color(vs::HEADING),
            );
        }
        if pages > 1 {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let now = ui.input(|i| i.time);
                let mut state: Pager = ui.data(|d| d.get_temp(id)).unwrap_or_default();
                let next = round_icon_button(
                    ui,
                    Icon::ChevronRight,
                    t("Phím mũi tên phải"),
                    state.page + 1 < pages,
                );
                let prev = round_icon_button(
                    ui,
                    Icon::ChevronLeft,
                    t("Phím mũi tên trái"),
                    state.page > 0,
                );
                if next || prev {
                    state.from = Some(state.page);
                    state.page = if next { state.page + 1 } else { state.page - 1 };
                    state.forward = next;
                    state.started = now;
                    ui.data_mut(|d| d.insert_temp(id, state));
                }
            });
        }
    });
    clicked
}

/// Vẽ trang hiện tại trong `area`; khi vừa lật trang thì trang cũ trượt ra, trang mới trượt vào
/// ([`HERO_TRANSITION`], ease-out), chỉ vẽ trong `area`.
fn paged(
    ui: &mut egui::Ui,
    id: egui::Id,
    area: egui::Rect,
    pages: usize,
    mut draw: impl FnMut(&mut egui::Ui, usize, egui::Rect),
) {
    let now = ui.input(|i| i.time);
    let mut state: Pager = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    if state.page >= pages {
        state = Pager::default();
        ui.data_mut(|d| d.insert_temp(id, state.clone()));
    }
    let t = if motion() {
        ((now - state.started) / HERO_TRANSITION).clamp(0.0, 1.0) as f32
    } else {
        1.0
    };
    let p = 1.0 - (1.0 - t).powi(3);
    let clip = area.intersect(ui.clip_rect());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.set_clip_rect(clip);
    match state.from.filter(|_| t < 1.0) {
        Some(from) => {
            let dir = if state.forward { 1.0 } else { -1.0 };
            let w = area.width() + 24.0;
            draw(
                &mut child,
                from,
                area.translate(egui::vec2(-dir * p * w, 0.0)),
            );
            draw(
                &mut child,
                state.page,
                area.translate(egui::vec2(dir * (1.0 - p) * w, 0.0)),
            );
            ui.ctx().request_repaint();
        }
        None => draw(&mut child, state.page, area),
    }
}

/// Thẻ trong hàng thẻ: ảnh chụp thật của sản phẩm phủ cả thẻ (chưa có ảnh thì nền màu của app với
/// logo lớn), dải tối mờ dần ở đáy với logo, tên, mô tả và nhãn "Sắp ra mắt"; rê chuột thì viền
/// xanh ngọc. Trả `true` khi bấm.
fn shelf_tile(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    item: &StoreItem,
    shot: Option<&egui::TextureHandle>,
) -> bool {
    use library::Listed;
    let response = ui.interact(
        rect,
        ui.scope_id().with(("shelf-tile", item.app_id())),
        egui::Sense::click(),
    );
    let hovered = response.hovered() || response.has_focus();
    let clip = rect.intersect(ui.clip_rect());
    let painter = ui.painter().with_clip_rect(clip);
    let radius = 14.0_f32;
    let r8 = radius as u8;
    let tint = item_tint(item);
    // Nền: ảnh chụp (lấp đầy khung, cắt phần thừa) hoặc màu của app với logo lớn.
    match shot {
        Some(tex) => {
            egui::Image::new((tex.id(), rect.size()))
                .uv(cover_uv(tex.size_vec2(), rect.size()))
                .corner_radius(radius)
                .paint_at(ui, rect);
        }
        None => {
            painter.rect_filled(rect, radius, tint);
            let logo = (rect.height() * 0.42).clamp(56.0, 112.0);
            let mut icon_ui = ui.new_child(egui::UiBuilder::new().max_rect(
                egui::Rect::from_center_size(
                    egui::pos2(rect.center().x, rect.top() + rect.height() * 0.38),
                    egui::vec2(logo, logo),
                ),
            ));
            icon_ui.set_clip_rect(clip);
            app_icon(&mut icon_ui, item.app_id(), item.title(), logo);
        }
    }
    // Dải tối ở đáy: mờ dần từ trong suốt lên đậm, để chữ trắng luôn đọc được trên ảnh.
    let band_h = 64.0_f32.min(rect.height() * 0.5);
    let fade_h = 40.0_f32.min(rect.height() * 0.3);
    let band = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - band_h), rect.max);
    let dark = egui::Color32::from_black_alpha(165);
    painter.rect_filled(
        band,
        egui::CornerRadius {
            nw: 0,
            ne: 0,
            sw: r8,
            se: r8,
        },
        dark,
    );
    let fade = egui::Rect::from_min_max(
        egui::pos2(rect.left(), band.top() - fade_h),
        egui::pos2(rect.right(), band.top()),
    );
    let mut mesh = egui::Mesh::default();
    let clear = egui::Color32::TRANSPARENT;
    mesh.colored_vertex(fade.left_top(), clear);
    mesh.colored_vertex(fade.right_top(), clear);
    mesh.colored_vertex(fade.right_bottom(), dark);
    mesh.colored_vertex(fade.left_bottom(), dark);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
    // Logo, tên, mô tả và nhãn trên dải tối.
    let icon = 40.0;
    let row = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 14.0, band.center().y - icon / 2.0),
        egui::pos2(rect.right() - 14.0, band.center().y + icon / 2.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.set_clip_rect(clip);
    child.style_mut().interaction.selectable_labels = false;
    child.spacing_mut().item_spacing.x = 10.0;
    app_icon(&mut child, item.app_id(), item.title(), icon);
    child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if let StoreItem::Upcoming { .. } = item {
            egui::Frame::new()
                .fill(egui::Color32::from_white_alpha(38))
                .corner_radius(10.0)
                .inner_margin(egui::Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(t("Sắp ra mắt"))
                            .font(bold(12.0))
                            .color(egui::Color32::WHITE),
                    );
                });
        }
        let text_w = ui.available_width().max(40.0);
        ui.allocate_ui_with_layout(
            egui::vec2(text_w, icon),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(text_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(item.title())
                            .font(bold(16.0))
                            .color(egui::Color32::WHITE),
                    )
                    .truncate(),
                );
                let sub = item.info().summary.clone().unwrap_or_default();
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(sub)
                            .size(12.5)
                            .color(egui::Color32::from_white_alpha(215)),
                    )
                    .truncate(),
                );
            },
        );
    });
    if hovered {
        painter.rect_stroke(
            rect,
            radius,
            egui::Stroke::new(2.0, vs::ACCENT),
            egui::StrokeKind::Inside,
        );
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(t("Xem chi tiết"))
        .clicked()
}

/// Biểu tượng chữ cái đầu của app, màu cố định theo mã app (design E4).
fn app_icon(ui: &mut egui::Ui, app_id: &str, title: &str, size: f32) -> egui::Response {
    // Không nhận chuột: bấm vào biểu tượng là bấm vào ô hoặc hàng chứa nó.
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    if let Some(texture) = icon_texture(ui.ctx(), app_id) {
        egui::Image::new((texture.id(), egui::vec2(size, size)))
            .corner_radius(size * 0.22)
            .paint_at(ui, rect);
        return response;
    }
    let [r, g, b] = library::tile_color(app_id);
    let painter = ui.painter();
    painter.rect_filled(rect, size * 0.22, egui::Color32::from_rgb(r, g, b));
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        library::monogram(title),
        egui::FontId::proportional(size * 0.38),
        egui::Color32::WHITE,
    );
    response
}

/// Bộ lọc "Sắp ra mắt" ở trang Ứng dụng (không trùng mã nhóm nào).
const UPCOMING_FILTER: &str = "upcoming:*";

/// Mã của phần mềm sắp ra mắt trong lưới Cửa hàng (không trùng mã app, vốn không có dấu `:`).
const UPCOMING_PREFIX: &str = "upcoming:";

/// Một ô trong Cửa hàng: app cài được, hoặc phần mềm sắp ra mắt (thay đổi launcher-store-sync).
#[derive(Clone)]
enum StoreItem {
    App(CatalogEntry),
    Upcoming {
        id: String,
        app: UpcomingApp,
        info: feco_launcher::AppInfo,
    },
}

impl StoreItem {
    fn upcoming(app: &UpcomingApp) -> Self {
        StoreItem::Upcoming {
            id: format!("{UPCOMING_PREFIX}{}", app.slug),
            info: feco_launcher::AppInfo {
                summary: (!app.tagline.is_empty()).then(|| app.tagline.clone()),
                developer: (!app.developer.is_empty()).then(|| app.developer.clone()),
                ..Default::default()
            },
            app: app.clone(),
        }
    }
}

impl library::Listed for StoreItem {
    fn app_id(&self) -> &str {
        match self {
            StoreItem::App(e) => &e.app,
            StoreItem::Upcoming { id, .. } => id,
        }
    }
    fn title(&self) -> &str {
        match self {
            StoreItem::App(e) => &e.title,
            StoreItem::Upcoming { app, .. } => &app.name,
        }
    }
    fn info(&self) -> &feco_launcher::AppInfo {
        match self {
            StoreItem::App(e) => &e.info,
            StoreItem::Upcoming { info, .. } => info,
        }
    }
}

/// Ghi nhận logo của phần mềm sắp ra mắt (PNG base64 từ `GET /v1/upcoming`).
fn register_upcoming_icons(apps: &[UpcomingApp]) {
    use base64::Engine;
    let mut sources = icon_sources().lock().expect("khóa");
    for a in apps {
        let key = format!("{UPCOMING_PREFIX}{}", a.slug);
        if sources.contains_key(&key) {
            continue;
        }
        if let Some(bytes) = a
            .icon
            .as_deref()
            .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
        {
            sources.insert(key, Arc::new(bytes));
        }
    }
}

/// Nhãn dạng viên thuốc (badge của design system VietSoft): nền và chữ cùng tông.
fn pill(ui: &mut egui::Ui, text: &str, fill: egui::Color32, fg: egui::Color32) {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(8, 1))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(egui::RichText::new(text).font(bold(12.0)).color(fg)).truncate(),
            );
        });
}

/// Nhãn "Sắp ra mắt" (cùng chữ với web).
fn coming_soon_badge(ui: &mut egui::Ui) {
    pill(ui, t("Sắp ra mắt"), vs::ACCENT_SOFT, vs::ACCENT_INK);
}

/// Nhãn thay cho nút Cài khi app chưa có bản cho máy này. Dùng `Button` không nhận bấm để cao theo
/// chữ như các nút cùng chỗ, không giãn theo chiều cao của hàng.
fn unavailable_badge(ui: &mut egui::Ui, text: &str) {
    ui.add(
        egui::Button::new(
            egui::RichText::new(text)
                .font(bold(12.0))
                .color(vs::MUTED_FG),
        )
        .fill(vs::MUTED)
        .stroke(egui::Stroke::NONE)
        .corner_radius(10.0)
        .sense(egui::Sense::hover()),
    );
}

/// Nút cửa sổ ở góc phải header (thay thanh tiêu đề của hệ điều hành): Thu nhỏ, Phóng to/Khôi
/// phục, Đóng (đỏ khi rê chuột). Mỗi nút rộng 46 px, cao bằng header.
fn window_controls(ui: &mut egui::Ui, maximized: bool) {
    let h = ui.available_height().max(40.0);
    for kind in [0u8, 1, 2] {
        // Vẽ từ phải sang trái: Đóng, Phóng to, Thu nhỏ.
        let (rect, response) = ui.allocate_exact_size(egui::vec2(46.0, h), egui::Sense::click());
        let close = kind == 0;
        let hovered = response.hovered();
        if hovered {
            let fill = if close {
                egui::Color32::from_rgb(0xC4, 0x2B, 0x1C)
            } else {
                vs::MUTED
            };
            ui.painter().rect_filled(rect, 0.0, fill);
        }
        let color = if close && hovered {
            egui::Color32::WHITE
        } else {
            vs::HEADING
        };
        let c = rect.center();
        let stroke = egui::Stroke::new(1.2, color);
        let p = ui.painter();
        let tip = match kind {
            0 => {
                let d = 5.0;
                p.line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], stroke);
                p.line_segment([c + egui::vec2(-d, d), c + egui::vec2(d, -d)], stroke);
                t("Đóng")
            }
            1 if maximized => {
                // Hai ô chồng nhau: khôi phục.
                p.rect_stroke(
                    egui::Rect::from_center_size(c + egui::vec2(-1.5, 1.5), egui::vec2(8.0, 8.0)),
                    1.0,
                    stroke,
                    egui::StrokeKind::Middle,
                );
                p.line_segment(
                    [c + egui::vec2(-2.5, -4.5), c + egui::vec2(4.5, -4.5)],
                    stroke,
                );
                p.line_segment(
                    [c + egui::vec2(4.5, -4.5), c + egui::vec2(4.5, 2.5)],
                    stroke,
                );
                t("Khôi phục")
            }
            1 => {
                p.rect_stroke(
                    egui::Rect::from_center_size(c, egui::vec2(10.0, 10.0)),
                    1.0,
                    stroke,
                    egui::StrokeKind::Middle,
                );
                t("Phóng to")
            }
            _ => {
                p.line_segment(
                    [c + egui::vec2(-5.0, 0.0), c + egui::vec2(5.0, 0.0)],
                    stroke,
                );
                t("Thu nhỏ")
            }
        };
        if response.on_hover_text(tip).clicked() {
            let cmd = match kind {
                0 => egui::ViewportCommand::Close,
                1 => egui::ViewportCommand::Maximized(!maximized),
                _ => egui::ViewportCommand::Minimized(true),
            };
            ui.ctx().send_viewport_cmd(cmd);
        }
    }
}

/// Vùng kéo đổi cỡ ở mép và góc cửa sổ (cửa sổ không có khung của hệ điều hành). Không hiện khi
/// cửa sổ đang phóng to.
fn window_resize_handles(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    use egui::ResizeDirection as D;
    let r = ctx.content_rect();
    let e = 5.0;
    let c = 10.0;
    let zones = [
        (
            egui::Rect::from_min_max(r.min, egui::pos2(r.left() + c, r.top() + c)),
            D::NorthWest,
            egui::CursorIcon::ResizeNwSe,
        ),
        (
            egui::Rect::from_min_max(
                egui::pos2(r.right() - c, r.top()),
                egui::pos2(r.right(), r.top() + c),
            ),
            D::NorthEast,
            egui::CursorIcon::ResizeNeSw,
        ),
        (
            egui::Rect::from_min_max(
                egui::pos2(r.left(), r.bottom() - c),
                egui::pos2(r.left() + c, r.bottom()),
            ),
            D::SouthWest,
            egui::CursorIcon::ResizeNeSw,
        ),
        (
            egui::Rect::from_min_max(egui::pos2(r.right() - c, r.bottom() - c), r.max),
            D::SouthEast,
            egui::CursorIcon::ResizeNwSe,
        ),
        (
            egui::Rect::from_min_max(r.min, egui::pos2(r.right(), r.top() + e)),
            D::North,
            egui::CursorIcon::ResizeVertical,
        ),
        (
            egui::Rect::from_min_max(egui::pos2(r.left(), r.bottom() - e), r.max),
            D::South,
            egui::CursorIcon::ResizeVertical,
        ),
        (
            egui::Rect::from_min_max(r.min, egui::pos2(r.left() + e, r.bottom())),
            D::West,
            egui::CursorIcon::ResizeHorizontal,
        ),
        (
            egui::Rect::from_min_max(egui::pos2(r.right() - e, r.top()), r.max),
            D::East,
            egui::CursorIcon::ResizeHorizontal,
        ),
    ];
    egui::Area::new(egui::Id::unique("resize-handles"))
        .order(egui::Order::Foreground)
        .fixed_pos(r.min)
        .interactable(true)
        .show(ctx, |ui| {
            for (i, (zone, dir, cursor)) in zones.into_iter().enumerate() {
                let resp = ui
                    .interact(zone, ui.scope_id().with(("resize", i)), egui::Sense::drag())
                    .on_hover_cursor(cursor);
                if resp.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
                }
            }
        });
}

/// Mục menu có icon: cao 36 px, icon 18 px bên trái, chữ cách icon 10 px; rê chuột thì nền xám.
fn menu_item(ui: &mut egui::Ui, icon: Icon, text: &str, enabled: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(14.0),
        egui::Color32::PLACEHOLDER,
    );
    let width = ui
        .available_width()
        .min(260.0)
        .max(12.0 + 18.0 + 10.0 + galley.size().x + 12.0);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 36.0), sense);
    if enabled && (response.hovered() || response.has_focus()) {
        ui.painter().rect_filled(rect, f32::from(vs::R_SM), vs::BG);
    }
    let color = if enabled { vs::HEADING } else { vs::MUTED_FG };
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 12.0 + 9.0, rect.center().y),
        egui::vec2(18.0, 18.0),
    );
    icons::paint(ui.painter(), icon_rect, icon, vs::MUTED_FG);
    ui.painter().galley(
        egui::pos2(
            icon_rect.right() + 10.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Khoảng cách trong menu thả: mục cao 36 px, chữ cách mép 12 px, menu rộng tối thiểu 200 px.
fn menu_spacing(ui: &mut egui::Ui) {
    ui.spacing_mut().button_padding = egui::vec2(12.0, 8.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.set_min_width(200.0);
    // Menu không giãn theo chỗ trống của cửa sổ.
    ui.set_max_width(260.0);
}

/// Ảnh đại diện: chữ cái đầu trên nền cam nhạt.
fn avatar(ui: &mut egui::Ui, name: &str, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), size / 2.0, vs::ACCENT_SOFT);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        library::monogram(name),
        bold(size * 0.42),
        vs::ACCENT_INK,
    );
    response
}

/// Tên app trên thẻ: đậm, màu tiêu đề.
fn tile_title(title: &str) -> egui::RichText {
    egui::RichText::new(title)
        .font(bold(15.0))
        .color(vs::HEADING)
}

thread_local! {
    /// Đang vẽ trong ô hoặc hàng của lưới/danh sách: nút chính dạng viên thuốc cam nhạt thay cho
    /// nút cam đặc (bố cục kiểu kho ứng dụng của design system VietSoft).
    static TONAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Vẽ `f` với nút chính dạng viên thuốc cam nhạt (trong thẻ app).
fn tonal<R>(ui: &mut egui::Ui, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let before = TONAL.with(|c| c.replace(true));
    let radius = egui::CornerRadius::same(16);
    ui.spacing_mut().interact_size.y = TILE_BUTTON;
    let w = &mut ui.style_mut().visuals.widgets;
    w.inactive.corner_radius = radius;
    w.hovered.corner_radius = radius;
    w.active.corner_radius = radius;
    let out = f(ui);
    TONAL.with(|c| c.set(before));
    out
}

/// Trong hàng và ô app (nút dạng viên thuốc) chữ dài làm tên app bị cắt: dùng chữ ngắn "Đăng nhập".
fn short_in_tile(label: &'static str) -> &'static str {
    if TONAL.with(std::cell::Cell::get) {
        t("Đăng nhập")
    } else {
        label
    }
}

/// Nút hành động chính: nền xanh ngọc chữ trắng; trong hàng và ô app là viên thuốc xanh ngọc nhạt.
fn primary_button(ui: &mut egui::Ui, enabled: bool, icon: Icon, text: &str) -> bool {
    // Trong hàng và ô app: viên thuốc xanh ngọc nhạt, chỉ có chữ (bản "Kiểu App Store").
    let (colors, icon) = if TONAL.with(std::cell::Cell::get) {
        ([vs::ACCENT_SOFT, vs::ACCENT_SOFT_HOVER, vs::ACCENT], None)
    } else {
        ([vs::ACCENT, vs::ACCENT_HOVER, vs::ON_ACCENT], Some(icon))
    };
    icons::filled(ui, icon, text, colors, enabled, 0.0).clicked()
}

fn size_mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// "Nhà phát triển · Nhóm" (bỏ phần trống).
fn byline(info: &feco_launcher::AppInfo) -> String {
    let category = library::category_label(&library::category_of(info));
    let line = match &info.developer {
        Some(d) => format!("{d} · {category}"),
        None => category,
    };
    // Nhãn "App web" (launcher-sidebar-and-web-apps).
    if info.web {
        format!("{} · {line}", t("App web"))
    } else {
        line
    }
}

/// Chữ của nút cài: "Thêm" cho app web (vào Thư viện, không cài gì lên máy), "Cài" cho app desktop.
fn install_label(entry: &CatalogEntry) -> &'static str {
    if entry.is_web() {
        t("Thêm")
    } else {
        t("Cài")
    }
}

/// Lề trong của ô lưới.
const TILE_MARGIN: f32 = 16.0;

/// Chiều cao nút trong ô và hàng app (`control-sm-desktop`).
const TILE_BUTTON: f32 = 32.0;

/// Số cột và chiều rộng mỗi ô: càng nhiều cột càng tốt mà ô không hẹp hơn `min_width`; các ô
/// trải đều để hàng lấp đầy chiều rộng.
fn grid_columns(available: f32, min_width: f32, gap: f32) -> (usize, f32) {
    let columns = (((available + gap) / (min_width + gap)).floor() as usize).max(1);
    let width = ((available - gap * (columns - 1) as f32) / columns as f32).floor();
    (columns, width.max(1.0))
}

/// Thẻ (`.card` của VietSoft): nền trắng, viền 1px, bo 20 px.
fn card_frame(_ui: &egui::Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(vs::CARD)
        .stroke(egui::Stroke::new(1.0, vs::BORDER))
        .corner_radius(f32::from(vs::R_LG))
        .inner_margin(16.0)
}

impl LauncherApp {
    fn set_prefs(&mut self, prefs: Prefs) {
        let prefs = prefs.sanitized();
        if prefs == self.prefs {
            return;
        }
        let ai_changed = prefs.local_ai != self.prefs.local_ai;
        if ai_changed {
            let _rt = self.rt.enter();
            self.shared.local_ai.set_enabled(prefs.local_ai);
        }
        if prefs.local_ai_model != self.prefs.local_ai_model {
            let _rt = self.rt.enter();
            self.shared
                .local_ai
                .set_preferred(Some(prefs.local_ai_model.clone()));
        }
        self.prefs = prefs;
        if ai_changed && self.signed_in() {
            self.save_ai_mode(self.prefs.local_ai);
        }
        apply_prefs(&self.ctx, &self.prefs);
        if let Err(e) = self.prefs.save(&self.prefs_path) {
            self.notice = Some((true, tf("Không lưu được cài đặt: {}", &[&e])));
        }
    }

    /// Mục điều hướng: icon, trang, tên, số cần báo (bản cập nhật, thông báo chưa đọc).
    fn nav_entries(&self) -> [(Icon, Page, &'static str, usize); 6] {
        let unread = self.view.notifications.iter().filter(|n| !n.read).count();
        // Không tính bản đã bỏ qua, như hộp thoại "Có bản cập nhật mới" (app-update-notices U4).
        let updates = update_suggestions(&self.view.my_apps, &self.prefs.skipped_updates).len();
        [
            (Icon::Compass, Page::Discover, t("Khám phá"), 0),
            (Icon::Grid, Page::Categories, t("Ứng dụng"), 0),
            (Icon::Download, Page::Updates, t("Cập nhật"), updates),
            (Icon::Library, Page::Library, t("Thư viện"), 0),
            (Icon::Chat, Page::Messages, t("Tin nhắn"), self.chat.unread),
            (Icon::Bell, Page::Notifications, t("Thông báo"), unread),
        ]
    }

    /// Lựa chọn nơi chạy AI vừa đổi theo tài khoản (lúc đăng nhập): lưu vào cài đặt của máy. Bỏ qua
    /// ảnh chụp cũ hơn lựa chọn hiện tại (người dùng vừa bấm đổi).
    fn adopt_ai_mode(&mut self) {
        let local = self.view.ai_local;
        if local != self.prefs.local_ai && self.shared.local_ai.is_enabled() == local {
            self.prefs.local_ai = local;
            if let Err(e) = self.prefs.save(&self.prefs_path) {
                self.notice = Some((true, tf("Không lưu được cài đặt: {}", &[&e])));
            }
        }
    }

    /// Lưu nơi chạy AI vào tài khoản: mọi app con, web và app di động theo cùng lựa chọn.
    fn save_ai_mode(&mut self, local: bool) {
        self.run(t("Đang lưu lựa chọn AI..."), false, move |s| async move {
            let mode = if local { "local" } else { "cloud" };
            let token = s.identity.access_token().await.map_err(|e| e.to_string())?;
            s.identity
                .auth
                .set_ai_mode(&token, mode)
                .await
                .map_err(|e| tf("Chưa lưu được lựa chọn AI vào tài khoản: {}", &[&e]))?;
            Ok(if local {
                t("Đã chọn chạy AI trên máy này cho mọi app.").into()
            } else {
                t("Đã chọn AI đám mây của V-Eco cho mọi app.").into()
            })
        });
    }

    fn signed_in(&self) -> bool {
        matches!(
            self.view.sign_in,
            Some(SignIn::SignedIn) | Some(SignIn::Offline)
        )
    }

    /// Địa chỉ trang ví trên web.
    fn wallet_url(&self) -> Option<String> {
        let w = self.view.wallet.as_ref()?;
        Some(w.wallet_url.clone().unwrap_or_else(|| {
            self.shared
                .config
                .server
                .join("wallet")
                .map(|u| u.to_string())
                .unwrap_or_default()
        }))
    }

    fn wallet_tip(&self) -> &'static str {
        match &self.view.wallet {
            Some(w) if w.frozen => t("Ví V-Coin đang bị khóa"),
            _ => t("Số dư V-Coin · bấm để nạp hoặc rút"),
        }
    }

    /// Tiến độ chuyển động của icon menu `icon` (0..1; 1 là đứng yên); đang chạy thì vẽ lại.
    fn icon_anim(&self, ui: &egui::Ui, icon: Icon) -> f32 {
        match self.nav_anim {
            Some((i, start)) if i == icon && motion() => {
                let t = ((ui.input(|i| i.time) - start) / icons::anim_duration(icon)) as f32;
                if t < 1.0 {
                    ui.ctx().request_repaint();
                }
                t
            }
            _ => 1.0,
        }
    }

    /// Bấm một icon menu: ghi lại để chạy chuyển động.
    fn start_icon_anim(&mut self, ui: &egui::Ui, icon: Icon) {
        if motion() {
            self.nav_anim = Some((icon, ui.input(|i| i.time)));
        }
    }

    /// Chấm và chữ trạng thái kết nối.
    fn connection(&self) -> (egui::Color32, &'static str) {
        if self.view.online {
            (vs::GREEN, t("Đã kết nối"))
        } else {
            (vs::WAIT_FG, t("Đang ngoại tuyến"))
        }
    }

    /// Thanh bên đầy đủ: logo, mục điều hướng có huy hiệu số, trạng thái, nút công cụ, tài khoản.
    /// Header: trái là nút thu gọn thanh bên và logo; giữa là ô tìm; phải là nút cập nhật
    /// VietLauncher (khi có), trạng thái kết nối kèm nút Đồng bộ, và tài khoản.
    fn header(&mut self, ui: &mut egui::Ui, collapsed: bool, actions: &mut Vec<Action>) {
        // Cả header là vùng kéo cửa sổ (các nút vẽ sau được ưu tiên); nhấp đúp để phóng to/khôi
        // phục.
        let bar = ui.max_rect();
        let drag = ui.interact(
            bar,
            ui.scope_id().with("title-drag"),
            egui::Sense::click_and_drag(),
        );
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        if drag.double_clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        } else if drag.drag_started_by(egui::PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            // Trái: cùng bề rộng với thanh bên để ô tìm thẳng hàng với vùng nội dung.
            // Bề rộng cố định (bằng thanh bên mở rộng) để thu gọn thanh bên không làm ô tìm xê dịch.
            let left_w = sidebar_width(false) - 14.0;
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, 40.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(left_w);
                    ui.spacing_mut().interact_size.y = 36.0;
                    let (icon, tip) = if collapsed {
                        (Icon::Menu, t("Mở rộng thanh bên (Ctrl+B)"))
                    } else {
                        (Icon::PanelLeft, t("Thu gọn thanh bên (Ctrl+B)"))
                    };
                    if icons::button(ui, icon, tip, false, true).clicked() {
                        actions.push(Action::ToggleSidebar);
                    }
                    // Chỉ logo (tên app có trong tooltip).
                    app_icon(ui, "f-launcher", "V Launcher", 28.0).on_hover_text("VietLauncher");
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                window_controls(ui, maximized);
                ui.add_space(10.0);
                ui.spacing_mut().item_spacing.x = 8.0;
                self.header_account(ui, actions);
                self.header_status(ui, actions);
                self.header_update(ui, actions);
                // Giữa: ô tìm, tối đa 560 px, canh giữa phần còn lại.
                let avail = ui.available_width();
                ui.allocate_ui_with_layout(
                    egui::vec2(avail, 40.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        let w = avail.clamp(160.0, 560.0);
                        ui.add_space(((avail - w) / 2.0).max(0.0).min(avail));
                        self.search_box(ui, w);
                    },
                );
            });
        });
    }

    /// Ô tìm: tìm app trong Cửa hàng (kể cả app đã cài); Esc hoặc nút x để xóa. Nền xám nhạt, viền
    /// xanh khi đang gõ.
    fn search_box(&mut self, ui: &mut egui::Ui, width: f32) {
        ui.scope(|ui| {
            ui.visuals_mut().text_edit_bg_color = Some(vs::BG);
            ui.visuals_mut().extreme_bg_color = vs::BG;
            let w = &mut ui.style_mut().visuals.widgets;
            for state in [&mut w.inactive, &mut w.hovered] {
                state.bg_stroke = egui::Stroke::new(1.0, vs::BORDER);
                state.corner_radius = egui::CornerRadius::same(20);
            }
            w.active.corner_radius = egui::CornerRadius::same(20);
            ui.visuals_mut().selection.stroke = egui::Stroke::new(1.5, vs::RING);
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.store_filter.text)
                    .hint_text(t("Tìm kiếm"))
                    .margin(egui::Margin {
                        left: 38,
                        right: 32,
                        top: 9,
                        bottom: 9,
                    })
                    .desired_width(width),
            );
            let r = response.rect;
            let icon = egui::Rect::from_center_size(
                egui::pos2(r.left() + 20.0, r.center().y),
                egui::vec2(16.0, 16.0),
            );
            icons::paint(ui.painter(), icon, Icon::Search, vs::MUTED_FG);
            if response.changed() {
                self.detail = None;
            }
            if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.store_filter.text.clear();
            }
            if !self.store_filter.text.is_empty() {
                let x = egui::Rect::from_center_size(
                    egui::pos2(r.right() - 18.0, r.center().y),
                    egui::vec2(20.0, 20.0),
                );
                let clear = ui
                    .interact(x, ui.scope_id().with("clear-search"), egui::Sense::click())
                    .on_hover_text(t("Xóa bộ lọc"));
                icons::paint(ui.painter(), x.shrink(3.0), Icon::Close, vs::MUTED_FG);
                if clear.clicked() {
                    self.store_filter.text.clear();
                }
            }
        });
    }

    /// Bản VietLauncher mới đã tải xong: nút "Cập nhật" dạng viên thuốc, bấm để khởi động lại.
    fn header_update(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let Some(version) = &self.view.self_update_ready else {
            return;
        };
        let tip = tf(
            "VietLauncher {} đã tải xong. Khởi động lại để cập nhật.",
            &[version],
        );
        let clicked = tonal(ui, |ui| {
            ui.spacing_mut().interact_size.y = 32.0;
            let r = ui.scope(|ui| primary_button(ui, true, Icon::ArrowUp, t("Cập nhật")));
            r.response.on_hover_text(tip);
            r.inner
        });
        if clicked {
            actions.push(Action::RestartForUpdate);
        }
    }

    /// Trạng thái kết nối: chấm màu kèm chữ (không chỉ dựa vào màu) và giờ đồng bộ; nút Đồng bộ.
    fn header_status(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.spacing_mut().interact_size.y = 36.0;
        let idle = self.busy.is_none();
        let sync_tip = match self.view.last_sync {
            Some(at) => tf(
                "Đồng bộ lúc {}",
                &[&at
                    .to_zoned(jiff::tz::TimeZone::system())
                    .strftime("%H:%M %d/%m")],
            ),
            None => t("Đồng bộ").to_owned(),
        };
        if icons::button(ui, Icon::Sync, &sync_tip, false, idle).clicked() {
            actions.push(Action::Sync);
        }
        let (color, label) = self.connection();
        // Cửa sổ hẹp: chỉ còn chấm (chữ trong tooltip).
        let wide = ui.ctx().content_rect().width() >= 1100.0;
        let response = if wide {
            ui.label(egui::RichText::new(label).size(13.0).color(vs::MUTED_FG))
        } else {
            ui.allocate_exact_size(egui::vec2(0.0, 0.0), egui::Sense::hover())
                .1
        };
        let (dot, dot_resp) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, color);
        dot_resp.on_hover_text(format!("{label} · {sync_tip}"));
        response.on_hover_text(sync_tip);
    }

    /// Tài khoản ở góc phải header. Đã đăng nhập: ảnh đại diện, tên và mũi tên; bấm mở menu (số dư
    /// V-Coin, V-Eco trên web, lối tắt theo vai trò, Cài đặt, Đăng xuất). Chưa đăng nhập: nút
    /// Đăng nhập và nút "..." mở cùng menu.
    fn header_account(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let idle = self.busy.is_none();
        if !self.signed_in() {
            ui.spacing_mut().interact_size.y = 36.0;
            if primary_button(ui, idle, Icon::SignIn, t("Đăng nhập")) {
                actions.push(Action::Login);
            }
            return;
        }
        let name = self
            .view
            .user
            .clone()
            .unwrap_or_else(|| t("Đã đăng nhập").into());
        // Chỉ ảnh đại diện (tên trong tooltip); bấm mở menu tài khoản.
        let (rect, response) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::click());
        let open = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(egui::Id::unique("account-menu")))
            .unwrap_or(false);
        if response.hovered() || open {
            ui.painter().circle_filled(rect.center(), 20.0, vs::BG);
        }
        if response.has_focus() {
            ui.painter()
                .circle_stroke(rect.center(), 20.0, egui::Stroke::new(2.0, vs::RING));
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(
            egui::Rect::from_center_size(rect.center(), egui::vec2(32.0, 32.0)),
        ));
        avatar(&mut child, &name, 32.0);
        let tip = match &self.view.role {
            Some(role) => format!("{name} · {}", role_label(&role.role)),
            None => name.clone(),
        };
        let response = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip);
        // Menu tài khoản tự vẽ (Area) để mở/đóng có hiệu ứng: mờ dần và trượt xuống 6 px, mở
        // 300 ms, đóng 200 ms (đóng nhanh hơn mở), ease-out; tắt khi người dùng tắt chuyển động.
        let ctx = ui.ctx().clone();
        let menu_id = egui::Id::unique("account-menu");
        let mut open = ctx.data(|d| d.get_temp::<bool>(menu_id).unwrap_or(false));
        if response.clicked() {
            open = !open;
        }
        let duration = match (MOTION.load(std::sync::atomic::Ordering::Relaxed), open) {
            (false, _) => 0.0,
            (true, true) => 0.3,
            (true, false) => 0.2,
        };
        let shown = ctx.animate_bool_with_time_and_easing(
            menu_id.with("t"),
            open,
            duration,
            egui::emath::easing::quadratic_out,
        );
        if shown > 0.0 {
            let pos = egui::pos2(rect.right(), rect.bottom() + 6.0);
            let area = egui::Area::new(menu_id)
                .kind(egui::UiKind::Menu)
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .pivot(egui::Align2::RIGHT_TOP)
                .interactable(open)
                .fade_in(false)
                .show(&ctx, |ui| {
                    ui.multiply_opacity(shown);
                    egui::Frame::menu(ui.style()).show(ui, |ui| {
                        menu_spacing(ui);
                        // Số dư V-Coin: mở ví trên web.
                        if let (Some(w), Some(url)) = (
                            self.view.wallet.as_ref().filter(|_| self.view.fcoin),
                            self.wallet_url(),
                        ) {
                            if ui
                                .button(format!("{} · {}", coins(w.balance), self.wallet_tip()))
                                .clicked()
                            {
                                actions.push(Action::OpenLink(url));
                                ui.close();
                            }
                            ui.separator();
                        }
                        self.account_menu(ui, actions);
                    });
                });
            // Phóng to từ góc trên phải (dưới ảnh đại diện) 92% -> 100% và trượt xuống 10 px.
            let scale = 0.92 + 0.08 * shown;
            let offset = egui::vec2(0.0, -10.0 * (1.0 - shown));
            let anchor = pos.to_vec2();
            ctx.set_transform_layer(
                area.response.layer_id,
                egui::emath::TSTransform::new(anchor * (1.0 - scale) + offset, scale),
            );
            // Đóng khi chọn một mục, bấm ra ngoài menu hoặc nhấn Esc.
            let clicked_outside = ctx.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !area.response.rect.contains(p) && !rect.contains(p))
            });
            if area.response.should_close()
                || clicked_outside
                || ctx.input(|i| i.key_pressed(egui::Key::Escape))
            {
                open = false;
            }
        }
        ctx.data_mut(|d| d.insert_temp(menu_id, open));
    }

    /// Thanh bên đầy đủ: các mục điều hướng (logo, ô tìm, trạng thái và tài khoản nằm ở header).
    fn sidebar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.add_space(4.0);
        let width = ui.available_width();
        // Cài đặt ở cuối thanh bên (mở hộp thoại Cài đặt).
        egui::Panel::bottom("nav-settings")
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 0,
                right: 0,
                top: 8,
                bottom: 4,
            }))
            .show(ui, |ui| {
                let (line, _) =
                    ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
                ui.painter().hline(
                    line.x_range().shrink(8.0),
                    line.center().y,
                    egui::Stroke::new(1.0, vs::MUTED),
                );
                ui.add_space(8.0);
                let anim = self.icon_anim(ui, Icon::Gear);
                let response = icons::nav_item(
                    ui,
                    Icon::Gear,
                    t("Cài đặt"),
                    self.settings_open,
                    width,
                    0,
                    anim,
                );
                if response.clicked() {
                    self.start_icon_anim(ui, Icon::Gear);
                    actions.push(Action::OpenSettings);
                }
            });
        ui.spacing_mut().item_spacing.y = 4.0;
        let searching = self.searching();
        for (icon, page, name, count) in self.nav_entries() {
            // Nhóm kho ứng dụng tách khỏi nhóm trao đổi (Tin nhắn, Thông báo) bằng một vạch mảnh.
            if page == Page::Messages {
                ui.add_space(8.0);
                let (line, _) =
                    ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
                ui.painter().hline(
                    line.x_range().shrink(8.0),
                    line.center().y,
                    egui::Stroke::new(1.0, vs::MUTED),
                );
                ui.add_space(8.0);
            }
            let tip = match (page, count) {
                (_, 0) => None,
                (Page::Updates, n) => Some(tf("{} bản cập nhật", &[&n])),
                (Page::Messages, n) => Some(tf("Tin nhắn  ({})", &[&n])),
                (_, n) => Some(tf("Thông báo  ({})", &[&n])),
            };
            let selected = !searching && self.page == page;
            let anim = self.icon_anim(ui, icon);
            let mut response = icons::nav_item(ui, icon, name, selected, width, count, anim);
            if let Some(tip) = tip {
                response = response.on_hover_text(tip);
            }
            if response.clicked() {
                self.start_icon_anim(ui, icon);
                self.go(page);
            }
        }
    }

    /// Mục trong menu tài khoản (chỉ khi đã đăng nhập): các trang V-Eco trên web hiện thẳng (không
    /// menu con), lối tắt theo vai trò, Đăng xuất. Tin nhắn, Thông báo và Cài đặt ở thanh bên.
    fn account_menu(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        menu_spacing(ui);
        let server = self.shared.config.server.clone();
        for (icon, label, path) in [
            (Icon::Globe, t("Hồ sơ và vai trò"), ""),
            (Icon::Wallet, t("Ví V-Coin"), "wallet"),
            (Icon::Library, t("Ứng dụng của tôi"), "library"),
            (Icon::Grid, t("Dự án phần mềm"), "projects"),
            (Icon::List, t("Đơn xây app"), "orders"),
        ]
        .into_iter()
        .filter(|(_, _, path)| *path != "wallet" || self.view.fcoin)
        {
            if menu_item(ui, icon, label, true).clicked() {
                if let Ok(url) = server.join(path) {
                    actions.push(Action::OpenLink(url.to_string()));
                }
                ui.close();
            }
        }
        if let Some(role) = self.view.role.as_ref().filter(|_| self.signed_in()) {
            if let Some(url) = role.admin_console.as_ref().filter(|_| role.is_admin()) {
                if role.admin_sections.is_empty() {
                    if menu_item(ui, Icon::Shield, t("Bảng quản trị"), true).clicked() {
                        actions.push(Action::OpenLink(url.clone()));
                        ui.close();
                    }
                } else {
                    // Mở thẳng từng mục quản trị trên web (thay đổi admin-list-tools, L5).
                    ui.menu_button(t("Bảng quản trị"), |ui| {
                        menu_spacing(ui);
                        if ui.button(t("Trang chủ quản trị")).clicked() {
                            actions.push(Action::OpenLink(url.clone()));
                            ui.close();
                        }
                        for (key, link) in &role.admin_sections {
                            if ui.button(admin_section_label(key)).clicked() {
                                actions.push(Action::OpenLink(link.clone()));
                                ui.close();
                            }
                        }
                    });
                }
            }
            if let Some(url) = role
                .developer_portal
                .as_ref()
                .filter(|_| role.can_develop())
            {
                if menu_item(ui, Icon::Code, t("Cổng nhà phát triển"), true).clicked() {
                    actions.push(Action::OpenLink(url.clone()));
                    ui.close();
                }
            }
        }
        ui.separator();
        let idle = self.busy.is_none();
        if menu_item(ui, Icon::SignOut, t("Đăng xuất"), idle).clicked() {
            actions.push(Action::Logout);
            ui.close();
        }
    }

    /// Thanh bên thu gọn: chỉ icon, tooltip ghi tên, huy hiệu số (launcher-sidebar-and-web-apps).
    fn sidebar_compact(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        egui::Panel::bottom("nav-settings-compact")
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 6)))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let anim = self.icon_anim(ui, Icon::Gear);
                    if icons::nav_icon(ui, Icon::Gear, t("Cài đặt"), self.settings_open, anim)
                        .clicked()
                    {
                        self.start_icon_anim(ui, Icon::Gear);
                        actions.push(Action::OpenSettings);
                    }
                });
            });
        let badge_fill = vs::ACCENT;
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            for (icon, page, name, count) in self.nav_entries() {
                if page == Page::Messages {
                    ui.separator();
                }
                let tip = if count > 0 {
                    format!("{name} ({count})")
                } else {
                    name.to_owned()
                };
                let anim = self.icon_anim(ui, icon);
                let selected = !self.searching() && self.page == page;
                let response = icons::nav_icon(ui, icon, &tip, selected, anim);
                icons::badge(ui, response.rect, count, badge_fill);
                if response.clicked() {
                    self.start_icon_anim(ui, icon);
                    self.go(page);
                }
            }
        });
    }

    fn query(&self, store: bool) -> library::Query {
        let (filter, sort) = if store {
            (&self.store_filter, self.prefs.store_sort)
        } else {
            (&self.library_filter, self.prefs.library_sort)
        };
        library::Query {
            text: filter.text.clone(),
            category: filter.category.clone(),
            sort,
        }
    }

    /// Hiện khi không có app nào khớp bộ lọc (scenario "Không có kết quả").
    fn empty_result(&mut self, ui: &mut egui::Ui, store: bool) {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(t("Không có app nào khớp"));
            if ui.button(t("Xóa bộ lọc")).clicked() {
                if store {
                    self.store_filter = Filter::default();
                } else {
                    self.library_filter = Filter::default();
                    self.updates_only = false;
                }
            }
        });
    }

    /// Cỡ biểu tượng trong ô lưới: Thư viện là lưới biểu tượng lớn, Cửa hàng là hàng có biểu
    /// tượng bên trái (bố cục kiểu kho ứng dụng).
    fn tile_icon(&self, store: bool) -> f32 {
        let w = self.prefs.tile_size.width();
        if store {
            (w * 0.30).clamp(48.0, 56.0)
        } else {
            (w * 0.42).clamp(56.0, 88.0)
        }
    }

    /// Chiều cao chung của mọi ô lưới: biểu tượng, tên, dòng phụ, mô tả (nếu bật), phiên bản, nút.
    fn tile_height(&self, ui: &egui::Ui, store: bool) -> f32 {
        let body = ui.text_style_height(&egui::TextStyle::Body);
        let small = ui.text_style_height(&egui::TextStyle::Small);
        let gap = ui.spacing().item_spacing.y;
        let icon = self.tile_icon(store);
        let mut h = if store {
            TILE_MARGIN * 2.0 + icon.max(body + small + gap) + small + TILE_BUTTON + gap * 2.0
        } else {
            TILE_MARGIN * 2.0 + icon + body + 20.0 + TILE_BUTTON + gap * 3.0
        };
        if self.prefs.show_summary {
            h += small + gap;
        }
        h.ceil()
    }

    /// Lưới: mọi ô cùng kích thước, xếp liền nhau và trải đều chiều rộng (spec "Ô lưới đều nhau").
    /// Ô không viền; rê chuột thì hiện nền `vs-bg`.
    fn grid<T: library::Listed>(
        &self,
        ui: &mut egui::Ui,
        items: &[&T],
        height: f32,
        mut tile: impl FnMut(&Self, &mut egui::Ui, &T),
    ) -> Option<String> {
        let mut clicked = None;
        let gap = if self.prefs.compact { 8.0 } else { 16.0 };
        let min_width = self.prefs.tile_size.width() + TILE_MARGIN * 2.0;
        egui::ScrollArea::vertical()
            .content_margin(page_margin())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (columns, width) = grid_columns(ui.available_width(), min_width, gap);
                for row in items.chunks(columns) {
                    let (row_rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), height),
                        egui::Sense::hover(),
                    );
                    for (i, item) in row.iter().enumerate() {
                        let rect = egui::Rect::from_min_size(
                            row_rect.min + egui::vec2(i as f32 * (width + gap), 0.0),
                            egui::vec2(width, height),
                        );
                        let id = ui.scope_id().with(("tile", item.app_id()));
                        let response = ui.interact(rect, id, egui::Sense::click());
                        if response.hovered() || response.has_focus() {
                            ui.painter().rect_filled(rect, 16.0, vs::BG);
                        }
                        if response.has_focus() {
                            ui.painter().rect_stroke(
                                rect,
                                16.0,
                                egui::Stroke::new(2.0, vs::RING),
                                egui::StrokeKind::Inside,
                            );
                        }
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(rect.shrink(TILE_MARGIN))
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        child.set_clip_rect(rect.intersect(ui.clip_rect()));
                        // Chữ trong ô không chọn được, để bấm vào đâu cũng mở chi tiết.
                        child.style_mut().interaction.selectable_labels = false;
                        tonal(&mut child, |child| tile(self, child, item));
                        let response = response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(t("Xem chi tiết"));
                        if response.clicked() {
                            clicked = Some(item.app_id().to_owned());
                        }
                    }
                    ui.add_space(gap);
                }
            });
        clicked
    }

    /// Danh sách: mỗi app một hàng, kẻ vạch mảnh giữa các hàng; rê chuột thì hiện nền `vs-bg`.
    fn list<T: library::Listed>(
        &self,
        ui: &mut egui::Ui,
        items: &[&T],
        mut row: impl FnMut(&Self, &mut egui::Ui, &T),
    ) -> Option<String> {
        let mut clicked = None;
        let pad = if self.prefs.compact { 6 } else { 12 };
        egui::ScrollArea::vertical()
            .content_margin(page_margin())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for item in items {
                    let card = ui.scope_builder(
                        egui::UiBuilder::new().sense(egui::Sense::click()),
                        |ui| {
                            ui.style_mut().interaction.selectable_labels = false;
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let hovered = ui.response().hovered();
                            egui::Frame::new()
                                .fill(if hovered {
                                    vs::BG
                                } else {
                                    egui::Color32::TRANSPARENT
                                })
                                .corner_radius(f32::from(vs::R))
                                .inner_margin(egui::Margin::symmetric(12, pad))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    tonal(ui, |ui| ui.horizontal(|ui| row(self, ui, item)));
                                });
                        },
                    );
                    let rect = card.response.rect;
                    ui.painter().hline(
                        rect.x_range().shrink(12.0),
                        rect.bottom(),
                        egui::Stroke::new(1.0, vs::MUTED),
                    );
                    let card = card
                        .response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(t("Xem chi tiết"));
                    if card.clicked() {
                        clicked = Some(item.app_id().to_owned());
                    }
                }
            });
        clicked
    }

    /// Menu "..." của một app đã cài: cập nhật, quay lại, gỡ, mã nguồn.
    fn app_menu(&self, ui: &mut egui::Ui, app: &MyApp, actions: &mut Vec<Action>) {
        let idle = self.busy.is_none();
        let button = icons::button(ui, Icon::More, t("Thêm thao tác"), false, true);
        egui::Popup::menu(&button).show(|ui| {
            menu_spacing(ui);
            if let Some(u) = &app.update {
                if ui
                    .add_enabled(
                        idle,
                        egui::Button::new(tf("Cập nhật lên {}", &[&u.version])),
                    )
                    .clicked()
                {
                    actions.push(Action::Update(app.app.clone()));
                    ui.close();
                }
            }
            if let Some(prev) = &app.previous_version {
                if ui
                    .add_enabled(idle, egui::Button::new(tf("Quay lại {}", &[&prev])))
                    .clicked()
                {
                    actions.push(Action::Rollback(app.app.clone()));
                    ui.close();
                }
            }
            if let Some(source) = &app.info.source {
                if ui.button(t("Xem mã nguồn")).clicked() {
                    actions.push(Action::OpenLink(source.clone()));
                    ui.close();
                }
            }
            if ui
                .add_enabled(idle, egui::Button::new(t("Gỡ...")))
                .clicked()
            {
                actions.push(Action::AskUninstall(Box::new(app.clone())));
                ui.close();
            }
        });
    }

    fn open_button(&self, ui: &mut egui::Ui, app: &MyApp, actions: &mut Vec<Action>) {
        if !app.info.web && self.view.unlicensed.contains(&app.app) {
            if self.view.legacy {
                ui.colored_label(
                    warn_color(ui),
                    t("Đăng nhập để kích hoạt bản cài trên máy này."),
                );
                return;
            }
            ui.colored_label(warn_color(ui), t("Bản cài này không thuộc máy này."));
            let latest = self.view.catalog.iter().find(|e| e.app == app.app).cloned();
            if let Some(entry) = latest {
                if primary_button(ui, self.busy.is_none(), Icon::Download, t("Cài lại")) {
                    actions.push(Action::Install(Box::new(entry)));
                }
            }
            return;
        }
        let ready = app.status == AppStatus::Ready;
        let label = if app.info.terminal {
            t("Mở (terminal)")
        } else {
            t("Mở")
        };
        if primary_button(ui, self.busy.is_none() && ready, Icon::Play, label) {
            actions.push(Action::Open(app.app.clone()));
        }
    }

    /// Thư viện trống (ui-ux-pro-max: empty-states): hình minh họa, lời giải thích, nút đi tới
    /// Khám phá và Ứng dụng, rồi vài app gợi ý cài ngay.
    fn empty_library(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let catalog = self.view.catalog.clone();
        egui::ScrollArea::vertical()
            .content_margin(page_margin())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Khối giới thiệu: thẻ nền xám nhạt, nội dung ở giữa.
                egui::Frame::new()
                    .fill(vs::BG)
                    .corner_radius(f32::from(vs::R_LG))
                    .inner_margin(egui::Margin::symmetric(24, 40))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            // Hình minh họa: icon Thư viện lớn trên nền tròn xanh ngọc nhạt, có kệ.
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(120.0, 120.0),
                                egui::Sense::hover(),
                            );
                            let c = rect.center();
                            ui.painter().circle_filled(c, 60.0, vs::ACCENT_SOFT);
                            ui.painter().circle_filled(c, 44.0, vs::CARD);
                            let anim = self.icon_anim(ui, Icon::Library);
                            icons::paint_animated(
                                ui.painter(),
                                egui::Rect::from_center_size(c, egui::vec2(48.0, 48.0)),
                                Icon::Library,
                                vs::ACCENT,
                                anim,
                            );
                            ui.painter().hline(
                                egui::Rangef::new(c.x - 30.0, c.x + 30.0),
                                c.y + 22.0,
                                egui::Stroke::new(2.5, vs::ACCENT),
                            );
                            ui.add_space(20.0);
                            ui.label(
                                egui::RichText::new(t("Thư viện của bạn đang trống"))
                                    .font(bold(22.0))
                                    .color(vs::HEADING),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(t(
                                    "Cài app từ Cửa hàng: app sẽ hiện ở đây và mở được cả khi không có mạng.",
                                ))
                                .size(15.0)
                                .color(vs::MUTED_FG),
                            );
                            ui.add_space(20.0);
                            // Hai nút canh giữa: đo bề rộng ở khung hình trước.
                            let id = ui.scope_id().with("empty-actions");
                            let w: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0);
                            ui.horizontal(|ui| {
                                ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                                let start = ui.cursor().min.x;
                                ui.spacing_mut().interact_size.y = 40.0;
                                ui.spacing_mut().item_spacing.x = 10.0;
                                if primary_button(ui, true, Icon::Compass, t("Khám phá ứng dụng")) {
                                    self.go(Page::Discover);
                                }
                                if secondary_button(ui, t("Xem tất cả ứng dụng"), true) {
                                    self.store_filter.category = None;
                                    self.go(Page::Categories);
                                }
                                let used = ui.min_rect().right() - start;
                                ui.ctx().data_mut(|d| d.insert_temp(id, used));
                            });
                        });
                    });
                // Gợi ý: vài app trong Cửa hàng, cài được ngay.
                if !catalog.is_empty() {
                    ui.add_space(32.0);
                    section_header(ui, t("Gợi ý cho bạn"), None);
                    ui.add_space(12.0);
                    let items: Vec<StoreItem> =
                        catalog.iter().take(4).cloned().map(StoreItem::App).collect();
                    let order: Vec<String> = items
                        .iter()
                        .map(|i| library::Listed::app_id(i).to_owned())
                        .collect();
                    let gap = 16.0;
                    let (cols, card_w) = grid_columns(ui.available_width(), 240.0, gap);
                    let cols = cols.min(4);
                    let card_w = if cols == 4 {
                        ((ui.available_width() - gap * 3.0) / 4.0).floor()
                    } else {
                        card_w
                    };
                    let mut clicked = None;
                    for row in items.chunks(cols) {
                        let (row_rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 188.0),
                            egui::Sense::hover(),
                        );
                        for (i, item) in row.iter().enumerate() {
                            let rect = egui::Rect::from_min_size(
                                row_rect.min + egui::vec2(i as f32 * (card_w + gap), 0.0),
                                egui::vec2(card_w, 188.0),
                            );
                            if self.app_card(ui, rect, item, actions) {
                                clicked = Some(library::Listed::app_id(item).to_owned());
                            }
                        }
                        ui.add_space(gap);
                    }
                    if let Some(id) = clicked {
                        self.open_store_item(id, order, actions);
                    }
                }
            });
    }

    fn library_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Đầu trang: tiêu đề, bộ lọc "Tất cả / Có bản mới", sắp xếp, lưới hoặc danh sách.
        let total = self.view.my_apps.len();
        let with_update = self
            .view
            .my_apps
            .iter()
            .filter(|a| a.update.is_some())
            .count();
        let mut prefs = self.prefs.clone();
        page_pad(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    page_title(ui, t("Thư viện"));
                    ui.label(
                        egui::RichText::new(t("Mở được cả khi không có mạng.")).color(vs::MUTED_FG),
                    );
                });
                // Thư viện trống: không có gì để lọc hay sắp xếp, nên ẩn các điều khiển này.
                if total == 0 {
                    return;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (layout, icon) in [(Layout::List, Icon::List), (Layout::Grid, Icon::Grid)] {
                        let selected = prefs.layout == layout;
                        if icons::button(ui, icon, layout.label(), selected, true).clicked() {
                            prefs.layout = layout;
                        }
                    }
                    sort_menu(
                        ui,
                        "library-sort",
                        &mut prefs.library_sort,
                        &SortKey::for_library(),
                    );
                    let labels = [
                        tf("Tất cả · {}", &[&total]),
                        tf("Có bản mới · {}", &[&with_update]),
                    ];
                    if let Some(i) = segmented(ui, &labels, usize::from(self.updates_only)) {
                        self.updates_only = i == 1;
                    }
                });
            });
        });
        self.set_prefs(prefs);
        ui.add_space(24.0);
        if self.view.my_apps.is_empty() {
            self.empty_library(ui, actions);
            return;
        }
        let apps = self.view.my_apps.clone();
        let query = self.query(false);
        let mut shown = library::arrange(&apps, &query);
        if self.updates_only {
            shown.retain(|a| a.update.is_some());
        }
        if shown.is_empty() {
            self.empty_result(ui, false);
            return;
        }
        let order: Vec<String> = shown.iter().map(|a| a.app.clone()).collect();
        let show_summary = self.prefs.show_summary;
        let clicked = match self.prefs.layout {
            Layout::Grid => self.grid(ui, &shown, self.tile_height(ui, false), |me, ui, app| {
                // Ô kiểu kho ứng dụng: biểu tượng lớn ở giữa, tên, trạng thái, nút Mở và "...".
                let icon = me.tile_icon(false);
                ui.vertical_centered(|ui| {
                    app_icon(ui, &app.app, &app.title, icon);
                    ui.add(egui::Label::new(tile_title(&app.title)).truncate());
                    if show_summary {
                        let s = app.info.summary.as_deref().unwrap_or_default();
                        ui.add(egui::Label::new(egui::RichText::new(s).small().weak()).truncate());
                    }
                    if let AppStatus::Revoked { .. } = &app.status {
                        pill(ui, t("Đã bị thu hồi"), vs::BAD_BG, vs::BAD_FG);
                    } else if let Some(u) = &app.update {
                        pill(ui, &tf("Có bản {}", &[&u.version]), vs::WAIT_BG, vs::WAIT_FG);
                    } else {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(tf("Bản {}", &[&app.version])).small().weak(),
                            )
                            .truncate(),
                        );
                    }
                    ui.add_space(2.0);
                    // Canh giữa hàng nút: đo trước, rồi chừa lề trái.
                    let id = ui.scope_id().with(("tile-actions", &app.app));
                    let w: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0);
                    ui.horizontal(|ui| {
                        ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                        let start = ui.cursor().min.x;
                        me.open_button(ui, app, actions);
                        me.app_menu(ui, app, actions);
                        let used = ui.min_rect().right() - start;
                        ui.ctx().data_mut(|d| d.insert_temp(id, used));
                    });
                });
            }),
            Layout::List => self.list(ui, &shown, |me, ui, app| {
                let icon = if me.prefs.compact { 32.0 } else { 44.0 };
                app_icon(ui, &app.app, &app.title, icon);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(tile_title(&app.title));
                        ui.weak(&app.version);
                        if app.update.is_some() {
                            pill(ui, t("có bản cập nhật"), vs::WAIT_BG, vs::WAIT_FG);
                        }
                    });
                    if show_summary {
                        if let Some(s) = &app.info.summary {
                            ui.add(egui::Label::new(s).truncate());
                        }
                    }
                    if let AppStatus::Revoked { reason } = &app.status {
                        ui.colored_label(
                            danger_color(ui),
                            tf("Phiên bản này đã bị thu hồi: {}. Hãy cập nhật, quay lại bản trước hoặc gỡ app.", &[&reason]),
                        );
                    } else {
                        ui.weak(byline(&app.info));
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    me.app_menu(ui, app, actions);
                    if let Some(u) = &app.update {
                        if ui
                            .add_enabled(me.busy.is_none(), egui::Button::new(tf("Cập nhật lên {}", &[&u.version])))
                            .clicked()
                        {
                            actions.push(Action::Update(app.app.clone()));
                        }
                    }
                    me.open_button(ui, app, actions);
                });
            }),
        };
        if let Some(app) = clicked {
            actions.push(Action::ShowDetail(Detail { app, order }));
        }
    }

    /// Nút chính của một app trong Cửa hàng: Cài, Cập nhật, hoặc nhãn "Đã cài".
    fn store_button(&self, ui: &mut egui::Ui, entry: &CatalogEntry, actions: &mut Vec<Action>) {
        let installed = self.view.my_apps.iter().find(|a| a.app == entry.app);
        if installed.is_none() {
            self.acquire_button(ui, entry, self.busy.is_none() && self.view.online, actions);
            return;
        }
        let label = match installed {
            Some(a) if a.version == entry.version => None,
            Some(_) => Some((Icon::ArrowUp, t("Cập nhật"))),
            None => Some((Icon::Download, t("Cài"))),
        };
        match label {
            Some((icon, label)) => {
                if primary_button(ui, self.busy.is_none() && self.view.online, icon, label) {
                    actions.push(Action::AskInstall(Box::new(entry.clone())));
                }
            }
            None => {
                ui.weak(if entry.is_web() {
                    t("Đã thêm")
                } else {
                    t("Đã cài")
                });
            }
        }
    }

    /// Nút Cài, Mua · N V-Coin, hoặc Đăng nhập để mua cho app chưa cài.
    fn acquire_button(
        &self,
        ui: &mut egui::Ui,
        entry: &CatalogEntry,
        enabled: bool,
        actions: &mut Vec<Action>,
    ) {
        let platform = &self.shared.config.platform;
        if !entry.runs_on(platform) {
            let missing = library::missing_build(platform, &entry.platforms);
            unavailable_badge(ui, &tf("Chưa có bản {}", &[&missing]));
            return;
        }
        match acquire(&self.view, &entry.app) {
            Acquire::Install => {
                if primary_button(ui, enabled, Icon::Download, install_label(entry)) {
                    actions.push(Action::AskInstall(Box::new(entry.clone())));
                }
            }
            Acquire::Buy(price) => {
                let label = format!("{} · {}", t("Mua"), coins(price));
                if primary_button(ui, enabled, Icon::Coin, &label) {
                    actions.push(Action::AskBuy(Box::new(entry.clone()), price));
                }
            }
            Acquire::NotForSale => {
                ui.weak(t("Chưa mở bán"));
            }
            Acquire::BuyVnd(price) => {
                let label = format!("{} · {}", t("Mua"), library::vnd(price));
                if primary_button(ui, enabled, Icon::Coin, &label) {
                    if let Ok(url) = self
                        .shared
                        .config
                        .server
                        .join(&format!("store/{}", entry.app))
                    {
                        actions.push(Action::OpenLink(url.to_string()));
                    }
                }
            }
            Acquire::SignInToInstall => {
                if primary_button(
                    ui,
                    enabled,
                    Icon::SignIn,
                    short_in_tile(t("Đăng nhập để cài")),
                ) {
                    actions.push(Action::Login);
                }
            }
            Acquire::SignInToBuy(price) => {
                ui.weak(coins(price));
                if primary_button(
                    ui,
                    enabled,
                    Icon::SignIn,
                    short_in_tile(t("Đăng nhập để mua")),
                ) {
                    actions.push(Action::Login);
                }
            }
        }
    }

    /// Hàng app kiểu kho ứng dụng: biểu tượng, tên, dòng phụ, nút bên phải; xếp tối đa
    /// `max_columns` cột, vạch mảnh dưới mỗi hàng, rê chuột thì hiện nền. Trả mã app được bấm.
    fn app_rows<T: library::Listed>(
        &self,
        ui: &mut egui::Ui,
        items: &[&T],
        icon: f32,
        max_columns: usize,
        sub: impl Fn(&T) -> String,
        mut right: impl FnMut(&Self, &mut egui::Ui, &T),
    ) -> Option<String> {
        let mut clicked = None;
        let gap = 32.0;
        let (columns, _) = grid_columns(ui.available_width(), 260.0, gap);
        let columns = columns.min(max_columns).max(1);
        let width = ((ui.available_width() - gap * (columns - 1) as f32) / columns as f32).floor();
        let height = icon + 24.0;
        for chunk in items.chunks(columns) {
            let (row_rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), height),
                egui::Sense::hover(),
            );
            for (i, item) in chunk.iter().enumerate() {
                let rect = egui::Rect::from_min_size(
                    row_rect.min + egui::vec2(i as f32 * (width + gap), 0.0),
                    egui::vec2(width, height),
                );
                let id = ui.scope_id().with(("row", item.app_id()));
                let response = ui.interact(rect, id, egui::Sense::click());
                if response.hovered() || response.has_focus() {
                    ui.painter().rect_filled(
                        rect.expand2(egui::vec2(8.0, 0.0)),
                        f32::from(vs::R),
                        vs::BG,
                    );
                }
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom() - 0.5,
                    egui::Stroke::new(1.0, vs::MUTED),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(egui::vec2(0.0, 12.0)))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                child.set_clip_rect(rect.intersect(ui.clip_rect()));
                child.style_mut().interaction.selectable_labels = false;
                app_icon(&mut child, item.app_id(), item.title(), icon);
                child.add_space(4.0);
                // Nút bên phải vẽ trước; chữ lấp phần còn lại và bị cắt bớt nếu dài.
                child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    tonal(ui, |ui| right(self, ui, item));
                    ui.add_space(4.0);
                    let text_w = ui.available_width().max(40.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(text_w, icon),
                        egui::Layout::top_down(egui::Align::Min)
                            .with_main_align(egui::Align::Center),
                        |ui| {
                            ui.set_width(text_w);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.add(egui::Label::new(tile_title(item.title())).truncate());
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(sub(item))
                                        .size(13.0)
                                        .color(vs::MUTED_FG),
                                )
                                .truncate(),
                            );
                        },
                    );
                });
                let response = response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(t("Xem chi tiết"));
                if response.clicked() {
                    clicked = Some(item.app_id().to_owned());
                }
            }
        }
        clicked
    }

    /// Máy chưa có app nào cho hệ điều hành này: nói rõ, để trang trống không bị hiểu là lỗi.
    fn no_app_here_notice(&self, ui: &mut egui::Ui) {
        if !self.view.catalog.is_empty() || self.view.elsewhere.is_empty() {
            return;
        }
        let platform = library::platform_label(&self.shared.config.platform);
        let text = tf(
            "Chưa có app nào cho {}. Các app dưới đây đã có cho máy khác.",
            &[&platform],
        );
        notice_box(ui, &text);
        ui.add_space(16.0);
    }

    /// Trang Khám phá: app chưa có bản cho máy này (thay đổi store-other-platforms). Mỗi hàng ghi
    /// app chạy trên đâu, và nhãn thay cho nút Cài.
    fn elsewhere_section(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if self.view.elsewhere.is_empty() {
            return;
        }
        section_title(ui, t("Chưa có bản cho máy này"));
        let items: Vec<StoreItem> = self
            .view
            .elsewhere
            .iter()
            .cloned()
            .map(StoreItem::App)
            .collect();
        let shown: Vec<&StoreItem> = items.iter().collect();
        let order = self.view.elsewhere.iter().map(|e| e.app.clone()).collect();
        let clicked = self.app_rows(
            ui,
            &shown,
            52.0,
            2,
            |i| match i {
                StoreItem::App(e) => platforms_line(e),
                StoreItem::Upcoming { .. } => String::new(),
            },
            |me, ui, i| me.store_item_button(ui, i, actions),
        );
        if let Some(id) = clicked {
            self.open_store_item(id, order, actions);
        }
    }

    /// Ghi chú trạng thái của danh mục (ngoại tuyến, lỗi phân phối).
    fn catalog_notice(&self, ui: &mut egui::Ui) {
        let text = if let Some(text) = self.view.distribution_error {
            t(text)
        } else if !self.view.online {
            t("Đang ngoại tuyến. Danh mục sẽ cập nhật khi có mạng; các app đã cài vẫn mở được.")
        } else {
            return;
        };
        notice_box(ui, text);
        ui.add_space(16.0);
    }

    /// Mở trang giới thiệu của một app (hoặc phần mềm sắp ra mắt) trong Cửa hàng.
    fn open_store_item(&self, id: String, order: Vec<String>, actions: &mut Vec<Action>) {
        // Phần mềm sắp ra mắt: trước/sau chuyển giữa các phần mềm sắp ra mắt.
        let order = if id.starts_with(UPCOMING_PREFIX) && !order.contains(&id) {
            self.upcoming_order()
        } else {
            order
        };
        actions.push(Action::ShowDetail(Detail { app: id, order }));
    }

    /// Mã của mọi phần mềm sắp ra mắt, theo thứ tự của máy chủ.
    fn upcoming_order(&self) -> Vec<String> {
        self.view
            .upcoming
            .iter()
            .map(|a| format!("{UPCOMING_PREFIX}{}", a.slug))
            .collect()
    }

    /// Nút bên phải của một hàng trong Cửa hàng.
    fn store_item_button(&self, ui: &mut egui::Ui, item: &StoreItem, actions: &mut Vec<Action>) {
        match item {
            StoreItem::App(entry) => self.store_button(ui, entry, actions),
            StoreItem::Upcoming { .. } => coming_soon_badge(ui),
        }
    }

    /// Khu nổi bật đầu trang Khám phá (học bố cục cửa hàng ứng dụng): trình chiếu bên trái tự
    /// chuyển mỗi [`HERO_DWELL`] giây với hiệu ứng trượt mượt (ease-out), dừng khi rê chuột hoặc
    /// khi người dùng bấm tạm dừng (ui-ux-pro-max: auto-rotation-controls); chấm chọn slide và nút
    /// trước/sau; bên phải một ô lớn và hai ô nhỏ. Cửa sổ hẹp thì chỉ có trình chiếu. Trả mã app
    /// được bấm.
    fn hero(&mut self, ui: &mut egui::Ui, items: &[StoreItem]) -> Option<String> {
        use library::Listed;
        let mut clicked = None;
        let now = ui.input(|i| i.time);
        let slides: Vec<&StoreItem> = items.iter().take(HERO_SLIDES).collect();
        let count = slides.len();
        if self.hero.index >= count {
            self.hero = Hero::default();
        }
        let width = ui.available_width();
        let height = (width * 0.36).clamp(300.0, 420.0);
        let gap = 12.0;
        let tiles: Vec<&StoreItem> = items.iter().skip(1).take(3).collect();
        let side = width >= 900.0 && tiles.len() == 3;
        let main_w = if side { (width * 0.62).floor() } else { width };
        let (area, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let main = egui::Rect::from_min_size(area.min, egui::vec2(main_w, height));

        // Trình chiếu. Bấm vào bất kỳ đâu trên slide cũng mở trang giới thiệu (các nút vẽ sau nên
        // được ưu tiên).
        let body = ui
            .interact(main, ui.scope_id().with("hero-body"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if body.clicked() {
            if let Some(item) = slides.get(self.hero.index) {
                clicked = Some(item.app_id().to_owned());
            }
        }
        let hover = ui.rect_contains_pointer(main);
        // Tắt "Hiệu ứng chuyển động": không tự chuyển, đổi slide tức thì (reduced-motion).
        let running = motion() && self.hero.from.is_some() && self.hero.progress(now) < 1.0;
        if !running {
            self.hero.from = None;
        }
        if !running && count > 1 && !self.hero.paused && !hover && motion() {
            let left = HERO_DWELL - (now - self.hero.started);
            if left <= 0.0 {
                let next = (self.hero.index + 1) % count;
                self.hero.go(next, count, 1.0, now);
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
        }
        let p = if motion() {
            self.hero.progress(now)
        } else {
            1.0
        };
        if self.hero.from.is_some() && p < 1.0 {
            ui.ctx().request_repaint();
        }
        let offset = |k: f32| main.translate(egui::vec2(k * main_w, 0.0));
        if let (Some(from), true) = (self.hero.from, p < 1.0) {
            if let Some(item) = slides.get(from) {
                hero_slide(ui, offset(-self.hero.dir * p), main, item);
            }
            if let Some(item) = slides.get(self.hero.index) {
                if hero_slide(ui, offset(self.hero.dir * (1.0 - p)), main, item) {
                    clicked = Some(item.app_id().to_owned());
                }
            }
        } else if let Some(item) = slides.get(self.hero.index) {
            if hero_slide(ui, main, main, item) {
                clicked = Some(item.app_id().to_owned());
            }
        }

        // Nút trước/sau (khi rê chuột) và chấm chọn slide, nút tạm dừng.
        if count > 1 {
            let mut target: Option<(usize, f32)> = None;
            if hover {
                for (dir, icon, x) in [
                    (-1.0, Icon::ChevronLeft, main.left() + 28.0),
                    (1.0, Icon::ChevronRight, main.right() - 28.0),
                ] {
                    let r = egui::Rect::from_center_size(
                        egui::pos2(x, main.center().y),
                        egui::vec2(36.0, 36.0),
                    );
                    let resp = ui.interact(
                        r,
                        ui.scope_id().with(("hero-arrow", icon as u8)),
                        egui::Sense::click(),
                    );
                    let fill = if resp.hovered() {
                        vs::CARD
                    } else {
                        egui::Color32::from_white_alpha(210)
                    };
                    ui.painter().circle_filled(r.center(), 18.0, fill);
                    icons::paint(ui.painter(), r.shrink(9.0), icon, vs::HEADING);
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        let to = if dir < 0.0 {
                            (self.hero.index + count - 1) % count
                        } else {
                            (self.hero.index + 1) % count
                        };
                        target = Some((to, dir));
                    }
                }
            }
            // Thanh chấm ở đáy slide: chấm đang chọn dài hơn.
            let dots_w = count as f32 * 14.0 + 10.0 + 28.0;
            let bar = egui::Rect::from_center_size(
                egui::pos2(main.center().x, main.bottom() - 22.0),
                egui::vec2(dots_w + 16.0, 26.0),
            );
            ui.painter()
                .rect_filled(bar, 13.0, egui::Color32::from_white_alpha(200));
            let mut x = bar.left() + 14.0;
            for (i, slide) in slides.iter().enumerate() {
                let on = i == self.hero.index;
                let w = if on { 18.0 } else { 6.0 };
                let dot = egui::Rect::from_min_size(
                    egui::pos2(x, bar.center().y - 3.0),
                    egui::vec2(w, 6.0),
                );
                let hit = dot.expand2(egui::vec2(4.0, 8.0));
                let resp = ui.interact(
                    hit,
                    ui.scope_id().with(("hero-dot", i)),
                    egui::Sense::click(),
                );
                let color = if on {
                    vs::ACCENT
                } else if resp.hovered() {
                    vs::MUTED_FG
                } else {
                    vs::BORDER
                };
                ui.painter().rect_filled(dot, 3.0, color);
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(slide.title())
                    .clicked()
                    && !on
                {
                    target = Some((i, if i > self.hero.index { 1.0 } else { -1.0 }));
                }
                x += w + 8.0;
            }
            let pause = egui::Rect::from_center_size(
                egui::pos2(bar.right() - 16.0, bar.center().y),
                egui::vec2(20.0, 20.0),
            );
            let resp = ui.interact(
                pause,
                ui.scope_id().with("hero-pause"),
                egui::Sense::click(),
            );
            let tip = if self.hero.paused {
                t("Tiếp tục trình chiếu")
            } else {
                t("Tạm dừng trình chiếu")
            };
            icons::paint(
                ui.painter(),
                pause.shrink(4.0),
                if self.hero.paused {
                    Icon::Play
                } else {
                    Icon::Pause
                },
                if resp.hovered() {
                    vs::HEADING
                } else {
                    vs::MUTED_FG
                },
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tip)
                .clicked()
            {
                self.hero.paused = !self.hero.paused;
                self.hero.started = now;
            }
            if let Some((to, dir)) = target {
                self.hero.go(to, count, dir, now);
            }
        }

        // Ba ô bên phải: một ô lớn trên, hai ô nhỏ dưới.
        if side {
            let x0 = main.right() + gap;
            let right_w = area.right() - x0;
            let top_h = ((height - gap) * 0.6).floor();
            let rects = [
                egui::Rect::from_min_size(egui::pos2(x0, area.top()), egui::vec2(right_w, top_h)),
                egui::Rect::from_min_max(
                    egui::pos2(x0, area.top() + top_h + gap),
                    egui::pos2(x0 + (right_w - gap) / 2.0, area.bottom()),
                ),
                egui::Rect::from_min_max(
                    egui::pos2(x0 + (right_w + gap) / 2.0, area.top() + top_h + gap),
                    area.max,
                ),
            ];
            for (rect, item) in rects.into_iter().zip(tiles) {
                if hero_tile(ui, rect, item) {
                    clicked = Some(item.app_id().to_owned());
                }
            }
        }
        clicked
    }

    /// Thẻ panel của một nhóm app: tiêu đề "Nhóm ›" (bấm để mở Danh mục), nút lật trang ‹ ›,
    /// lưới gọn `cols` cột × [`PANEL_ROWS`] hàng; mỗi mục có biểu tượng, tên, một dòng mô tả và
    /// nút hành động. Trả (mã app được bấm, có bấm "xem tất cả").
    #[allow(clippy::too_many_arguments)]
    fn app_panel(
        &self,
        ui: &mut egui::Ui,
        key: &str,
        title: &str,
        items: &[StoreItem],
        width: f32,
        cols: usize,
        actions: &mut Vec<Action>,
    ) -> (Option<String>, bool) {
        let mut clicked = None;
        let mut all = false;
        let per_page = cols * PANEL_ROWS;
        let pages = items.len().div_ceil(per_page).max(1);
        let id = ui.scope_id().with(("panel", key));
        egui::Frame::new()
            .fill(vs::CARD)
            .stroke(egui::Stroke::new(1.0, vs::BORDER))
            .corner_radius(f32::from(vs::R_LG))
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                // Khung nằm trong hàng ngang (hai panel cạnh nhau): nội dung xếp theo chiều dọc.
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    let inner_w = width - 42.0;
                    ui.set_width(inner_w);
                    all = shelf_header(ui, title, id, pages, true);
                    section_rule(ui);
                    ui.add_space(8.0);
                    let row_h = 76.0;
                    let gap = 28.0;
                    let area_h = row_h * PANEL_ROWS.min(items.len().div_ceil(cols)) as f32;
                    let (area, _) =
                        ui.allocate_exact_size(egui::vec2(inner_w, area_h), egui::Sense::hover());
                    let col_w = (inner_w - gap * (cols - 1) as f32) / cols as f32;
                    paged(ui, id, area, pages, |ui, page, rect| {
                        for (i, item) in items
                            .iter()
                            .skip(page * per_page)
                            .take(per_page)
                            .enumerate()
                        {
                            let (r, c) = (i / cols, i % cols);
                            let cell = egui::Rect::from_min_size(
                                rect.min + egui::vec2(c as f32 * (col_w + gap), r as f32 * row_h),
                                egui::vec2(col_w, row_h),
                            );
                            if self.compact_item(ui, cell, item, actions) {
                                clicked = Some(library::Listed::app_id(item).to_owned());
                            }
                        }
                    });
                });
            });
        (clicked, all)
    }

    /// Một mục gọn trong panel, trên một hàng: biểu tượng 52 px | tên và một dòng phụ ngắn (nhà
    /// phát triển, không cắt mô tả dài) | nút hành động canh giữa bên phải. Vạch mảnh dưới mục; rê
    /// chuột thì nền xám nhạt. Trả `true` khi bấm vào mục (không tính nút).
    fn compact_item(
        &self,
        ui: &mut egui::Ui,
        cell: egui::Rect,
        item: &StoreItem,
        actions: &mut Vec<Action>,
    ) -> bool {
        use library::Listed;
        let rect = cell.shrink2(egui::vec2(0.0, 2.0));
        let response = ui.interact(
            rect,
            ui.scope_id().with(("compact", item.app_id())),
            egui::Sense::click(),
        );
        if response.hovered() || response.has_focus() {
            ui.painter()
                .rect_filled(rect.expand2(egui::vec2(6.0, 0.0)), f32::from(vs::R), vs::BG);
        }
        ui.painter().hline(
            rect.x_range(),
            cell.bottom() - 0.5,
            egui::Stroke::new(1.0, vs::MUTED),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(egui::vec2(4.0, 6.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        child.set_clip_rect(rect.expand(6.0).intersect(ui.clip_rect()));
        child.style_mut().interaction.selectable_labels = false;
        child.spacing_mut().item_spacing.x = 12.0;
        app_icon(&mut child, item.app_id(), item.title(), 52.0);
        // Nút bên phải vẽ trước (canh giữa theo chiều dọc), chữ lấp phần còn lại.
        child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().interact_size.y = 30.0;
            tonal(ui, |ui| {
                ui.spacing_mut().interact_size.y = 30.0;
                self.store_item_button(ui, item, actions);
            });
            let text_w = ui.available_width().max(40.0);
            ui.allocate_ui_with_layout(
                egui::vec2(text_w, 52.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let body = ui.text_style_height(&egui::TextStyle::Body);
                    ui.add_space(((52.0 - body - 18.0) / 2.0).max(0.0));
                    ui.add(egui::Label::new(tile_title(item.title())).truncate());
                    let sub = match item {
                        StoreItem::App(e) => e.info.developer.clone().unwrap_or_else(|| {
                            library::category_label(&library::category_of(&e.info))
                        }),
                        StoreItem::Upcoming { app, .. } => app.developer.clone(),
                    };
                    ui.add(
                        egui::Label::new(egui::RichText::new(sub).size(12.5).color(vs::MUTED_FG))
                            .truncate(),
                    );
                },
            );
        });
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(
                item.info()
                    .summary
                    .clone()
                    .unwrap_or_else(|| t("Xem chi tiết").to_owned()),
            )
            .clicked()
    }

    /// Hàng thẻ có lật trang (phần mềm sắp ra mắt): tiêu đề, nút ‹ ›; mỗi thẻ là ảnh chụp thật
    /// của sản phẩm (ảnh đầu tiên từ máy chủ) với dải tối ở đáy mang logo, tên, mô tả và nhãn.
    /// Trả mã mục được bấm.
    fn shelf(&mut self, ui: &mut egui::Ui, title: &str, items: &[StoreItem]) -> Option<String> {
        let mut clicked = None;
        let width = ui.available_width();
        let gap = 16.0;
        let per_page = ((width + gap) / (SHELF_TILE + gap)).floor().max(1.0) as usize;
        let tile_w = ((width - gap * (per_page - 1) as f32) / per_page as f32).floor();
        let pages = items.len().div_ceil(per_page).max(1);
        let id = ui.scope_id().with(("shelf", title));
        shelf_header(ui, title, id, pages, false);
        ui.add_space(12.0);
        let tile_h = (tile_w * 0.62).round();
        let (area, _) = ui.allocate_exact_size(egui::vec2(width, tile_h), egui::Sense::hover());
        // Tải ảnh chụp của các mục (mỗi app một lần, chạy nền).
        for item in items {
            self.ensure_shots(library::Listed::app_id(item));
        }
        // Tự chuyển trang mỗi SHELF_DWELL giây (vòng về trang đầu); dừng khi rê chuột vào hàng
        // thẻ hoặc khi tắt "Hiệu ứng chuyển động".
        // Đổi cỡ cửa sổ: số thẻ mỗi trang đổi theo bề rộng. Giữ thẻ đầu tiên đang xem (tính lại số
        // trang), bỏ hiệu ứng trượt đang chạy và đếm lại thời gian tự chuyển, để hàng thẻ đứng yên
        // trong lúc kéo cửa sổ.
        let now = ui.input(|i| i.time);
        let layout_id = id.with("layout");
        // (bề rộng lần trước, chỉ số thẻ đầu tiên đang xem). Chỉ số thẻ không đổi khi kéo qua lại
        // quanh ngưỡng đổi số thẻ mỗi trang, nên không bị nhảy trang.
        let last: Option<(f32, usize)> = ui.data(|d| d.get_temp(layout_id));
        let resized = last.is_some_and(|(w, _)| (w - width).abs() > 0.5);
        let first = ui.data_mut(|d| {
            let state: &mut Pager = d.get_temp_mut_or_default(id);
            match last {
                Some((_, first)) if resized => {
                    state.page = (first / per_page).min(pages - 1);
                    state.from = None;
                    state.started = now;
                    first
                }
                _ => state.page * per_page,
            }
        });
        ui.data_mut(|d| d.insert_temp(layout_id, (width, first)));
        let hover = ui.rect_contains_pointer(area.expand2(egui::vec2(0.0, 48.0)));
        if pages > 1 && motion() && !hover && !resized {
            let now = ui.input(|i| i.time);
            let mut state: Pager = ui.data(|d| d.get_temp(id)).unwrap_or_default();
            if state.started == 0.0 {
                state.started = now;
                ui.data_mut(|d| d.insert_temp(id, state.clone()));
            }
            let left = SHELF_DWELL - (now - state.started);
            if left <= 0.0 {
                state.from = Some(state.page);
                state.page = (state.page + 1) % pages;
                state.forward = true;
                state.started = now;
                ui.data_mut(|d| d.insert_temp(id, state));
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
        } else if hover && pages > 1 {
            // Rê chuột vào: tính lại thời gian chờ từ lúc rời chuột.
            let now = ui.input(|i| i.time);
            ui.data_mut(|d| {
                let state: &mut Pager = d.get_temp_mut_or_default(id);
                if state.from.is_none() || now - state.started >= HERO_TRANSITION {
                    state.started = now;
                }
            });
        }
        paged(ui, id, area, pages, |ui, page, rect| {
            for (i, item) in items
                .iter()
                .skip(page * per_page)
                .take(per_page)
                .enumerate()
            {
                let tile = egui::Rect::from_min_size(
                    rect.min + egui::vec2(i as f32 * (tile_w + gap), 0.0),
                    egui::vec2(tile_w, tile_h),
                );
                let key = library::Listed::app_id(item);
                let shot = match self.shots.get(key) {
                    Some(Shots::Ready(textures)) => textures.first().cloned(),
                    _ => None,
                };
                if shelf_tile(ui, tile, item, shot.as_ref()) {
                    clicked = Some(library::Listed::app_id(item).to_owned());
                }
            }
        });
        clicked
    }

    /// Trang Khám phá (bản "Kiểu App Store"): app nổi bật, từng nhóm app, phần mềm sắp ra mắt.
    fn discover_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let catalog = self.view.catalog.clone();
        let upcoming = self.view.upcoming.clone();
        egui::ScrollArea::vertical()
            .content_margin(page_margin())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                page_header(ui, t("Khám phá"), None);
                self.catalog_notice(ui);
                if catalog.is_empty() && upcoming.is_empty() && self.view.elsewhere.is_empty() {
                    ui.label(t("Danh mục trống."));
                    return;
                }
                self.no_app_here_notice(ui);
                let order: Vec<String> = catalog.iter().map(|e| e.app.clone()).collect();
                // Khu nổi bật: trình chiếu bên trái, ba ô bên phải (phần mềm sắp ra mắt trước, rồi
                // app trong danh mục).
                let featured: Vec<StoreItem> = upcoming
                    .iter()
                    .map(StoreItem::upcoming)
                    .chain(catalog.iter().cloned().map(StoreItem::App))
                    .collect();
                if !featured.is_empty() {
                    if let Some(id) = self.hero(ui, &featured) {
                        self.open_store_item(id, order.clone(), actions);
                    }
                    ui.add_space(32.0);
                }
                // Các nhóm app: mỗi nhóm một thẻ panel có lật trang; cửa sổ rộng thì hai panel
                // cạnh nhau.
                let groups: Vec<(String, String, Vec<StoreItem>)> = library::categories(&catalog)
                    .into_iter()
                    .map(|(code, label)| {
                        let query = library::Query {
                            text: String::new(),
                            category: Some(code.clone()),
                            sort: self.prefs.store_sort,
                        };
                        let apps = library::arrange(&catalog, &query)
                            .into_iter()
                            .cloned()
                            .map(StoreItem::App)
                            .collect();
                        (code, label, apps)
                    })
                    .collect();
                let gap = 20.0;
                let pair = ui.available_width() >= 1100.0 && groups.len() > 1;
                let chunk = if pair { 2 } else { 1 };
                for row in groups.chunks(chunk) {
                    let w = if pair {
                        ((ui.available_width() - gap) / 2.0).floor()
                    } else {
                        ui.available_width()
                    };
                    let cols = if pair || w < 900.0 { 2 } else { 3 };
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (code, label, apps) in row {
                            let (clicked, all) =
                                self.app_panel(ui, code, label, apps, w, cols, actions);
                            if all {
                                self.store_filter.category = Some(code.clone());
                                self.go(Page::Categories);
                            }
                            if let Some(id) = clicked {
                                self.open_store_item(id, order.clone(), actions);
                            }
                        }
                    });
                    ui.add_space(gap);
                }
                self.elsewhere_section(ui, actions);
                // Phần mềm sắp ra mắt: một hàng thẻ nhỏ, lật trang.
                if !upcoming.is_empty() {
                    ui.add_space(12.0);
                    let items: Vec<StoreItem> = upcoming.iter().map(StoreItem::upcoming).collect();
                    if let Some(id) = self.shelf(ui, t("Sắp ra mắt"), &items) {
                        self.open_store_item(id, Vec::new(), actions);
                    }
                }
            });
    }

    /// Trang Ứng dụng (ui-ux-pro-max: phân cấp tiêu đề → bộ lọc → lưới thẻ): chip lọc có số lượng
    /// (Tất cả, từng nhóm, Sắp ra mắt), ô sắp xếp, lưới thẻ app. Mục "Trò chơi" sau này là một
    /// trang ngang hàng trong menu.
    fn categories_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // App chưa có bản cho máy này cũng hiện (sau app cài được), kèm nhãn thay cho nút Cài.
        let platform = self.shared.config.platform.clone();
        let catalog: Vec<CatalogEntry> = self
            .view
            .catalog
            .iter()
            .chain(&self.view.elsewhere)
            .cloned()
            .collect();
        let upcoming = self.view.upcoming.clone();
        let categories = library::categories(&catalog);
        // Bộ lọc đang chọn: None = Tất cả; mã nhóm; hoặc UPCOMING_FILTER.
        let current = self
            .store_filter
            .category
            .clone()
            .filter(|c| c == UPCOMING_FILTER || categories.iter().any(|(code, _)| code == c));
        egui::ScrollArea::vertical()
            .content_margin(page_margin())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                page_header(
                    ui,
                    t("Ứng dụng"),
                    Some(t("Phần mềm do người Việt làm, kiểm tra trước khi cài.")),
                );
                self.catalog_notice(ui);
                if catalog.is_empty() && upcoming.is_empty() {
                    ui.label(t("Danh mục trống."));
                    return;
                }
                self.no_app_here_notice(ui);
                // Chip lọc có số lượng, và ô sắp xếp bên phải.
                let mut prefs = self.prefs.clone();
                ui.horizontal(|ui| {
                    // Một hàng chip: Tất cả, các nhóm nhiều app nhất vừa một hàng, Sắp ra mắt, và
                    // "Thêm" mở danh sách các nhóm còn lại (nhóm đang chọn luôn hiện trên hàng).
                    let row_w = (ui.available_width() - 210.0).max(200.0);
                    let mut groups: Vec<(String, String, usize)> = categories
                        .iter()
                        .map(|(code, label)| {
                            let n = catalog
                                .iter()
                                .filter(|e| library::category_of(&e.info) == *code)
                                .count();
                            (code.clone(), label.clone(), n)
                        })
                        .collect();
                    groups.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
                    let all_label = tf("Tất cả · {}", &[&catalog.len()]);
                    let soon_label = (!upcoming.is_empty())
                        .then(|| format!("{} · {}", t("Sắp ra mắt"), upcoming.len()));
                    let gap = 8.0;
                    let label_of = |g: &(String, String, usize)| format!("{} · {}", g.1, g.2);
                    let used = chip_width(ui, &all_label, false)
                        + soon_label
                            .as_ref()
                            .map_or(0.0, |l| chip_width(ui, l, false) + gap);
                    let more_w = |n: usize, ui: &egui::Ui| {
                        chip_width(ui, &tf("Thêm · {}", &[&n]), true) + gap
                    };
                    let widths: Vec<f32> = groups
                        .iter()
                        .map(|g| chip_width(ui, &label_of(g), false) + gap)
                        .collect();
                    let selected = groups
                        .iter()
                        .position(|g| current.as_deref() == Some(g.0.as_str()));
                    let shown = visible_chips(&widths, used, |n| more_w(n, ui), row_w, selected);
                    let hidden: Vec<usize> =
                        (0..groups.len()).filter(|k| !shown.contains(k)).collect();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        if chip(ui, &all_label, current.is_none()) {
                            self.store_filter.category = None;
                        }
                        for k in &shown {
                            let g = &groups[*k];
                            let on = current.as_deref() == Some(g.0.as_str());
                            if chip(ui, &label_of(g), on) {
                                self.store_filter.category = Some(g.0.clone());
                            }
                        }
                        if let Some(label) = &soon_label {
                            let on = current.as_deref() == Some(UPCOMING_FILTER);
                            if chip(ui, label, on) {
                                self.store_filter.category = Some(UPCOMING_FILTER.to_owned());
                            }
                        }
                        if !hidden.is_empty() {
                            let more =
                                chip_response(ui, &tf("Thêm · {}", &[&hidden.len()]), false, true);
                            egui::Popup::menu(&more).show(|ui| {
                                menu_spacing(ui);
                                for k in &hidden {
                                    let g = &groups[*k];
                                    if ui.button(label_of(g)).clicked() {
                                        self.store_filter.category = Some(g.0.clone());
                                        ui.close();
                                    }
                                }
                            });
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        sort_menu(
                            ui,
                            "store-sort",
                            &mut prefs.store_sort,
                            &SortKey::for_store(),
                        );
                    });
                });
                self.set_prefs(prefs);
                ui.add_space(20.0);

                // Danh sách theo bộ lọc.
                let items: Vec<StoreItem> = match current.as_deref() {
                    Some(UPCOMING_FILTER) => upcoming.iter().map(StoreItem::upcoming).collect(),
                    other => {
                        let query = library::Query {
                            text: String::new(),
                            category: other.map(str::to_owned),
                            sort: self.prefs.store_sort,
                        };
                        let (here, elsewhere): (Vec<_>, Vec<_>) =
                            library::arrange(&catalog, &query)
                                .into_iter()
                                .cloned()
                                .partition(|e| e.runs_on(&platform));
                        here.into_iter()
                            .chain(elsewhere)
                            .map(StoreItem::App)
                            .collect()
                    }
                };
                ui.label(
                    egui::RichText::new(tf("{} app", &[&items.len()]))
                        .size(13.0)
                        .color(vs::MUTED_FG),
                );
                ui.add_space(10.0);
                if items.is_empty() {
                    ui.label(egui::RichText::new(t("Không có app nào khớp")).color(vs::MUTED_FG));
                    return;
                }
                let order: Vec<String> = items
                    .iter()
                    .map(|i| library::Listed::app_id(i).to_owned())
                    .collect();
                let gap = 16.0;
                let (cols, card_w) = grid_columns(ui.available_width(), 260.0, gap);
                let cols = cols.min(4);
                let card_w = if cols == 4 {
                    ((ui.available_width() - gap * 3.0) / 4.0).floor()
                } else {
                    card_w
                };
                let card_h = 188.0;
                let mut clicked = None;
                for row in items.chunks(cols) {
                    let (row_rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), card_h),
                        egui::Sense::hover(),
                    );
                    for (i, item) in row.iter().enumerate() {
                        let rect = egui::Rect::from_min_size(
                            row_rect.min + egui::vec2(i as f32 * (card_w + gap), 0.0),
                            egui::vec2(card_w, card_h),
                        );
                        if self.app_card(ui, rect, item, actions) {
                            clicked = Some(library::Listed::app_id(item).to_owned());
                        }
                    }
                    ui.add_space(gap);
                }
                if let Some(id) = clicked {
                    self.open_store_item(id, order, actions);
                }
            });
    }

    /// Thẻ app ở trang Ứng dụng: biểu tượng, tên, nhà phát triển, mô tả hai dòng, nhãn nhóm và nút
    /// hành động; rê chuột thì viền xanh ngọc. Trả `true` khi bấm vào thẻ (không tính nút).
    fn app_card(
        &self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        item: &StoreItem,
        actions: &mut Vec<Action>,
    ) -> bool {
        use library::Listed;
        let response = ui.interact(
            rect,
            ui.scope_id().with(("app-card", item.app_id())),
            egui::Sense::click(),
        );
        let hovered = response.hovered() || response.has_focus();
        let clip = rect.intersect(ui.clip_rect());
        let painter = ui.painter().with_clip_rect(clip);
        painter.rect(
            rect,
            16.0,
            if hovered { vs::BG } else { vs::CARD },
            egui::Stroke::new(
                if hovered { 1.5 } else { 1.0 },
                if hovered { vs::ACCENT } else { vs::BORDER },
            ),
            egui::StrokeKind::Inside,
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink(16.0))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(clip);
        child.style_mut().interaction.selectable_labels = false;
        child.spacing_mut().item_spacing.y = 6.0;
        let info = item.info().clone();
        child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            app_icon(ui, item.app_id(), item.title(), 56.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add(egui::Label::new(tile_title(item.title())).truncate());
                let dev = info.developer.clone().unwrap_or_default();
                if !dev.is_empty() {
                    ui.add(
                        egui::Label::new(egui::RichText::new(dev).size(12.5).color(vs::MUTED_FG))
                            .truncate(),
                    );
                }
            });
        });
        // Mô tả: tối đa hai dòng, cắt bằng dấu "…".
        let summary = info.summary.clone().unwrap_or_default();
        let mut job = egui::text::LayoutJob::simple(
            summary,
            egui::FontId::proportional(13.0),
            vs::FG,
            child.available_width(),
        );
        job.wrap.max_rows = 2;
        job.wrap.break_anywhere = false;
        let galley = child.fonts_mut(|f| f.layout_job(job));
        let (text_rect, _) = child.allocate_exact_size(
            egui::vec2(child.available_width(), 36.0),
            egui::Sense::hover(),
        );
        child.painter().galley(text_rect.min, galley, vs::FG);
        // Hàng dưới: nhãn nhóm (hoặc "Sắp ra mắt") và nút hành động.
        let bottom = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 16.0, rect.bottom() - 16.0 - 30.0),
            egui::pos2(rect.right() - 16.0, rect.bottom() - 16.0),
        );
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bottom)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        row.set_clip_rect(clip);
        match item {
            StoreItem::App(e) => {
                let label = library::category_label(&library::category_of(&e.info));
                pill(&mut row, &label, vs::MUTED, vs::FG);
            }
            StoreItem::Upcoming { .. } => coming_soon_badge(&mut row),
        }
        if let StoreItem::App(_) = item {
            row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                tonal(ui, |ui| self.store_item_button(ui, item, actions));
            });
        }
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t("Xem chi tiết"))
            .clicked()
    }

    /// Trang Cập nhật: bản mới có sẵn cho app đã cài, nút cập nhật tất cả, tự động cập nhật.
    fn updates_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Bản mới chưa bị bỏ qua (cùng danh sách với hộp thoại "Có bản cập nhật mới").
        let pending: Vec<MyApp> =
            update_suggestions(&self.view.my_apps, &self.prefs.skipped_updates)
                .into_iter()
                .filter_map(|u| self.view.my_apps.iter().find(|a| a.app == u.app).cloned())
                .collect();
        let idle = self.busy.is_none();
        egui::ScrollArea::vertical()
            .content_margin(page_margin())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        page_title(ui, t("Cập nhật"));
                        ui.label(
                            egui::RichText::new(t(
                                "Bản mới được V-Eco ký và kiểm tra trước khi cài. Dữ liệu của app được giữ nguyên.",
                            ))
                            .color(vs::MUTED_FG),
                        );
                    });
                    if !pending.is_empty() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if primary_button(ui, idle, Icon::ArrowUp, t("Cập nhật tất cả")) {
                                actions.push(Action::UpdateAll);
                            }
                        });
                    }
                });
                ui.add_space(32.0);
                section_header(ui, &tf("Có sẵn · {}", &[&pending.len()]), None);
                if pending.is_empty() {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new(t("Mọi app đã là bản mới nhất.")).color(vs::MUTED_FG));
                } else {
                    let shown: Vec<&MyApp> = pending.iter().collect();
                    let order: Vec<String> = pending.iter().map(|a| a.app.clone()).collect();
                    let clicked = self.app_rows(
                        ui,
                        &shown,
                        64.0,
                        1,
                        |a| {
                            let new = a.update.as_ref().map(|u| u.version.clone()).unwrap_or_default();
                            let notes = a
                                .update
                                .as_ref()
                                .and_then(|u| u.info.release_notes.clone())
                                .map(|n| format!(" · {}", n.lines().next().unwrap_or_default()))
                                .unwrap_or_default();
                            format!("{}{notes}", tf("{} → {}", &[&a.version, &new]))
                        },
                        |me, ui, a| {
                            if primary_button(ui, me.busy.is_none(), Icon::ArrowUp, t("Cập nhật")) {
                                actions.push(Action::Update(a.app.clone()));
                            }
                        },
                    );
                    if let Some(app) = clicked {
                        actions.push(Action::ShowDetail(Detail {
                            app,
                            order,
                        }));
                    }
                }
                ui.add_space(32.0);
                // Tự động cập nhật (cùng thao tác với Cài đặt).
                egui::Frame::new()
                    .fill(vs::BG)
                    .corner_radius(f32::from(vs::R))
                    .inner_margin(egui::Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(egui::RichText::new(t("Tự động cập nhật app")).color(vs::HEADING));
                                ui.label(
                                    egui::RichText::new(t("Kiểm tra khi mở và mỗi 6 giờ"))
                                        .size(13.0)
                                        .color(vs::MUTED_FG),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let mut auto = self.view.auto_update;
                                if toggle(ui, &mut auto).changed() {
                                    actions.push(Action::SetAutoUpdate(auto));
                                }
                            });
                        });
                    });
            });
    }

    /// Kết quả tìm từ ô tìm ở thanh bên: app trong Cửa hàng (kể cả app đã cài) và phần mềm sắp
    /// ra mắt.
    fn search_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let text = self.store_filter.text.trim().to_owned();
        let catalog = self.view.catalog.clone();
        let query = library::Query {
            text: text.clone(),
            category: None,
            sort: self.prefs.store_sort,
        };
        let mut items: Vec<StoreItem> = library::arrange(&catalog, &query)
            .into_iter()
            .chain(library::arrange(&self.view.elsewhere, &query))
            .cloned()
            .map(StoreItem::App)
            .collect();
        let upcoming: Vec<StoreItem> = self.view.upcoming.iter().map(StoreItem::upcoming).collect();
        items.extend(library::search(&upcoming, &text).into_iter().cloned());
        egui::ScrollArea::vertical()
            .content_margin(page_margin())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                page_header(
                    ui,
                    &tf("Kết quả cho “{}”", &[&text]),
                    Some(&tf("{} app", &[&items.len()])),
                );
                if items.is_empty() {
                    self.empty_result(ui, true);
                    return;
                }
                let shown: Vec<&StoreItem> = items.iter().collect();
                let order: Vec<String> = items
                    .iter()
                    .filter_map(|i| match i {
                        StoreItem::App(e) => Some(e.app.clone()),
                        StoreItem::Upcoming { .. } => None,
                    })
                    .collect();
                let clicked = self.app_rows(
                    ui,
                    &shown,
                    64.0,
                    2,
                    |i| {
                        let info = library::Listed::info(i);
                        match (&info.developer, &info.summary) {
                            (Some(d), Some(s)) => format!("{d} · {s}"),
                            _ => byline(info),
                        }
                    },
                    |me, ui, i| me.store_item_button(ui, i, actions),
                );
                if let Some(id) = clicked {
                    self.open_store_item(id, order, actions);
                }
            });
    }

    /// Trang Cài đặt (spec launcher, "Cài đặt giao diện của launcher").
    fn settings_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let mut prefs = self.prefs.clone();
        let idle = self.busy.is_none();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .content_margin(egui::Margin {
                left: 24,
                right: 24,
                top: 20,
                bottom: 8,
            })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;

                // Giao diện VietSoft duy nhất (thay đổi vietsoft-design-system): không còn chọn
                // phong cách hay màu nhấn. Chủ đề tối làm sau, nên chưa có ô chọn chủ đề.
                settings_card(ui, t("Giao diện"), |ui| {
                    setting_row(ui, t("Ngôn ngữ"), None, true, |ui| {
                        // Tên ngôn ngữ luôn viết bằng chính ngôn ngữ đó.
                        let labels: Vec<String> =
                            Language::ALL.iter().map(|l| l.native_name().to_owned()).collect();
                        let current = Language::ALL
                            .iter()
                            .position(|l| *l == prefs.language)
                            .unwrap_or(0);
                        if let Some(i) = segmented(ui, &labels, current) {
                            prefs.language = Language::ALL[i];
                        }
                    });
                    setting_row(ui, t("Cỡ chữ"), None, false, |ui| {
                        let min = feco_launcher::prefs::FONT_SCALE_MIN;
                        let max = feco_launcher::prefs::FONT_SCALE_MAX;
                        if let Some(v) = stepper(ui, prefs.font_scale, min, max, 0.1) {
                            prefs.font_scale = v;
                        }
                    });
                    setting_row(ui, t("Bố cục mặc định"), None, false, |ui| {
                        let all = [Layout::Grid, Layout::List];
                        let labels: Vec<String> = all.iter().map(|l| l.label().to_owned()).collect();
                        let current = all.iter().position(|l| *l == prefs.layout).unwrap_or(0);
                        if let Some(i) = segmented(ui, &labels, current) {
                            prefs.layout = all[i];
                        }
                    });
                    setting_row(ui, t("Cỡ ô lưới"), None, false, |ui| {
                        let labels: Vec<String> =
                            TileSize::ALL.iter().map(|s| s.label().to_owned()).collect();
                        let current = TileSize::ALL
                            .iter()
                            .position(|s| *s == prefs.tile_size)
                            .unwrap_or(0);
                        if let Some(i) = segmented(ui, &labels, current) {
                            prefs.tile_size = TileSize::ALL[i];
                        }
                    });
                    setting_row(ui, t("Trang mở đầu"), None, false, |ui| {
                        let all = [StartPage::Store, StartPage::Library];
                        let labels: Vec<String> = all.iter().map(|p| p.label().to_owned()).collect();
                        let current = all.iter().position(|p| *p == prefs.start_page).unwrap_or(0);
                        if let Some(i) = segmented(ui, &labels, current) {
                            prefs.start_page = all[i];
                        }
                    });
                    setting_row(ui, t("Hiện mô tả ngắn của app"), None, false, |ui| {
                        toggle(ui, &mut prefs.show_summary);
                    });
                    setting_row(ui, t("Chế độ gọn (ít khoảng trống)"), None, false, |ui| {
                        toggle(ui, &mut prefs.compact);
                    });
                    setting_row(
                        ui,
                        t("Hiệu ứng chuyển động"),
                        Some(t("Icon menu, trình chiếu tự chuyển, lật trang")),
                        false,
                        |ui| {
                            toggle(ui, &mut prefs.motion);
                        },
                    );
                    card_footer(ui, |ui| {
                        if text_button(ui, t("Khôi phục mặc định"), vs::ACCENT, true) {
                            prefs = Prefs::default();
                        }
                    });
                });

                // Local AI bị ẩn trên máy chủ (hide-local-ai-and-binhai): không có mục này.
                if self.view.ai_shown {
                    settings_card(ui, t("AI cho app"), |ui| {
                        card_body(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            for (local, text) in [
                                (
                                    false,
                                    t("Đám mây (mặc định): máy chủ V-Eco trả lời, dùng được trên mọi thiết bị"),
                                ),
                                (
                                    true,
                                    t("Trên máy này: câu hỏi không rời khỏi máy (cần gói Local AI)"),
                                ),
                            ] {
                                if choice_card(ui, text, prefs.local_ai == local) {
                                    prefs.local_ai = local;
                                }
                            }
                            // Chọn mô hình Local AI đã cài (thay đổi local-ai-model-choice).
                            if prefs.local_ai && !self.view.ai_models.is_empty() {
                                local_ai_model_picker(ui, &mut prefs.local_ai_model, &self.view.ai_models);
                            }
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(if self.signed_in() {
                                        t("Lựa chọn lưu vào tài khoản: mọi app con, web và app di động dùng cùng lựa chọn.")
                                    } else {
                                        t("Chưa đăng nhập: chỉ AI trên máy này dùng được. Đăng nhập để dùng AI đám mây.")
                                    })
                                    .size(12.5)
                                    .color(vs::MUTED_FG),
                                )
                                .wrap(),
                            );
                            use feco_launcher::local_ai::Status as AiStatus;
                            let hw = self.view.ai_hardware;
                            let line = match &self.view.ai_status {
                                AiStatus::Off => t("App dùng AI đám mây của V-Eco.").to_owned(),
                                AiStatus::NotInstalled => t("Chưa cài gói AI tại chỗ: cài \"Local AI\" trong Cửa hàng. Trong lúc đó app báo AI chưa sẵn sàng (không gửi lên đám mây).").to_owned(),
                                AiStatus::TooWeak(_) => t("Máy này chưa đủ mạnh cho mô hình nào: hãy chọn Đám mây.").to_owned(),
                                AiStatus::Ready { model } => tf("Sẵn sàng: {} (chạy khi app cần, tắt sau 10 phút rảnh)", &[model]),
                                AiStatus::Starting { model } => tf("Đang khởi động {}…", &[model]),
                                AiStatus::Running { model } => tf("Đang chạy: {}", &[model]),
                                AiStatus::Failed(e) => tf("Lỗi: {}", &[e]),
                            };
                            // Trạng thái AI tại chỗ: khung xám nhạt, chi tiết phụ chữ mờ.
                            egui::Frame::new()
                                .fill(vs::BG)
                                .corner_radius(f32::from(vs::R))
                                .inner_margin(egui::Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.add(
                                        egui::Label::new(egui::RichText::new(line).color(vs::HEADING))
                                            .wrap(),
                                    );
                                    ui.label(
                                        egui::RichText::new(tf(
                                            "Máy này: RAM {} GB, GPU {} GB",
                                            &[&hw.ram_gb, &hw.vram_gb],
                                        ))
                                        .size(12.5)
                                        .color(vs::MUTED_FG),
                                    );
                                    for (app, n) in &self.view.ai_usage {
                                        ui.label(
                                            egui::RichText::new(tf("{}: {} lượt", &[app, n]))
                                                .size(12.5)
                                                .color(vs::MUTED_FG),
                                        );
                                    }
                                });
                        });
                    });
                }

                settings_card(ui, t("Cập nhật"), |ui| {
                    setting_row(
                        ui,
                        t("Tự động cập nhật app"),
                        Some(t("Kiểm tra khi mở và mỗi 6 giờ")),
                        true,
                        |ui| {
                            let mut auto = self.view.auto_update;
                            if toggle(ui, &mut auto).changed() {
                                actions.push(Action::SetAutoUpdate(auto));
                            }
                        },
                    );
                    let last = self.view.last_sync.map(|at| {
                        // Giờ địa phương của máy (Timestamp là UTC).
                        tf(
                            "Đồng bộ lúc {}",
                            &[&at
                                .to_zoned(jiff::tz::TimeZone::system())
                                .strftime("%H:%M %d/%m")],
                        )
                    });
                    setting_row(ui, t("Đồng bộ"), last.as_deref(), false, |ui| {
                        if secondary_button(ui, t("Kiểm tra cập nhật ngay"), idle) {
                            actions.push(Action::Sync);
                        }
                    });
                });

                settings_card(ui, t("Tài khoản"), |ui| match self.view.sign_in {
                    Some(SignIn::SignedIn) | Some(SignIn::Offline) => {
                        let name = self.view.user.clone().unwrap_or_default();
                        card_body(ui, |ui| {
                            ui.horizontal(|ui| {
                                avatar(ui, &name, 40.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.label(
                                        egui::RichText::new(&name)
                                            .font(bold(15.0))
                                            .color(vs::HEADING),
                                    );
                                    if let Some(role) = &self.view.role {
                                        ui.label(
                                            egui::RichText::new(role_label(&role.role))
                                                .size(12.5)
                                                .color(vs::MUTED_FG),
                                        );
                                    }
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if secondary_button(ui, t("Ứng dụng đã kết nối"), true) {
                                            if let Ok(url) = self.shared.config.server.join("apps")
                                            {
                                                actions.push(Action::OpenLink(url.to_string()));
                                            }
                                        }
                                    },
                                );
                            });
                        });
                        // Đăng xuất: màu đỏ, tách khỏi các thao tác khác.
                        card_footer(ui, |ui| {
                            if text_button(ui, t("Đăng xuất"), vs::DANGER_FG, idle) {
                                actions.push(Action::Logout);
                            }
                        });
                    }
                    _ => {
                        setting_row(ui, t("Chưa đăng nhập."), None, true, |ui| {
                            if primary_button(ui, idle, Icon::SignIn, t("Đăng nhập")) {
                                actions.push(Action::Login);
                            }
                        });
                    }
                });

                settings_card(ui, t("Giới thiệu"), |ui| {
                    let version = env!("CARGO_PKG_VERSION");
                    let data_dir = self.shared.config.data_dir.display().to_string();
                    for (i, (key, value)) in [
                        (t("Phiên bản"), version.to_owned()),
                        (t("Nền tảng"), self.shared.config.platform.clone()),
                        (t("Thư mục dữ liệu"), data_dir),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        setting_row(ui, key, None, i == 0, |ui| {
                            ui.add(
                                egui::Label::new(egui::RichText::new(&value).color(vs::FG))
                                    .truncate(),
                            )
                            .on_hover_text(&value);
                        });
                    }
                    card_footer(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(tf(
                                    "{}. Mọi gói cài đặt được kiểm tra chữ ký của V-Eco trước khi cài.",
                                    &[&t(ISOLATION_NOTICE)],
                                ))
                                .size(12.5)
                                .color(vs::MUTED_FG),
                            )
                            .wrap(),
                        );
                    });
                });
            });
        self.set_prefs(prefs);
    }
}

/// Thời gian hiện của toast thông báo thường (ui-ux-pro-max: 3–5 giây).
const TOAST_SECONDS: u64 = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToastKind {
    Busy,
    Done,
    Error,
}

/// Một toast: thẻ trắng có bóng, biểu tượng theo loại (vòng xoay, dấu tích, dấu chấm than) để
/// không chỉ dựa vào màu; lỗi có viền đỏ. Thông báo và lỗi có nút đóng; trả `true` khi bấm đóng.
fn toast_card(ui: &mut egui::Ui, kind: ToastKind, text: &str) -> bool {
    let mut close = false;
    let (stroke, icon_bg, icon_fg) = match kind {
        ToastKind::Busy => (vs::BORDER, vs::BG, vs::MUTED_FG),
        ToastKind::Done => (vs::BORDER, vs::ACCENT_SOFT, vs::ACCENT),
        ToastKind::Error => (vs::DANGER, vs::BAD_BG, vs::BAD_FG),
    };
    egui::Frame::new()
        .fill(vs::CARD)
        .stroke(egui::Stroke::new(1.0, stroke))
        .corner_radius(f32::from(vs::R))
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: egui::Color32::from_black_alpha(28),
        })
        .inner_margin(egui::Margin {
            left: 12,
            right: 8,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(340.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (badge, _) =
                    ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                ui.painter().circle_filled(badge.center(), 14.0, icon_bg);
                let inner = egui::Rect::from_center_size(badge.center(), egui::vec2(16.0, 16.0));
                match kind {
                    ToastKind::Busy => egui::Spinner::new().color(icon_fg).paint_at(ui, inner),
                    ToastKind::Done => icons::paint(ui.painter(), inner, Icon::Check, icon_fg),
                    ToastKind::Error => {
                        ui.painter().text(
                            badge.center(),
                            egui::Align2::CENTER_CENTER,
                            "!",
                            bold(15.0),
                            icon_fg,
                        );
                    }
                }
                let text_w = if kind == ToastKind::Busy {
                    290.0
                } else {
                    256.0
                };
                ui.allocate_ui_with_layout(
                    egui::vec2(text_w, 28.0),
                    egui::Layout::top_down(egui::Align::Min).with_main_align(egui::Align::Center),
                    |ui| {
                        ui.set_width(text_w);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(text).size(13.5).color(vs::HEADING),
                            )
                            .wrap()
                            .selectable(kind == ToastKind::Error),
                        );
                    },
                );
                if kind != ToastKind::Busy {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        ui.spacing_mut().interact_size.y = 28.0;
                        close = icons::button(ui, Icon::Close, "Esc", false, true).clicked();
                    });
                }
            });
        });
    close
}

// ---- Khung hộp thoại dùng chung: tiêu đề có biểu tượng và nút đóng, thân, chân có nút chính
// ---- bên phải.

/// Hộp thoại chặn: thẻ trắng bo 20 px, nền mờ phía sau. Bấm ra ngoài hoặc Esc để đóng
/// (`should_close`).
fn modal<R>(
    ctx: &egui::Context,
    id: &str,
    width: f32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::ModalResponse<R> {
    egui::Modal::new(egui::Id::unique(id))
        .backdrop_color(egui::Color32::from_black_alpha(90))
        .frame(
            egui::Frame::new()
                .fill(vs::CARD)
                .corner_radius(f32::from(vs::R_LG))
                .shadow(egui::Shadow {
                    offset: [0, 12],
                    blur: 32,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(36),
                }),
        )
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui)
        })
}

/// Đầu hộp thoại: biểu tượng app (nếu có), tiêu đề đậm, dòng mô tả, nút đóng. Trả `true` khi bấm
/// nút đóng.
fn modal_header(
    ui: &mut egui::Ui,
    app: Option<(&str, &str)>,
    title: &str,
    subtitle: Option<&str>,
) -> bool {
    let mut close = false;
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 24,
            right: 16,
            top: 20,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                if let Some((id, name)) = app {
                    app_icon(ui, id, name, 56.0);
                }
                let text_w = (ui.available_width() - 40.0).max(120.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(text_w, if app.is_some() { 56.0 } else { 0.0 }),
                    egui::Layout::top_down(egui::Align::Min).with_main_align(egui::Align::Center),
                    |ui| {
                        ui.set_width(text_w);
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(title)
                                    .font(bold(19.0))
                                    .color(vs::HEADING),
                            )
                            .wrap(),
                        );
                        if let Some(sub) = subtitle {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(sub).size(13.5).color(vs::MUTED_FG),
                                )
                                .wrap(),
                            );
                        }
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    ui.spacing_mut().interact_size.y = 32.0;
                    close = icons::button(ui, Icon::Close, t("Hủy"), false, true).clicked();
                });
            });
        });
    close
}

/// Thân hộp thoại: lề 24 px hai bên.
fn modal_body(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 24,
            right: 24,
            top: 4,
            bottom: 20,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Chân hộp thoại: vạch mảnh, nền xám nhạt, các nút canh phải (gọi nút chính trước: nó nằm ngoài
/// cùng bên phải).
fn modal_footer(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let (line, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(
        line.x_range(),
        line.center().y,
        egui::Stroke::new(1.0, vs::MUTED),
    );
    let r = vs::R_LG;
    egui::Frame::new()
        .fill(vs::BG)
        .corner_radius(egui::CornerRadius {
            nw: 0,
            ne: 0,
            sw: r,
            se: r,
        })
        .inner_margin(egui::Margin::symmetric(24, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                add(ui);
            });
        });
}

/// Bảng thông tin ngắn (nhãn mờ bên trái, giá trị bên phải) trên nền xám nhạt.
fn info_rows(ui: &mut egui::Ui, rows: &[(&str, String)]) {
    egui::Frame::new()
        .fill(vs::BG)
        .corner_radius(f32::from(vs::R))
        .inner_margin(egui::Margin::symmetric(14, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (i, (key, value)) in rows.iter().enumerate() {
                if i > 0 {
                    let (line, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 1.0),
                        egui::Sense::hover(),
                    );
                    ui.painter().hline(
                        line.x_range(),
                        line.center().y,
                        egui::Stroke::new(1.0, vs::MUTED),
                    );
                }
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 36.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.label(egui::RichText::new(*key).size(13.0).color(vs::MUTED_FG));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(value)
                                        .font(bold(13.5))
                                        .color(vs::HEADING),
                                )
                                .truncate(),
                            )
                            .on_hover_text(value);
                        });
                    },
                );
            }
        });
}

/// Nút thao tác nguy hiểm (Gỡ): nền đỏ, chữ trắng.
fn danger_button(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add(
        egui::Button::new(
            egui::RichText::new(text)
                .font(bold(14.0))
                .color(egui::Color32::WHITE),
        )
        .fill(vs::DANGER)
        .stroke(egui::Stroke::NONE)
        .corner_radius(f32::from(vs::R_SM))
        .min_size(egui::vec2(72.0, 36.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
}

// ---- Khối dựng trang Cài đặt (thẻ có tiêu đề, dòng nhãn và điều khiển).

/// Thẻ cài đặt: nền trắng, viền 1px, bo 16 px, tiêu đề nhóm ở đầu.
fn settings_card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(vs::CARD)
        .stroke(egui::Stroke::new(1.0, vs::BORDER))
        .corner_radius(16.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 18,
                    right: 18,
                    top: 16,
                    bottom: 4,
                })
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(bold(15.0))
                            .color(vs::HEADING),
                    );
                });
            add(ui);
        });
    ui.add_space(16.0);
}

/// Vùng nội dung tự do trong thẻ cài đặt (cùng lề với các dòng).
fn card_body(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(18, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Chân thẻ: vạch mảnh rồi một hàng thao tác phụ.
fn card_footer(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let (line, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(
        line.x_range().shrink(18.0),
        line.center().y,
        egui::Stroke::new(1.0, vs::MUTED),
    );
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(18, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(add);
        });
}

/// Một dòng cài đặt: nhãn (và dòng gợi ý) bên trái, điều khiển bên phải; vạch mảnh phía trên trừ
/// dòng đầu.
fn setting_row(
    ui: &mut egui::Ui,
    label: &str,
    hint: Option<&str>,
    first: bool,
    control: impl FnOnce(&mut egui::Ui),
) {
    if !first {
        let (line, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
        ui.painter().hline(
            line.x_range().shrink(18.0),
            line.center().y,
            egui::Stroke::new(1.0, vs::MUTED),
        );
    }
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(18, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(36.0);
            ui.horizontal(|ui| {
                let label_w = (ui.available_width() * 0.42).clamp(140.0, 260.0);
                // Dòng cao 40 px; nhãn (và gợi ý) canh giữa theo chiều dọc với điều khiển bên phải.
                ui.set_min_height(40.0);
                let body = ui.text_style_height(&egui::TextStyle::Body);
                let content_h = if hint.is_some() { body + 17.0 } else { body };
                ui.allocate_ui_with_layout(
                    egui::vec2(label_w, 40.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(label_w);
                        ui.add_space(((40.0 - content_h) / 2.0).max(0.0));
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add(
                            egui::Label::new(egui::RichText::new(label).color(vs::HEADING)).wrap(),
                        );
                        if let Some(hint) = hint {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(hint).size(12.5).color(vs::MUTED_FG),
                                )
                                .wrap(),
                            );
                        }
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
            });
        });
}

/// Nút phụ: nền trắng, viền 1px, bo 8 px, cao 32 px.
fn secondary_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(
            egui::RichText::new(text)
                .font(bold(13.5))
                .color(vs::HEADING),
        )
        .fill(vs::CARD)
        .stroke(egui::Stroke::new(1.0, vs::BORDER))
        .corner_radius(f32::from(vs::R_SM))
        .min_size(egui::vec2(0.0, 32.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
}

/// Nút chữ (không nền): thao tác phụ ở chân thẻ; `color` đỏ cho thao tác nguy hiểm.
fn text_button(ui: &mut egui::Ui, text: &str, color: egui::Color32, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).font(bold(13.5)).color(color))
            .fill(egui::Color32::TRANSPARENT)
            .stroke(egui::Stroke::NONE)
            .min_size(egui::vec2(0.0, 32.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
}

/// Bước tăng giảm (cỡ chữ): nút "-" và "+" quanh giá trị phần trăm; trả giá trị mới khi bấm.
fn stepper(ui: &mut egui::Ui, value: f32, min: f32, max: f32, step: f32) -> Option<f32> {
    let mut out = None;
    egui::Frame::new()
        .fill(vs::BG)
        .corner_radius(18.0)
        .inner_margin(3.0)
        .show(ui, |ui| {
            // Hàng phải-sang-trái (dòng cài đặt): vẽ "+" trước để đọc từ trái sang phải.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let ltr = !ui.layout().prefer_right_to_left();
                let parts: [i8; 3] = if ltr { [-1, 0, 1] } else { [1, 0, -1] };
                for part in parts {
                    match part {
                        0 => {
                            ui.add_sized(
                                egui::vec2(56.0, 32.0),
                                egui::Label::new(
                                    egui::RichText::new(format!("{:.0}%", value * 100.0))
                                        .font(bold(14.0))
                                        .color(vs::HEADING),
                                ),
                            );
                        }
                        dir => {
                            let next = ((value + step * f32::from(dir)) * 10.0).round() / 10.0;
                            let enabled = next >= min - 1e-3 && next <= max + 1e-3;
                            let text = if dir < 0 { "-" } else { "+" };
                            let response = ui.add_enabled(
                                enabled,
                                egui::Button::new(
                                    egui::RichText::new(text)
                                        .font(bold(16.0))
                                        .color(vs::HEADING),
                                )
                                .fill(vs::CARD)
                                .stroke(egui::Stroke::NONE)
                                .corner_radius(16.0)
                                .min_size(egui::vec2(32.0, 32.0)),
                            );
                            if response.clicked() {
                                out = Some(next.clamp(min, max));
                            }
                        }
                    }
                }
            });
        });
    out
}

/// Thẻ lựa chọn (thay nút radio): chấm tròn, tiêu đề đậm và mô tả. Chuỗi dạng "Tiêu đề: mô tả"
/// được tách ở dấu ":" đầu tiên. Trả `true` khi bấm.
fn choice_card(ui: &mut egui::Ui, text: &str, selected: bool) -> bool {
    let (title, desc) = match text.split_once(": ") {
        Some((a, b)) => (a, Some(b)),
        None => (text, None),
    };
    let (fill, stroke) = if selected {
        (vs::ACCENT_SOFT, egui::Stroke::new(1.5, vs::ACCENT))
    } else {
        (vs::CARD, egui::Stroke::new(1.0, vs::BORDER))
    };
    let response = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(f32::from(vs::R))
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                let c = dot.center();
                if selected {
                    ui.painter().circle_filled(c, 9.0, vs::ACCENT);
                    ui.painter().circle_filled(c, 3.5, vs::ON_ACCENT);
                } else {
                    ui.painter()
                        .circle_stroke(c, 8.5, egui::Stroke::new(1.5, vs::BORDER));
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(title)
                                .font(bold(14.0))
                                .color(vs::HEADING),
                        )
                        .wrap(),
                    );
                    if let Some(desc) = desc {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(desc).size(12.5).color(vs::MUTED_FG),
                            )
                            .wrap(),
                        );
                    }
                });
            });
        })
        .response
        .interact(egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.clicked()
}

// ---- Trang chi tiết app (spec launcher: "Trang chi tiết app trong launcher", "Bảng thông tin và
// ---- nút hành động của trang chi tiết", "Chuyển sang app trước và sau").

/// Ảnh chụp màn hình của một app ở trang giới thiệu.
enum Shots {
    Loading,
    Ready(Vec<egui::TextureHandle>),
    Failed,
}

/// Trang giới thiệu đang mở: app và thứ tự app đang hiển thị lúc mở (sau tìm, lọc, sắp xếp) để
/// chuyển app trước và sau.
#[derive(Clone, Debug)]
struct Detail {
    app: String,
    order: Vec<String>,
}

/// Các nền tảng app đang có gói, ví dụ "Windows (x64), Linux (x64)".
fn platforms_line(e: &CatalogEntry) -> String {
    if e.platforms.is_empty() {
        return library::platform_label(&e.platform);
    }
    e.platforms
        .iter()
        .map(|p| library::platform_label(p))
        .collect::<Vec<_>>()
        .join(", ")
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.add_space(24.0);
    ui.label(
        egui::RichText::new(text)
            .font(bold(20.0))
            .color(vs::HEADING),
    );
    ui.add_space(4.0);
}

/// Nút quay lại ở trang giới thiệu: viên thuốc cao 32 px, icon ‹ và tên trang trước, nền xám nhạt
/// (đậm hơn khi rê chuột), viền focus khi dùng bàn phím.
fn back_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), bold(13.5), egui::Color32::PLACEHOLDER);
    let size = egui::vec2(10.0 + 16.0 + 6.0 + galley.size().x + 14.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let fill = if response.is_pointer_button_down_on() {
        vs::BORDER
    } else if response.hovered() {
        vs::MUTED
    } else {
        vs::BG
    };
    ui.painter().rect_filled(rect, 16.0, fill);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            18.0,
            egui::Stroke::new(2.0, vs::RING),
            egui::StrokeKind::Outside,
        );
    }
    let icon = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 10.0 + 8.0, rect.center().y),
        egui::vec2(16.0, 16.0),
    );
    icons::paint(ui.painter(), icon, Icon::ChevronLeft, vs::HEADING);
    ui.painter().galley(
        egui::pos2(icon.right() + 6.0, rect.center().y - galley.size().y / 2.0),
        galley,
        vs::HEADING,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Esc")
}

/// Nút icon tròn 32 px trong nhóm trước/sau; trả `true` khi bấm.
fn round_icon_button(ui: &mut egui::Ui, icon: Icon, tip: &str, enabled: bool) -> bool {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), sense);
    if enabled && response.hovered() {
        ui.painter().circle_filled(rect.center(), 16.0, vs::CARD);
    }
    let color = if enabled { vs::HEADING } else { vs::BORDER };
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0)),
        icon,
        color,
    );
    let response = response.on_hover_text(tip);
    enabled
        && response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
}

/// Vùng ảnh (uv) để ảnh lấp đầy khung `frame` mà không méo: cắt bớt phần thừa ở giữa.
fn cover_uv(image: egui::Vec2, frame: egui::Vec2) -> egui::Rect {
    if image.x <= 0.0 || image.y <= 0.0 || frame.y <= 0.0 {
        return egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    }
    let target = frame.x / frame.y;
    let actual = image.x / image.y;
    if actual > target {
        let w = target / actual;
        egui::Rect::from_min_max(
            egui::pos2((1.0 - w) / 2.0, 0.0),
            egui::pos2((1.0 + w) / 2.0, 1.0),
        )
    } else {
        let h = actual / target;
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, h))
    }
}

/// Dải thông số ngang ở trang chi tiết: nhãn viết hoa, giá trị đậm, dòng phụ; vạch mảnh giữa
/// các cột và trên dưới.
fn stats_strip(ui: &mut egui::Ui, stats: &[(&str, String, String)]) {
    let width = ui.available_width();
    let col = width / stats.len() as f32;
    let height = 78.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let stroke = egui::Stroke::new(1.0, vs::MUTED);
    ui.painter().hline(rect.x_range(), rect.top(), stroke);
    ui.painter().hline(rect.x_range(), rect.bottom(), stroke);
    for (i, (label, value, sub)) in stats.iter().enumerate() {
        let cell = egui::Rect::from_min_size(
            rect.min + egui::vec2(col * i as f32, 0.0),
            egui::vec2(col, height),
        );
        if i > 0 {
            ui.painter()
                .vline(cell.left(), cell.y_range().shrink(14.0), stroke);
        }
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(cell.shrink2(egui::vec2(10.0, 12.0)))
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        child.spacing_mut().item_spacing.y = 2.0;
        child.add(
            egui::Label::new(
                egui::RichText::new(label.to_uppercase())
                    .font(bold(11.5))
                    .color(vs::MUTED_FG),
            )
            .truncate(),
        );
        child.add(
            egui::Label::new(
                egui::RichText::new(value)
                    .font(bold(18.0))
                    .color(vs::HEADING),
            )
            .truncate(),
        );
        if !sub.is_empty() {
            child.add(
                egui::Label::new(egui::RichText::new(sub).size(12.5).color(vs::MUTED_FG))
                    .truncate(),
            );
        }
    }
}

fn link_label(url: &str) -> &'static str {
    if url.contains("github.com") {
        t("Mã nguồn (GitHub)")
    } else {
        t("Mã nguồn")
    }
}

impl LauncherApp {
    /// Tên hiển thị của một app (trong danh mục hoặc đã cài), cho nút Trước/Sau.
    fn title_of(&self, app: &str) -> String {
        self.view
            .store_entry(app)
            .map(|e| e.title.clone())
            .or_else(|| {
                self.view
                    .my_apps
                    .iter()
                    .find(|a| a.app == app)
                    .map(|a| a.title.clone())
            })
            .unwrap_or_else(|| app.to_owned())
    }

    /// Thanh trên trang giới thiệu: quay lại trang trước, vị trí trong danh sách, app trước và
    /// sau.
    fn detail_bar(
        &self,
        ui: &mut egui::Ui,
        detail: &Detail,
        prev: Option<&str>,
        next: Option<&str>,
        actions: &mut Vec<Action>,
    ) {
        let origin = if self.searching() {
            t("Tìm kiếm")
        } else {
            match self.page {
                Page::Discover => t("Khám phá"),
                Page::Categories => t("Ứng dụng"),
                Page::Updates => t("Cập nhật"),
                Page::Library => t("Thư viện"),
                Page::Messages => t("Tin nhắn"),
                Page::Notifications => t("Thông báo"),
            }
        };
        page_pad(ui, |ui| {
            ui.horizontal(|ui| {
                // Nút quay lại: viên thuốc có icon ‹ và tên trang trước (Esc cũng quay lại).
                if back_button(ui, origin).clicked() {
                    actions.push(Action::CloseDetail);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Nhóm trước/sau: ‹ 2/3 › trên nền xám nhạt (khung con trái-sang-phải để thứ tự
                    // không bị đảo trong hàng phải-sang-trái).
                    egui::Frame::new()
                        .fill(vs::BG)
                        .corner_radius(18.0)
                        .inner_margin(2.0)
                        .show(ui, |ui| {
                            let w = if detail.order.contains(&detail.app) {
                                108.0
                            } else {
                                64.0
                            };
                            ui.allocate_ui_with_layout(
                                egui::vec2(w, 32.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().interact_size.y = 32.0;
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    let prev_tip = match prev {
                                        Some(p) => tf("‹ Trước: {}", &[&self.title_of(p)]),
                                        None => t("‹ Trước").to_owned(),
                                    };
                                    if round_icon_button(
                                        ui,
                                        Icon::ChevronLeft,
                                        &format!("{prev_tip} ({})", t("Phím mũi tên trái")),
                                        prev.is_some(),
                                    ) {
                                        if let Some(p) = prev {
                                            actions.push(Action::MoveDetail(p.to_owned()));
                                        }
                                    }
                                    if let Some(i) =
                                        detail.order.iter().position(|a| *a == detail.app)
                                    {
                                        ui.add_sized(
                                            egui::vec2(44.0, 32.0),
                                            egui::Label::new(
                                                egui::RichText::new(format!(
                                                    "{}/{}",
                                                    i + 1,
                                                    detail.order.len()
                                                ))
                                                .font(bold(12.5))
                                                .color(vs::MUTED_FG),
                                            ),
                                        );
                                    }
                                    let next_tip = match next {
                                        Some(n) => tf("Sau: {} ›", &[&self.title_of(n)]),
                                        None => t("Sau ›").to_owned(),
                                    };
                                    if round_icon_button(
                                        ui,
                                        Icon::ChevronRight,
                                        &format!("{next_tip} ({})", t("Phím mũi tên phải")),
                                        next.is_some(),
                                    ) {
                                        if let Some(n) = next {
                                            actions.push(Action::MoveDetail(n.to_owned()));
                                        }
                                    }
                                },
                            );
                        });
                });
            });
        });
        ui.add_space(8.0);
    }

    /// Trang giới thiệu phần mềm sắp ra mắt, đủ các phần như app đã phát hành (và như trang
    /// `/upcoming/{slug}` trên web): đầu trang, dải thông số, ảnh (hoặc khung ảnh mẫu), giới thiệu,
    /// tính năng dự kiến theo nhóm, bảo mật khi ra mắt, phần mềm sắp ra mắt khác.
    fn upcoming_detail(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        app: &UpcomingApp,
        actions: &mut Vec<Action>,
    ) {
        let [r, g, b] = app.tint_rgb();
        let tint = egui::Color32::from_rgb(r, g, b);
        let others: Vec<UpcomingApp> = self
            .view
            .upcoming
            .iter()
            .filter(|o| o.slug != app.slug)
            .cloned()
            .collect();
        self.detail_scroll_area()
            .content_margin(page_margin())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Đầu trang: logo, tên, mô tả ngắn, nhà phát triển, nhãn và liên kết web.
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    app_icon(ui, id, &app.name, 128.0);
                    ui.add_space(16.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(
                            egui::RichText::new(&app.name)
                                .font(bold(30.0))
                                .color(vs::HEADING),
                        );
                        if !app.tagline.is_empty() {
                            ui.label(
                                egui::RichText::new(&app.tagline)
                                    .size(16.0)
                                    .color(vs::MUTED_FG),
                            );
                        }
                        if !app.developer.is_empty() {
                            ui.label(
                                egui::RichText::new(&app.developer)
                                    .font(bold(14.0))
                                    .color(vs::ACCENT),
                            );
                        }
                        ui.add_space(8.0);
                        // Như artboard AS-Detail: nhãn "Sắp ra mắt" lớn và dòng giải thích, không có
                        // nút dẫn ra trang khác (đây đã là trang chi tiết).
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            egui::Frame::new()
                                .fill(vs::ACCENT_SOFT)
                                .corner_radius(16.0)
                                .inner_margin(egui::Margin::symmetric(16, 7))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(t("Sắp ra mắt"))
                                            .font(bold(14.0))
                                            .color(vs::ACCENT_INK),
                                    );
                                });
                            ui.label(
                                egui::RichText::new(t("Cài được ngay khi phát hành"))
                                    .size(13.0)
                                    .color(vs::MUTED_FG),
                            );
                        });
                    });
                });
                ui.add_space(24.0);

                // Dải thông số.
                let developer = if app.developer.is_empty() {
                    "–".to_owned()
                } else {
                    app.developer.clone()
                };
                let groups = {
                    let mut names: Vec<&str> = Vec::new();
                    for f in &app.features {
                        if !f.group.is_empty() && !names.contains(&f.group.as_str()) {
                            names.push(&f.group);
                        }
                    }
                    names
                };
                let stats = [
                    (
                        t("Trạng thái"),
                        t("Sắp ra mắt").to_owned(),
                        t("Chưa cài được").to_owned(),
                    ),
                    (t("Nhà phát triển"), developer, String::new()),
                    (
                        t("Dự kiến có"),
                        if app.features.is_empty() {
                            "–".to_owned()
                        } else {
                            tf("{} tính năng", &[&app.features.len()])
                        },
                        if groups.is_empty() {
                            String::new()
                        } else {
                            tf("{} nhóm", &[&groups.len()])
                        },
                    ),
                    (
                        t("Bảo mật"),
                        t("Ký TUF").to_owned(),
                        t("Kiểm trước khi cài").to_owned(),
                    ),
                ];
                stats_strip(ui, &stats);
                ui.add_space(24.0);

                // Ảnh chụp màn hình, hoặc khung ảnh mẫu theo màu của app.
                self.gallery(ui, id, Some((tint, &app.name)));

                // Giới thiệu (chưa có thì dùng mô tả ngắn).
                section_title(ui, t("Giới thiệu"));
                if app.intro.is_empty() {
                    let text = if app.tagline.is_empty() {
                        t("Thông tin có thể thay đổi trước khi ra mắt.")
                    } else {
                        &app.tagline
                    };
                    ui.add(egui::Label::new(egui::RichText::new(text).color(vs::FG)).wrap());
                } else {
                    for p in &app.intro {
                        ui.add(egui::Label::new(egui::RichText::new(p).color(vs::FG)).wrap());
                        ui.add_space(6.0);
                    }
                }

                // Tính năng dự kiến, theo nhóm, kèm mô tả.
                if !app.features.is_empty() {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(t("Dự kiến có"))
                                .font(bold(20.0))
                                .color(vs::HEADING),
                        );
                        pill(
                            ui,
                            &app.features.len().to_string(),
                            vs::ACCENT_SOFT,
                            vs::ACCENT_INK,
                        );
                    });
                    ui.add_space(4.0);
                    let mut group: Option<&str> = None;
                    for f in &app.features {
                        if !f.group.is_empty() && group != Some(f.group.as_str()) {
                            group = Some(&f.group);
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(f.group.to_uppercase())
                                    .font(bold(12.0))
                                    .color(vs::MUTED_FG),
                            );
                        }
                        ui.add_space(8.0);
                        ui.horizontal_top(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
                            icons::paint(ui.painter(), rect, Icon::Check, vs::ACCENT);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&f.title)
                                            .font(bold(14.0))
                                            .color(vs::HEADING),
                                    )
                                    .wrap(),
                                );
                                if !f.desc.is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&f.desc)
                                                .size(13.0)
                                                .color(vs::MUTED_FG),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                        });
                        ui.add_space(6.0);
                        section_rule(ui);
                    }
                }

                // Bảo mật khi ra mắt và ghi chú.
                section_title(ui, t("Bảo mật"));
                notice_box(
                    ui,
                    t("Khi ra mắt, mọi bản phát hành đều được ký số và quét bảo mật như các ứng dụng khác trong Cửa hàng."),
                );
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(t("Thông tin có thể thay đổi trước khi ra mắt."))
                        .size(12.5)
                        .color(vs::MUTED_FG),
                );

                // Phần mềm sắp ra mắt khác.
                if !others.is_empty() {
                    ui.add_space(24.0);
                    section_header(ui, t("Sắp ra mắt khác"), None);
                    let items: Vec<StoreItem> = others.iter().map(StoreItem::upcoming).collect();
                    let shown: Vec<&StoreItem> = items.iter().collect();
                    let clicked = self.app_rows(
                        ui,
                        &shown,
                        56.0,
                        2,
                        |i| library::Listed::info(i).summary.clone().unwrap_or_default(),
                        |_, ui, _| coming_soon_badge(ui),
                    );
                    if let Some(next) = clicked {
                        actions.push(Action::ShowDetail(Detail {
                            app: next,
                            order: self.upcoming_order(),
                        }));
                    }
                }
                ui.add_space(24.0);
            });
    }

    /// Bắt đầu tải ảnh chụp màn hình của một app (một lần cho mỗi app trong phiên).
    fn ensure_shots(&mut self, key: &str) {
        if self.shots.contains_key(key) {
            return;
        }
        self.shots.insert(key.to_owned(), Shots::Loading);
        let upcoming: Option<Vec<String>> = key.strip_prefix(UPCOMING_PREFIX).map(|slug| {
            self.view
                .upcoming
                .iter()
                .find(|a| a.slug == slug)
                .map(|a| a.shots.clone())
                .unwrap_or_default()
        });
        let shared = self.shared.clone();
        let tx = self.shots_tx.clone();
        let ctx = self.ctx.clone();
        let key = key.to_owned();
        self.rt.spawn(async move {
            let auth = &shared.identity.auth;
            let urls: Result<Vec<url::Url>, String> = match upcoming {
                Some(list) => Ok(list
                    .iter()
                    .filter_map(|u| url::Url::parse(u).ok())
                    .collect()),
                None => auth.screenshots(&key).await.map_err(|e| e.to_string()),
            };
            let result = match urls {
                Err(e) => Err(e),
                Ok(urls) => {
                    let mut out = Vec::new();
                    for url in urls {
                        // Ảnh lỗi thì bỏ qua, các ảnh khác vẫn hiện.
                        let Ok(bytes) = auth.shot_bytes(&url).await else {
                            continue;
                        };
                        let decoded = tokio::task::spawn_blocking(move || {
                            feco_launcher::shots::decode(&bytes)
                        })
                        .await
                        .ok()
                        .flatten();
                        out.extend(decoded);
                    }
                    Ok(out)
                }
            };
            let _ = tx.send((key, result));
            ctx.request_repaint();
        });
    }

    /// Ảnh vừa tải xong: tạo texture.
    fn drain_shots(&mut self, ctx: &egui::Context) {
        while let Ok((key, result)) = self.shots_rx.try_recv() {
            let state = match result {
                Ok(images) => Shots::Ready(
                    images
                        .into_iter()
                        .enumerate()
                        .map(|(i, d)| {
                            ctx.load_texture(
                                format!("shot-{key}-{i}"),
                                egui::ColorImage::from_rgba_unmultiplied(
                                    [d.width, d.height],
                                    &d.rgba,
                                ),
                                egui::TextureOptions::LINEAR,
                            )
                        })
                        .collect(),
                ),
                Err(e) => {
                    eprintln!("không tải được ảnh của {key}: {e}");
                    Shots::Failed
                }
            };
            self.shots.insert(key, state);
        }
    }

    /// Mục "Xem trước": ảnh chụp màn hình thu nhỏ (tỉ lệ 16:10, cuộn ngang khi nhiều ảnh); bấm
    /// để xem lớn. Không có ảnh thì không hiện mục này.
    /// `placeholder`: màu và tên app để vẽ khung ảnh mẫu khi chưa có ảnh (phần mềm sắp ra mắt,
    /// như trang web); `None` thì ẩn mục khi không có ảnh.
    fn gallery(
        &mut self,
        ui: &mut egui::Ui,
        key: &str,
        placeholder: Option<(egui::Color32, &str)>,
    ) {
        self.ensure_shots(key);
        let gap = 16.0;
        let width = ((ui.available_width() - gap * 2.0) / 3.0).clamp(220.0, 420.0);
        let height = (width * 10.0 / 16.0).round();
        let size = egui::vec2(width, height);
        let mut open = None;
        let mut retry = false;
        match self.shots.get(key) {
            Some(Shots::Ready(textures)) if textures.is_empty() => {
                let Some((tint, name)) = placeholder else {
                    return;
                };
                section_title(ui, t("Xem trước"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for i in 0..3 {
                        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        let fill = mix(vs::CARD, tint, if i == 0 { 0.2 } else { 0.1 });
                        ui.painter().rect_filled(rect, f32::from(vs::R), fill);
                        let icon = if i == 0 { 72.0 } else { 44.0 };
                        icon_in(
                            ui,
                            egui::Rect::from_center_size(rect.center(), egui::vec2(icon, icon)),
                            key,
                            name,
                        );
                    }
                });
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(t("Ảnh chụp màn hình sẽ có khi app ra mắt."))
                        .size(12.5)
                        .color(vs::MUTED_FG),
                );
            }
            Some(Shots::Ready(textures)) => {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(t("Xem trước"))
                            .font(bold(20.0))
                            .color(vs::HEADING),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(tf("{} ảnh", &[&textures.len()]))
                                .size(13.0)
                                .color(vs::MUTED_FG),
                        );
                    });
                });
                ui.add_space(12.0);
                egui::ScrollArea::horizontal()
                    .id_salt(("gallery", key))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (i, tex) in textures.iter().enumerate() {
                                let (rect, response) =
                                    ui.allocate_exact_size(size, egui::Sense::click());
                                egui::Image::new((tex.id(), size))
                                    .uv(cover_uv(tex.size_vec2(), size))
                                    .corner_radius(f32::from(vs::R))
                                    .paint_at(ui, rect);
                                let stroke = if response.hovered() {
                                    egui::Stroke::new(1.5, vs::ACCENT)
                                } else {
                                    egui::Stroke::new(1.0, vs::BORDER)
                                };
                                ui.painter().rect_stroke(
                                    rect,
                                    f32::from(vs::R),
                                    stroke,
                                    egui::StrokeKind::Inside,
                                );
                                if response.on_hover_cursor(egui::CursorIcon::ZoomIn).clicked() {
                                    open = Some(i);
                                }
                            }
                        });
                    });
            }
            Some(Shots::Loading) | None => {
                section_title(ui, t("Xem trước"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for _ in 0..3 {
                        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        ui.painter().rect_filled(rect, f32::from(vs::R), vs::BG);
                        egui::Spinner::new().color(vs::MUTED_FG).paint_at(
                            ui,
                            egui::Rect::from_center_size(rect.center(), egui::vec2(20.0, 20.0)),
                        );
                    }
                });
            }
            Some(Shots::Failed) => {
                section_title(ui, t("Xem trước"));
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(t("Chưa tải được ảnh.")).color(vs::MUTED_FG));
                    retry = text_button(ui, t("Thử lại"), vs::ACCENT, true);
                });
            }
        }
        if let Some(i) = open {
            self.lightbox = Some((key.to_owned(), i));
        }
        if retry {
            self.shots.remove(key);
        }
        ui.add_space(8.0);
    }

    /// Xem ảnh lớn: ảnh vừa khung, nút trước/sau, Esc hoặc bấm ra ngoài để đóng.
    fn lightbox_modal(&mut self, ctx: &egui::Context) {
        let Some((key, index)) = self.lightbox.clone() else {
            return;
        };
        let Some(Shots::Ready(textures)) = self.shots.get(&key) else {
            self.lightbox = None;
            return;
        };
        if textures.is_empty() {
            self.lightbox = None;
            return;
        }
        let index = index.min(textures.len() - 1);
        let tex = textures[index].clone();
        let count = textures.len();
        let screen = ctx.content_rect().size();
        let max = egui::vec2((screen.x * 0.86).min(1400.0), (screen.y * 0.78).min(900.0));
        let t_size = tex.size_vec2();
        let scale = (max.x / t_size.x).min(max.y / t_size.y).min(1.0);
        let shown = t_size * scale;
        let mut step: i32 = 0;
        let mut close = false;
        let response = modal(ctx, "lightbox", shown.x.max(360.0), |ui| {
            ui.vertical_centered(|ui| {
                ui.add(
                    egui::Image::new((tex.id(), shown)).corner_radius(egui::CornerRadius {
                        nw: vs::R_LG,
                        ne: vs::R_LG,
                        sw: 0,
                        se: 0,
                    }),
                );
            });
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().interact_size.y = 32.0;
                        ui.label(
                            egui::RichText::new(tf("Ảnh {} / {}", &[&(index + 1), &count]))
                                .size(13.0)
                                .color(vs::MUTED_FG),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if icons::button(ui, Icon::Close, "Esc", false, true).clicked() {
                                close = true;
                            }
                            ui.add_space(8.0);
                            if icons::button(
                                ui,
                                Icon::ChevronRight,
                                t("Phím mũi tên phải"),
                                false,
                                index + 1 < count,
                            )
                            .clicked()
                            {
                                step = 1;
                            }
                            if icons::button(
                                ui,
                                Icon::ChevronLeft,
                                t("Phím mũi tên trái"),
                                false,
                                index > 0,
                            )
                            .clicked()
                            {
                                step = -1;
                            }
                        });
                    });
                });
        });
        let (left, right) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
            )
        });
        if left {
            step = -1;
        }
        if right {
            step = 1;
        }
        if close || response.should_close() {
            self.lightbox = None;
        } else if step != 0 {
            let next = (index as i32 + step).clamp(0, count as i32 - 1) as usize;
            self.lightbox = Some((key, next));
        }
    }

    /// Vùng cuộn của trang giới thiệu: id riêng (không dùng chung vị trí cuộn với trang Khám phá,
    /// Danh mục... nằm cùng chỗ), và về đầu trang khi vừa mở hoặc vừa chuyển app.
    fn detail_scroll_area(&mut self) -> egui::ScrollArea {
        let area = egui::ScrollArea::vertical().id_salt("detail-page-scroll");
        if std::mem::take(&mut self.detail_scroll_top) {
            area.vertical_scroll_offset(0.0)
        } else {
            area
        }
    }

    fn detail_page(&mut self, ui: &mut egui::Ui, detail: &Detail, actions: &mut Vec<Action>) {
        let entry = self.view.store_entry(&detail.app).cloned();
        let installed = self
            .view
            .my_apps
            .iter()
            .find(|a| a.app == detail.app)
            .cloned();
        let (prev, next) = library::neighbors(&detail.order, &detail.app);
        let (prev, next) = (prev.map(str::to_owned), next.map(str::to_owned));

        // Phím tắt: trái/phải chuyển app, Esc quay lại (bỏ qua khi đang gõ hoặc đang xem ảnh lớn).
        if !ui.ctx().egui_wants_keyboard_input() && self.lightbox.is_none() {
            let (left, right, esc) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::ArrowLeft),
                    i.key_pressed(egui::Key::ArrowRight),
                    i.key_pressed(egui::Key::Escape),
                )
            });
            if esc {
                actions.push(Action::CloseDetail);
            } else if let (true, Some(p)) = (left, &prev) {
                actions.push(Action::MoveDetail(p.clone()));
            } else if let (true, Some(n)) = (right, &next) {
                actions.push(Action::MoveDetail(n.clone()));
            }
        }
        self.detail_bar(ui, detail, prev.as_deref(), next.as_deref(), actions);

        // Phần mềm sắp ra mắt: trang giới thiệu riêng (chưa cài được).
        if let Some(slug) = detail.app.strip_prefix(UPCOMING_PREFIX) {
            match self.view.upcoming.iter().find(|a| a.slug == slug).cloned() {
                Some(app) => self.upcoming_detail(ui, &detail.app, &app, actions),
                None => {
                    ui.add_space(24.0);
                    ui.label(t("App này không còn trong danh mục."));
                }
            }
            return;
        }

        let (title, info) = match (&entry, &installed) {
            (Some(e), _) => (e.title.clone(), e.info.clone()),
            (None, Some(a)) => (a.title.clone(), a.info.clone()),
            (None, None) => {
                ui.add_space(24.0);
                ui.label(t("App này không còn trong danh mục."));
                return;
            }
        };
        let idle = self.busy.is_none();

        self.detail_scroll_area()
            .content_margin(page_margin())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Phần đầu: biểu tượng, tên, nhà phát triển, mô tả ngắn, nút hành động.
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    app_icon(ui, &detail.app, &title, 128.0);
                    ui.add_space(16.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(
                            egui::RichText::new(&title)
                                .font(bold(30.0))
                                .color(vs::HEADING),
                        );
                        if let Some(s) = &info.summary {
                            ui.label(egui::RichText::new(s).size(16.0).color(vs::MUTED_FG));
                        }
                        if let Some(d) = &info.developer {
                            ui.label(egui::RichText::new(d).font(bold(14.0)).color(vs::ACCENT));
                        }
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            match &installed {
                                Some(app) => {
                                    self.open_button(ui, app, actions);
                                    if let Some(u) = &app.update {
                                        if ui
                                            .add_enabled(
                                                idle && self.view.online,
                                                egui::Button::new(tf(
                                                    "Cập nhật lên {}",
                                                    &[&u.version],
                                                )),
                                            )
                                            .clicked()
                                        {
                                            actions.push(Action::Update(app.app.clone()));
                                        }
                                    }
                                    if let Some(prev) = &app.previous_version {
                                        if icons::button(
                                            ui,
                                            Icon::Undo,
                                            &tf("Quay lại {}", &[&prev]),
                                            false,
                                            idle,
                                        )
                                        .clicked()
                                        {
                                            actions.push(Action::Rollback(app.app.clone()));
                                        }
                                    }
                                    if icons::button(ui, Icon::Trash, t("Gỡ..."), false, idle)
                                        .clicked()
                                    {
                                        actions.push(Action::AskUninstall(Box::new(app.clone())));
                                    }
                                }
                                None => {
                                    if let Some(e) = &entry {
                                        self.acquire_button(
                                            ui,
                                            e,
                                            idle && self.view.online,
                                            actions,
                                        );
                                    }
                                }
                            }
                            if let Some(source) = &info.source {
                                if icons::button(
                                    ui,
                                    Icon::Code,
                                    &format!("{}: {source}", link_label(source)),
                                    false,
                                    true,
                                )
                                .clicked()
                                {
                                    actions.push(Action::OpenLink(source.clone()));
                                }
                            }
                            if let Some(site) = &info.website {
                                if icons::button(
                                    ui,
                                    Icon::Globe,
                                    &format!("{}: {site}", t("Website")),
                                    false,
                                    true,
                                )
                                .clicked()
                                {
                                    actions.push(Action::OpenLink(site.clone()));
                                }
                            }
                        });
                        if let Some(app) = &installed {
                            if let AppStatus::Revoked { reason } = &app.status {
                                ui.colored_label(
                                    danger_color(ui),
                                    tf("Phiên bản đã cài bị thu hồi: {}", &[&reason]),
                                );
                            }
                        }
                    });
                });

                ui.add_space(24.0);
                // Dải thông số (bản "Kiểu App Store"): phiên bản, nhà phát triển, nhóm, nơi chạy, bảo mật.
                let platforms = entry.as_ref().map(platforms_line);
                let version = entry
                    .as_ref()
                    .map(|e| e.version.clone())
                    .or_else(|| installed.as_ref().map(|a| a.version.clone()))
                    .unwrap_or_default();
                let installed_line = match &installed {
                    Some(a) => tf("Đã cài {}", &[&a.version]),
                    None => t("Chưa cài").to_owned(),
                };
                let stats = [
                    (t("Phiên bản"), version, installed_line),
                    (
                        t("Nhà phát triển"),
                        info.developer.clone().unwrap_or_else(|| "–".into()),
                        info.license.clone().unwrap_or_default(),
                    ),
                    (
                        t("Nhóm"),
                        library::category_label(&library::category_of(&info)),
                        if info.web {
                            t("App web").to_owned()
                        } else {
                            String::new()
                        },
                    ),
                    (
                        t("Chạy trên"),
                        platforms.unwrap_or_else(|| "–".into()),
                        String::new(),
                    ),
                    (
                        t("Bảo mật"),
                        t("Ký TUF").to_owned(),
                        t("Kiểm trước khi cài").to_owned(),
                    ),
                ];
                stats_strip(ui, &stats);
                self.gallery(ui, &detail.app, None);

                // Giới thiệu và tính năng.
                if let Some(d) = info
                    .description
                    .as_ref()
                    .filter(|d| Some(*d) != info.summary.as_ref())
                {
                    section_title(ui, t("Giới thiệu"));
                    ui.label(d);
                }
                if !info.features.is_empty() {
                    section_title(ui, t("Tính năng"));
                    for f in &info.features {
                        ui.add_space(8.0);
                        ui.add(egui::Label::new(egui::RichText::new(f).color(vs::HEADING)).wrap());
                        ui.add_space(4.0);
                        section_rule(ui);
                    }
                }
                section_title(ui, t("Quyền trên máy"));
                notice_box(ui, t(ISOLATION_NOTICE));

                // Có gì mới trong bản mới nhất.
                if let Some(notes) = &info.release_notes {
                    let version = entry
                        .as_ref()
                        .map(|e| e.version.clone())
                        .or_else(|| installed.as_ref().map(|a| a.version.clone()))
                        .unwrap_or_default();
                    section_title(ui, &tf("Có gì mới trong bản {}", &[&version]));
                    if let Some(date) = info.released_at.as_deref().and_then(library::release_date)
                    {
                        ui.weak(tf("Phát hành ngày {}", &[&date]));
                    }
                    ui.label(notes);
                }

                // Bảng thông tin.
                section_title(ui, t("Thông tin"));
                card_frame(ui).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::Grid::new(("detail-info", &detail.app))
                        .num_columns(2)
                        .spacing([32.0, 8.0])
                        .show(ui, |ui| {
                            let row = |ui: &mut egui::Ui, k: &str, v: String| {
                                ui.weak(k);
                                ui.label(v);
                                ui.end_row();
                            };
                            if let Some(e) = &entry {
                                row(ui, t("Phiên bản mới nhất"), e.version.clone());
                            }
                            match &installed {
                                Some(a) => row(ui, t("Đã cài"), a.version.clone()),
                                None => row(ui, t("Đã cài"), t("Chưa cài").into()),
                            }
                            if let Some(date) =
                                info.released_at.as_deref().and_then(library::release_date)
                            {
                                row(ui, t("Ngày phát hành"), date);
                            }
                            if let Some(e) = &entry {
                                match e.info.web_url.as_deref().filter(|_| e.is_web()) {
                                    Some(url) => row(ui, t("App web"), url.to_owned()),
                                    None => row(ui, t("Dung lượng tải về"), size_mb(e.length)),
                                }
                                let platforms = if e.platforms.is_empty() {
                                    library::platform_label(&e.platform)
                                } else {
                                    e.platforms
                                        .iter()
                                        .map(|p| library::platform_label(p))
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                };
                                row(ui, t("Chạy trên"), platforms);
                            }
                            if let Some(d) = &info.developer {
                                row(ui, t("Nhà phát triển"), d.clone());
                            }
                            row(
                                ui,
                                t("Nhóm"),
                                library::category_label(&library::category_of(&info)),
                            );
                            if let Some(l) = &info.license {
                                row(ui, t("Giấy phép"), l.clone());
                            }
                            let terminal = if info.terminal {
                                t("Trong cửa sổ terminal")
                            } else {
                                t("Cửa sổ riêng của app")
                            };
                            row(ui, t("Cách chạy"), terminal.into());
                            let sso = entry
                                .as_ref()
                                .map(|e| e.client_id.is_some())
                                .unwrap_or(false);
                            row(
                                ui,
                                t("Tài khoản V-Eco"),
                                if sso {
                                    t("Đăng nhập một lần qua VietLauncher").into()
                                } else {
                                    t("Không dùng").into()
                                },
                            );
                            if let Some(source) = &info.source {
                                ui.weak(t("Mã nguồn"));
                                ui.hyperlink_to(source, source);
                                ui.end_row();
                            }
                            if let Some(site) = &info.website {
                                ui.weak(t("Website"));
                                ui.hyperlink_to(site, site);
                                ui.end_row();
                            }
                        });
                });
                ui.add_space(6.0);
                ui.weak(tf(
                    "{}. Gói được kiểm tra chữ ký của V-Eco trước khi cài.",
                    &[&t(ISOLATION_NOTICE)],
                ));
            });
    }
}

// ---- Tin nhắn (thay đổi chat-and-source-scan: spec launcher "Tin nhắn trong VietLauncher").

/// Giờ địa phương của thời điểm RFC 3339 máy chủ trả: hôm nay thì chỉ giờ, ngày khác kèm ngày.
fn chat_time(at: &str) -> String {
    match at.parse::<Timestamp>() {
        Ok(ts) => {
            let tz = jiff::tz::TimeZone::system();
            let local = ts.to_zoned(tz.clone());
            if local.date() == Timestamp::now().to_zoned(tz).date() {
                local.strftime("%H:%M").to_string()
            } else {
                local.strftime("%H:%M %d/%m/%Y").to_string()
            }
        }
        Err(_) => at.chars().take(16).collect(),
    }
}

fn kind_label(kind: chat::Kind) -> &'static str {
    match kind {
        chat::Kind::Project => t("Dự án"),
        chat::Kind::Direct => t("Trực tiếp"),
    }
}

async fn chat_token(s: &Shared) -> Result<String, ChatError> {
    s.identity.access_token().await.map_err(ChatError::Auth)
}

/// Một tin trong luồng: của mình bên phải (màu nhấn), của bên kia bên trái, của quản trị có viền
/// và nhãn riêng, tin hệ thống ở giữa (chữ nghiêng).
fn chat_bubble(ui: &mut egui::Ui, m: &Message, actions: &mut Vec<Action>) {
    let time = chat_time(&m.at);
    if m.side == chat::Side::System {
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new(&m.body).italics().weak());
            ui.label(egui::RichText::new(time).small().weak());
        });
        ui.add_space(6.0);
        return;
    }
    let max = (ui.available_width() * 0.72).max(160.0);
    let admin = m.side == chat::Side::Admin;
    let warn = warn_color(ui);
    let (fill, color, align) = if m.mine {
        (vs::ACCENT, vs::ON_ACCENT, egui::Align::Max)
    } else if admin {
        (
            warn.gamma_multiply(0.18),
            ui.visuals().text_color(),
            egui::Align::Min,
        )
    } else {
        (
            ui.visuals().widgets.inactive.weak_bg_fill,
            ui.visuals().text_color(),
            egui::Align::Min,
        )
    };
    let stroke = if admin {
        egui::Stroke::new(1.0, warn)
    } else {
        egui::Stroke::NONE
    };
    ui.with_layout(egui::Layout::top_down(align), |ui| {
        egui::Frame::new()
            .fill(fill)
            .stroke(stroke)
            .corner_radius(10.0)
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_max_width(max);
                if admin {
                    ui.label(
                        egui::RichText::new(t("Quản trị V-Eco"))
                            .small()
                            .strong()
                            .color(warn),
                    );
                }
                ui.add(egui::Label::new(egui::RichText::new(&m.body).color(color)).wrap());
                if let Some(a) = &m.attachment {
                    chat_attachment(ui, a, color, actions);
                }
                ui.label(
                    egui::RichText::new(time)
                        .small()
                        .color(color.gamma_multiply(0.75)),
                );
            });
    });
    ui.add_space(6.0);
}

/// Tệp đính kèm: tên, dung lượng, trạng thái quét; chỉ tệp sạch mới mở được (bằng trình duyệt).
fn chat_attachment(
    ui: &mut egui::Ui,
    a: &chat::Attachment,
    color: egui::Color32,
    actions: &mut Vec<Action>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(format!("{} · {}", a.name, chat::file_size(a.size)))
                .strong()
                .color(color),
        );
        ui.label(
            egui::RichText::new(chat::scan_label(a.status))
                .small()
                .color(color),
        );
        if let Some(url) = a.open_url() {
            if ui
                .button(t("Mở tệp"))
                .on_hover_text(t("Mở bằng trình duyệt"))
                .clicked()
            {
                actions.push(Action::OpenLink(url.to_owned()));
            }
        }
    });
}

impl LauncherApp {
    /// Chuyển trang; vào trang Tin nhắn thì tải lại danh sách hội thoại và số chưa đọc.
    fn go(&mut self, page: Page) {
        if page == Page::Messages && self.page != Page::Messages {
            self.chat_load_list();
            self.chat.schedule.refresh_unread_now(Instant::now());
        }
        self.page = page;
        self.detail = None;
        self.lightbox = None;
        self.store_filter.text.clear();
    }

    /// Ô tìm ở thanh bên đang có chữ.
    fn searching(&self) -> bool {
        !self.store_filter.text.trim().is_empty()
    }

    /// Chạy một lời gọi chat trên runtime nền; kết quả về qua `chat_rx`.
    fn chat_task<Fut>(&self, fut: Fut)
    where
        Fut: Future<Output = ChatDone> + Send + 'static,
    {
        let tx = self.chat_tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let _ = tx.send(fut.await);
            ctx.request_repaint();
        });
    }

    fn chat_load_list(&mut self) {
        if self.chat.listing || !self.signed_in() {
            return;
        }
        self.chat.listing = true;
        let s = self.shared.clone();
        self.chat_task(async move {
            let result = async {
                let token = chat_token(&s).await?;
                s.identity.auth.chat_conversations(&token).await
            }
            .await;
            ChatDone::Conversations(result)
        });
    }

    /// Lịch hỏi máy chủ (design C3): số chưa đọc mỗi 60 giây khi đã đăng nhập, tin mới mỗi 5 giây
    /// khi đang mở hội thoại. Trả thời gian tới lần hỏi kế tiếp.
    fn chat_tick(&mut self) -> Option<Duration> {
        self.chat_drain();
        let now = Instant::now();
        let signed_in = self.signed_in();
        if !signed_in && self.chat.has_data() {
            // Đăng xuất: bỏ tin của tài khoản cũ.
            self.chat = ChatState::default();
        }
        let open = if self.page == Page::Messages {
            self.chat.selected.clone()
        } else {
            None
        };
        self.chat.schedule.set_open(open.as_deref(), now);
        for due in self.chat.schedule.due(now, signed_in) {
            match due {
                Due::Unread => {
                    let s = self.shared.clone();
                    self.chat_task(async move {
                        let result = async {
                            let token = chat_token(&s).await?;
                            s.identity.auth.chat_unread(&token).await
                        }
                        .await;
                        ChatDone::Unread(result)
                    });
                    if self.page == Page::Messages {
                        self.chat_load_list();
                    }
                }
                Due::Poll(id) => {
                    let after = self
                        .chat
                        .thread
                        .as_ref()
                        .filter(|t| t.conversation == id)
                        .map_or(0, Thread::poll_after);
                    let s = self.shared.clone();
                    self.chat_task(async move {
                        let result = async {
                            let token = chat_token(&s).await?;
                            s.identity
                                .auth
                                .chat_messages_after(&token, &id, after)
                                .await
                        }
                        .await;
                        ChatDone::Messages {
                            conversation: id,
                            result,
                        }
                    });
                }
            }
        }
        self.chat.schedule.wake_in(now, signed_in)
    }

    fn chat_drain(&mut self) {
        while let Ok(done) = self.chat_rx.try_recv() {
            let now = Instant::now();
            match done {
                ChatDone::Unread(result) => {
                    self.chat.schedule.unread_done(now);
                    match result {
                        Ok(n) => self.chat.unread = n,
                        Err(e) => eprintln!("không lấy được số tin chưa đọc: {e}"),
                    }
                }
                ChatDone::Conversations(result) => {
                    self.chat.listing = false;
                    match result {
                        Ok(list) => {
                            self.chat.conversations = list;
                            self.chat.listed = true;
                            if let Some(id) = self.chat.selected.clone() {
                                self.chat.touch(&id);
                            }
                        }
                        Err(e) => self.chat.error = Some(e.message()),
                    }
                }
                ChatDone::Messages {
                    conversation,
                    result,
                } => {
                    self.chat.schedule.poll_done(&conversation, now);
                    let Some(thread) = self
                        .chat
                        .thread
                        .as_mut()
                        .filter(|t| t.conversation == conversation)
                    else {
                        continue;
                    };
                    match result {
                        Ok(page) => {
                            thread.apply(page);
                            let due = thread.read_due();
                            self.chat.touch(&conversation);
                            if let Some(up_to) = due {
                                self.chat_mark_read(conversation, up_to);
                            }
                        }
                        Err(e) => self.chat.error = Some(e.message()),
                    }
                }
                ChatDone::Sent {
                    conversation,
                    body,
                    result,
                } => {
                    self.chat.sending = false;
                    match result {
                        Ok(message) => {
                            if let Some(thread) = self
                                .chat
                                .thread
                                .as_mut()
                                .filter(|t| t.conversation == conversation)
                            {
                                thread.push_sent(message);
                            }
                            self.chat.error = None;
                            self.chat.touch(&conversation);
                            // Hội thoại vừa có tin lên đầu danh sách (mới nhất trước).
                            if let Some(i) = self
                                .chat
                                .conversations
                                .iter()
                                .position(|c| c.id == conversation)
                            {
                                let c = self.chat.conversations.remove(i);
                                self.chat.conversations.insert(0, c);
                            }
                        }
                        Err(e) => {
                            if matches!(&e, ChatError::Api { code, .. } if code == "chat_blocked") {
                                if let Some(c) = self
                                    .chat
                                    .conversations
                                    .iter_mut()
                                    .find(|c| c.id == conversation)
                                {
                                    c.blocked = true;
                                }
                            }
                            // Gửi không được: trả lại nội dung vào ô soạn tin.
                            if self.chat.selected.as_deref() == Some(conversation.as_str())
                                && self.chat.draft.is_empty()
                            {
                                self.chat.draft = body;
                            }
                            self.chat.error = Some(e.message());
                        }
                    }
                }
                ChatDone::Read {
                    conversation,
                    result,
                } => match result {
                    Ok(()) => {
                        if let Some(c) = self
                            .chat
                            .conversations
                            .iter_mut()
                            .find(|c| c.id == conversation)
                        {
                            c.unread = 0;
                        }
                        self.chat.schedule.refresh_unread_now(now);
                    }
                    Err(e) => eprintln!("không đánh dấu đã đọc được: {e}"),
                },
            }
        }
    }

    fn chat_mark_read(&mut self, conversation: String, up_to: i64) {
        if let Some(thread) = self.chat.thread.as_mut() {
            thread.read_up_to = thread.read_up_to.max(up_to);
        }
        let s = self.shared.clone();
        self.chat_task(async move {
            let result = async {
                let token = chat_token(&s).await?;
                s.identity
                    .auth
                    .chat_read(&token, &conversation, up_to)
                    .await
            }
            .await;
            ChatDone::Read {
                conversation,
                result,
            }
        });
    }

    fn chat_select(&mut self, id: &str) {
        if self.chat.selected.as_deref() == Some(id) {
            return;
        }
        self.chat.selected = Some(id.to_owned());
        self.chat.thread = Some(Thread::new(id));
        self.chat.draft.clear();
        self.chat.error = None;
        self.chat.sending = false;
    }

    fn chat_send(&mut self) {
        let Some(id) = self.chat.selected.clone() else {
            return;
        };
        if self.chat.sending {
            return;
        }
        let body = match chat::validate_body(&self.chat.draft) {
            Ok(body) => body,
            Err(code) => {
                self.chat.error = Some(chat::error_message(code).to_owned());
                return;
            }
        };
        self.chat.draft.clear();
        self.chat.sending = true;
        self.chat.error = None;
        let s = self.shared.clone();
        self.chat_task(async move {
            let result = async {
                let token = chat_token(&s).await?;
                s.identity.auth.chat_send(&token, &id, &body).await
            }
            .await;
            ChatDone::Sent {
                conversation: id,
                body,
                result,
            }
        });
    }

    /// Trang Tin nhắn: danh sách hội thoại bên trái, luồng tin của hội thoại đang chọn bên phải.
    fn messages_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if !self.signed_in() {
            ui.heading(t("Tin nhắn"));
            ui.add_space(6.0);
            ui.label(t(
                "Đăng nhập để nhắn tin với nhà phát triển và bên nhận dự án của bạn.",
            ));
            ui.add_space(8.0);
            if primary_button(ui, self.busy.is_none(), Icon::SignIn, t("Đăng nhập")) {
                actions.push(Action::Login);
            }
            return;
        }
        if !self.chat.listed && !self.chat.listing && self.chat.error.is_none() {
            self.chat_load_list();
        }
        egui::Panel::left("chat_list")
            .resizable(true)
            .default_size(280.0)
            .size_range(200.0..=440.0)
            .show(ui, |ui| self.conversation_list(ui));
        self.thread_view(ui, actions);
    }

    fn conversation_list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(t("Tin nhắn"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icons::button(ui, Icon::Sync, t("Tải lại"), false, !self.chat.listing).clicked()
                {
                    self.chat.error = None;
                    self.chat_load_list();
                    self.chat.schedule.refresh_unread_now(Instant::now());
                }
            });
        });
        ui.add_space(4.0);
        if self.chat.conversations.is_empty() {
            if self.chat.listing {
                ui.spinner();
            } else {
                ui.weak(t("Chưa có hội thoại nào. Bấm \"Nhắn nhà phát triển\" ở trang app trên web để bắt đầu."));
            }
            return;
        }
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for c in &self.chat.conversations {
                    if self.conversation_row(ui, c) {
                        clicked = Some(c.id.clone());
                    }
                }
            });
        if let Some(id) = clicked {
            self.chat_select(&id);
        }
    }

    /// Một dòng của danh sách: tiêu đề, loại và tên bên kia, dòng cuối, số chưa đọc, thời gian.
    fn conversation_row(&self, ui: &mut egui::Ui, c: &Conversation) -> bool {
        let selected = self.chat.selected.as_deref() == Some(c.id.as_str());
        let fill = if selected {
            ui.visuals().selection.bg_fill.gamma_multiply(0.35)
        } else {
            ui.visuals().faint_bg_color
        };
        let inner = egui::Frame::new()
            .fill(fill)
            .corner_radius(6.0)
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if c.unread > 0 {
                            ui.label(
                                egui::RichText::new(format!(" {} ", c.unread))
                                    .small()
                                    .strong()
                                    .color(vs::ON_ACCENT)
                                    .background_color(vs::ACCENT),
                            );
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let title = egui::RichText::new(&c.title);
                            let title = if c.unread > 0 { title.strong() } else { title };
                            ui.add(egui::Label::new(title).truncate());
                        });
                    });
                });
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!(
                                "{} · {}",
                                kind_label(c.kind),
                                c.peer_name
                            ))
                            .small()
                            .weak(),
                        )
                        .truncate(),
                    );
                });
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(chat_time(&c.last_message_at))
                                .small()
                                .weak(),
                        );
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let last = c.last_message.clone().unwrap_or_default();
                            ui.add(egui::Label::new(egui::RichText::new(last).weak()).truncate());
                        });
                    });
                });
            });
        let response = ui
            .interact(
                inner.response.rect,
                ui.scope_id().with(("chat", &c.id)),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        ui.add_space(4.0);
        response.clicked()
    }

    fn thread_view(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let Some(conv) = self.chat.selected_conversation().cloned() else {
            if let Some(e) = &self.chat.error {
                ui.colored_label(danger_color(ui), e.as_str());
            }
            ui.centered_and_justified(|ui| {
                ui.weak(t("Chọn một hội thoại để xem tin nhắn."));
            });
            return;
        };
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.strong(&conv.title);
                ui.weak(format!("{} · {}", kind_label(conv.kind), conv.peer_name));
            });
            if let Some(url) = &conv.web_url {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(t("Mở trên web"))
                        .on_hover_text(t("Mở hội thoại trên web, nơi gửi được tệp đính kèm"))
                        .clicked()
                    {
                        actions.push(Action::OpenLink(url.clone()));
                    }
                });
            }
        });
        ui.separator();
        egui::Panel::bottom("chat_composer")
            .resizable(false)
            .show(ui, |ui| self.composer(ui, &conv, actions));
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| match &self.chat.thread {
                Some(thread) if thread.loaded => {
                    if thread.messages.is_empty() {
                        ui.weak(t("Chưa có tin nhắn nào. Hãy gửi lời chào."));
                    }
                    for m in &thread.messages {
                        chat_bubble(ui, m, actions);
                    }
                }
                _ => {
                    ui.spinner();
                }
            });
    }

    /// Ô soạn tin nhiều dòng và nút Gửi (Ctrl+Enter cũng gửi). Tệp đính kèm chỉ gửi trên web.
    fn composer(&mut self, ui: &mut egui::Ui, conv: &Conversation, actions: &mut Vec<Action>) {
        ui.add_space(4.0);
        if let Some(e) = &self.chat.error {
            ui.colored_label(danger_color(ui), e.as_str());
        }
        if conv.send_blocked() {
            ui.colored_label(warn_color(ui), chat::error_message("chat_blocked"));
            ui.add_space(4.0);
            return;
        }
        let id = ui.make_persistent_id("chat_draft");
        let shortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Enter);
        let mut send =
            ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_shortcut(&shortcut));
        ui.add(
            egui::TextEdit::multiline(&mut self.chat.draft)
                .id(id)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .hint_text(t("Nhập tin nhắn... (Ctrl+Enter để gửi)")),
        );
        ui.horizontal(|ui| {
            let ready = !self.chat.sending && !self.chat.draft.trim().is_empty();
            if primary_button(ui, ready, Icon::Send, t("Gửi")) {
                send = true;
            }
            if self.chat.sending {
                ui.spinner();
            }
            if let Some(url) = &conv.web_url {
                if ui
                    .link(t("Gửi tệp đính kèm trên web"))
                    .on_hover_text(t("Tệp đính kèm chỉ gửi được trên web"))
                    .clicked()
                {
                    actions.push(Action::OpenLink(url.clone()));
                }
            }
        });
        ui.add_space(4.0);
        if send {
            self.chat_send();
        }
    }
}

fn summarize(results: &[(String, Result<(), LauncherError>)]) -> Result<String, String> {
    if results.is_empty() {
        return Ok(t("Mọi app đã ở bản mới nhất").into());
    }
    let failed: Vec<String> = results
        .iter()
        .filter_map(|(app, r)| r.as_ref().err().map(|e| format!("{app}: {e}")))
        .collect();
    if failed.is_empty() {
        Ok(tf("Đã cập nhật {} app", &[&results.len()]))
    } else {
        Err(tf(
            "Cập nhật lỗi (bản cũ vẫn dùng được): {}",
            &[&failed.join("; ")],
        ))
    }
}

async fn startup(s: Arc<Shared>) -> Result<String, String> {
    let mut notice = String::new();
    match s.identity.auth.restore().await {
        Ok(Some(session)) => {
            let name = session.name.clone();
            if let Some(mode) = &session.ai_mode {
                s.local_ai.set_enabled(mode == "local");
            }
            *s.identity.session.lock().await = Some(session);
            s.identity.set(SignIn::SignedIn);
            if name.is_some() {
                let _ = s.launcher.lock().await.set_user_name(name);
            }
        }
        Ok(None) => s.identity.set(SignIn::SignedOut),
        Err(AuthError::Offline(_)) => s.identity.set(SignIn::Offline),
        Err(e) => {
            s.identity.set(SignIn::SignedOut);
            notice = e.to_string();
        }
    }
    let synced = sync(s).await;
    if notice.is_empty() {
        synced
    } else {
        Err(notice)
    }
}

async fn sync(s: Arc<Shared>) -> Result<String, String> {
    let now = Timestamp::now();
    let mut l = s.launcher.lock().await;
    match l.sync(now).await {
        Ok(()) => {}
        // Ngoại tuyến: thanh trên cùng đã báo, không cần thông báo lỗi.
        Err(LauncherError::Offline(_)) => return Ok(String::new()),
        // Metadata bị từ chối: trang Cửa hàng đã hiện thông báo dễ hiểu (không lặp lại mỗi lần
        // đồng bộ); chi tiết nằm trong nhật ký sự kiện.
        Err(e @ (LauncherError::ExpiredMetadata(_) | LauncherError::InvalidMetadata(_))) => {
            eprintln!("đồng bộ danh mục bị từ chối: {}", e.detail());
            return Ok(String::new());
        }
        Err(e) => return Err(e.to_string()),
    }
    // Giá V-Coin công khai (hiện giá cả khi chưa đăng nhập); lỗi thì giữ lần trước.
    match s.identity.auth.catalog_prices().await {
        Ok(p) => {
            *s.prices.lock().expect("khóa") = p.coin;
            *s.prices_vnd.lock().expect("khóa") = p.vnd;
            s.fcoin.store(p.fcoin, std::sync::atomic::Ordering::Relaxed);
            s.local_ai_shown
                .store(p.local_ai, std::sync::atomic::Ordering::Relaxed);
            if let Err(e) = l.set_hidden_apps(p.hidden_apps) {
                eprintln!("không lưu được danh sách app bị ẩn: {e}");
            }
        }
        Err(e) => eprintln!("không lấy được giá app: {e}"),
    }
    // Phần mềm sắp ra mắt như trên web (launcher-store-sync); lỗi thì giữ lần trước.
    match s.identity.auth.upcoming().await {
        Ok(apps) => {
            let _ = l.set_upcoming(apps);
        }
        Err(e) => eprintln!("không lấy được phần mềm sắp ra mắt: {e}"),
    }
    // App riêng tư (bản build của đơn xây app): chỉ hiện những app máy chủ liệt kê cho người
    // dùng đang đăng nhập; chưa đăng nhập thì ẩn hết. Không hỏi được thì giữ danh sách cũ.
    match s.identity.access_token().await {
        Ok(token) => {
            match s.identity.auth.private_apps(&token).await {
                Ok(apps) => {
                    let _ = l.set_private_apps(apps.into_iter().collect());
                }
                Err(e) => eprintln!("không lấy được app riêng tư: {e}"),
            }
            match s.identity.auth.notifications(&token).await {
                Ok(n) => *s.notifications.lock().expect("khóa") = n,
                Err(e) => eprintln!("không lấy được thông báo: {e}"),
            }
            // Ví V-Coin: số dư, app đã mua, giá; không hỏi được thì giữ lần trước.
            match s.identity.auth.wallet(&token).await {
                Ok(w) => *s.wallet.lock().expect("khóa") = Some(w),
                Err(e) => eprintln!("không lấy được ví V-Coin: {e}"),
            }
            // Vai trò nền tảng; không hỏi được thì giữ lần trước.
            match s.identity.auth.account_role(&token).await {
                Ok(role) => {
                    let _ = l.set_account_role(Some(role));
                }
                Err(e) => eprintln!("không lấy được vai trò: {e}"),
            }
            // Giấy phép cài theo máy: bỏ giấy phép của máy đã bị gỡ trên web; kích hoạt các bản
            // cài có từ trước khi có giấy phép (lần đầu đăng nhập trên trạng thái cũ của máy này).
            if let Some(device) = &s.device {
                match s.identity.auth.licensed_apps(&token, device).await {
                    Ok((apps, _)) => {
                        let _ = l.keep_licenses(&apps);
                    }
                    Err(e) => eprintln!("không lấy được giấy phép cài: {e}"),
                }
                adopt_machine(&s, &mut l, &token, device).await;
            }
        }
        Err(AuthError::Offline(_)) => {}
        Err(_) => {
            let _ = l.set_private_apps(Default::default());
            s.notifications.lock().expect("khóa").clear();
            *s.wallet.lock().expect("khóa") = None;
        }
    }
    // Hỏi máy chủ thiết bị này nhận bản nào của từng app đã cài, và bản đang cài có bị quản trị
    // rút không (`rollback`, thay đổi repo-linked-submission).
    if let Ok(device) = l.device_id() {
        for (app, installed) in l.installed() {
            match s
                .identity
                .auth
                .rollout_version(&app, &s.config.platform, &device, Some(&installed))
                .await
            {
                Ok(rollout) => {
                    let _ = l.set_rollout(&app, rollout.as_ref().map(|r| r.version.clone()));
                    let _ = l.set_rollback(&app, rollout.filter(|r| r.rollback).map(|r| r.version));
                }
                // Không hỏi được thì giữ câu trả lời lần trước.
                Err(e) => eprintln!("không hỏi được bản phát hành của {app}: {e}"),
            }
        }
    }
    // Bản VietLauncher mới trong kho phân phối: tải và kiểm tra nền, cài khi khởi động lại
    // (launcher-self-update, design S4). Lỗi chỉ ghi nhật ký.
    if let Some(entry) = l.self_update(env!("CARGO_PKG_VERSION")).cloned() {
        if l.pending_self_update().as_deref() != Some(entry.version.as_str()) {
            if let Err(e) = l.stage_self_update(&entry).await {
                let (version, detail) = (&entry.version, e.detail());
                eprintln!("không tải được VietLauncher {version}: {detail}");
            }
        }
    }
    // Quay về bản quản trị chỉ định: kể cả khi tự động cập nhật đang tắt.
    drop(l);
    let notices = apply_downgrades(&s).await;
    let mut l = s.launcher.lock().await;
    if l.state().auto_update && l.due_for_update_check(now) {
        let skipped = skip_unlicensed(&s, &l);
        let results = l.update_all(now, &skipped).await;
        let installed = l.installed();
        drop(l);
        report_updates(&s, &results, &installed).await;
        if !results.is_empty() {
            return summarize(&results);
        }
    }
    Ok(notices.join("\n"))
}

/// Chuyển các app có bản đang cài bị quản trị rút về bản đích (trừ app đang chạy), báo Store
/// phiên bản mới, trả thông báo cho người dùng (mỗi lần hạ phiên bản chỉ báo một lần).
async fn apply_downgrades(s: &Shared) -> Vec<String> {
    let running: std::collections::BTreeSet<String> = s
        .running
        .lock()
        .expect("khóa")
        .iter()
        .filter(|(_, n)| **n > 0)
        .map(|(app, _)| app.clone())
        .collect();
    let results = s
        .launcher
        .lock()
        .await
        .downgrade_all(Timestamp::now(), &running)
        .await;
    let mut notices = Vec::new();
    for (app, result) in results {
        match result {
            Ok(d) => {
                report_install(s, &d.app, &d.version).await;
                if d.notify {
                    notices.push(tf(
                        "{} đã được đưa về {} theo V-Eco",
                        &[&d.title, &d.version],
                    ));
                }
            }
            // Bản đang cài vẫn mở được; lần kiểm tra sau thử lại.
            Err(e) => eprintln!("không chuyển được {app} về bản quản trị chỉ định: {e}"),
        }
    }
    notices
}

/// Báo máy chủ phiên bản mới của các app vừa cập nhật thành công (thay đổi app-update-notices U3).
async fn report_updates(
    s: &Shared,
    results: &[(String, Result<(), LauncherError>)],
    installed: &[(String, String)],
) {
    for (app, result) in results {
        if result.is_err() {
            continue;
        }
        if let Some((_, version)) = installed.iter().find(|(a, _)| a == app) {
            report_install(s, app, version).await;
        }
    }
}

/// Báo Store đã gỡ app (rời "Ứng dụng của tôi", không nhận thông báo cập nhật nữa). Không chặn
/// việc gỡ nếu thất bại.
async fn report_uninstall(s: &Shared, app: &str) {
    if let Ok(token) = s.identity.access_token().await {
        if let Err(e) = s.identity.auth.remove_install(&token, app).await {
            eprintln!("không báo được lượt gỡ {app}: {e}");
        }
    }
}

/// Báo Store phiên bản đang cài sau khi cài, cập nhật hay quay lại bản trước (để được đánh giá
/// app, và để "Ứng dụng của tôi" trên web và di động biết đã có bản mới). Không chặn việc cài nếu
/// thất bại.
async fn report_install(s: &Shared, app: &str, version: &str) {
    if let Ok(token) = s.identity.access_token().await {
        if let Err(e) = s.identity.auth.record_install(&token, app, version).await {
            eprintln!("không báo được lượt cài {app}: {e}");
        }
    }
}

/// Xin giấy phép cài `entry` cho máy này trước khi tải (cài app cần đăng nhập). App web không cần.
async fn obtain_license(s: &Shared, entry: &CatalogEntry) -> Result<(), String> {
    let token = s
        .identity
        .access_token()
        .await
        .map_err(|_| t("Hãy đăng nhập để cài app.").to_owned())?;
    if entry.info.web {
        return Ok(());
    }
    let device = s
        .device
        .as_deref()
        .ok_or(t("Không đọc được mã máy này nên không cài được app."))?;
    let (license, key) = s
        .identity
        .auth
        .issue_license(
            &token,
            &entry.app,
            device,
            &feco_launcher::license::machine_name(),
        )
        .await
        .map_err(|e| match e {
            LicenseError::PurchaseRequired => {
                t("App này có giá. Hãy mua trong V-Store trước khi cài.").to_owned()
            }
            other => other.to_string(),
        })?;
    let mut l = s.launcher.lock().await;
    if !license.valid_for(&key, &entry.app, device) {
        return Err(t("Giấy phép cài máy chủ trả về không hợp lệ.").to_owned());
    }
    l.set_license(&entry.app, license, &key)
        .map_err(|e| e.to_string())?;
    adopt_machine(s, &mut l, &token, device).await;
    Ok(())
}

/// Lần đầu có giấy phép trên trạng thái của bản launcher cũ (chưa ghi mã máy): xin giấy phép cho
/// các bản cài sẵn có rồi ghi mã máy. Trạng thái đã ghi mã máy khác (chép từ máy khác) thì không.
async fn adopt_machine(s: &Shared, l: &mut Launcher, token: &str, device: &str) {
    if l.machine().is_some() {
        return;
    }
    for app in l.unlicensed(device) {
        match s
            .identity
            .auth
            .issue_license(token, &app, device, &feco_launcher::license::machine_name())
            .await
        {
            Ok((license, key)) if license.valid_for(&key, &app, device) => {
                let _ = l.set_license(&app, license, &key);
            }
            Ok(_) => eprintln!("giấy phép cài {app} không hợp lệ"),
            Err(e) => eprintln!("không kích hoạt được giấy phép cài {app}: {e}"),
        }
    }
    let _ = l.set_machine(device);
}

/// App desktop đã cài chỉ cập nhật và mở được khi có giấy phép hợp lệ cho máy này.
fn check_license(s: &Shared, l: &Launcher, app: &str) -> Result<(), String> {
    let device = s
        .device
        .as_deref()
        .ok_or(t("Không đọc được mã máy này nên không mở được app."))?;
    if l.unlicensed(device).iter().all(|a| a != app) {
        return Ok(());
    }
    Err(if l.machine().is_none() {
        t("Hãy đăng nhập để kích hoạt bản cài trên máy này.").to_owned()
    } else {
        t("Bản cài này không thuộc máy này. Hãy cài lại app trên máy này.").to_owned()
    })
}

/// Phiên bản bỏ qua khi cập nhật tất cả: các bản người dùng đã bỏ qua, cộng bản cập nhật của
/// app không có giấy phép hợp lệ cho máy này.
fn skip_unlicensed(s: &Shared, l: &Launcher) -> std::collections::BTreeMap<String, String> {
    let mut skipped = s.skipped.lock().expect("khóa").clone();
    let unlicensed = match &s.device {
        Some(d) => l.unlicensed(d),
        None => l.installed().into_iter().map(|(a, _)| a).collect(),
    };
    for app in unlicensed {
        if let Some(e) = l.update_for(&app) {
            skipped.insert(app, e.version.clone());
        }
    }
    skipped
}

/// Chọn mô hình Local AI: "Tự động" hoặc một mô hình đã cài; mô hình máy không chạy được thì
/// không chọn được (thay đổi local-ai-model-choice, scenario "Chọn mô hình đã cài").
fn local_ai_model_picker(
    ui: &mut egui::Ui,
    chosen: &mut String,
    models: &[feco_launcher::local_ai::ModelChoice],
) {
    let label = |m: &feco_launcher::local_ai::ModelChoice| {
        if m.min_vram_gb > 0 {
            tf(
                "{} ({}, cần GPU {} GB)",
                &[&m.name, &m.license, &m.min_vram_gb],
            )
        } else {
            tf(
                "{} ({}, cần RAM {} GB)",
                &[&m.name, &m.license, &m.min_ram_gb],
            )
        }
    };
    let current = models
        .iter()
        .find(|m| &m.id == chosen)
        .map_or_else(|| t("Tự động theo phần cứng").to_owned(), label);
    ui.horizontal(|ui| {
        ui.label(t("Mô hình"));
        egui::ComboBox::from_id_salt("local-ai-model")
            .selected_text(current)
            .show_ui(ui, |ui| {
                ui.selectable_value(chosen, String::new(), t("Tự động theo phần cứng"));
                for m in models {
                    let r =
                        ui.add_enabled(m.fits, egui::Button::selectable(chosen == &m.id, label(m)));
                    let r = if m.fits {
                        r
                    } else {
                        r.on_disabled_hover_text(t("Máy này không đủ RAM hoặc GPU cho mô hình này"))
                    };
                    if r.clicked() {
                        *chosen = m.id.clone();
                    }
                }
            });
    });
    ui.weak(t("Thêm mô hình trong Cửa hàng (gói \"Mô hình cho Local AI\"); đổi mô hình có hiệu lực từ câu hỏi tiếp theo."));
}

async fn open_app(s: &Arc<Shared>, app: &str) -> Result<String, String> {
    let plan = s
        .launcher
        .lock()
        .await
        .prepare_launch(app)
        .map_err(|e| e.to_string())?;
    if let Some(url) = &plan.web_url {
        // App web: mở bằng trình duyệt, app tự đăng nhập V-Eco bằng OIDC (không cấp mã khởi chạy).
        open::that(url).map_err(|e| tf("Không mở được trình duyệt: {}", &[&e]))?;
        if let Err(e) = s.launcher.lock().await.mark_opened(app, Timestamp::now()) {
            eprintln!("không ghi được lần mở {app}: {e}");
        }
        return Ok(tf("Đã mở {} trong trình duyệt", &[&plan.title]));
    }
    if feco_launcher::local_ai::is_package(app) {
        // Gói Local AI và gói mô hình không phải app mở được: runtime chạy khi app con cần AI.
        return Ok(t(
            "AI tại chỗ chạy tự động khi app cần; chọn mô hình và xem trạng thái trong Cài đặt.",
        )
        .into());
    }
    // Giấy phép cài theo máy: bản cài chép từ máy khác không mở được.
    check_license(s, &*s.launcher.lock().await, app)?;
    let mut note = String::new();
    let code = match &plan.client_id {
        Some(client_id) => match s.identity.access_token().await {
            Ok(token) => match s
                .identity
                .auth
                .launch_code(&token, client_id, s.device.as_deref())
                .await
            {
                Ok(code) => Some(code.code),
                Err(e) => {
                    note = tf(" (không lấy được mã đăng nhập: {})", &[&e]);
                    None
                }
            },
            Err(_) => {
                note = t(" (chưa đăng nhập: app sẽ tự yêu cầu đăng nhập)").into();
                None
            }
        },
        None => None,
    };
    let secret = plan.client_id.as_deref().map(|c| s.broker.register(c));
    let env = LaunchEnv {
        launch_code: code,
        server_url: s.config.server.to_string(),
        issuer_url: s.config.hydra.to_string(),
        broker_url: secret.as_ref().map(|_| s.broker_url.clone()),
        broker_secret: secret.clone(),
        ai_url: None,
        ai_key: None,
        ai_mode: None,
    };
    // Nơi chạy AI theo tài khoản (thay đổi ai-cloud-or-local). Chọn "trên máy này" thì app nhận AI
    // tại chỗ khi máy dùng được (spec local-ai, design D4, D5); không thì app báo bận, không gửi
    // câu hỏi lên máy chủ.
    // Local AI bị ẩn (hide-local-ai-and-binhai): app dùng AI đám mây, lựa chọn đã lưu giữ nguyên.
    let local =
        s.local_ai.is_enabled() && s.local_ai_shown.load(std::sync::atomic::Ordering::Relaxed);
    let ai_key = if local {
        s.local_ai_url
            .as_ref()
            .and_then(|_| s.local_ai.register(&plan.app))
    } else {
        None
    };
    let env = LaunchEnv {
        ai_url: ai_key.as_ref().and(s.local_ai_url.clone()),
        ai_key: ai_key.clone(),
        ai_mode: Some(if local { "local" } else { "cloud" }.into()),
        ..env
    };
    let spawned = command(&plan, &env).spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => {
            if let Some(secret) = &secret {
                s.broker.unregister(secret);
            }
            if let Some(key) = &ai_key {
                s.local_ai.unregister(key);
            }
            return Err(tf("không mở được {}: {}", &[&plan.title, &e]));
        }
    };
    // Hủy bí mật của lần chạy khi app thoát. App terminal được mở qua `cmd /C start` hay
    // `open -a Terminal` (thoát ngay sau khi mở cửa sổ), nên giữ bí mật tới khi launcher đóng.
    // Ghi app đang chạy để không đổi phiên bản dưới chân nó (thay đổi repo-linked-submission).
    if !plan.terminal {
        *s.running
            .lock()
            .expect("khóa")
            .entry(app.to_owned())
            .or_default() += 1;
        let broker = s.broker.clone();
        let local_ai = s.local_ai.clone();
        let shared = s.clone();
        let app = app.to_owned();
        std::thread::spawn(move || {
            let _ = child.wait();
            if let Some(secret) = &secret {
                broker.unregister(secret);
            }
            if let Some(key) = &ai_key {
                local_ai.unregister(key);
            }
            if let Some(n) = shared.running.lock().expect("khóa").get_mut(&app) {
                *n = n.saturating_sub(1);
            }
            shared
                .app_exited
                .store(true, std::sync::atomic::Ordering::SeqCst);
        });
    }
    if let Err(e) = s.launcher.lock().await.mark_opened(app, Timestamp::now()) {
        eprintln!("không ghi được lần mở {app}: {e}");
    }
    Ok(tf("Đã mở {} {}{}", &[&plan.title, &plan.version, &note]))
}

#[cfg(test)]
mod tests {

    /// Chip nhóm ở trang Ứng dụng: đủ chỗ thì hiện hết; thiếu chỗ thì chừa chip "Thêm", và nhóm
    /// đang chọn trong phần bị ẩn được đưa lên hàng.
    #[test]
    fn chips_fit_one_row_with_more_menu() {
        let more = |_: usize| 60.0;
        assert_eq!(
            visible_chips(&[100.0; 3], 100.0, more, 500.0, None),
            [0, 1, 2]
        );
        // 6 nhóm × 100 không vừa 500: lấy 3 nhóm, chừa 60 cho "Thêm".
        assert_eq!(
            visible_chips(&[100.0; 6], 100.0, more, 500.0, None),
            [0, 1, 2]
        );
        // Nhóm 5 đang chọn: thay nhóm cuối trên hàng.
        assert_eq!(
            visible_chips(&[100.0; 6], 100.0, more, 500.0, Some(5)),
            [0, 1, 5]
        );
        // Nhóm đang chọn đã hiện: giữ nguyên.
        assert_eq!(
            visible_chips(&[100.0; 6], 100.0, more, 500.0, Some(1)),
            [0, 1, 2]
        );
        assert!(visible_chips(&[], 100.0, more, 500.0, None).is_empty());
    }

    /// Trình chiếu: chuyển slide vòng quanh, tiến độ ease-out tăng dần từ 0 tới 1 trong
    /// HERO_TRANSITION giây, chuyển tới chính slide đang hiện thì không làm gì.
    #[test]
    fn hero_slides_move_with_ease_out() {
        let mut h = Hero::default();
        h.go(0, 3, 1.0, 1.0);
        assert!(h.from.is_none());
        h.go(4, 3, 1.0, 10.0);
        assert_eq!((h.index, h.from), (1, Some(0)));
        assert_eq!(h.progress(10.0), 0.0);
        let mid = h.progress(10.0 + HERO_TRANSITION / 2.0);
        assert!(
            mid > 0.5 && mid < 1.0,
            "ease-out: nửa thời gian đã đi hơn nửa đường"
        );
        assert_eq!(h.progress(10.0 + HERO_TRANSITION), 1.0);
        assert_eq!(h.progress(99.0), 1.0);
    }

    /// Đọc ascent từ phông nhúng (Inter: 1984/2048 em); dữ liệu hỏng thì None; phông dự phòng
    /// có ascent nhỏ hơn được dịch xuống đúng phần chênh.
    #[test]
    fn fallback_fonts_share_inters_baseline() {
        let inter = font_ascent(INTER_REGULAR[0].1).unwrap();
        assert!((inter - 1984.0 / 2048.0).abs() < 1e-4);
        assert!(font_ascent(b"not a font").is_none());
        assert!(font_ascent(&[]).is_none());
        let same = fallback_font(INTER_BOLD[0].1.to_vec(), 0.0);
        assert!(same.tweak.y_offset_factor.abs() < 0.02);
    }

    /// Phông Inter nhúng sẵn đủ chữ tiếng Việt có dấu, cả bản thường và bản đậm, kể cả khi máy
    /// không có phông hệ thống nào.
    #[test]
    fn inter_covers_vietnamese_without_system_fonts() {
        let ctx = egui::Context::default();
        ctx.set_fonts(font_definitions(None, None, None, None));
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        let sample = "Thư viện Khám phá Danh mục Cập nhật Đăng nhập ẤẦẨẪẬ ắằẳẵặ ếềểễệ ốồổỗộ ớờởỡợ ứừửữự ỳỷỹỵ đĐ “” · ›";
        for font in [egui::FontId::proportional(14.0), bold(14.0)] {
            let ok = ctx.fonts_mut(|f| f.has_glyphs(&font, sample));
            assert!(ok, "thiếu chữ trong {font:?}");
        }
        // Chữ Nhật: Noto Sans JP nhúng sẵn, có cả bản đậm.
        for font in [egui::FontId::proportional(14.0), bold(14.0)] {
            let ok = ctx.fonts_mut(|f| f.has_glyphs(&font, "見つけるアプリ更新ライブラリ設定"));
            assert!(ok, "thiếu chữ Nhật trong {font:?}");
        }
        // Mũi tên không có trong Inter: có trong Noto Sans JP nhúng sẵn. Ký tự không phông nào có
        // (emoji) thì phép kiểm báo thiếu.
        let body = egui::FontId::proportional(14.0);
        assert!(ctx.fonts_mut(|f| f.has_glyphs(&body, "\u{2192}")));
        assert!(!ctx.fonts_mut(|f| f.has_glyphs(&body, "\u{1F600}")));
    }
    use super::*;

    /// Windows mặc định chỉ khởi động DX12 (driver Vulkan/GL của Intel làm sập launcher);
    /// `WGPU_BACKEND` vẫn chọn được backend khác.
    #[test]
    fn windows_starts_dx12_unless_asked_otherwise() {
        use eframe::wgpu::Backends;
        assert_eq!(windows_backends(None), Backends::DX12);
        assert_eq!(windows_backends(Some(Backends::VULKAN)), Backends::VULKAN);
        assert_eq!(windows_backends(Some(Backends::GL)), Backends::GL);
    }

    fn wallet_view(balance: i64, owned: &[&str], signed_in: bool) -> View {
        let body = serde_json::json!({
            "balance": balance, "rate_vnd": 1000, "frozen": false,
            "owned": owned, "prices": {"so-tay-pro": 49, "free-app": 0},
            "wallet_url": "http://127.0.0.1:8080/wallet"
        });
        View {
            sign_in: Some(if signed_in {
                SignIn::SignedIn
            } else {
                SignIn::SignedOut
            }),
            wallet: signed_in.then(|| WalletInfo::from_json(&body)),
            prices: [("so-tay-pro".to_owned(), 49)].into_iter().collect(),
            fcoin: true,
            ..Default::default()
        }
    }

    /// Scenario "Mua rồi cài": app có giá chưa mua thì nút chính là Mua; đủ V-Coin thì không thiếu.
    #[test]
    fn paid_app_needs_purchase_before_install() {
        let v = wallet_view(120, &[], true);
        assert_eq!(acquire(&v, "so-tay-pro"), Acquire::Buy(49));
        assert_eq!(acquire(&v, "free-app"), Acquire::Install);
        assert_eq!(acquire(&v, "khong-co"), Acquire::Install);
        assert_eq!(shortfall(120, 49), None);
        assert_eq!(120 - 49, 71, "số dư sau khi mua");
        let owned = wallet_view(71, &["so-tay-pro"], true);
        assert_eq!(acquire(&owned, "so-tay-pro"), Acquire::Install);
        let anon = wallet_view(0, &[], false);
        assert_eq!(acquire(&anon, "so-tay-pro"), Acquire::SignInToBuy(49));
        assert_eq!(
            v.wallet.as_ref().unwrap().wallet_url.as_deref(),
            Some("http://127.0.0.1:8080/wallet")
        );
    }

    /// Scenario "App có giá khi ẩn", "App đã mua khi ẩn" (hide-fcoin).
    #[test]
    fn paid_app_not_for_sale_while_fcoin_hidden() {
        let hide = |mut v: View| {
            v.fcoin = false;
            v
        };
        let v = hide(wallet_view(120, &[], true));
        assert_eq!(acquire(&v, "so-tay-pro"), Acquire::NotForSale);
        assert_eq!(acquire(&v, "free-app"), Acquire::Install);
        let anon = hide(wallet_view(0, &[], false));
        assert_eq!(acquire(&anon, "so-tay-pro"), Acquire::NotForSale);
        assert_eq!(acquire(&anon, "free-app"), Acquire::SignInToInstall);
        let owned = hide(wallet_view(71, &["so-tay-pro"], true));
        assert_eq!(acquire(&owned, "so-tay-pro"), Acquire::Install);
        // Máy chủ cũ không có trường `fcoin`: coi như bật.
        use feco_launcher::auth::parse_catalog_fcoin;
        assert!(parse_catalog_fcoin(&serde_json::json!({"apps": []})));
        assert!(!parse_catalog_fcoin(
            &serde_json::json!({"apps": [], "fcoin": false})
        ));
    }

    /// Scenario "Mua qua cổng", "Cài app cần đăng nhập" (vnd-prices-and-device-licenses): app có
    /// giá bằng ₫ mua trên trang V-Store; chưa đăng nhập thì cài cũng cần đăng nhập.
    #[test]
    fn vnd_price_buys_on_web_and_install_needs_sign_in() {
        let vnd_view = |owned: &[&str], signed_in: bool, fcoin: bool| {
            let mut v = wallet_view(0, owned, signed_in);
            v.fcoin = fcoin;
            v.prices_vnd = [("so-tay-pro".to_owned(), 49_000)].into_iter().collect();
            v
        };
        let v = vnd_view(&[], true, false);
        assert_eq!(acquire(&v, "so-tay-pro"), Acquire::BuyVnd(49_000));
        assert_eq!(acquire(&v, "free-app"), Acquire::Install);
        let anon = vnd_view(&[], false, false);
        assert_eq!(acquire(&anon, "so-tay-pro"), Acquire::BuyVnd(49_000));
        assert_eq!(acquire(&anon, "free-app"), Acquire::SignInToInstall);
        // Đã mua (bằng ₫ hay V-Coin) thì cài.
        assert_eq!(
            acquire(&vnd_view(&["so-tay-pro"], true, false), "so-tay-pro"),
            Acquire::Install
        );
        // V-Coin bật: người đã đăng nhập vẫn mua được bằng V-Coin trong launcher.
        assert_eq!(
            acquire(&vnd_view(&[], true, true), "so-tay-pro"),
            Acquire::Buy(49)
        );
        assert_eq!(library::vnd(49_000), "49.000 ₫");
        assert_eq!(library::vnd(1_250_000), "1.250.000 ₫");
        let prices = feco_launcher::auth::parse_catalog_vnd(&serde_json::json!({
            "apps": [{"id": "so-tay-pro", "price_vnd": 49000}, {"id": "free-app", "price_vnd": 0}]
        }));
        assert_eq!(prices.get("so-tay-pro"), Some(&49_000));
        assert!(!prices.contains_key("free-app"));
    }

    fn my_app(app: &str, version: &str, update: Option<&str>) -> MyApp {
        let entry = |v: &str| CatalogEntry {
            app: app.into(),
            title: app.to_uppercase(),
            version: v.into(),
            platform: "windows-x64".into(),
            target: format!("{app}-{v}.zip"),
            length: 1,
            sha256: String::new(),
            entry: "bin/app.exe".into(),
            client_id: None,
            private: false,
            info: feco_launcher::AppInfo {
                release_notes: Some(format!("Ghi chú bản {v}")),
                ..Default::default()
            },
            platforms: Vec::new(),
        };
        MyApp {
            app: app.into(),
            title: app.to_uppercase(),
            version: version.into(),
            previous_version: None,
            status: AppStatus::Ready,
            update: update.map(entry),
            info: Default::default(),
            installed_at: Timestamp::UNIX_EPOCH,
            last_opened: None,
        }
    }

    /// Scenario "Phát hiện bản mới" và "Bỏ qua phiên bản": gợi ý app có bản mới, trừ bản đã bỏ qua.
    /// admin-list-tools: nhãn mục quản trị có bản dịch, khóa lạ hiện nguyên khóa.
    #[test]
    fn admin_section_labels() {
        assert_eq!(admin_section_label("reviews"), "Hàng chờ duyệt app");
        assert_eq!(admin_section_label("chat-reports"), "Báo cáo tin nhắn");
        assert_eq!(admin_section_label("moi-la"), "moi-la");
    }

    #[test]
    fn suggests_updates_except_skipped_versions() {
        let apps = vec![
            my_app("kibi", "0.3.2", Some("0.3.3")),
            my_app("bottom", "0.10.2", None),
            my_app("f-notes", "1.5.0", Some("1.6.0")),
        ];
        let s = update_suggestions(&apps, &Default::default());
        assert_eq!(
            s.iter()
                .map(|u| (u.app.as_str(), u.from.as_str(), u.to.as_str()))
                .collect::<Vec<_>>(),
            [("f-notes", "1.5.0", "1.6.0"), ("kibi", "0.3.2", "0.3.3")]
        );
        assert_eq!(s[1].notes.as_deref(), Some("Ghi chú bản 0.3.3"));
        let skipped = [("kibi".to_owned(), "0.3.3".to_owned())]
            .into_iter()
            .collect();
        let s = update_suggestions(&apps, &skipped);
        assert_eq!(s.len(), 1, "bỏ qua kibi 0.3.3");
        // Có bản mới hơn bản đã bỏ qua thì gợi ý lại.
        let newer = vec![my_app("kibi", "0.3.2", Some("0.3.4"))];
        assert_eq!(update_suggestions(&newer, &skipped).len(), 1);
    }

    /// launcher-sidebar-and-web-apps, scenario "Thu gọn thanh bên", "Cửa sổ hẹp".
    #[test]
    fn sidebar_collapses_when_chosen_or_narrow() {
        assert_eq!(sidebar_width(sidebar_collapsed(false, 1000.0)), 236.0);
        assert_eq!(sidebar_width(sidebar_collapsed(true, 1000.0)), 72.0);
        // Cửa sổ hẹp tự thu gọn thanh bên mà không đổi lựa chọn đã lưu.
        assert!(sidebar_collapsed(false, 800.0));
        assert!(sidebar_collapsed(false, 700.0));
        assert!(!sidebar_collapsed(false, 1000.0));
        assert!(sidebar_collapsed(true, 700.0));
    }

    /// Logo VietLauncher và logo app (PNG trong metadata TUF) giải mã được.
    #[test]
    fn logos_decode() {
        let (w, h, rgba) = decode_png(LAUNCHER_LOGO).expect("logo VietLauncher");
        assert_eq!((w, h, rgba.len()), (256, 256, 256 * 256 * 4));
        assert!(window_icon().is_some());
        use base64::Engine;
        let kibi = include_bytes!("../../../assets/logos/f-launcher-128.png");
        let mut entry = my_app("kibi", "0.3.3", Some("0.3.3")).update.unwrap();
        entry.info.icon = Some(base64::engine::general_purpose::STANDARD.encode(kibi));
        register_icons(&[entry]);
        let bytes = icon_sources().lock().unwrap().get("kibi").cloned().unwrap();
        assert_eq!(decode_png(&bytes).unwrap().0, 128);
        assert!(decode_png(b"not a png").is_none());
    }

    /// Logo khai kích thước 65535×65535 trong IHDR bị bỏ qua, không cấp phát bộ đệm khổng lồ.
    #[test]
    fn huge_png_header_is_rejected() {
        fn crc32(data: &[u8]) -> u32 {
            let mut c = !0u32;
            for &b in data {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 != 0 {
                        0xEDB8_8320 ^ (c >> 1)
                    } else {
                        c >> 1
                    };
                }
            }
            !c
        }
        fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let start = out.len();
            out.extend_from_slice(kind);
            out.extend_from_slice(data);
            let crc = crc32(&out[start..]);
            out.extend_from_slice(&crc.to_be_bytes());
        }
        let png = |w: u32, h: u32| {
            let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
            let mut ihdr = Vec::new();
            ihdr.extend_from_slice(&w.to_be_bytes());
            ihdr.extend_from_slice(&h.to_be_bytes());
            ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
            chunk(&mut out, b"IHDR", &ihdr);
            chunk(
                &mut out,
                b"IDAT",
                &[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            );
            chunk(&mut out, b"IEND", &[]);
            out
        };
        assert!(decode_png(&png(65535, 65535)).is_none());
        assert!(decode_png(&png(1025, 1)).is_none());
    }

    /// Scenario "Không đủ V-Coin trong launcher": còn thiếu 39 V-Coin.
    #[test]
    fn shortfall_when_balance_is_low() {
        assert_eq!(shortfall(10, 49), Some(39));
        i18n::set_language(Language::Vi);
        assert_eq!(coins(1250), "1.250 V-Coin");
        assert_eq!(tf("Còn thiếu {}", &[&coins(39)]), "Còn thiếu 39 V-Coin");
    }

    /// Scenario "Ô lưới đều nhau": các ô cùng chiều rộng, lấp đầy hàng, không hẹp hơn cỡ đã chọn.
    #[test]
    fn grid_tiles_fill_rows_evenly() {
        for (available, min, gap) in [
            (900.0, 180.0, 12.0),
            (500.0, 230.0, 8.0),
            (120.0, 180.0, 12.0),
        ] {
            let (columns, width) = grid_columns(available, min, gap);
            assert!(columns >= 1);
            if columns > 1 {
                assert!(width >= min, "{available}: ô {width} < {min}");
            }
            let used = width * columns as f32 + gap * (columns - 1) as f32;
            assert!(
                used <= available + 0.5 && available - used < columns as f32,
                "{available}: {used}"
            );
        }
        assert_eq!(grid_columns(900.0, 180.0, 12.0).0, 4);
    }
}
