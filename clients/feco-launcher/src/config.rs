//! Cấu hình launcher. Mỗi giá trị lấy theo thứ tự: biến môi trường lúc chạy, giá trị đóng gói sẵn
//! lúc dựng ([`Builtin`], xem `build.rs`), mặc định của máy dev (chỉ bản debug hoặc
//! `FECO_LAUNCHER_DEV=1`). Thiếu cả ba thì báo lỗi.
//!
//! | Biến | Mặc định | Ý nghĩa |
//! |---|---|---|
//! | `FECO_LAUNCHER_CLIENT_ID` | đóng gói sẵn, nếu có | Client ID của launcher trong Hydra |
//! | `FECO_LAUNCHER_SERVER` | đóng gói sẵn; `http://127.0.0.1:8080/` (chỉ bản dev) | veco-server |
//! | `FECO_LAUNCHER_HYDRA` | Hydra đóng gói sẵn, không có thì địa chỉ máy chủ đóng gói sẵn; `http://127.0.0.1:4444/` (chỉ bản dev) | Hydra (OAuth 2.0) |
//! | `FECO_LAUNCHER_DEV` | | `1`: bản release vẫn dùng địa chỉ mặc định của máy dev |
//! | `FECO_LAUNCHER_TUF` | `<máy chủ đóng gói sẵn>/tuf/` | Gốc kho TUF (có `metadata/` và `targets/`): HTTPS, hoặc thư mục cục bộ khi dev |
//! | `FECO_LAUNCHER_TRUSTED_ROOT` | `<TUF>/metadata/1.root.json` nếu là thư mục; root.json đóng gói sẵn | root.json tin cậy |
//! | `FECO_LAUNCHER_DATA_DIR` | thư mục dữ liệu của người dùng | Nơi cài app và lưu trạng thái |
//! | `FECO_LAUNCHER_PLATFORM` | nền tảng của máy | Ví dụ `windows-x64` |

use crate::paths::Paths;
use std::path::PathBuf;
use url::Url;

#[derive(Clone, Debug)]
pub struct Config {
    pub client_id: String,
    pub server: Url,
    pub hydra: Url,
    pub tuf_metadata: Url,
    pub tuf_targets: Url,
    pub trusted_root: TrustedRoot,
    pub data_dir: PathBuf,
    pub platform: String,
}

/// root.json tin cậy, gốc của chuỗi tin cậy TUF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrustedRoot {
    /// Tệp trên máy (`FECO_LAUNCHER_TRUSTED_ROOT`, hoặc kho TUF cục bộ khi dev).
    File(PathBuf),
    /// Nhúng vào chương trình lúc dựng (`FECO_LAUNCHER_BUILTIN_ROOT_FILE`).
    Builtin(&'static [u8]),
}

/// root.json nhúng lúc dựng; rỗng khi bản dựng không đặt `FECO_LAUNCHER_BUILTIN_ROOT_FILE`.
const BUILTIN_ROOT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/builtin-root.json"));

/// Giá trị đóng gói sẵn vào chương trình lúc dựng (task 6.6), để bản phát hành chạy được mà
/// không cần biến môi trường. Biến môi trường lúc chạy vẫn được ưu tiên.
#[derive(Clone, Copy, Debug, Default)]
pub struct Builtin {
    /// Địa chỉ máy chủ; Hydra cùng địa chỉ (trừ khi có `hydra`), kho TUF ở `<máy chủ>/tuf/`.
    pub server: Option<&'static str>,
    /// Địa chỉ Hydra khi khác máy chủ (máy dev: Hydra ở cổng riêng; thay đổi
    /// vietlauncher-dev-download).
    pub hydra: Option<&'static str>,
    pub client_id: Option<&'static str>,
    pub root: Option<&'static [u8]>,
}

