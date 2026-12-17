//! AI tại chỗ (spec `local-ai`, "AI tại chỗ trong VietLauncher"; design D3, D4).
//!
//! - Runtime (`llama-server` của llama.cpp, dựng từ mã nguồn ghim) và mô hình mặc định là gói
//!   [`APP_ID`] ("Local AI") trong kho TUF, cài như app khác (chữ ký, hash, độ dài). Gói có
//!   `local-ai.json` mô tả runtime và các mô hình.
//! - Mô hình khác là gói riêng tên `veco-local-ai-<mô hình>` ([`MODEL_APP_PREFIX`]): người dùng chỉ
//!   tải mô hình mình chọn. Gói mô hình có `local-ai.json` không có runtime (thay đổi
//!   `local-ai-model-choice`).
//! - Người dùng chọn mô hình trong Cài đặt ([`LocalAi::set_preferred`]); để "Tự động" hoặc mô hình
//!   đã chọn không chạy được trên máy thì chọn theo phần cứng ([`pick_model`]). Máy không đủ cho
//!   mô hình nào thì không có AI tại chỗ.
//! - Runtime chỉ nghe ở `127.0.0.1`, cổng ngẫu nhiên, khóa ngẫu nhiên do launcher giữ; chạy khi
//!   có app gọi và tắt sau [`IDLE_STOP`] rảnh.
//! - Mỗi lần mở app có khóa riêng (`FECO_AI_KEY`); proxy của launcher kiểm khóa rồi mới chuyển
//!   yêu cầu tới runtime, nên app không biết khóa của runtime và không dùng được khóa của app khác.
//! - Không lưu câu hỏi hay câu trả lời; chỉ đếm số lượt theo app trong bộ nhớ.

use crate::events::EventLog;
use axum::{
    body::{Body, Bytes},
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sha2::Digest;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Mã app của gói AI tại chỗ ("Local AI": runtime và mô hình mặc định) trong kho TUF.
pub const APP_ID: &str = "veco-local-ai";
/// Tiền tố mã app của gói mô hình thêm cho Local AI.
pub const MODEL_APP_PREFIX: &str = "veco-local-ai-";

/// Gói của Local AI (runtime hoặc mô hình): không mở như app.
pub fn is_package(app: &str) -> bool {
    app == APP_ID || app.starts_with(MODEL_APP_PREFIX)
}
/// Tệp mô tả trong gói.
pub const BUNDLE_FILE: &str = "local-ai.json";
/// Tắt runtime sau khoảng rảnh này.
pub const IDLE_STOP: Duration = Duration::from_secs(10 * 60);
const START_TIMEOUT: Duration = Duration::from_secs(180);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(600);

/// Mô tả gói AI tại chỗ (`local-ai.json`).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Bundle {
    /// File chạy của runtime, tương đối với thư mục gói. Gói mô hình không có runtime.
    #[serde(default)]
    pub runtime: Option<String>,
    pub models: Vec<ModelSpec>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct ModelSpec {
    /// Tên mô hình báo cho app (ví dụ `qwen3.5-9b`).
    pub id: String,
    /// Tên hiển thị.
    pub name: String,
    /// File GGUF, tương đối với thư mục gói.
    pub file: String,
    pub license: String,
    /// RAM tối thiểu (GB) khi chạy bằng CPU.
    pub min_ram_gb: u32,
    /// VRAM tối thiểu (GB); 0 = chạy được không cần GPU.
    #[serde(default)]
    pub min_vram_gb: u32,
    #[serde(default = "default_context")]
    pub context: u32,
}

fn default_context() -> u32 {
    8192
}

impl Bundle {
    pub fn read(dir: &Path) -> Result<Self, String> {
        let path = dir.join(BUNDLE_FILE);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("không đọc được {}: {e}", path.display()))?;
        let b: Bundle =
            serde_json::from_str(&text).map_err(|e| format!("{BUNDLE_FILE} sai: {e}"))?;
        for rel in b.runtime.iter().chain(b.models.iter().map(|m| &m.file)) {
            if !safe_relative(rel) {
                return Err(format!(
                    "đường dẫn không an toàn trong {BUNDLE_FILE}: {rel}"
                ));
            }
        }
        if b.models.iter().any(|m| !valid_id(&m.id)) {
            return Err(format!("tên mô hình không hợp lệ trong {BUNDLE_FILE}"));
        }
        Ok(b)
    }
}

fn safe_relative(p: &str) -> bool {
    let path = Path::new(p);
    // `C:/...` là đường dẫn tương đối trên Unix: chặn dấu hai chấm trên mọi hệ.
    !p.is_empty()
        && !p.contains(':')
        && path.is_relative()
        && path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// Phần cứng của máy (GB, làm tròn xuống).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hardware {
    pub ram_gb: u32,
    pub vram_gb: u32,
}

