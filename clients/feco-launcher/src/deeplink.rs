//! Mở app từ đường dẫn web (thay đổi launcher-open-from-web, spec launcher "Mở app từ đường dẫn
//! web").
//!
//! Trang `/store/{id}` trên web có liên kết `vn.feco.launcher://store/{id}`. Hệ điều hành mở
//! VietLauncher với đường dẫn đó làm đối số; VietLauncher chỉ **mở trang chi tiết** app, không bao giờ
//! tự cài, mua hay chạy.
//!
//! - [`parse`]: lấy mã app từ đường dẫn, mã phải đúng dạng mã danh mục.
//! - [`register`]: đăng ký scheme cho người dùng hiện tại mỗi lần chạy (Windows: `HKCU\Software\Classes`
//!   qua `reg.exe`; Linux: tệp `.desktop` + `xdg-mime`). macOS: khai báo trong
//!   `Info.plist` của `VietLauncher.app`, mới chỉ mở VietLauncher chứ chưa mở đúng trang app (QUESTIONS 223).
//! - [`forward`] / [`listen`]: VietLauncher đang chạy nhận mã app qua `127.0.0.1:47202`, để tiến
//!   trình mới mở bởi đường dẫn chuyển mã rồi thoát thay vì mở thêm một cửa sổ.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

/// Scheme của VietLauncher (cùng scheme với VietLauncher di động).
pub const SCHEME: &str = "vn.feco.launcher";
/// Cổng loopback để chuyển mã app cho VietLauncher đang chạy (cạnh cổng đăng nhập 47201).
pub const PORT: u16 = 47202;
/// Một dòng lệnh tối đa (`open ` + mã app 63 ký tự + xuống dòng, còn dư).
const MAX_LINE: u64 = 256;

/// Mã app hợp lệ: cùng dạng mã danh mục `^[a-z0-9][a-z0-9._-]{0,62}$`, không chứa `..`.
pub fn valid_app_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 63
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(c))
        && !id.contains("..")
}

/// Mã app trong `vn.feco.launcher://store/{id}` (cho phép `/` cuối, scheme và host viết hoa).
/// Mọi dạng khác (scheme khác, host khác `store`, thêm đoạn đường dẫn, query, mã sai dạng hay có
/// ký tự mã hóa `%`) trả `None`.
pub fn parse(arg: &str) -> Option<String> {
    let url = url::Url::parse(arg.trim()).ok()?;
    if !url.scheme().eq_ignore_ascii_case(SCHEME)
        || !url.host_str()?.eq_ignore_ascii_case("store")
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let path = url.path();
    let id = path.strip_prefix('/')?;
    let id = id.strip_suffix('/').unwrap_or(id);
    // `Url` gộp các đoạn `..` ("store/../x" thành "/x"): chỉ nhận khi chuỗi gốc kết thúc đúng
    // bằng mã app, không có đoạn nào bị gộp hay giải mã.
    let raw = arg.trim().to_ascii_lowercase();
    let exact =
        raw.ends_with(&format!("://store/{id}")) || raw.ends_with(&format!("://store/{id}/"));
    (exact && valid_app_id(id)).then(|| id.to_owned())
}

/// Mã app trong các đối số dòng lệnh (đối số đầu tiên là đường dẫn hợp lệ).
pub fn from_args(args: impl IntoIterator<Item = std::ffi::OsString>) -> Option<String> {
    args.into_iter()
        .filter_map(|a| a.into_string().ok())
        .find_map(|a| parse(&a))
}

/// Các lệnh `reg.exe` đăng ký scheme cho tệp `exe` (Windows, khóa của người dùng hiện tại).
pub fn windows_reg_commands(exe: &str) -> Vec<Vec<String>> {
    let key = format!(r"HKCU\Software\Classes\{SCHEME}");
    let s = |v: &str| v.to_owned();
    vec![
        vec![
            s("add"),
            key.clone(),
            s("/ve"),
            s("/d"),
            s("URL:VietLauncher"),
            s("/f"),
        ],
        vec![
            s("add"),
            key.clone(),
            s("/v"),
            s("URL Protocol"),
            s("/d"),
            String::new(),
            s("/f"),
        ],
        vec![
            s("add"),
            format!(r"{key}\shell\open\command"),
            s("/ve"),
            s("/d"),
            windows_open_command(exe),
            s("/f"),
        ],
    ]
}

/// Giá trị mặc định của `shell\open\command`: `"<exe>" "%1"`.
pub fn windows_open_command(exe: &str) -> String {
    format!("\"{exe}\" \"%1\"")
}

