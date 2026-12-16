//! Giấy phép cài theo máy (thay đổi vnd-prices-and-device-licenses, design D3, D4).
//!
//! - [`machine_id`]: mã máy ổn định do hệ điều hành cấp (Windows `MachineGuid`, Linux
//!   `/etc/machine-id`, macOS `IOPlatformUUID`), băm SHA-256 rồi lấy 32 ký tự hex đầu. Không đọc
//!   được thì báo lỗi, không bao giờ thay bằng mã ngẫu nhiên (mã ngẫu nhiên đi theo thư mục dữ liệu
//!   khi bị chép sang máy khác).
//! - [`InstallLicense`]: giấy phép máy chủ ký Ed25519 cho (người dùng, app, máy). VietLauncher chỉ
//!   cập nhật và mở app khi giấy phép đúng chữ ký, đúng app, đúng máy này.

use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// Băm mã máy thô thành mã máy gửi lên máy chủ (không lộ mã gốc của hệ điều hành).
pub fn device_from_raw(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let digest = Sha256::digest(format!("feco-device-v1:{}", raw.to_ascii_lowercase()));
    Some(hex::encode(digest)[..32].to_owned())
}

/// Mã máy này (32 ký tự hex).
pub fn machine_id() -> Result<String, String> {
    let raw = raw_machine_id()?;
    device_from_raw(&raw).ok_or_else(|| "mã máy rỗng".to_owned())
}

#[cfg(windows)]
fn raw_machine_id() -> Result<String, String> {
    // Đọc bằng `reg query` (có sẵn trên mọi Windows) để không thêm thư viện registry.
    let out = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\SOFTWARE\Microsoft\Cryptography",
            "/v",
            "MachineGuid",
        ])
        .output()
        .map_err(|e| format!("không chạy được reg: {e}"))?;
    parse_reg_query(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| "không đọc được MachineGuid".to_owned())
}

#[cfg(target_os = "macos")]
fn raw_machine_id() -> Result<String, String> {
    let out = std::process::Command::new("ioreg")
        .args(["-rd1", "-c", "IOPlatformExpertDevice"])
        .output()
        .map_err(|e| format!("không chạy được ioreg: {e}"))?;
    parse_ioreg(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| "không đọc được IOPlatformUUID".to_owned())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn raw_machine_id() -> Result<String, String> {
    for p in ["/etc/machine-id", "/var/lib/dbus/machine-id"] {
        if let Ok(s) = std::fs::read_to_string(p) {
            if !s.trim().is_empty() {
                return Ok(s.trim().to_owned());
            }
        }
    }
    Err("không đọc được /etc/machine-id".to_owned())
}

/// Giá trị `MachineGuid` trong kết quả của `reg query`.
pub fn parse_reg_query(out: &str) -> Option<String> {
    out.lines()
        .find(|l| l.trim_start().starts_with("MachineGuid"))
        .and_then(|l| l.split_whitespace().last())
        .map(str::to_owned)
}

/// Giá trị `IOPlatformUUID` trong kết quả của `ioreg`.
pub fn parse_ioreg(out: &str) -> Option<String> {
    out.lines()
        .find(|l| l.contains("\"IOPlatformUUID\""))
        .and_then(|l| l.split('"').nth(3))
        .map(str::to_owned)
}

/// Tên máy hiện trên trang "Máy đã cài" của web.
pub fn machine_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default()
        .chars()
        .take(100)
        .collect()
}

/// Giấy phép cài như máy chủ cấp (`POST /v1/licenses`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallLicense {
    /// JSON (base64url) gồm `v`, `sub`, `app`, `device`, `issued_at`.
    pub license: String,
    /// Chữ ký Ed25519 (base64url) trên bản giải mã của `license`.
    pub signature: String,
}

/// Nội dung đã kiểm tra của một giấy phép.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub app: String,
    pub device: String,
}

