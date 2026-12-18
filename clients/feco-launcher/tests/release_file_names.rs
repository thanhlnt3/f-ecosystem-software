//! Tên tệp phát hành VietLauncher (thay đổi OpenSpec `vietlauncher-file-name`, scenario "Gói phát
//! hành mang tên VietLauncher"): mọi nơi đóng gói hay ký VietLauncher cho người dùng tải về đặt tên
//! `VietLauncher-<phiên bản>-<nền tảng>.zip`, không còn `f-launcher-…` hay `feco-launcher-…`. Mã app
//! trong kho TUF vẫn là `feco-launcher` (`install::SELF_APP`) để bản đã cài tự cập nhật được.

use std::path::Path;

fn read(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn desktop_pipeline_packages_vietlauncher_zip() {
    let yml = read("ci/desktop-stages.yml");
    assert!(yml.contains(r#"$name = "VietLauncher-$version-windows-x64""#));
    assert_eq!(
        yml.matches(r#"name="VietLauncher-$version-$PLATFORM""#)
            .count(),
        2,
        "macOS và Linux"
    );
    for old in [r#""f-launcher-$version"#, r#""feco-launcher-$version"#] {
        assert!(!yml.contains(old), "{old}");
    }
}

#[test]
fn dev_publish_self_signs_vietlauncher_zip() {
    let sh = read("scripts/dev-launcher.sh");
    assert!(sh.contains(r#"zipname="VietLauncher-$version-$plat.zip""#));
    assert!(sh.contains("--app feco-launcher"));
    assert!(!sh.contains(r#"zipname="feco-launcher-"#));
}

#[test]
fn server_publish_signs_under_vietlauncher_name() {
    let sh = read("deploy/publish-launcher.sh");
    assert!(sh.contains(r#"name="VietLauncher-$version-$platform.zip""#));
    // Tên ký vào kho luôn là $name; tên cũ chỉ dùng để tìm tệp trên Blob của bản dựng trước.
    assert!(sh.contains(r#"--name "$name""#));
    assert!(sh.contains("--app feco-launcher"));
}
