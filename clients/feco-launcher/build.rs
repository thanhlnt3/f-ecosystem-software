//! Đóng gói sẵn cấu hình vào VietLauncher lúc dựng (task 6.6), để bản phát hành chạy được mà không
//! cần biến môi trường. Biến lúc dựng (đều tùy chọn; để trống thì launcher dùng biến môi trường
//! lúc chạy như trước):
//!
//! | Biến lúc dựng | Ý nghĩa |
//! |---|---|
//! | `FECO_LAUNCHER_BUILTIN_SERVER` | Địa chỉ máy chủ (HTTPS). Hydra cùng địa chỉ, kho TUF ở `<máy chủ>/tuf/` |
//! | `FECO_LAUNCHER_BUILTIN_HYDRA` | Địa chỉ Hydra khi khác máy chủ (máy dev); không đặt thì cùng địa chỉ máy chủ |
//! | `FECO_LAUNCHER_BUILTIN_CLIENT_ID` | Client ID của launcher trong Hydra |
//! | `FECO_LAUNCHER_BUILTIN_ROOT_FILE` | Đường dẫn tới `1.root.json` của kho TUF; nội dung được nhúng vào chương trình |
//! | `FECO_LAUNCHER_BUNDLED_FILE` | Danh sách app đóng kèm `VietLauncher.app` (JSON, do `packaging/macos/fetch-apps.py` ghi) |
//!
//! Ba biến đầu được `option_env!` đọc trong `src/config.rs`; script này chỉ nhúng `root.json`
//! (vào `OUT_DIR/builtin-root.json`, rỗng khi không đặt) và danh sách app đóng kèm (vào
//! `OUT_DIR/builtin-bundled.json`, `[]` khi không đặt).

use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=FECO_LAUNCHER_BUILTIN_SERVER");
    println!("cargo::rerun-if-env-changed=FECO_LAUNCHER_BUILTIN_HYDRA");
    println!("cargo::rerun-if-env-changed=FECO_LAUNCHER_BUILTIN_CLIENT_ID");
    println!("cargo::rerun-if-env-changed=FECO_LAUNCHER_BUILTIN_ROOT_FILE");

    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo đặt OUT_DIR"));
    let root = match std::env::var_os("FECO_LAUNCHER_BUILTIN_ROOT_FILE") {
        Some(path) if !path.is_empty() => {
            let path = PathBuf::from(path);
            println!("cargo::rerun-if-changed={}", path.display());
            let bytes = std::fs::read(&path).unwrap_or_else(|e| {
                panic!(
                    "FECO_LAUNCHER_BUILTIN_ROOT_FILE: không đọc được {}: {e}",
                    path.display()
                )
            });
            // Kiểm tra sơ bộ: đúng là root.json của TUF (chữ ký được kiểm khi launcher chạy).
            let text = String::from_utf8_lossy(&bytes);
            assert!(
                text.contains("\"_type\"") && text.contains("\"root\""),
                "FECO_LAUNCHER_BUILTIN_ROOT_FILE: {} không phải root.json của TUF",
                path.display()
            );
            bytes
        }
        _ => Vec::new(),
    };
    let dest = out.join("builtin-root.json");
    std::fs::write(&dest, root)
        .unwrap_or_else(|e| panic!("không ghi được {}: {e}", dest.display()));

    println!("cargo::rerun-if-env-changed=FECO_LAUNCHER_BUNDLED_FILE");
    let bundled = match std::env::var_os("FECO_LAUNCHER_BUNDLED_FILE") {
        Some(path) if !path.is_empty() => {
            let path = PathBuf::from(path);
            println!("cargo::rerun-if-changed={}", path.display());
            std::fs::read(&path).unwrap_or_else(|e| {
                panic!(
                    "FECO_LAUNCHER_BUNDLED_FILE: không đọc được {}: {e}",
                    path.display()
                )
            })
        }
        _ => b"[]".to_vec(),
    };
    let dest = out.join("builtin-bundled.json");
    std::fs::write(&dest, bundled)
        .unwrap_or_else(|e| panic!("không ghi được {}: {e}", dest.display()));
}