/// Máy chạy được mô hình: cần GPU thì đủ VRAM, không cần GPU thì đủ RAM.
pub fn fits(m: &ModelSpec, hw: Hardware) -> bool {
    if m.min_vram_gb > 0 {
        hw.vram_gb >= m.min_vram_gb && hw.ram_gb >= m.min_ram_gb.min(16)
    } else {
        hw.ram_gb >= m.min_ram_gb
    }
}

/// Mô hình lớn nhất máy chạy được; bằng nhau thì lấy mô hình đứng trước (mô hình mặc định của gói
/// Local AI đứng đầu). `None`: máy không đủ cho mô hình nào.
pub fn pick_model(models: &[ModelSpec], hw: Hardware) -> Option<&ModelSpec> {
    models
        .iter()
        .filter(|m| fits(m, hw))
        .fold(None, |best: Option<&ModelSpec>, m| match best {
            Some(b) if (b.min_vram_gb, b.min_ram_gb) >= (m.min_vram_gb, m.min_ram_gb) => Some(b),
            _ => Some(m),
        })
}

/// Một mô hình đã cài, cho danh sách chọn trong Cài đặt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelChoice {
    pub id: String,
    pub name: String,
    pub license: String,
    pub min_ram_gb: u32,
    pub min_vram_gb: u32,
    /// Máy này chạy được.
    pub fits: bool,
}

/// Đọc RAM và VRAM của máy. VRAM đọc bằng `nvidia-smi` khi có (không có thì 0); máy Apple dùng
/// bộ nhớ chung nên VRAM tính bằng 3/4 RAM.
pub fn detect_hardware() -> Hardware {
    let ram_gb = total_ram_bytes().map_or(0, |b| (b >> 30) as u32);
    let vram_gb = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        ram_gb * 3 / 4
    } else {
        nvidia_vram_mib().map_or(0, |m| m / 1024)
    };
    Hardware { ram_gb, vram_gb }
}

/// Windows: đọc qua CIM (không dùng `unsafe`); chạy một lần khi mở launcher, ngoài luồng giao diện.
#[cfg(windows)]
fn total_ram_bytes() -> Option<u64> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

#[cfg(target_os = "linux")]
fn total_ram_bytes() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb: u64 = text
        .lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))?
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;
    Some(kb * 1024)
}