/// Nội dung tệp `.desktop` khai báo VietLauncher xử lý scheme (Linux).
pub fn linux_desktop_entry(exe: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=VietLauncher\nExec=\"{exe}\" %u\nNoDisplay=true\n\
         Terminal=false\nMimeType=x-scheme-handler/{SCHEME};\n"
    )
}

/// Đăng ký scheme cho người dùng hiện tại; chỉ ghi khi giá trị khác. Lỗi được trả về để ghi log,
/// không làm hỏng khởi động.
pub fn register() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    register_for(&exe.to_string_lossy())
}

#[cfg(windows)]
fn register_for(exe: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let reg = |args: &[String]| {
        std::process::Command::new("reg.exe")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
    };
    let key = format!(r"HKCU\Software\Classes\{SCHEME}\shell\open\command");
    let wanted = windows_open_command(exe);
    if let Ok(out) = reg(&["query".into(), key, "/ve".into()]) {
        if out.status.success() && String::from_utf8_lossy(&out.stdout).contains(&wanted) {
            return Ok(());
        }
    }
    for args in windows_reg_commands(exe) {
        let out = reg(&args).map_err(|e| format!("reg.exe: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "reg.exe {}: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
    }
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn register_for(exe: &str) -> Result<(), String> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".local/share")))
        .ok_or("không có HOME")?;
    let dir = base.join("applications");
    let file = dir.join(format!("{SCHEME}.desktop"));
    let wanted = linux_desktop_entry(exe);
    if std::fs::read_to_string(&file).ok().as_deref() == Some(wanted.as_str()) {
        return Ok(());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(&file, wanted).map_err(|e| e.to_string())?;
    // Không có xdg-mime (máy không có môi trường đồ họa đầy đủ) thì tệp .desktop vẫn đủ cho nhiều
    // trình duyệt; bỏ qua lỗi.
    let _ = std::process::Command::new("xdg-mime")
        .args([
            "default",
            &format!("{SCHEME}.desktop"),
            &format!("x-scheme-handler/{SCHEME}"),
        ])
        .output();
    Ok(())
}

#[cfg(target_os = "macos")]
fn register_for(_exe: &str) -> Result<(), String> {
    // macOS đăng ký scheme qua Info.plist của VietLauncher.app (packaging/macos/Info.plist.in).
    Ok(())
}

/// Chuyển mã app cho VietLauncher đang chạy ở `addr`; `true` nếu nó nhận.
pub fn forward_to(addr: SocketAddr, id: &str) -> bool {
    let timeout = Duration::from_millis(500);
    let Ok(mut s) = TcpStream::connect_timeout(&addr, timeout) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(timeout));
    let _ = s.set_write_timeout(Some(timeout));
    if s.write_all(format!("open {id}\n").as_bytes()).is_err() {
        return false;
    }
    let mut reply = String::new();
    let _ = BufReader::new(s.take(MAX_LINE)).read_line(&mut reply);
    reply.trim() == "ok"
}

/// Chuyển mã app cho VietLauncher đang chạy trên máy này.
pub fn forward(id: &str) -> bool {
    forward_to(SocketAddr::from(([127, 0, 0, 1], PORT)), id)
}

/// Xử lý một kết nối: đọc một dòng `open <id>`, kiểm mã app, trả `ok` hoặc `bad`.
fn serve(stream: TcpStream, on_open: &(impl Fn(String) + ?Sized)) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut line = String::new();
    let _ = BufReader::new(stream.take(MAX_LINE)).read_line(&mut line);
    let id = line
        .strip_suffix('\n')
        .and_then(|l| l.strip_prefix("open "))
        .filter(|id| valid_app_id(id));
    match id {
        Some(id) => {
            on_open(id.to_owned());
            let _ = writer.write_all(b"ok\n");
        }
        None => {
            let _ = writer.write_all(b"bad\n");
        }
    }
}

/// Nhận mã app từ tiến trình VietLauncher mới trên `listener` (chạy trong thread riêng).
pub fn listen_on(listener: TcpListener, on_open: impl Fn(String) + Send + 'static) {
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            serve(stream, &on_open);
        }
    });
}

