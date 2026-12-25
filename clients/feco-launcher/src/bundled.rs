//! App đóng kèm `VietLauncher.app` (thay đổi launcher-macos-app-bundle, design D2).
//!
//! Bản macOS có thể mang sẵn gói zip của vài app trong `Contents/Resources/apps/`. Danh sách gói (mã
//! app, phiên bản, tệp chạy, độ dài, SHA-256) được nhúng vào chương trình lúc dựng
//! (`FECO_LAUNCHER_BUNDLED_FILE`, xem `build.rs`), nên tin cậy ngang `root.json` nhúng sẵn: gói bị
//! thay sau khi dựng thì SHA-256 không khớp và bị từ chối như gói tải về.
//!
//! Kho phân phối luôn được ưu tiên: kho có cùng phiên bản hoặc mới hơn thì gói đóng kèm không hiện.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::catalog::{compare_versions, CatalogEntry};
use crate::paths::{safe_component, safe_relative};

/// Danh sách gói nhúng lúc dựng; `[]` khi bản dựng không đóng kèm app nào.
const MANIFEST: &str = include_str!(concat!(env!("OUT_DIR"), "/builtin-bundled.json"));

/// Một gói đóng kèm có mặt trong `VietLauncher.app`.
#[derive(Clone, Debug)]
pub struct BundledApp {
    pub entry: CatalogEntry,
    pub path: PathBuf,
}

/// Các gói đóng kèm của bản dựng này, trong gói `bundle` (`…/VietLauncher.app`).
pub fn compiled(bundle: &Path, platform: &str) -> Vec<BundledApp> {
    let dir = bundle.join("Contents").join("Resources").join("apps");
    load(MANIFEST, &dir, platform).unwrap_or_else(|e| {
        eprintln!("danh sách app đóng kèm hỏng: {e}");
        Vec::new()
    })
}

/// Đọc danh sách; bỏ gói cho nền tảng khác, gói có tên không an toàn, gói thiếu tệp hoặc sai độ dài.
/// SHA-256 được kiểm lúc cài, cùng chỗ với gói tải về.
pub fn load(manifest: &str, dir: &Path, platform: &str) -> Result<Vec<BundledApp>, String> {
    let entries: Vec<CatalogEntry> = serde_json::from_str(manifest).map_err(|e| e.to_string())?;
    Ok(entries
        .into_iter()
        .filter(|e| e.platform == platform)
        .filter(|e| {
            safe_component(&e.app)
                && safe_component(&e.version)
                && safe_component(&e.target)
                && safe_relative(&e.entry)
        })
        .filter_map(|mut entry| {
            let path = dir.join(&entry.target);
            let found = std::fs::metadata(&path).is_ok_and(|m| m.len() == entry.length);
            entry.bundled = true;
            entry.platforms = vec![entry.platform.clone()];
            found.then_some(BundledApp { entry, path })
        })
        .collect())
}

/// Thêm gói đóng kèm vào danh mục dựng từ kho (thay các gói đóng kèm của lần trước). `clients`:
/// client OAuth của app theo kho, kể cả của nền tảng khác, để app đóng kèm vẫn đăng nhập được V-Eco.
pub fn merge(
    catalog: &mut Vec<CatalogEntry>,
    bundled: &[BundledApp],
    clients: &HashMap<String, String>,
) {
    catalog.retain(|e| !e.bundled);
    for b in bundled {
        let app = &b.entry.app;
        let in_store = catalog.iter().any(|e| {
            &e.app == app
                && !e.is_web()
                && compare_versions(&e.version, &b.entry.version) != Ordering::Less
        });
        if in_store {
            continue;
        }
        // App có gói cho nền tảng này thì bỏ bản web của nó (như `catalog::build`).
        catalog.retain(|e| &e.app != app || !e.is_web());
        let mut entry = b.entry.clone();
        entry.client_id = entry.client_id.or_else(|| clients.get(app).cloned());
        catalog.push(entry);
    }
    crate::catalog::sort(catalog);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(app: &str, version: &str, platform: &str) -> CatalogEntry {
        serde_json::from_value(serde_json::json!({
            "app": app, "title": app, "version": version, "platform": platform,
            "target": format!("{app}-{version}-{platform}.zip"), "length": 3,
            "sha256": "00", "entry": format!("{app}.app/Contents/MacOS/{app}"),
        }))
        .unwrap()
    }

    fn bundled(app: &str, version: &str) -> BundledApp {
        let mut e = entry(app, version, "macos-arm64");
        e.bundled = true;
        BundledApp {
            path: PathBuf::from(&e.target),
            entry: e,
        }
    }

    fn versions(c: &[CatalogEntry]) -> Vec<(&str, &str, bool)> {
        c.iter()
            .map(|e| (e.app.as_str(), e.version.as_str(), e.bundled))
            .collect()
    }

    #[test]
    fn manifest_keeps_only_present_packages_for_this_platform() {
        let dir = tempfile::tempdir().unwrap();
        let list = vec![
            entry("vietword", "0.1.0", "macos-arm64"),
            entry("vietmeet", "0.1.1", "macos-arm64"), // sai độ dài
            entry("vietnotion", "1.7.0", "macos-arm64"), // thiếu tệp
            entry("vietpdf", "0.2.4", "windows-x64"),
            entry("../x", "1.0.0", "macos-arm64"),
        ];
        std::fs::write(dir.path().join(&list[0].target), b"abc").unwrap();
        std::fs::write(dir.path().join(&list[1].target), b"abcd").unwrap();
        std::fs::write(dir.path().join(&list[3].target), b"abc").unwrap();
        let json = serde_json::to_string(&list).unwrap();
        let got = load(&json, dir.path(), "macos-arm64").unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].entry.app, "vietword");
        assert!(got[0].entry.bundled);
        assert!(load("{", dir.path(), "macos-arm64").is_err());
    }

    /// Scenario "Kho có bản bằng hoặc mới hơn": bản của kho được dùng.
    #[test]
    fn store_wins_unless_the_bundled_version_is_newer() {
        let kit = [
            bundled("a", "1.0.0"),
            bundled("b", "1.0.0"),
            bundled("c", "1.0.0"),
        ];
        let mut catalog = vec![
            entry("a", "1.0.0", "macos-arm64"),
            entry("b", "0.9.0", "macos-arm64"),
        ];
        merge(&mut catalog, &kit, &HashMap::new());
        assert_eq!(
            versions(&catalog),
            [
                ("a", "1.0.0", false),
                ("b", "1.0.0", true),
                ("b", "0.9.0", false),
                ("c", "1.0.0", true)
            ]
        );
        // Gộp lại (mỗi lần đồng bộ) không nhân đôi; bản launcher không còn đóng kèm thì mục cũ mất.
        merge(&mut catalog, &kit, &HashMap::new());
        assert_eq!(catalog.len(), 4);
        merge(&mut catalog, &[], &HashMap::new());
        assert_eq!(catalog.len(), 2);
    }

    #[test]
    fn bundled_app_uses_the_store_client_id_and_replaces_the_web_entry() {
        let mut catalog = vec![entry("vietcalendar", "9.0.0", "web")];
        let clients = HashMap::from([("vietcalendar".to_owned(), "client-1".to_owned())]);
        merge(&mut catalog, &[bundled("vietcalendar", "0.1.2")], &clients);
        assert_eq!(versions(&catalog), [("vietcalendar", "0.1.2", true)]);
        assert_eq!(catalog[0].client_id.as_deref(), Some("client-1"));
    }
}
