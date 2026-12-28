//! Cài bản VietLauncher đã tải về khi khởi động (thay đổi launcher-self-update, design S3).
//!
//! [`crate::Launcher::stage_self_update`] tải gói `feco-launcher` qua kho phân phối (TUF: chữ ký,
//! hash, độ dài), giải nén vào `self-update/<phiên bản>/` và ghi `self-update/pending.json`.
//! [`apply_pending`] chạy đầu `main`, trước khi mở cửa sổ: đổi tên tệp đang chạy thành `.old`
//! (Windows cho đổi tên nhưng không cho ghi đè tệp đang chạy), chép bản mới vào chỗ cũ; lỗi thì
//! đặt lại bản cũ. Tệp `.old` được xóa ở lần chạy sau.
//!
//! Chạy từ gói `.app` (macOS, thay đổi launcher-macos-app-bundle, design D3) thì thay cả gói `.app` theo
//! cùng cách: chỉ thay tệp chạy bên trong sẽ làm hỏng chữ ký của gói.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::compare_versions;
use crate::paths::{safe_component, safe_relative};

/// Tên tệp ghi bản đang chờ cài trong thư mục `self-update`.
pub const PENDING_FILE: &str = "pending.json";

/// Bản VietLauncher đã tải về, chờ cài khi khởi động lại.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub version: String,
    /// Tệp chạy, tương đối với `self-update/<phiên bản>/`.
    pub entry: String,
}

/// Đọc bản đang chờ cài (`None`: không có, hoặc tệp hỏng).
pub fn read_pending(dir: &Path) -> Option<Pending> {
    let text = std::fs::read_to_string(dir.join(PENDING_FILE)).ok()?;
    let p: Pending = serde_json::from_str(&text).ok()?;
    (safe_component(&p.version) && safe_relative(&p.entry)).then_some(p)
}

pub fn write_pending(dir: &Path, pending: &Pending) -> std::io::Result<()> {
    std::fs::write(
        dir.join(PENDING_FILE),
        serde_json::to_vec(pending).expect("JSON"),
    )
}

/// Đường dẫn bản cũ được giữ tạm trong lúc cài: `vietlauncher.exe` → `vietlauncher.exe.old`.
pub fn old_path(exe: &Path) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(".old");
    PathBuf::from(name)
}

/// Gói `X.app` chứa tệp chạy `exe` (`X.app/Contents/MacOS/<tệp>`); `None` khi chạy tệp rời.
pub fn app_bundle(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    (macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && app.extension()? == "app")
        .then(|| app.to_path_buf())
}

/// Tệp chạy `entry` của một gói phân phối nằm trong gói `.app`.
pub fn is_app_entry(entry: &str) -> bool {
    app_bundle(Path::new(entry)).is_some()
}

/// Xóa tệp hoặc thư mục, không theo liên kết.
fn remove(path: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(path)?.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Chép tệp, hoặc cả thư mục (gói `.app`; bước giải nén đã từ chối liên kết tượng trưng).
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return std::fs::copy(from, to).map(|_| ());
    }
    std::fs::create_dir(to)?;
    for item in std::fs::read_dir(from)? {
        let item = item?;
        copy_tree(&item.path(), &to.join(item.file_name()))?;
    }
    Ok(())
}

/// Cài bản đang chờ (nếu mới hơn `current_version`) vào `current_exe`. Trả phiên bản đã cài;
/// `Ok(None)` khi không có gì để cài. Lỗi chép thì bản cũ được đặt lại và trả lỗi.
pub fn apply_pending(
    dir: &Path,
    current_exe: &Path,
    current_version: &str,
) -> std::io::Result<Option<String>> {
    apply_pending_with(dir, current_exe, current_version, copy_tree)
}