impl Builtin {
    /// Giá trị của bản dựng này (`FECO_LAUNCHER_BUILTIN_*` lúc dựng).
    pub fn compiled() -> Self {
        let text = |v: Option<&'static str>| v.map(str::trim).filter(|s| !s.is_empty());
        Self {
            server: text(option_env!("FECO_LAUNCHER_BUILTIN_SERVER")),
            hydra: text(option_env!("FECO_LAUNCHER_BUILTIN_HYDRA")),
            client_id: text(option_env!("FECO_LAUNCHER_BUILTIN_CLIENT_ID")),
            root: (!BUILTIN_ROOT.is_empty()).then_some(BUILTIN_ROOT),
        }
    }
}

/// `windows-x64`, `macos-arm64`, `linux-x64`...
pub fn current_platform() -> String {
    let os = std::env::consts::OS;
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("{os}-{arch}")
}

fn with_slash(mut url: Url) -> Url {
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    url
}

/// Chỉ cho HTTPS; HTTP chỉ khi trỏ vào máy này (dev); `file://` cho kho cục bộ khi dev.
fn check_transport(name: &str, url: &Url) -> Result<(), String> {
    let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    match url.scheme() {
        "https" => Ok(()),
        "http" if local => Ok(()),
        "file" if name == "FECO_LAUNCHER_TUF" => Ok(()),
        _ => Err(format!("{name} phải dùng HTTPS: {url}")),
    }
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::from_vars(|k| std::env::var(k).ok().filter(|v| !v.trim().is_empty()))
    }

    /// Đọc cấu hình; địa chỉ máy chủ và Hydra chỉ có mặc định (máy dev) ở bản debug hoặc khi
    /// `FECO_LAUNCHER_DEV=1`. Giá trị đóng gói sẵn ([`Builtin::compiled`]) dùng khi thiếu biến.
    pub fn from_vars(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let dev = cfg!(debug_assertions) || get("FECO_LAUNCHER_DEV").as_deref() == Some("1");
        Self::from_vars_full(get, dev, Builtin::compiled())
    }

    /// Như [`Config::from_vars`], không có giá trị đóng gói sẵn; `dev_defaults` quyết định có
    /// dùng địa chỉ mặc định của máy dev.
    pub fn from_vars_with(
        get: impl Fn(&str) -> Option<String>,
        dev_defaults: bool,
    ) -> Result<Self, String> {
        Self::from_vars_full(get, dev_defaults, Builtin::default())
    }

    /// Đọc cấu hình theo thứ tự: biến môi trường, `builtin`, mặc định máy dev (`dev_defaults`).
    pub fn from_vars_full(
        get: impl Fn(&str) -> Option<String>,
        dev_defaults: bool,
        builtin: Builtin,
    ) -> Result<Self, String> {
        // Địa chỉ đóng gói sẵn cho một biến: Hydra đóng gói riêng hoặc cùng địa chỉ máy chủ, kho TUF
        // ở `<máy chủ>/tuf/`.
        let builtin_url = |name: &str| -> Option<String> {
            if name == "FECO_LAUNCHER_HYDRA" {
                if let Some(hydra) = builtin.hydra {
                    return Some(hydra.to_owned());
                }
            }
            let server = builtin.server?;
            Some(match name {
                "FECO_LAUNCHER_TUF" => format!("{}/tuf/", server.trim_end_matches('/')),
                _ => server.to_owned(),
            })
        };
        let url = |name: &str, default: &str| -> Result<Url, String> {
            let raw = match get(name).or_else(|| builtin_url(name)) {
                Some(raw) => raw,
                None if dev_defaults => default.to_owned(),
                // Bản phát hành không được lặng lẽ trỏ vào máy này.
                None => return Err(format!("thiếu {name} (bản phát hành phải cấu hình địa chỉ này; máy dev đặt FECO_LAUNCHER_DEV=1 để dùng {default})")),
            };
            let url = Url::parse(&raw).map_err(|e| format!("{name} không hợp lệ: {e}"))?;
            check_transport(name, &url)?;
            Ok(with_slash(url))
        };
        let client_id = get("FECO_LAUNCHER_CLIENT_ID")
            .or_else(|| builtin.client_id.map(str::to_owned))
            .ok_or("thiếu FECO_LAUNCHER_CLIENT_ID (client ID của launcher trong Hydra)")?;
        let tuf_raw = get("FECO_LAUNCHER_TUF")
            .or_else(|| builtin_url("FECO_LAUNCHER_TUF"))
            .ok_or("thiếu FECO_LAUNCHER_TUF (địa chỉ hoặc thư mục kho TUF)")?;
        let (tuf, local_dir) = match Url::parse(&tuf_raw) {
            Ok(u) if u.scheme().len() > 1 => (with_slash(u), None),
            // Không phải URL (kể cả "C:\..."): coi là thư mục cục bộ.
            _ => {
                let dir = std::path::absolute(&tuf_raw)
                    .map_err(|e| format!("FECO_LAUNCHER_TUF không hợp lệ: {e}"))?;
                let u = Url::from_directory_path(&dir)
                    .map_err(|()| format!("FECO_LAUNCHER_TUF không hợp lệ: {}", dir.display()))?;
                (u, Some(dir))
            }
        };
        check_transport("FECO_LAUNCHER_TUF", &tuf)?;
        let trusted_root = match (get("FECO_LAUNCHER_TRUSTED_ROOT"), &local_dir, builtin.root) {
            (Some(p), _, _) => TrustedRoot::File(PathBuf::from(p)),
            (None, Some(dir), _) => TrustedRoot::File(dir.join("metadata").join("1.root.json")),
            (None, None, Some(root)) => TrustedRoot::Builtin(root),
            (None, None, None) => {
                return Err("thiếu FECO_LAUNCHER_TRUSTED_ROOT (root.json đi kèm bộ cài)".into())
            }
        };
        let data_dir = match get("FECO_LAUNCHER_DATA_DIR") {
            Some(p) => PathBuf::from(p),
            None => {
                Paths::default_root().ok_or("không xác định được thư mục dữ liệu người dùng")?
            }
        };
        Ok(Self {
            client_id,
            server: url("FECO_LAUNCHER_SERVER", "http://127.0.0.1:8080/")?,
            hydra: url("FECO_LAUNCHER_HYDRA", "http://127.0.0.1:4444/")?,
            tuf_metadata: tuf.join("metadata/").map_err(|e| e.to_string())?,
            tuf_targets: tuf.join("targets/").map_err(|e| e.to_string())?,
            trusted_root,
            data_dir,
            platform: get("FECO_LAUNCHER_PLATFORM").unwrap_or_else(current_platform),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn config(vars: &[(&str, &str)]) -> Result<Config, String> {
        let map: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_vars(|k| map.get(k).cloned())
    }

    #[test]
    fn https_required_except_local_dev() {
        let ok = config(&[
            ("FECO_LAUNCHER_CLIENT_ID", "launcher"),
            ("FECO_LAUNCHER_TUF", "https://dl.f-eco.example/tuf"),
            ("FECO_LAUNCHER_TRUSTED_ROOT", "root.json"),
            ("FECO_LAUNCHER_DATA_DIR", "data"),
            ("FECO_LAUNCHER_SERVER", "https://id.f-eco.example"),
            ("FECO_LAUNCHER_HYDRA", "https://auth.f-eco.example"),
        ])
        .unwrap();
        assert_eq!(
            ok.tuf_metadata.as_str(),
            "https://dl.f-eco.example/tuf/metadata/"
        );
        assert_eq!(
            ok.tuf_targets.as_str(),
            "https://dl.f-eco.example/tuf/targets/"
        );
        assert_eq!(ok.server.as_str(), "https://id.f-eco.example/");

        let err = config(&[
            ("FECO_LAUNCHER_CLIENT_ID", "launcher"),
            ("FECO_LAUNCHER_TUF", "http://dl.f-eco.example/tuf"),
            ("FECO_LAUNCHER_TRUSTED_ROOT", "root.json"),
        ])
        .unwrap_err();
        assert!(err.contains("HTTPS"), "{err}");
        let err = config(&[
            ("FECO_LAUNCHER_CLIENT_ID", "launcher"),
            ("FECO_LAUNCHER_TUF", "https://dl.f-eco.example/tuf"),
            ("FECO_LAUNCHER_TRUSTED_ROOT", "root.json"),
            ("FECO_LAUNCHER_SERVER", "http://id.f-eco.example"),
        ])
        .unwrap_err();
        assert!(err.contains("FECO_LAUNCHER_SERVER"), "{err}");
    }

    /// Bản phát hành không có địa chỉ mặc định trỏ vào máy này: thiếu biến thì báo lỗi rõ ràng.
    #[test]
    fn release_build_needs_server_and_hydra() {
        let base = [
            ("FECO_LAUNCHER_CLIENT_ID", "launcher"),
            ("FECO_LAUNCHER_TUF", "https://dl.f-eco.example/tuf"),
            ("FECO_LAUNCHER_TRUSTED_ROOT", "root.json"),
            ("FECO_LAUNCHER_DATA_DIR", "data"),
        ];
        let release = |extra: &[(&str, &str)]| {
            let map: HashMap<String, String> = base
                .iter()
                .chain(extra)
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            Config::from_vars_with(|k| map.get(k).cloned(), false)
        };
        let err = release(&[]).unwrap_err();
        assert!(err.contains("thiếu FECO_LAUNCHER_SERVER"), "{err}");
        let err = release(&[("FECO_LAUNCHER_SERVER", "https://id.f-eco.example")]).unwrap_err();
        assert!(err.contains("thiếu FECO_LAUNCHER_HYDRA"), "{err}");
        let ok = release(&[
            ("FECO_LAUNCHER_SERVER", "https://id.f-eco.example"),
            ("FECO_LAUNCHER_HYDRA", "https://auth.f-eco.example"),
        ])
        .unwrap();
        assert_eq!(ok.hydra.as_str(), "https://auth.f-eco.example/");
        // Bản dev (hoặc FECO_LAUNCHER_DEV=1) giữ mặc định của máy dev.
        let dev = Config::from_vars_with(
            |k| {
                base.iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| v.to_string())
            },
            true,
        )
        .unwrap();
        assert_eq!(dev.server.as_str(), "http://127.0.0.1:8080/");
    }

    #[test]
    fn local_directory_for_dev() {
        let dir = std::env::temp_dir().join("feco-tuf-repo");
        let c = config(&[
            ("FECO_LAUNCHER_CLIENT_ID", "launcher"),
            ("FECO_LAUNCHER_TUF", dir.to_str().unwrap()),
            ("FECO_LAUNCHER_DATA_DIR", "data"),
        ])
        .unwrap();
        assert_eq!(c.tuf_metadata.scheme(), "file");
        let TrustedRoot::File(root) = &c.trusted_root else {
            panic!(
                "kho cục bộ phải dùng root.json trong kho: {:?}",
                c.trusted_root
            );
        };
        assert!(root.ends_with("metadata/1.root.json") || root.ends_with("metadata\\1.root.json"));
        assert!(!current_platform().is_empty());
    }

    const ROOT: &[u8] = br#"{"signed":{"_type":"root"}}"#;

    fn built_in() -> Builtin {
        Builtin {
            server: Some("https://vietsoft.example"),
            hydra: None,
            client_id: Some("launcher-built-in"),
            root: Some(ROOT),
        }
    }

    /// Scenario "Bản tải từ web máy dev chạy được ngay" (thay đổi vietlauncher-dev-download): bản
    /// dựng cho máy dev đóng gói sẵn máy chủ `127.0.0.1:8080` và Hydra ở cổng riêng; không cần biến
    /// môi trường nào.
    #[test]
    fn dev_built_in_values_with_separate_hydra() {
        let builtin = Builtin {
            server: Some("http://127.0.0.1:8080/"),
            hydra: Some("http://127.0.0.1:4444/"),
            ..built_in()
        };
        let c = Config::from_vars_full(
            |k| (k == "FECO_LAUNCHER_DATA_DIR").then(|| "data".to_owned()),
            false,
            builtin,
        )
        .unwrap();
        assert_eq!(c.client_id, "launcher-built-in");
        assert_eq!(c.server.as_str(), "http://127.0.0.1:8080/");
        assert_eq!(c.hydra.as_str(), "http://127.0.0.1:4444/");
        assert_eq!(
            c.tuf_metadata.as_str(),
            "http://127.0.0.1:8080/tuf/metadata/"
        );
        assert_eq!(c.trusted_root, TrustedRoot::Builtin(ROOT));
    }

    /// Hydra đóng gói sẵn cũng phải là HTTPS khi không trỏ vào máy này.
    #[test]
    fn built_in_hydra_must_use_https() {
        let builtin = Builtin {
            hydra: Some("http://auth.vietsoft.example"),
            ..built_in()
        };
        let err = Config::from_vars_full(
            |k| (k == "FECO_LAUNCHER_DATA_DIR").then(|| "data".to_owned()),
            false,
            builtin,
        )
        .unwrap_err();
        assert!(
            err.contains("FECO_LAUNCHER_HYDRA") && err.contains("HTTPS"),
            "{err}"
        );
    }

    /// Bản phát hành có cấu hình đóng gói sẵn chạy được không cần biến môi trường (task 6.6):
    /// Hydra cùng địa chỉ máy chủ, kho TUF ở `<máy chủ>/tuf/`, root.json nhúng sẵn.
    #[test]
    fn built_in_values_need_no_environment() {
        let c = Config::from_vars_full(
            |k| (k == "FECO_LAUNCHER_DATA_DIR").then(|| "data".to_owned()),
            false,
            built_in(),
        )
        .unwrap();
        assert_eq!(c.client_id, "launcher-built-in");
        assert_eq!(c.server.as_str(), "https://vietsoft.example/");
        assert_eq!(c.hydra.as_str(), "https://vietsoft.example/");
        assert_eq!(
            c.tuf_metadata.as_str(),
            "https://vietsoft.example/tuf/metadata/"
        );
        assert_eq!(
            c.tuf_targets.as_str(),
            "https://vietsoft.example/tuf/targets/"
        );
        assert_eq!(c.trusted_root, TrustedRoot::Builtin(ROOT));
    }

    /// Biến môi trường lúc chạy thắng giá trị đóng gói sẵn (thử với máy chủ khác).
    #[test]
    fn environment_overrides_built_in_values() {
        let vars: HashMap<&str, &str> = [
            ("FECO_LAUNCHER_DATA_DIR", "data"),
            ("FECO_LAUNCHER_CLIENT_ID", "other-client"),
            ("FECO_LAUNCHER_SERVER", "https://other.example"),
            ("FECO_LAUNCHER_TRUSTED_ROOT", "root.json"),
        ]
        .into_iter()
        .collect();
        let c = Config::from_vars_full(|k| vars.get(k).map(|v| v.to_string()), false, built_in())
            .unwrap();
        assert_eq!(c.client_id, "other-client");
        assert_eq!(c.server.as_str(), "https://other.example/");
        // Biến không đặt vẫn lấy giá trị đóng gói sẵn.
        assert_eq!(c.hydra.as_str(), "https://vietsoft.example/");
        assert_eq!(
            c.trusted_root,
            TrustedRoot::File(PathBuf::from("root.json"))
        );
    }

    /// Địa chỉ đóng gói sẵn cũng phải là HTTPS.
    #[test]
    fn built_in_server_must_use_https() {
        let builtin = Builtin {
            server: Some("http://vietsoft.example"),
            ..built_in()
        };
        let err = Config::from_vars_full(
            |k| (k == "FECO_LAUNCHER_DATA_DIR").then(|| "data".to_owned()),
            false,
            builtin,
        )
        .unwrap_err();
        assert!(err.contains("HTTPS"), "{err}");
    }
}