/// Mở cổng `127.0.0.1:47202` để nhận mã app; không mở được (cổng bận) thì báo lỗi để ghi log.
pub fn listen(on_open: impl Fn(String) + Send + 'static) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", PORT)).map_err(|e| e.to_string())?;
    listen_on(listener, on_open);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn parses_store_links() {
        assert_eq!(
            parse("vn.feco.launcher://store/soundlab").as_deref(),
            Some("soundlab")
        );
        assert_eq!(
            parse("vn.feco.launcher://store/soundlab/").as_deref(),
            Some("soundlab")
        );
        assert_eq!(
            parse("VN.FECO.LAUNCHER://STORE/vietpdf").as_deref(),
            Some("vietpdf")
        );
        assert_eq!(
            parse(" vn.feco.launcher://store/app-1.2_x ").as_deref(),
            Some("app-1.2_x")
        );
        let max = format!("a{}", "b".repeat(62));
        assert_eq!(parse(&format!("vn.feco.launcher://store/{max}")), Some(max));
    }

    /// Scenario "Mã app sai dạng".
    #[test]
    fn rejects_other_links() {
        for bad in [
            "vn.feco.launcher://store/..%2F..%2Fsecret",
            "vn.feco.launcher://install/soundlab",
            "vn.feco.launcher://store/../secret",
            "vn.feco.launcher://store/a..b",
            "vn.feco.launcher://store/sound%20lab",
            "vn.feco.launcher://store/SoundLab",
            "vn.feco.launcher://store/soundlab/extra",
            "vn.feco.launcher://store/soundlab?install=1",
            "vn.feco.launcher://store/soundlab#x",
            "vn.feco.launcher://user@store/soundlab",
            "vn.feco.launcher://store:80/soundlab",
            "vn.feco.launcher://store/",
            "vn.feco.launcher://store",
            "vn.feco.launcher:store/soundlab",
            "https://store/soundlab",
            "feco://store/soundlab",
            "soundlab",
            "",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        let long = format!("vn.feco.launcher://store/a{}", "b".repeat(63));
        assert_eq!(parse(&long), None);
        assert_eq!(parse("vn.feco.launcher://store/-app"), None);
    }

    #[test]
    fn finds_the_link_among_arguments() {
        let args = ["--flag", "vn.feco.launcher://store/kibi"].map(std::ffi::OsString::from);
        assert_eq!(from_args(args).as_deref(), Some("kibi"));
        assert_eq!(from_args([std::ffi::OsString::from("--x")]), None);
    }

    /// Scenario "Đăng ký scheme trên Windows": lệnh ghi đúng khóa và lệnh mở kèm "%1".
    #[test]
    fn windows_registration_commands() {
        let cmds = windows_reg_commands(r"C:\Users\a\F-Eco\feco-launcher.exe");
        assert_eq!(cmds.len(), 3);
        assert_eq!(cmds[0][1], r"HKCU\Software\Classes\vn.feco.launcher");
        assert!(cmds[0].contains(&"URL:VietLauncher".to_owned()));
        assert_eq!(cmds[1][3], "URL Protocol");
        assert_eq!(
            cmds[2][1],
            r"HKCU\Software\Classes\vn.feco.launcher\shell\open\command"
        );
        assert_eq!(cmds[2][4], r#""C:\Users\a\F-Eco\feco-launcher.exe" "%1""#);
        assert!(cmds
            .iter()
            .all(|c| c[0] == "add" && c.last().unwrap() == "/f"));
    }

    #[test]
    fn linux_desktop_file() {
        let d = linux_desktop_entry("/home/a/f-launcher/feco-launcher");
        assert!(d.starts_with("[Desktop Entry]\n"));
        assert!(d.contains("Exec=\"/home/a/f-launcher/feco-launcher\" %u\n"));
        assert!(d.contains("MimeType=x-scheme-handler/vn.feco.launcher;\n"));
        assert!(d.contains("NoDisplay=true\n"));
    }

    /// Scenario "VietLauncher đang chạy": tiến trình mới chuyển mã app cho tiến trình đang nghe.
    #[test]
    fn forwards_to_the_running_launcher() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        listen_on(listener, move |id| tx.send(id).unwrap());
        assert!(forward_to(addr, "soundlab"));
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), "soundlab");
        // Mã sai dạng bị từ chối, không tới giao diện.
        assert!(!forward_to(addr, "../x"));
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(b"install soundlab\n").unwrap();
        let mut reply = String::new();
        BufReader::new(s).read_line(&mut reply).unwrap();
        assert_eq!(reply, "bad\n");
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn nothing_listening_means_not_forwarded() {
        let addr = {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap()
        };
        assert!(!forward_to(addr, "soundlab"));
    }
}