/// Như [`apply_pending`], với hàm chép cho trước (test giả lập chép lỗi).
fn apply_pending_with(
    dir: &Path,
    current_exe: &Path,
    current_version: &str,
    copy: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> std::io::Result<Option<String>> {
    let bundle = app_bundle(current_exe);
    let current = bundle.as_deref().unwrap_or(current_exe);
    // Bản cũ của lần cập nhật trước (tiến trình cũ đã thoát).
    let old = old_path(current);
    if old.exists() {
        let _ = remove(&old);
    }
    let Some(pending) = read_pending(dir) else {
        let _ = std::fs::remove_file(dir.join(PENDING_FILE));
        return Ok(None);
    };
    let new_exe = dir.join(&pending.version).join(&pending.entry);
    // Chạy từ gói `.app` thì chỉ thay bằng gói `.app`; tệp rời thì chỉ lấy tệp chạy của bản mới.
    let new = match &bundle {
        Some(_) => app_bundle(&new_exe),
        None => Some(new_exe.clone()),
    };
    let (Some(new), true, true) = (
        new,
        new_exe.is_file(),
        compare_versions(&pending.version, current_version) == Ordering::Greater,
    ) else {
        // Đã cài (hoặc bản chờ cũ hơn, thư mục bị xóa, gói không hợp cách cài): bỏ.
        std::fs::remove_file(dir.join(PENDING_FILE))?;
        return Ok(None);
    };
    std::fs::rename(current, &old)?;
    if let Err(e) = copy(&new, current) {
        // Đặt lại bản cũ; giữ pending để thử lại lần sau.
        let _ = remove(current);
        std::fs::rename(&old, current)?;
        return Err(e);
    }
    std::fs::remove_file(dir.join(PENDING_FILE))?;
    Ok(Some(pending.version))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("self-update");
        std::fs::create_dir_all(dir.join("99.0.0")).unwrap();
        std::fs::write(dir.join("99.0.0").join("vietlauncher.exe"), b"ban moi").unwrap();
        let exe = tmp.path().join("bin").join("vietlauncher.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, b"ban cu").unwrap();
        (tmp, dir, exe)
    }

    /// Scenario "Có bản launcher mới": lúc khởi động, bản chờ thay tệp đang chạy; lần sau xóa `.old`.
    #[test]
    fn pending_update_replaces_the_executable() {
        let (_tmp, dir, exe) = setup();
        assert_eq!(
            apply_pending(&dir, &exe, "1.17.0").unwrap(),
            None,
            "chưa có gì chờ"
        );
        write_pending(
            &dir,
            &Pending {
                version: "99.0.0".into(),
                entry: "vietlauncher.exe".into(),
            },
        )
        .unwrap();
        assert_eq!(
            apply_pending(&dir, &exe, "1.17.0").unwrap().as_deref(),
            Some("99.0.0")
        );
        assert_eq!(std::fs::read(&exe).unwrap(), b"ban moi");
        assert_eq!(std::fs::read(old_path(&exe)).unwrap(), b"ban cu");
        assert!(read_pending(&dir).is_none());
        // Lần chạy sau (bản mới): xóa bản cũ, không cài lại.
        assert_eq!(apply_pending(&dir, &exe, "99.0.0").unwrap(), None);
        assert!(!old_path(&exe).exists());
    }

    /// Bản chờ không mới hơn bản đang chạy, hoặc `pending.json` không an toàn: bỏ, không cài.
    #[test]
    fn stale_or_unsafe_pending_is_ignored() {
        let (_tmp, dir, exe) = setup();
        write_pending(
            &dir,
            &Pending {
                version: "99.0.0".into(),
                entry: "vietlauncher.exe".into(),
            },
        )
        .unwrap();
        assert_eq!(apply_pending(&dir, &exe, "99.0.0").unwrap(), None);
        assert!(!dir.join(PENDING_FILE).exists());
        assert_eq!(std::fs::read(&exe).unwrap(), b"ban cu");
        std::fs::write(
            dir.join(PENDING_FILE),
            r#"{"version":"99.0.0","entry":"../../evil.exe"}"#,
        )
        .unwrap();
        assert!(read_pending(&dir).is_none());
        assert_eq!(apply_pending(&dir, &exe, "1.17.0").unwrap(), None);
        assert_eq!(std::fs::read(&exe).unwrap(), b"ban cu");
    }

    /// Tạo `VietLauncher.app` tối thiểu trong `at`, trả đường dẫn tệp chạy.
    fn make_app(at: &Path, exe: &[u8], plist: &[u8]) -> PathBuf {
        let contents = at.join("VietLauncher.app").join("Contents");
        std::fs::create_dir_all(contents.join("MacOS")).unwrap();
        std::fs::write(contents.join("Info.plist"), plist).unwrap();
        let path = contents.join("MacOS").join("vietlauncher");
        std::fs::write(&path, exe).unwrap();
        path
    }

    /// Scenario "Tự cập nhật khi chạy từ gói .app": thay cả gói; chép lỗi thì đặt lại cả gói cũ.
    #[test]
    fn app_bundle_is_replaced_as_a_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("self-update");
        make_app(&dir.join("99.0.0").join("pkg"), b"moi", b"plist moi");
        let exe = make_app(&tmp.path().join("Applications"), b"cu", b"plist cu");
        let app = app_bundle(&exe).unwrap();
        std::fs::write(app.join("Contents").join("chi-co-o-ban-cu"), b"x").unwrap();
        let pending = Pending {
            version: "99.0.0".into(),
            entry: "pkg/VietLauncher.app/Contents/MacOS/vietlauncher".into(),
        };
        write_pending(&dir, &pending).unwrap();

        apply_pending_with(&dir, &exe, "1.26.2", |from, to| {
            copy_tree(from, to)?;
            Err(std::io::Error::other("đĩa đầy"))
        })
        .unwrap_err();
        assert_eq!(std::fs::read(&exe).unwrap(), b"cu", "gói cũ được đặt lại");
        assert!(app.join("Contents/chi-co-o-ban-cu").exists());

        let done = apply_pending(&dir, &exe, "1.26.2").unwrap();
        assert_eq!(done.as_deref(), Some("99.0.0"));
        assert_eq!(std::fs::read(&exe).unwrap(), b"moi");
        assert_eq!(
            std::fs::read(app.join("Contents/Info.plist")).unwrap(),
            b"plist moi"
        );
        assert!(!app.join("Contents/chi-co-o-ban-cu").exists());
        // Lần chạy sau: xóa gói cũ.
        assert!(old_path(&app).is_dir());
        assert_eq!(apply_pending(&dir, &exe, "99.0.0").unwrap(), None);
        assert!(!old_path(&app).exists());
    }

    /// Gói chỉ có tệp chạy không được chép đè vào trong `.app`; bản tệp rời vẫn cập nhật được từ gói
    /// có `.app`.
    #[test]
    fn bare_executable_never_replaces_part_of_an_app_bundle() {
        let (tmp, dir, bare) = setup();
        let exe = make_app(&tmp.path().join("Applications"), b"cu", b"plist");
        let legacy = Pending {
            version: "99.0.0".into(),
            entry: "vietlauncher.exe".into(),
        };
        write_pending(&dir, &legacy).unwrap();
        assert_eq!(apply_pending(&dir, &exe, "1.26.2").unwrap(), None);
        assert_eq!(std::fs::read(&exe).unwrap(), b"cu");
        assert!(read_pending(&dir).is_none());

        make_app(&dir.join("99.0.0"), b"moi", b"plist moi");
        let entry = "VietLauncher.app/Contents/MacOS/vietlauncher";
        assert!(is_app_entry(entry) && !is_app_entry("goi/vietlauncher"));
        write_pending(
            &dir,
            &Pending {
                version: "99.0.0".into(),
                entry: entry.into(),
            },
        )
        .unwrap();
        assert!(apply_pending(&dir, &bare, "1.26.2").unwrap().is_some());
        assert_eq!(std::fs::read(&bare).unwrap(), b"moi");
    }

    /// Scenario "Cài không thành công": chép lỗi thì bản cũ được đặt lại, bản chờ còn để thử lại.
    #[test]
    fn failed_copy_restores_the_old_executable() {
        let (_tmp, dir, exe) = setup();
        let pending = Pending {
            version: "99.0.0".into(),
            entry: "vietlauncher.exe".into(),
        };
        write_pending(&dir, &pending).unwrap();
        let err = apply_pending_with(&dir, &exe, "1.17.0", |_, to| {
            // Chép được một phần rồi lỗi (đĩa đầy).
            std::fs::write(to, b"do dang")?;
            Err(std::io::Error::other("đĩa đầy"))
        })
        .unwrap_err();
        assert_eq!(err.to_string(), "đĩa đầy");
        assert_eq!(
            std::fs::read(&exe).unwrap(),
            b"ban cu",
            "bản cũ được đặt lại"
        );
        assert!(!old_path(&exe).exists());
        assert_eq!(read_pending(&dir), Some(pending), "bản chờ còn để thử lại");
    }
}
