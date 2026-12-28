//! Đóng gói VietLauncher cho macOS (thay đổi OpenSpec `launcher-macos-app-bundle`): scenario "Pipeline
//! dựng DMG và zip cho macOS". Phần ký vào kho TUF: `scripts/test-publish-launcher.sh`.

use std::path::Path;

fn read(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn macos_pipelines_package_app_bundle_and_dmg() {
    const SCRIPT: &str = "bash clients/feco-launcher/packaging/macos/package.sh\n";
    for file in [
        "ci/desktop-stages.yml",
        ".github/workflows/desktop-build.yml",
    ] {
        let yml = read(file);
        assert!(yml.contains(SCRIPT), "{file}");
        // Chỉ cho bản thử nội bộ (QUESTIONS 230).
        assert!(!yml.contains("--with-apps"), "{file}");
    }
    let sh = read("clients/feco-launcher/packaging/macos/package.sh");
    // Tên tệp và tệp chạy phải khớp chỗ deploy/publish-launcher.sh tìm.
    assert!(sh.contains(r#"name="VietLauncher-$version-$platform""#));
    assert!(sh.contains(r#"app="$work/$name/VietLauncher.app""#));
    for ext in ["zip", "dmg"] {
        assert!(sh.contains(&format!("$dist/$name.{ext}")), "{ext}");
    }
}