impl InstallLicense {
    /// Nội dung của giấy phép nếu chữ ký đúng với khóa công khai `key` (base64url).
    pub fn claims(&self, key: &str) -> Option<Claims> {
        let key = B64.decode(key).ok()?;
        let body = B64.decode(&self.license).ok()?;
        let sig = B64.decode(&self.signature).ok()?;
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
            .verify(&body, &sig)
            .ok()?;
        serde_json::from_slice(&body).ok()
    }

    /// Giấy phép có chữ ký đúng, cho đúng `app` trên đúng máy `device`.
    pub fn valid_for(&self, key: &str, app: &str, device: &str) -> bool {
        self.claims(key)
            .is_some_and(|c| c.app == app && c.device == device)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn signed(kp: &Ed25519KeyPair, app: &str, device: &str) -> InstallLicense {
        let body =
            serde_json::json!({"v": 1, "sub": "u", "app": app, "device": device, "issued_at": 1})
                .to_string();
        InstallLicense {
            license: B64.encode(body.as_bytes()),
            signature: B64.encode(kp.sign(body.as_bytes()).as_ref()),
        }
    }

    #[test]
    fn license_only_valid_on_its_machine_and_app() {
        let kp = Ed25519KeyPair::from_seed_unchecked(&[3u8; 32]).unwrap();
        let key = B64.encode(kp.public_key().as_ref());
        let a = "0123456789abcdef0123456789abcdef";
        let b = "fedcba9876543210fedcba9876543210";
        let lic = signed(&kp, "so-tay", a);
        assert!(lic.valid_for(&key, "so-tay", a));
        assert!(!lic.valid_for(&key, "so-tay", b), "máy khác");
        assert!(!lic.valid_for(&key, "app-khac", a), "app khác");
        // Khóa khác (giấy phép giả) không hợp lệ.
        let other = Ed25519KeyPair::from_seed_unchecked(&[4u8; 32]).unwrap();
        assert!(!signed(&other, "so-tay", a).valid_for(&key, "so-tay", a));
        // Sửa nội dung (đổi máy) làm hỏng chữ ký.
        let tampered = InstallLicense {
            license: B64.encode(
                String::from_utf8(B64.decode(&lic.license).unwrap())
                    .unwrap()
                    .replace(a, b),
            ),
            ..lic.clone()
        };
        assert!(!tampered.valid_for(&key, "so-tay", b));
    }

    #[test]
    fn machine_id_parsing_and_hashing() {
        let reg = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Cryptography\r\n    MachineGuid    REG_SZ    6f1c2e1a-1111-2222-3333-444455556666\r\n\r\n";
        assert_eq!(
            parse_reg_query(reg).as_deref(),
            Some("6f1c2e1a-1111-2222-3333-444455556666")
        );
        let io = "+-o J314sAP  <class IOPlatformExpertDevice>\n    {\n      \"IOPlatformUUID\" = \"A1B2C3D4-0000-1111-2222-333344445555\"\n    }";
        assert_eq!(
            parse_ioreg(io).as_deref(),
            Some("A1B2C3D4-0000-1111-2222-333344445555")
        );
        let d = device_from_raw("6F1C2E1A-1111-2222-3333-444455556666").unwrap();
        assert_eq!(d.len(), 32);
        assert!(d
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        // Ổn định, không phân biệt hoa thường; mã khác cho kết quả khác.
        assert_eq!(
            device_from_raw("6f1c2e1a-1111-2222-3333-444455556666").unwrap(),
            d
        );
        assert_ne!(device_from_raw("other").unwrap(), d);
        assert_eq!(device_from_raw("  "), None);
    }

    #[test]
    fn this_machine_has_an_id() {
        // Máy chạy kiểm thử (Windows, Linux, macOS) phải đọc được mã máy, và đọc lại cho cùng kết quả.
        let a = machine_id().expect("đọc được mã máy");
        assert_eq!(machine_id().unwrap(), a);
    }
}