#[cfg(target_os = "macos")]
fn total_ram_bytes() -> Option<u64> {
    let out = std::process::Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn total_ram_bytes() -> Option<u64> {
    None
}

fn nvidia_vram_mib() -> Option<u32> {
    let mut cmd = std::process::Command::new("nvidia-smi");
    cmd.args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    parse_vram(&String::from_utf8_lossy(&out.stdout))
}

/// VRAM lớn nhất trong các GPU `nvidia-smi` liệt kê (MiB).
pub fn parse_vram(text: &str) -> Option<u32> {
    text.lines()
        .filter_map(|l| l.trim().parse::<u32>().ok())
        .max()
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Trạng thái hiện trong Cài đặt.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// Người dùng tắt AI tại chỗ.
    Off,
    /// Chưa cài gói [`APP_ID`].
    #[default]
    NotInstalled,
    /// Máy không đủ cho mô hình nào trong gói.
    TooWeak(Hardware),
    /// Sẵn sàng; runtime chạy khi có app gọi.
    Ready {
        model: String,
    },
    Starting {
        model: String,
    },
    Running {
        model: String,
    },
    Failed(String),
}

/// Mô hình sẽ chạy: thư mục và file chạy của runtime, thư mục gói chứa mô hình.
struct Chosen {
    runtime_dir: PathBuf,
    runtime: String,
    model_dir: PathBuf,
    model: ModelSpec,
}

struct Runtime {
    child: tokio::process::Child,
    base: String,
    key: String,
    model: String,
}

struct Inner {
    enabled: AtomicBool,
    hardware: Mutex<Hardware>,
    /// Gói Local AI đã cài (runtime) và các gói mô hình: thư mục và mô tả. Gói Local AI đứng đầu.
    bundles: Mutex<Vec<(PathBuf, Bundle)>>,
    /// Mô hình người dùng chọn; `None` = tự động theo phần cứng.
    preferred: Mutex<Option<String>>,
    /// Thư mục chạy (tệp khóa của runtime).
    run_dir: PathBuf,
    runtime: tokio::sync::Mutex<Option<Runtime>>,
    status: Mutex<Status>,
    /// SHA-256 của khóa → mã app.
    keys: Mutex<HashMap<String, String>>,
    usage: Mutex<HashMap<String, u64>>,
    last_used: Mutex<Instant>,
    in_flight: AtomicUsize,
    http: reqwest::Client,
    events: EventLog,
}

/// AI tại chỗ của launcher (rẻ để clone).
#[derive(Clone)]
pub struct LocalAi {
    inner: Arc<Inner>,
}

fn hash(key: &str) -> String {
    hex::encode(sha2::Sha256::digest(key.as_bytes()))
}

fn error(status: StatusCode, code: &str, en: &str, vi: &str) -> Response {
    let mut res = (
        status,
        Json(json!({ "error": code, "message": en, "message_vi": vi })),
    )
        .into_response();
    if status == StatusCode::SERVICE_UNAVAILABLE {
        res.headers_mut()
            .insert(header::RETRY_AFTER, header::HeaderValue::from_static("5"));
    }
    res
}

fn busy(en: &str, vi: &str) -> Response {
    error(StatusCode::SERVICE_UNAVAILABLE, "ai_busy", en, vi)
}

impl LocalAi {
    pub fn new(run_dir: PathBuf, hardware: Hardware, enabled: bool, events: EventLog) -> Self {
        Self {
            inner: Arc::new(Inner {
                enabled: AtomicBool::new(enabled),
                hardware: Mutex::new(hardware),
                bundles: Mutex::new(Vec::new()),
                preferred: Mutex::new(None),
                run_dir,
                runtime: tokio::sync::Mutex::new(None),
                status: Mutex::new(if enabled {
                    Status::NotInstalled
                } else {
                    Status::Off
                }),
                keys: Mutex::new(HashMap::new()),
                usage: Mutex::new(HashMap::new()),
                last_used: Mutex::new(Instant::now()),
                in_flight: AtomicUsize::new(0),
                http: reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
                    .expect("tạo HTTP client"),
                events,
            }),
        }
    }

    pub fn hardware(&self) -> Hardware {
        *self.inner.hardware.lock().expect("khóa AI")
    }

    /// Đặt phần cứng đã đọc (đọc ngoài luồng giao diện sau khi mở launcher).
    pub fn set_hardware(&self, hw: Hardware) {
        *self.inner.hardware.lock().expect("khóa AI") = hw;
        self.refresh_status();
    }

    pub fn status(&self) -> Status {
        self.inner.status.lock().expect("khóa AI").clone()
    }

    fn set_status(&self, s: Status) {
        *self.inner.status.lock().expect("khóa AI") = s;
    }

    /// Số lượt theo app từ khi mở launcher.
    pub fn usage(&self) -> Vec<(String, u64)> {
        let mut v: Vec<_> = self
            .inner
            .usage
            .lock()
            .expect("khóa AI")
            .iter()
            .map(|(k, n)| (k.clone(), *n))
            .collect();
        v.sort();
        v
    }

    /// Mọi mô hình đã cài (mỗi mã một lần, gói Local AI trước) cùng thư mục gói chứa nó.
    fn installed_models(&self) -> Vec<(PathBuf, ModelSpec)> {
        let guard = self.inner.bundles.lock().expect("khóa AI");
        let mut out: Vec<(PathBuf, ModelSpec)> = Vec::new();
        for (dir, b) in guard.iter() {
            for m in &b.models {
                if !out.iter().any(|(_, o)| o.id == m.id) {
                    out.push((dir.clone(), m.clone()));
                }
            }
        }
        out
    }

    /// Mô hình đã cài cho danh sách chọn trong Cài đặt.
    pub fn models(&self) -> Vec<ModelChoice> {
        let hw = self.hardware();
        self.installed_models()
            .into_iter()
            .map(|(_, m)| ModelChoice {
                fits: fits(&m, hw),
                id: m.id,
                name: m.name,
                license: m.license,
                min_ram_gb: m.min_ram_gb,
                min_vram_gb: m.min_vram_gb,
            })
            .collect()
    }

    /// Mô hình người dùng chọn (`None` = tự động).
    pub fn preferred(&self) -> Option<String> {
        self.inner.preferred.lock().expect("khóa AI").clone()
    }

    /// Đặt mô hình người dùng chọn; `None` hoặc chuỗi rỗng = tự động theo phần cứng. Runtime đang
    /// chạy mô hình khác thì tắt, lượt sau chạy mô hình mới.
    pub fn set_preferred(&self, model: Option<String>) {
        let model = model.filter(|m| !m.is_empty());
        let before = self.chosen().ok().map(|c| c.model.id);
        *self.inner.preferred.lock().expect("khóa AI") = model;
        let after = self.chosen().ok().map(|c| c.model.id);
        if before != after {
            self.restart_later();
        }
        self.refresh_status();
    }

    /// Mô hình sẽ dùng nếu bật: gói Local AI đã cài, máy đủ mạnh, có đủ tệp. Mô hình người dùng
    /// chọn được dùng khi đã cài và máy chạy được; không thì chọn theo phần cứng.
    fn chosen(&self) -> Result<Chosen, Status> {
        if !self.inner.enabled.load(Ordering::SeqCst) {
            return Err(Status::Off);
        }
        let (runtime_dir, runtime) = {
            let guard = self.inner.bundles.lock().expect("khóa AI");
            let Some((dir, rt)) = guard
                .iter()
                .find_map(|(d, b)| b.runtime.as_ref().map(|r| (d.clone(), r.clone())))
            else {
                return Err(Status::NotInstalled);
            };
            (dir, rt)
        };
        let hw = self.hardware();
        let models = self.installed_models();
        let preferred = self.preferred();
        let pick = preferred
            .as_deref()
            .and_then(|id| models.iter().find(|(_, m)| m.id == id && fits(m, hw)))
            .or_else(|| {
                let specs: Vec<ModelSpec> = models.iter().map(|(_, m)| m.clone()).collect();
                let id = pick_model(&specs, hw)?.id.clone();
                models.iter().find(|(_, m)| m.id == id)
            });
        let Some((model_dir, model)) = pick.cloned() else {
            return Err(Status::TooWeak(hw));
        };
        if !runtime_dir.join(&runtime).is_file() || !model_dir.join(&model.file).is_file() {
            return Err(Status::Failed(
                "gói AI tại chỗ thiếu tệp, hãy cài lại".into(),
            ));
        }
        Ok(Chosen {
            runtime_dir,
            runtime,
            model_dir,
            model,
        })
    }

    fn refresh_status(&self) {
        let running = matches!(
            self.status(),
            Status::Running { .. } | Status::Starting { .. }
        );
        if running {
            return;
        }
        self.set_status(match self.chosen() {
            Ok(c) => Status::Ready {
                model: c.model.name,
            },
            Err(s) => s,
        });
    }

    /// Tắt runtime đang chạy (nếu có), ngoài luồng gọi.
    fn restart_later(&self) {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let me = self.clone();
            handle.spawn(async move { me.stop().await });
        }
    }

    /// Đặt gói Local AI đã cài (thư mục phiên bản hiện tại của [`APP_ID`]) hoặc `None` khi chưa
    /// cài, bị gỡ hay bị thu hồi, không có gói mô hình thêm.
    pub fn set_bundle(&self, dir: Option<PathBuf>) {
        self.set_bundles(dir, Vec::new());
    }

    /// Đặt gói Local AI và các gói mô hình đã cài (thư mục phiên bản hiện tại).
    pub fn set_bundles(&self, main: Option<PathBuf>, models: Vec<PathBuf>) {
        let parsed: Vec<(PathBuf, Bundle)> = main
            .into_iter()
            .chain(models)
            .filter_map(|d| match Bundle::read(&d) {
                Ok(b) => Some((d, b)),
                Err(e) => {
                    eprintln!("AI tại chỗ: {e}");
                    None
                }
            })
            .collect();
        let before = self
            .chosen()
            .ok()
            .map(|c| (c.runtime_dir, c.model_dir, c.model.id));
        let changed = *self.inner.bundles.lock().expect("khóa AI") != parsed;
        *self.inner.bundles.lock().expect("khóa AI") = parsed;
        let after = self
            .chosen()
            .ok()
            .map(|c| (c.runtime_dir, c.model_dir, c.model.id));
        if changed && before != after {
            self.restart_later();
        }
        self.refresh_status();
    }

    pub fn set_enabled(&self, on: bool) {
        if self.inner.enabled.swap(on, Ordering::SeqCst) == on {
            return;
        }
        if !on {
            let me = self.clone();
            tokio::spawn(async move { me.stop().await });
            self.set_status(Status::Off);
        } else {
            self.set_status(Status::NotInstalled);
            self.refresh_status();
        }
    }

    /// Người dùng chọn chạy AI trên máy này (thay đổi ai-cloud-or-local).
    pub fn is_enabled(&self) -> bool {
        self.inner.enabled.load(Ordering::SeqCst)
    }

    /// AI tại chỗ dùng được (bật, đã cài, máy đủ mạnh).
    pub fn available(&self) -> bool {
        self.chosen().is_ok()
    }

    /// Cấp khóa cho một lần mở app; `None` khi AI tại chỗ không dùng được (app dùng máy chủ).
    pub fn register(&self, app: &str) -> Option<String> {
        if !self.available() {
            return None;
        }
        let key = crate::random_hex(32);
        self.inner
            .keys
            .lock()
            .expect("khóa AI")
            .insert(hash(&key), app.to_owned());
        Some(key)
    }

    pub fn unregister(&self, key: &str) {
        self.inner.keys.lock().expect("khóa AI").remove(&hash(key));
    }

    fn app_of(&self, headers: &HeaderMap) -> Option<String> {
        let key = headers
            .get(header::AUTHORIZATION)?
            .to_str()
            .ok()?
            .strip_prefix("Bearer ")?
            .trim();
        self.inner
            .keys
            .lock()
            .expect("khóa AI")
            .get(&hash(key))
            .cloned()
    }

    /// Chạy proxy ở một cổng ngẫu nhiên trên 127.0.0.1 và việc tắt runtime khi rảnh; trả địa chỉ.
    pub async fn serve(&self) -> std::io::Result<SocketAddr> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let router = Router::new()
            .route("/v1/models", get(models))
            .route("/v1/chat/completions", post(chat))
            .with_state(self.clone());
        tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, router).await {
                eprintln!("proxy AI tại chỗ dừng: {e}");
            }
        });
        let me = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let idle = me.inner.last_used.lock().expect("khóa AI").elapsed() >= IDLE_STOP;
                if idle && me.inner.in_flight.load(Ordering::SeqCst) == 0 {
                    me.stop().await;
                }
            }
        });
        Ok(addr)
    }

    /// Dừng runtime nếu đang chạy.
    pub async fn stop(&self) {
        let mut rt = self.inner.runtime.lock().await;
        if let Some(mut r) = rt.take() {
            let _ = r.child.kill().await;
            let _ = std::fs::remove_file(self.inner.run_dir.join("runtime.key"));
        }
        drop(rt);
        if matches!(
            self.status(),
            Status::Running { .. } | Status::Starting { .. }
        ) {
            self.set_status(Status::NotInstalled);
            self.refresh_status();
        }
    }

    /// Địa chỉ, khóa và tên mô hình của runtime đang chạy; khởi động nếu chưa chạy.
    async fn ensure_runtime(&self) -> Result<(String, String, String), String> {
        let mut rt = self.inner.runtime.lock().await;
        let Chosen {
            runtime_dir,
            runtime,
            model_dir,
            model,
        } = self.chosen().map_err(|s| format!("{s:?}"))?;
        if let Some(r) = rt.as_mut() {
            // Người dùng vừa đổi mô hình: tắt runtime đang chạy mô hình cũ.
            if r.model == model.id && matches!(r.child.try_wait(), Ok(None)) {
                return Ok((r.base.clone(), r.key.clone(), r.model.clone()));
            }
            let _ = r.child.kill().await;
            *rt = None;
        }
        self.set_status(Status::Starting {
            model: model.name.clone(),
        });
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map_err(|e| e.to_string())?
            .port();
        let key = crate::random_hex(32);
        std::fs::create_dir_all(&self.inner.run_dir).map_err(|e| e.to_string())?;
        let key_file = self.inner.run_dir.join("runtime.key");
        std::fs::write(&key_file, &key).map_err(|e| e.to_string())?;
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(1, 16));
        let mut cmd = tokio::process::Command::new(runtime_dir.join(&runtime));
        cmd.current_dir(&runtime_dir)
            .arg("-m")
            .arg(model_dir.join(&model.file))
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .arg("--api-key-file")
            .arg(&key_file)
            .args(["-c", &model.context.to_string(), "--alias", &model.id])
            .args(["-t", &threads.to_string(), "--no-webui"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("FECO_") {
                cmd.env_remove(k);
            }
        }
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let child = cmd
            .spawn()
            .map_err(|e| format!("không chạy được runtime: {e}"))?;
        let base = format!("http://127.0.0.1:{port}/v1/");
        let mut r = Runtime {
            child,
            base: base.clone(),
            key: key.clone(),
            model: model.id.clone(),
        };
        let started = Instant::now();
        loop {
            if let Ok(Some(status)) = r.child.try_wait() {
                let msg = format!("runtime thoát khi khởi động ({status})");
                self.set_status(Status::Failed(msg.clone()));
                return Err(msg);
            }
            let ok = self
                .inner
                .http
                .get(format!("http://127.0.0.1:{port}/health"))
                .timeout(Duration::from_secs(2))
                .send()
                .await
                .is_ok_and(|res| res.status().is_success());
            if ok {
                break;
            }
            if started.elapsed() > START_TIMEOUT {
                let _ = r.child.kill().await;
                let msg = "runtime khởi động quá lâu".to_owned();
                self.set_status(Status::Failed(msg.clone()));
                return Err(msg);
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        self.set_status(Status::Running {
            model: model.name.clone(),
        });
        self.inner.events.record(
            "local_ai_started",
            json!({ "model": model.id, "seconds": started.elapsed().as_secs() }),
        );
        *rt = Some(r);
        Ok((base, key, model.id))
    }

    fn touch(&self) {
        *self.inner.last_used.lock().expect("khóa AI") = Instant::now();
    }
}

/// Giữ một lượt đang chạy; trả lại khi xong (kể cả khi app ngắt stream).
struct InFlight(LocalAi);

impl InFlight {
    fn new(ai: &LocalAi) -> Self {
        ai.inner.in_flight.fetch_add(1, Ordering::SeqCst);
        ai.touch();
        Self(ai.clone())
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.inner.in_flight.fetch_sub(1, Ordering::SeqCst);
        self.0.touch();
    }
}

fn unknown_key() -> Response {
    error(
        StatusCode::UNAUTHORIZED,
        "invalid_token",
        "Unknown key: this process was not opened by VietLauncher.",
        "Khóa không đúng: tiến trình này không do VietLauncher mở.",
    )
}

async fn models(State(ai): State<LocalAi>, headers: HeaderMap) -> Response {
    if ai.app_of(&headers).is_none() {
        return unknown_key();
    }
    match ai.chosen().map(|c| c.model) {
        Ok(m) => Json(json!({
            "object": "list",
            "data": [{"id": m.id, "object": "model", "created": 0, "owned_by": "v-eco-local",
                      "name": m.name, "license": m.license}],
        }))
        .into_response(),
        Err(_) => busy(
            "Local AI is not available on this computer.",
            "AI tại chỗ không dùng được trên máy này.",
        ),
    }
}

/// Chuẩn hóa yêu cầu: mô hình của máy, một câu trả lời.
pub fn prepare(
    req: &mut Map<String, Value>,
    model: &str,
) -> Result<(), (&'static str, &'static str)> {
    match req.get("messages") {
        Some(Value::Array(m)) if !m.is_empty() => {}
        _ => {
            return Err((
                "`messages` must be a non-empty array.",
                "`messages` phải là mảng không rỗng.",
            ))
        }
    }
    req.insert("model".into(), json!(model));
    if req.contains_key("n") {
        req.insert("n".into(), json!(1));
    }
    Ok(())
}

async fn chat(State(ai): State<LocalAi>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(app) = ai.app_of(&headers) else {
        return unknown_key();
    };
    let mut req = match serde_json::from_slice::<Value>(&body) {
        Ok(Value::Object(m)) => m,
        _ => {
            return error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "The body must be a JSON object.",
                "Nội dung yêu cầu phải là đối tượng JSON.",
            )
        }
    };
    let guard = InFlight::new(&ai);
    let (base, key, model) = match ai.ensure_runtime().await {
        Ok(v) => v,
        Err(e) => {
            eprintln!("AI tại chỗ: {e}");
            return busy(
                "Local AI could not start. Use the V-Eco server AI instead.",
                "AI tại chỗ không khởi động được. Hãy dùng AI của máy chủ V-Eco.",
            );
        }
    };
    if let Err((en, vi)) = prepare(&mut req, &model) {
        return error(StatusCode::BAD_REQUEST, "invalid_request", en, vi);
    }
    *ai.inner
        .usage
        .lock()
        .expect("khóa AI")
        .entry(app)
        .or_default() += 1;
    let res = match ai
        .inner
        .http
        .post(format!("{base}chat/completions"))
        .bearer_auth(&key)
        .timeout(REQUEST_TIMEOUT)
        .json(&Value::Object(req))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("AI tại chỗ không trả lời: {e}");
            return busy("Local AI is busy.", "AI tại chỗ đang bận.");
        }
    };
    let status = res.status();
    if status == StatusCode::BAD_REQUEST {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "The AI model rejected the request (for example, it is too long).",
            "Mô hình AI từ chối yêu cầu (ví dụ quá dài).",
        );
    }
    if !status.is_success() {
        return busy("Local AI is busy.", "AI tại chỗ đang bận.");
    }
    let content_type = res
        .headers()
        .get(header::CONTENT_TYPE)
        .cloned()
        .unwrap_or(header::HeaderValue::from_static("application/json"));
    let stream = futures_util::stream::unfold((res, guard), |(mut res, guard)| async move {
        match res.chunk().await {
            Ok(Some(c)) => Some((Ok::<Bytes, std::io::Error>(c), (res, guard))),
            _ => None,
        }
    });
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| busy("Local AI is busy.", "AI tại chỗ đang bận."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str, ram: u32, vram: u32) -> ModelSpec {
        ModelSpec {
            id: id.into(),
            name: id.into(),
            file: format!("models/{id}.gguf"),
            license: "Apache-2.0".into(),
            min_ram_gb: ram,
            min_vram_gb: vram,
            context: 8192,
        }
    }

    #[test]
    fn picks_the_largest_model_the_machine_can_run() {
        let models = [
            model("qwen3.5-9b", 12, 0),
            model("muse-glimmer-30b", 32, 24),
        ];
        let pick = |ram, vram| {
            pick_model(
                &models,
                Hardware {
                    ram_gb: ram,
                    vram_gb: vram,
                },
            )
            .map(|m| m.id.as_str())
        };
        assert_eq!(
            pick(32, 24),
            Some("muse-glimmer-30b"),
            "GPU 24 GB: Muse Glimmer"
        );
        assert_eq!(pick(31, 12), Some("qwen3.5-9b"), "máy dev RTX 3060 12 GB");
        assert_eq!(pick(16, 0), Some("qwen3.5-9b"), "không có GPU, đủ RAM");
        assert_eq!(
            pick(8, 0),
            None,
            "scenario \"Máy không đủ mạnh\": dùng máy chủ"
        );
        assert_eq!(pick(8, 6), None);
    }

    #[test]
    fn parses_nvidia_smi_output() {
        assert_eq!(parse_vram("12288\n"), Some(12288));
        assert_eq!(parse_vram("8192\n24576\n"), Some(24576));
        assert_eq!(parse_vram("No devices were found\n"), None);
    }

    fn bundle_dir(json: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(BUNDLE_FILE), json).unwrap();
        d
    }

    #[test]
    fn bundle_rejects_unsafe_paths_and_names() {
        let ok = r#"{"runtime":"llama-server.exe","models":[{"id":"qwen3.5-9b","name":"Qwen3.5 9B",
            "file":"models/q.gguf","license":"Apache-2.0","min_ram_gb":12}]}"#;
        let b = Bundle::read(bundle_dir(ok).path()).unwrap();
        assert_eq!(b.models[0].context, 8192);
        for bad in [
            ok.replace("llama-server.exe", "../evil.exe"),
            ok.replace("models/q.gguf", "C:/x/q.gguf"),
            ok.replace("qwen3.5-9b", "a b"),
        ] {
            assert!(Bundle::read(bundle_dir(&bad).path()).is_err(), "{bad}");
        }
    }

    fn test_ai(dir: Option<&Path>, hw: Hardware) -> LocalAi {
        let events =
            EventLog::new(std::env::temp_dir().join(format!("ai-events-{}", crate::random_hex(4))));
        let ai = LocalAi::new(std::env::temp_dir(), hw, true, events);
        *ai.inner.bundles.lock().unwrap() = dir
            .map(|d| vec![(d.to_path_buf(), Bundle::read(d).unwrap())])
            .unwrap_or_default();
        ai
    }

    /// Gói Local AI (runtime, Qwen3.5 9B) và hai gói mô hình (không có runtime), đủ tệp.
    fn packages() -> (tempfile::TempDir, tempfile::TempDir, tempfile::TempDir) {
        let main = bundle_dir(
            r#"{"runtime":"llama-server.exe","models":[{"id":"qwen3.5-9b","name":"Qwen3.5 9B",
                "file":"q9.gguf","license":"Apache-2.0","min_ram_gb":12}]}"#,
        );
        std::fs::write(main.path().join("llama-server.exe"), b"x").unwrap();
        std::fs::write(main.path().join("q9.gguf"), b"x").unwrap();
        let small = bundle_dir(
            r#"{"models":[{"id":"qwen3.5-4b","name":"Qwen3.5 4B",
                "file":"models/q4.gguf","license":"Apache-2.0","min_ram_gb":8}]}"#,
        );
        std::fs::create_dir(small.path().join("models")).unwrap();
        std::fs::write(small.path().join("models/q4.gguf"), b"x").unwrap();
        let other = bundle_dir(
            r#"{"models":[{"id":"ministral-3-8b","name":"Ministral 3 8B",
                "file":"m8.gguf","license":"Apache-2.0","min_ram_gb":12}]}"#,
        );
        std::fs::write(other.path().join("m8.gguf"), b"x").unwrap();
        (main, small, other)
    }

    /// Scenario "Chọn mô hình đã cài" và "Mô hình đã chọn không chạy được trên máy".
    #[tokio::test]
    async fn uses_the_chosen_model_when_the_machine_can_run_it() {
        let (main, small, other) = packages();
        let ai = test_ai(
            None,
            Hardware {
                ram_gb: 16,
                vram_gb: 0,
            },
        );
        ai.set_bundles(
            Some(main.path().to_path_buf()),
            vec![small.path().to_path_buf(), other.path().to_path_buf()],
        );
        let ids: Vec<_> = ai.models().into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["qwen3.5-9b", "qwen3.5-4b", "ministral-3-8b"]);
        let chosen = |ai: &LocalAi| ai.chosen().ok().map(|c| c.model.id);
        assert_eq!(
            chosen(&ai).as_deref(),
            Some("qwen3.5-9b"),
            "tự động: mô hình lớn nhất, bằng nhau thì mô hình mặc định"
        );

        ai.set_preferred(Some("ministral-3-8b".into()));
        let c = ai.chosen().ok().unwrap();
        assert_eq!(c.model.id, "ministral-3-8b");
        assert_eq!(
            c.runtime_dir,
            main.path(),
            "runtime luôn lấy từ gói Local AI"
        );
        assert_eq!(c.model_dir, other.path(), "mô hình lấy từ gói của nó");
        assert_eq!(
            ai.status(),
            Status::Ready {
                model: "Ministral 3 8B".into()
            }
        );

        ai.set_preferred(Some("qwen3.5-4b".into()));
        assert_eq!(chosen(&ai).as_deref(), Some("qwen3.5-4b"));

        // Máy 8 GB RAM: chỉ chạy được Qwen3.5 4B; chọn Ministral thì dùng mô hình chạy được.
        ai.set_preferred(Some("ministral-3-8b".into()));
        ai.set_hardware(Hardware {
            ram_gb: 8,
            vram_gb: 0,
        });
        assert_eq!(chosen(&ai).as_deref(), Some("qwen3.5-4b"));
        let fits: Vec<_> = ai.models().into_iter().map(|m| (m.id, m.fits)).collect();
        assert!(fits.contains(&("ministral-3-8b".into(), false)));
        assert!(fits.contains(&("qwen3.5-4b".into(), true)));

        // Gỡ gói mô hình đã chọn: quay về chọn theo phần cứng.
        ai.set_hardware(Hardware {
            ram_gb: 16,
            vram_gb: 0,
        });
        ai.set_bundles(
            Some(main.path().to_path_buf()),
            vec![small.path().to_path_buf()],
        );
        assert_eq!(chosen(&ai).as_deref(), Some("qwen3.5-9b"));
        ai.set_preferred(None);
        assert_eq!(ai.preferred(), None);
    }

    /// Scenario "Gói mô hình khi chưa cài Local AI": không có runtime thì chưa có AI tại chỗ.
    #[tokio::test]
    async fn model_packages_need_the_local_ai_runtime() {
        let (_main, small, _other) = packages();
        let ai = test_ai(
            None,
            Hardware {
                ram_gb: 32,
                vram_gb: 0,
            },
        );
        ai.set_bundles(None, vec![small.path().to_path_buf()]);
        assert_eq!(ai.status(), Status::NotInstalled);
        assert!(ai.register("notes").is_none());
        assert!(is_package("veco-local-ai"));
        assert!(is_package("veco-local-ai-qwen3.5-4b"));
        assert!(!is_package("vietcalendar"));
    }

    #[tokio::test]
    async fn keys_are_per_launch_and_only_when_available() {
        let d = bundle_dir(
            r#"{"runtime":"llama-server.exe","models":[{"id":"qwen3.5-9b","name":"Qwen3.5 9B",
                "file":"q.gguf","license":"Apache-2.0","min_ram_gb":12}]}"#,
        );
        std::fs::write(d.path().join("llama-server.exe"), b"x").unwrap();
        std::fs::write(d.path().join("q.gguf"), b"x").unwrap();

        let weak = test_ai(
            Some(d.path()),
            Hardware {
                ram_gb: 8,
                vram_gb: 0,
            },
        );
        assert!(
            weak.register("notes").is_none(),
            "máy yếu: không cấp FECO_AI_*"
        );
        assert_eq!(weak.status(), Status::NotInstalled);
        assert!(matches!(weak.chosen(), Err(Status::TooWeak(_))));

        let none = test_ai(
            None,
            Hardware {
                ram_gb: 32,
                vram_gb: 0,
            },
        );
        assert!(none.register("notes").is_none(), "chưa cài gói");

        let ai = test_ai(
            Some(d.path()),
            Hardware {
                ram_gb: 32,
                vram_gb: 0,
            },
        );
        let a = ai.register("notes").unwrap();
        let b = ai.register("paint").unwrap();
        assert_ne!(a, b);
        let mut h = HeaderMap::new();
        h.insert(
            header::AUTHORIZATION,
            format!("Bearer {a}").parse().unwrap(),
        );
        assert_eq!(ai.app_of(&h).as_deref(), Some("notes"));
        ai.unregister(&a);
        assert_eq!(
            ai.app_of(&h),
            None,
            "khóa của lần chạy đã thoát không dùng được"
        );

        ai.set_enabled(false);
        assert!(ai.register("notes").is_none(), "người dùng tắt AI tại chỗ");
        assert_eq!(ai.status(), Status::Off);
    }

    /// Scenario "App dùng khóa của app khác": khóa sai bị từ chối, không chạy runtime.
    #[tokio::test]
    async fn proxy_rejects_wrong_keys_without_starting_the_runtime() {
        let ai = test_ai(
            None,
            Hardware {
                ram_gb: 32,
                vram_gb: 0,
            },
        );
        let addr = ai.serve().await.unwrap();
        let http = reqwest::Client::new();
        for auth in [None, Some("Bearer khoa-sai")] {
            let mut r = http
                .post(format!("http://{addr}/v1/chat/completions"))
                .json(&json!({"messages": [{"role": "user", "content": "hi"}]}));
            if let Some(a) = auth {
                r = r.header("authorization", a);
            }
            assert_eq!(r.send().await.unwrap().status(), 401);
        }
        assert!(ai.inner.runtime.lock().await.is_none());
        assert!(ai.usage().is_empty());
    }

    #[test]
    fn prepare_forces_the_local_model() {
        let mut r =
            json!({"model": "gpt-4o", "n": 3, "messages": [{"role": "user", "content": "hi"}]})
                .as_object()
                .unwrap()
                .clone();
        prepare(&mut r, "qwen3.5-9b").unwrap();
        assert_eq!(r["model"], "qwen3.5-9b");
        assert_eq!(r["n"], 1);
        assert!(prepare(&mut Map::new(), "x").is_err());
    }
}
