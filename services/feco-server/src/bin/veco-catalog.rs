//! Công cụ quản trị danh mục và kiểm duyệt tạm thời, cho tới khi có bảng quản trị (nhóm 14). Đọc cấu hình giống `veco-server` (`FECO_ENV`,
//! `FECO_DATABASE_URL`...).

use std::collections::HashMap;
use std::process::ExitCode;

use feco_config::Config;
use feco_server::{catalog, orders, payments, review, store, store_web, tuf_queue, AppState};

fn o_err(e: orders::OrderError) -> String {
    e.to_string()
}

async fn subject_by_email(state: &AppState, email: &str) -> Result<uuid::Uuid, String> {
    state
        .kratos
        .list_identities()
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|i| i["traits"]["email"] == email)
        .and_then(|i| i["id"].as_str().and_then(|s| s.parse().ok()))
        .ok_or_else(|| "không có người dùng với email này".to_owned())
}

const USAGE: &str = "\
veco-catalog: quản trị danh mục V-Store (tạm thời)

  veco-catalog add-app <app.json>                 thêm hoặc cập nhật app (xem docs/catalog-app.example.json)
  veco-catalog add-upcoming <upcoming.json>       thêm hoặc cập nhật phần mềm sắp ra mắt (mảng JSON,
                                                  xem docs/design/du-lieu-8-app/upcoming.json); ảnh lên
                                                  container Blob `screenshots`
  veco-catalog set-screenshots --app <app> <shots.json>
                                                  chỉ thay ảnh chụp màn hình của app (đã lên kệ hay sắp
                                                  ra mắt): mảng [{\"file\": \"a.png\", \"alt\": \"...\"}],
                                                  đường dẫn tương đối với tệp JSON; [] là xóa ảnh
  veco-catalog release <app> <version> <platform> <size-bytes> <tuf-target> [changelog]
  veco-catalog remove <app> <lý do>               gỡ app khỏi danh mục (không đụng tới TUF)
  veco-catalog reports                            hàng chờ báo cáo vi phạm
  veco-catalog resolve <report-id> upheld|rejected <ghi chú>

Kiểm duyệt (người duyệt ghi tên bằng FECO_REVIEWER, mặc định admin):
  veco-catalog scan                               chạy hàng đợi kiểm tra tự động, xếp lịch quét lại 7 ngày
  veco-catalog queue                              hàng chờ duyệt thủ công
  veco-catalog approve <app> <version> [ghi chú]
  veco-catalog reject <app> <version> <điều khoản> <ghi chú>   điều khoản: malware, undeclared_data,
                                                  hidden_mining, drm_copyright, brand_impersonation,
                                                  illegal_content, misleading, technical
  veco-catalog appeals                            kháng nghị đang mở
  veco-catalog appeal <app> <version> uphold|overturn <ghi chú>
  veco-catalog emergency <app> <version|all> <lý do>   thu hồi khẩn cấp (danh mục, TUF, email)
  veco-catalog alerts                             cảnh báo kiểm duyệt chưa xử lý
  veco-catalog add-signature <sha256> <tên>       thêm vào cơ sở dữ liệu mã độc

Quyền sử dụng (tạm, tới nhóm 12-13):
  veco-catalog grant <app|client ID> <email> owner|license|subscription <nguồn>
  veco-catalog ungrant <app|client ID> <email> owner|license|subscription

Đơn xây app (đội V-Eco ghi tên bằng FECO_REVIEWER; mã đơn dạng DH-000001):
  veco-catalog orders [trạng thái]                 danh sách đơn (submitted, quoted, in_progress...)
  veco-catalog order <mã đơn>                      chi tiết: mốc, yêu cầu thanh toán, tin nhắn, lịch sử
  veco-catalog order-quote <mã đơn> <quote.json>   gửi báo giá (xem docs/order-quote.example.json)
  veco-catalog order-paid <payment-request-id>     ghi nhận đã trả bằng tay (chỉ dev/staging, khi chưa nối cổng)
  veco-catalog private <app> <email|none>          đặt app thành app riêng tư của một khách hàng
  veco-catalog order-deliver <mã đơn> <mốc> <app> <phiên bản> <kết-quả-kiểm-tra.txt> [ghi chú]
  veco-catalog order-message <mã đơn> <nội dung>
  veco-catalog order-resolve <mã đơn> continue|full|partial <số tiền>   giải quyết tranh chấp
  veco-catalog order-handover <mã đơn> <bàn-giao.zip>   gói bàn giao cuối (mã nguồn, spec, tài liệu, build)
  veco-catalog order-due                           chạy ngay việc theo thời gian (nhắc, tự nghiệm thu)

Email:
  veco-catalog mail-dns <tên miền> <selector DKIM> [include SPF] [email nhận báo cáo DMARC]
                                                  kiểm tra SPF, DKIM, DMARC và gợi ý bản ghi

Kho phân phối (TUF; mọi lần ghi đi qua hàng đợi ký, xem /admin/tuf-jobs):
  veco-catalog tuf-enqueue publish --file F --name N --app A --version V --platform P [--sha256 HEX] [cờ như veco-tuf publish]
  veco-catalog tuf-enqueue revoke --name N --reason TEXT
  veco-catalog tuf-enqueue remove --app A
  veco-catalog tuf-enqueue set-icon --app A --icon LOGO.png
  veco-catalog tuf-enqueue maintain
                                                  thêm yêu cầu, in mã, chờ (mặc định 600 giây,
                                                  --wait SỐ-GIÂY) và in done hoặc lỗi
                                                  publish --launch app.json: khi ký xong, ghi app
                                                  (định dạng add-app) và phiên bản vào danh mục;
                                                  phần mềm sắp ra mắt chuyển sang đã phát hành
  veco-catalog tuf-offline init|rotate <cờ của veco-tuf>   chạy veco-tuf khi giữ khóa của hàng đợi
                                                  (chờ lượt ký đang chạy xong; bộ xử lý bỏ lượt)

Chuyển dữ liệu lên Blob Storage (đặt FECO_STORAGE=blob; máy chủ đã dừng):
  veco-catalog storage-migrate tuf                chép kho TUF từ FECO_TUF_REPO lên container tuf
                                                  (targets, metadata, timestamp.json sau cùng), bỏ
                                                  qua tệp đã có đúng SHA-256, rồi xác minh; chạy
                                                  lại an toàn
  veco-catalog storage-migrate files              chép gói (lên container downloads), mã nguồn, tệp
                                                  đơn, bàn giao, đính kèm chat (lên container files)
                                                  còn trên đĩa, rồi đổi CSDL sang khóa mới; giữ tệp
                                                  trên đĩa; chạy lại an toàn

Bảng quản trị:
  veco-catalog admin-set <email> <vai trò,...|none>   vai trò: reviewer, support, project_manager,
                                                  finance, sysadmin (cần passkey khi đăng nhập /admin)

Thanh toán (quản trị viên ghi tên bằng FECO_REVIEWER):
  veco-catalog payments <mã đơn>                   giao dịch, lệnh hoàn của một đơn
  veco-catalog payment-check <mã giao dịch>        truy vấn chủ động cổng thanh toán
  veco-catalog payment-link <payment-request-id> <cổng:phương thức>   tạo liên kết trả thay khách (chỉ dev/staging)
  veco-catalog refund <transaction-id> <số tiền> <lý do>   hoàn toàn bộ hoặc một phần
  veco-catalog refunds                             lệnh hoàn chờ phê duyệt hoặc đang xử lý
  veco-catalog refund-approve <refund-id>          phê duyệt (từ 10.000.000 ₫ cần hai người khác nhau)
  veco-catalog refund-resolve <refund-id> refunded|not_refunded <mã hoàn của cổng hoặc lý do>
                                                   kết thúc lệnh hoàn đang xử lý sau khi đối chiếu với cổng
  veco-catalog payments-due                        chạy ngay truy vấn giao dịch quá 15 phút, lệnh hoàn
  veco-catalog reconcile [yyyy-mm-dd]              đối soát một ngày (mặc định hôm qua)
  veco-catalog role-set <email> user|customer|business_customer|developer|dev_company|admin:<vai trò con,...> <lý do>
  veco-catalog wallet-check              kiểm tra sổ cái V-Coin (tổng bằng 0, số dư khớp các dòng)
                                                   đổi vai trò nền tảng (Người sử dụng ứng dụng,
                                                   Lập trình viên, Quản trị viên)
  veco-catalog role-requests                       yêu cầu quyền Lập trình viên đang chờ
  veco-catalog role-decide <id> approve|reject [ghi chú]   duyệt hoặc từ chối một yêu cầu
  veco-catalog payments-check                      kiểm khóa ZaloPay, VNPAY, MoMo và tài khoản MISA
                                                   bằng truy vấn vô hại (không tạo đơn, không phát
                                                   hành hóa đơn); xem docs/payments-setup.md
";

/// `veco-tuf` cạnh tệp chạy này (cùng ảnh container), nếu không thì tìm trong PATH.
fn feco_tuf_bin() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .map(|p| p.with_file_name(format!("veco-tuf{}", std::env::consts::EXE_SUFFIX)))
        .filter(|p| p.exists())
        .unwrap_or_else(|| "veco-tuf".into())
}

/// Cờ `--tên giá trị` sau lệnh con.
fn flags(args: &[String]) -> Result<HashMap<String, String>, String> {
    let mut out = HashMap::new();
    let mut iter = args.iter();
    while let Some(a) = iter.next() {
        let name = a
            .strip_prefix("--")
            .ok_or_else(|| format!("tham số không hợp lệ: {a}\n\n{USAGE}"))?;
        let value = iter
            .next()
            .ok_or_else(|| format!("--{name} cần một giá trị"))?;
        out.insert(name.to_owned(), value.clone());
    }
    Ok(out)
}

/// `veco-catalog tuf-enqueue <lệnh> ...`: thêm một yêu cầu vào hàng đợi ký, chờ kết quả (B3.2).
async fn tuf_enqueue(state: &AppState, args: &[String], reviewer: &str) -> Result<(), String> {
    let sub = arg(args, 0)?;
    let f = flags(&args[1..])?;
    let need = |name: &str| {
        f.get(name)
            .cloned()
            .ok_or_else(|| format!("thiếu --{name}\n\n{USAGE}"))
    };
    let mut launch = None;
    let (kind, changes) = match sub {
        "publish" => {
            let file = std::path::absolute(need("file")?).map_err(|e| e.to_string())?;
            if !file.is_file() {
                return Err(format!("không có tệp {}", file.display()));
            }
            let mut meta = feco_tuf::TargetMeta::from_flags(&f, jiff::Timestamp::now())?;
            // `--sha256` có sẵn (SHA256SUMS.txt của bản dựng) thì bộ xử lý không băm lại tệp; nội
            // dung tải lên kho vẫn được kiểm khớp.
            let sha256 = f.get("sha256").cloned();
            let length = match &sha256 {
                Some(_) => Some(
                    std::fs::metadata(&file)
                        .map_err(|e| format!("{}: {e}", file.display()))?
                        .len(),
                ),
                None => None,
            };
            let name = need("name")?;
            // `--launch app.json`: ra mắt phần mềm sắp ra mắt khi gói ký xong (launch-upcoming-app).
            if let Some(path) = f.get("launch") {
                let app = catalog::read_app_json(std::path::Path::new(path))?;
                catalog::check_launch(&state.db, &meta.app, &app).await?;
                // Không có `--icon`: ký logo của app vào target, không thì VietLauncher vẽ ô chữ cái.
                if meta.icon.is_none() {
                    meta.icon = catalog::launch_icon(&state.db, &app)
                        .await
                        .map_err(|e| e.to_string())?;
                }
                launch = Some(tuf_queue::LaunchHook {
                    app,
                    version: meta.version.clone(),
                    platform: meta.platform.clone(),
                    size_bytes: std::fs::metadata(&file)
                        .map_err(|e| format!("{}: {e}", file.display()))?
                        .len(),
                    tuf_target: name.clone(),
                    changelog: f.get("release-notes").cloned().unwrap_or_default(),
                });
            }
            (
                tuf_queue::PUBLISH,
                vec![feco_tuf::Change::Publish {
                    file,
                    name,
                    meta,
                    length,
                    sha256,
                    source: None,
                }],
            )
        }
        "revoke" => (
            tuf_queue::REVOKE,
            vec![feco_tuf::Change::Revoke {
                name: need("name")?,
                reason: need("reason")?,
                only_app: None,
            }],
        ),
        "remove" => (
            tuf_queue::REMOVE_APP,
            vec![feco_tuf::Change::RemoveApp { app: need("app")? }],
        ),
        "set-icon" => (
            tuf_queue::SET_ICON,
            vec![feco_tuf::Change::SetIcon {
                app: need("app")?,
                icon: feco_tuf::repo::read_icon_file(&need("icon")?)?,
            }],
        ),
        "maintain" => (tuf_queue::MAINTAIN, Vec::new()),
        other => return Err(format!("lệnh tuf-enqueue không hợp lệ: {other}\n\n{USAGE}")),
    };
    let wait: u64 = match f.get("wait") {
        Some(w) => w.parse().map_err(|_| format!("--wait không hợp lệ: {w}"))?,
        None => 600,
    };
    let payload = tuf_queue::Payload {
        changes,
        release: None,
        launch,
    };
    let id = tuf_queue::enqueue(&state.db, kind, &payload, &format!("cli:{reviewer}"))
        .await
        .map_err(|e| e.to_string())?;
    println!("yêu cầu {id}");
    let job = tuf_queue::wait_finished(
        state,
        id,
        std::time::Duration::from_secs(wait),
        std::time::Duration::from_secs(1),
    )
    .await
    .map_err(|e| e.to_string())?
    .ok_or_else(|| format!("yêu cầu {id} không còn trong CSDL"))?;
    let error = job.last_error.unwrap_or_default();
    match job.status.as_str() {
        "done" => {
            println!("done");
            Ok(())
        }
        "failed" => Err(format!("yêu cầu {id} thất bại: {error}")),
        "cancelled" => Err(format!("yêu cầu {id} đã bị hủy")),
        status => Err(format!(
            "yêu cầu {id} vẫn {status} sau {wait} giây (đã thử {} lần{}); xem /admin/tuf-jobs",
            job.attempts,
            if error.is_empty() {
                String::new()
            } else {
                format!(", lỗi gần nhất: {error}")
            }
        )),
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lỗi: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Đọc các tệp ảnh khai báo trong JSON (đường dẫn tương đối với thư mục `dir` của tệp JSON).
fn read_shots(
    dir: &std::path::Path,
    list: &[feco_server::upcoming::ShotInput],
) -> Result<Vec<feco_server::upcoming::ShotData>, String> {
    list.iter()
        .map(|s| {
            let file = dir.join(&s.file);
            let bytes = std::fs::read(&file)
                .map_err(|e| format!("không đọc được ảnh {}: {e}", file.display()))?;
            Ok(feco_server::upcoming::ShotData {
                bytes,
                alt: s.alt.clone(),
            })
        })
        .collect()
}

fn arg(args: &[String], i: usize) -> Result<&str, String> {
    args.get(i)
        .map(String::as_str)
        .ok_or_else(|| format!("thiếu tham số\n\n{USAGE}"))
}

async fn run(args: Vec<String>) -> Result<(), String> {
    let e = |e: sqlx::Error| e.to_string();
    let command = arg(&args, 0)?.to_owned();
    if command == "help" || command == "--help" {
        print!("{USAGE}");
        return Ok(());
    }
    let config = Config::from_env().map_err(|e| e.to_string())?;
    let state = AppState::from_config(&config).map_err(|e| e.to_string())?;
    store::MIGRATOR
        .run(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    let reviewer = std::env::var("FECO_REVIEWER").unwrap_or_else(|_| "admin".into());
    match command.as_str() {
        "add-app" => {
            // App đã có: chỉ đổi các trường có trong tệp và không rỗng (store-detail-like-upcoming).
            let value = catalog::read_app_value(std::path::Path::new(arg(&args, 1)?))?;
            let value = catalog::merge_with_current(&state.db, value).await?;
            let input = catalog::app_from_value(value)?;
            catalog::upsert_app(&state.db, &state.catalog, &input)
                .await
                .map_err(e)?;
            println!("đã lưu app {}", input.id);
        }
        "add-upcoming" => {
            let path = arg(&args, 1)?;
            let json = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let items: Vec<feco_server::upcoming::UpcomingInput> =
                serde_json::from_str(&json).map_err(|e| format!("{path} không hợp lệ: {e}"))?;
            let dir = std::path::Path::new(path)
                .parent()
                .unwrap_or(std::path::Path::new("."));
            let store = feco_server::storage::screenshots_store(&state);
            for item in &items {
                // "screenshots": [{"file": "shots/x.png", "alt": "..."}], tương đối với tệp JSON.
                let shots = match &item.screenshots {
                    None => None,
                    Some(list) => Some(read_shots(dir, list)?),
                };
                feco_server::upcoming::upsert(
                    &state.db,
                    &state.catalog,
                    &store,
                    item,
                    shots.as_deref(),
                )
                .await
                .map_err(|e| e.to_string())?;
                let n = shots
                    .as_ref()
                    .map_or("giữ ảnh cũ".to_owned(), |s| format!("{} ảnh", s.len()));
                println!(
                    "đã lưu phần mềm sắp ra mắt {} ({}, {n})",
                    item.id, item.name
                );
            }
        }
        "set-screenshots" => {
            if arg(&args, 1)? != "--app" {
                return Err("cách dùng: set-screenshots --app <app> <shots.json>".into());
            }
            let app = arg(&args, 2)?;
            let path = arg(&args, 3)?;
            let json = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            let list: Vec<feco_server::upcoming::ShotInput> =
                serde_json::from_str(&json).map_err(|e| format!("{path} không hợp lệ: {e}"))?;
            let dir = std::path::Path::new(path)
                .parent()
                .unwrap_or(std::path::Path::new("."));
            let shots = read_shots(dir, &list)?;
            let store = feco_server::storage::screenshots_store(&state);
            let n = feco_server::upcoming::set_screenshots(
                &state.db,
                &state.catalog,
                &store,
                app,
                &shots,
            )
            .await
            .map_err(|e| e.to_string())?;
            println!("đã thay ảnh chụp màn hình của {app} ({n} ảnh)");
        }
        "release" => {
            let app = arg(&args, 1)?;
            let v = catalog::VersionInput {
                version: arg(&args, 2)?.to_owned(),
                platform: arg(&args, 3)?.to_owned(),
                size_bytes: arg(&args, 4)?
                    .parse()
                    .map_err(|_| "size-bytes phải là số")?,
                tuf_target: arg(&args, 5)?.to_owned(),
                changelog: args.get(6).cloned().unwrap_or_default(),
            };
            catalog::release_version(&state.db, &state.catalog, app, &v)
                .await
                .map_err(e)?;
            println!("đã phát hành {app} {} ({})", v.version, v.platform);
        }
        "remove" => {
            let removed =
                catalog::remove_app(&state.db, &state.catalog, arg(&args, 1)?, arg(&args, 2)?)
                    .await
                    .map_err(e)?;
            println!(
                "{}",
                if removed {
                    "đã gỡ app khỏi danh mục"
                } else {
                    "app không có hoặc đã bị gỡ"
                }
            );
        }
        "scan" => {
            let queued = review::enqueue_rescans(&state.db).await.map_err(e)?;
            let done = review::process_due(&state).await.map_err(e)?;
            println!("đã xếp lịch quét lại {queued} phiên bản; đã chạy {done} job");
        }
        "queue" => {
            for q in review::manual_queue(&state.db).await.map_err(e)? {
                println!("{} {} — {}", q.app_id, q.version, q.reason);
            }
        }
        "approve" | "reject" => {
            let (app, version) = (arg(&args, 1)?, arg(&args, 2)?);
            let id = review::version_id(&state.db, app, version)
                .await
                .map_err(e)?
                .ok_or("không có phiên bản này")?;
            if command == "approve" {
                let note = args.get(3).cloned().unwrap_or_default();
                review::approve(&state, id, &reviewer, &note)
                    .await
                    .map_err(|e| e.to_string())?;
                println!("đã duyệt {app} {version}");
            } else {
                review::reject(&state, id, &reviewer, arg(&args, 3)?, arg(&args, 4)?)
                    .await
                    .map_err(|e| e.to_string())?;
                println!("đã từ chối {app} {version} và gửi email cho nhà phát triển");
            }
        }
        "appeals" => {
            for a in review::open_appeals(&state.db).await.map_err(e)? {
                println!(
                    "{} {} (điều khoản {}) — {}",
                    a.app_id,
                    a.version,
                    a.reject_code.unwrap_or_default(),
                    a.message
                );
            }
        }
        "appeal" => {
            let (app, version) = (arg(&args, 1)?, arg(&args, 2)?);
            let id = review::version_id(&state.db, app, version)
                .await
                .map_err(e)?
                .ok_or("không có phiên bản này")?;
            let overturn = match arg(&args, 3)? {
                "overturn" => true,
                "uphold" => false,
                other => {
                    return Err(format!(
                        "kết quả phải là uphold hoặc overturn, không phải {other}"
                    ))
                }
            };
            review::resolve_appeal(&state, id, &reviewer, overturn, arg(&args, 4)?)
                .await
                .map_err(|e| e.to_string())?;
            println!("đã xử lý kháng nghị và gửi email cho nhà phát triển");
        }
        "emergency" => {
            let version = Some(arg(&args, 2)?).filter(|v| *v != "all");
            let n = review::revoke(&state, arg(&args, 1)?, version, &reviewer, arg(&args, 3)?)
                .await
                .map_err(|e| e.to_string())?;
            println!("đã thu hồi {n} phiên bản và báo cho nhà phát triển");
        }
        "alerts" => {
            for a in review::open_alerts(&state.db).await.map_err(e)? {
                println!(
                    "#{} {} [{}] {}\n  {}",
                    a.id, a.created_at, a.kind, a.message, a.details
                );
            }
        }
        "grant" | "ungrant" => {
            let app = arg(&args, 1)?;
            let client_id: String = sqlx::query_scalar(
                "SELECT client_id FROM catalog_apps WHERE id = $1
                 UNION SELECT client_id FROM developer_apps WHERE app_id = $1 LIMIT 1",
            )
            .bind(app)
            .fetch_optional(&state.db)
            .await
            .map_err(e)?
            // App chưa có trong danh mục hay cổng (ví dụ app mẫu V-SDK): nhận thẳng client ID.
            .or_else(|| app.parse::<uuid::Uuid>().ok().map(|_| app.to_owned()))
            .ok_or("không có app này (nhập mã app hoặc client ID)")?;
            let email = arg(&args, 2)?;
            let subject = state
                .kratos
                .list_identities()
                .await
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|i| i["traits"]["email"] == email)
                .and_then(|i| i["id"].as_str().and_then(|s| s.parse().ok()))
                .ok_or("không có người dùng với email này")?;
            let kind = arg(&args, 3)?;
            let done = if command == "grant" {
                feco_server::entitlements::grant(
                    &state,
                    &client_id,
                    subject,
                    kind,
                    arg(&args, 4)?,
                    None,
                )
                .await
                .map_err(e)?
            } else {
                feco_server::entitlements::revoke(&state, &client_id, subject, kind)
                    .await
                    .map_err(e)?
            };
            println!(
                "{}",
                if done {
                    "đã cập nhật quyền và báo cho app (entitlement.changed)"
                } else {
                    "không có thay đổi"
                }
            );
        }
        "add-signature" => {
            sqlx::query("INSERT INTO malware_signatures (sha256, name) VALUES ($1, $2) ON CONFLICT DO NOTHING")
                .bind(arg(&args, 1)?.to_ascii_lowercase())
                .bind(arg(&args, 2)?)
                .execute(&state.db)
                .await
                .map_err(e)?;
            println!("đã thêm chữ ký mã độc");
        }
        "reports" => {
            for r in catalog::open_reports(&state.db).await.map_err(e)? {
                println!(
                    "{} {} app={} review={} lý do={} — {}",
                    r.id,
                    r.created_at,
                    r.app_id,
                    r.review_id
                        .map(|x| x.to_string())
                        .unwrap_or_else(|| "-".into()),
                    r.reason,
                    r.details
                );
            }
        }
        "resolve" => {
            let id = arg(&args, 1)?
                .parse()
                .map_err(|_| "report-id không hợp lệ")?;
            let upheld = match arg(&args, 2)? {
                "upheld" => true,
                "rejected" => false,
                other => {
                    return Err(format!(
                        "kết quả phải là upheld hoặc rejected, không phải {other}"
                    ))
                }
            };
            let note = args.get(3).cloned().unwrap_or_default();
            if store_web::resolve_and_notify(&state, id, upheld, &note).await? {
                println!("đã xử lý báo cáo và gửi email cho người báo cáo");
            } else {
                println!("không có báo cáo đang mở với id này");
            }
        }
        "orders" => {
            let status = match args.get(1) {
                Some(s) => Some(orders::Status::parse(s).ok_or("trạng thái không hợp lệ")?),
                None => None,
            };
            for o in orders::list_by_status(&state.db, status)
                .await
                .map_err(o_err)?
            {
                println!(
                    "{} {:<12} {} — {} ({})",
                    o.code,
                    o.status.as_str(),
                    o.created_at.date(),
                    o.title,
                    o.customer_email
                );
            }
        }
        "order" => {
            let o = orders::by_code(&state.db, arg(&args, 1)?)
                .await
                .map_err(o_err)?;
            println!(
                "{} {} [{}] khách: {}",
                o.code,
                o.title,
                o.status.as_str(),
                o.customer_email
            );
            println!("{}\n", o.description);
            if let Some(q) = orders::current_quote(&state.db, o.id)
                .await
                .map_err(o_err)?
            {
                println!("Báo giá {} ({}), tổng {}", q.number, q.status, q.total());
                for m in &q.milestones {
                    println!(
                        "  mốc {} {} — {} [{}] trả={} sửa còn {}/{} build={} {}",
                        m.position,
                        m.title,
                        m.amount_vnd,
                        m.status,
                        m.paid,
                        m.revisions_left(),
                        m.free_revisions,
                        m.app_id.as_deref().unwrap_or("-"),
                        m.app_version.as_deref().unwrap_or("")
                    );
                }
            }
            for p in orders::payment_requests(&state.db, o.id)
                .await
                .map_err(o_err)?
            {
                println!(
                    "  thanh toán {} {} {} [{}] {}",
                    p.id, p.kind, p.amount_vnd, p.status, p.reason
                );
            }
            for f in orders::files(&state.db, o.id).await.map_err(o_err)? {
                println!("  tệp {} {} ({} byte)", f.id, f.name, f.size);
            }
            for m in orders::messages(&state.db, o.id).await.map_err(o_err)? {
                println!("  [{}] {} {}: {}", m.at, m.author, m.kind, m.body);
            }
            for ev in orders::history(&state.db, o.id).await.map_err(o_err)? {
                println!(
                    "  {} {} -> {} bởi {} {}",
                    ev.at,
                    ev.from.unwrap_or_default(),
                    ev.to,
                    ev.actor,
                    ev.note
                );
            }
        }
        "order-quote" => {
            let o = orders::by_code(&state.db, arg(&args, 1)?)
                .await
                .map_err(o_err)?;
            let json = std::fs::read_to_string(arg(&args, 2)?).map_err(|e| e.to_string())?;
            let q: orders::QuoteInput =
                serde_json::from_str(&json).map_err(|e| format!("quote.json không hợp lệ: {e}"))?;
            orders::create_quote(&state, o.id, &reviewer, &q, time::OffsetDateTime::now_utc())
                .await
                .map_err(o_err)?;
            println!("đã gửi báo giá cho {} và email cho khách hàng", o.code);
        }
        "order-paid" => {
            let id = arg(&args, 1)?
                .parse()
                .map_err(|_| "payment-request-id không hợp lệ")?;
            let outcome = payments::record_manual(&state, id, time::OffsetDateTime::now_utc())
                .await
                .map_err(o_err)?;
            println!("đã ghi nhận thanh toán thủ công: {outcome:?}");
        }
        "payments" => {
            let o = orders::by_code(&state.db, arg(&args, 1)?)
                .await
                .map_err(o_err)?;
            for r in orders::payment_requests(&state.db, o.id)
                .await
                .map_err(o_err)?
            {
                println!(
                    "yêu cầu {} {} {} [{}] {}",
                    r.id, r.kind, r.amount_vnd, r.status, r.reason
                );
                for t in payments::transactions_of_request(&state, r.id)
                    .await
                    .map_err(o_err)?
                {
                    println!(
                        "  giao dịch {} {} lần {} {} {} [{}] hoàn {} {}",
                        t.id,
                        t.gateway_ref,
                        t.attempt,
                        t.method,
                        t.amount_vnd,
                        t.status.as_str(),
                        t.refunded_vnd,
                        t.gateway_trans_id.as_deref().unwrap_or("")
                    );
                }
            }
        }
        "payments-check" => {
            // Mỗi dòng: tên, trạng thái (chưa cấu hình / đạt / lỗi), chi tiết từ cổng.
            let mut failed = 0;
            let mut line = |name: &str, r: Option<Result<String, String>>| match r {
                None => println!("{name:<8} chưa cấu hình"),
                Some(Ok(detail)) => println!("{name:<8} đạt    {detail}"),
                Some(Err(detail)) => {
                    failed += 1;
                    println!("{name:<8} LỖI    {detail}");
                }
            };
            let zalopay = match &state.zalopay {
                Some(z) => Some(z.check().await),
                None => None,
            };
            line("ZaloPay", zalopay);
            let vnpay = match &state.vnpay {
                Some(v) => {
                    let txn = format!("fecocheck{}", uuid::Uuid::new_v4().simple());
                    let now = time::OffsetDateTime::now_utc();
                    let created = now
                        .to_offset(time::macros::offset!(+7))
                        .format(time::macros::format_description!(
                            "[year][month][day][hour][minute][second]"
                        ))
                        .unwrap_or_default();
                    // Mã giao dịch không tồn tại: VNPAY trả 91 khi TmnCode và chữ ký đúng.
                    Some(
                        v.query(&txn, &created, now, "127.0.0.1")
                            .await
                            .map(|_| "vnp_ResponseCode 91: không tìm thấy giao dịch thử".to_owned())
                            .map_err(|e| e.to_string()),
                    )
                }
                None => None,
            };
            line("VNPAY", vnpay);
            let momo = match &state.momo {
                Some(m) => Some(m.check().await),
                None => None,
            };
            line("MoMo", momo);
            let misa = match &state.misa {
                Some(m) => Some(
                    m.check()
                        .await
                        .map(|()| "lấy được token".to_owned())
                        .map_err(|e| e.to_string()),
                ),
                None => None,
            };
            line("MISA", misa);
            if failed > 0 {
                return Err(format!("{failed} dịch vụ báo lỗi"));
            }
        }
        "mail-dns" => {
            let (domain, selector) = (arg(&args, 1)?, arg(&args, 2)?);
            let servers = if state.dns_servers.is_empty() {
                vec!["1.1.1.1:53".parse().unwrap(), "8.8.8.8:53".parse().unwrap()]
            } else {
                state.dns_servers.clone()
            };
            let report = feco_server::maildns::check(&servers, domain, selector)
                .await
                .map_err(|e| e.to_string())?;
            println!("SPF:   {}", report.spf.as_deref().unwrap_or("(không có)"));
            println!("DKIM:  {}", report.dkim.as_deref().unwrap_or("(không có)"));
            println!("DMARC: {}", report.dmarc.as_deref().unwrap_or("(không có)"));
            if report.ok() {
                println!("đạt");
            } else {
                for p in &report.problems {
                    println!("- {p}");
                }
                println!(
                    "
Bản ghi gợi ý:"
                );
                let include = args
                    .get(3)
                    .map(String::as_str)
                    .unwrap_or("<include của máy chủ gửi>");
                let rua = args
                    .get(4)
                    .cloned()
                    .unwrap_or_else(|| format!("dmarc@{domain}"));
                for (name, value) in
                    feco_server::maildns::recommended(domain, selector, include, &rua)
                {
                    println!("  {name}  TXT  \"{value}\"");
                }
                return Err("tên miền chưa đủ SPF, DKIM, DMARC".into());
            }
        }
        "admin-set" => {
            let email = arg(&args, 1)?;
            let roles: Vec<feco_server::admin::Role> = match arg(&args, 2)? {
                "none" => Vec::new(),
                list => list
                    .split(',')
                    .map(|r| {
                        feco_server::admin::Role::parse(r.trim())
                            .ok_or(format!("vai trò không hợp lệ: {r}"))
                    })
                    .collect::<Result<_, _>>()?,
            };
            feco_server::admin::set_member(&state, &reviewer, email, &roles).await?;
            println!("đã cập nhật vai trò quản trị của {email}");
        }
        "role-set" => {
            let email = arg(&args, 1)?;
            let spec = arg(&args, 2)?;
            let reason = args.get(3..).map(|r| r.join(" ")).unwrap_or_default();
            let (role, subroles) = match spec.split_once(':') {
                Some(("admin", list)) => (
                    feco_server::roles::PlatformRole::Admin,
                    list.split(',')
                        .map(|r| {
                            feco_server::admin::Role::parse(r.trim())
                                .ok_or(format!("vai trò con không hợp lệ: {r}"))
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                ),
                _ => (
                    feco_server::roles::PlatformRole::parse(spec)
                        .ok_or(format!("vai trò không hợp lệ: {spec}"))?,
                    Vec::new(),
                ),
            };
            // Cấp vai trò chỉ cho tài khoản đã xác minh email.
            let target = feco_server::admin::subject_by_email(&state, email).await?;
            let by = feco_server::roles::ChangedBy {
                subject: None,
                name: reviewer.clone(),
            };
            let before = feco_server::roles::set_role(
                &state.db, target, email, role, &subroles, &by, &reason,
            )
            .await
            .map_err(|e| e.to_string())?;
            println!("{email}: {} → {}", before.as_str(), role.as_str());
        }
        "role-requests" => {
            for r in feco_server::roles::pending_requests(&state.db)
                .await
                .map_err(|e| e.to_string())?
            {
                println!(
                    "{}	{}	{}	{}	{}",
                    r.id, r.email, r.role, r.created_at, r.note
                );
            }
        }
        "wallet-check" => {
            let c = feco_server::wallet::check_ledger(&state.db)
                .await
                .map_err(|e| e.to_string())?;
            println!(
                "tài khoản: {}, bút toán: {}, tổng số dư: {}, lệch: {}, không cân: {}",
                c.accounts,
                c.txns,
                c.total,
                c.mismatched.len(),
                c.unbalanced.len()
            );
            if !c.ok() {
                return Err("sổ cái V-Coin không khớp".into());
            }
            println!("đạt");
        }
        "role-decide" => {
            let id: uuid::Uuid = arg(&args, 1)?
                .parse()
                .map_err(|_| "mã yêu cầu không hợp lệ")?;
            let approve = match arg(&args, 2)? {
                "approve" => true,
                "reject" => false,
                other => return Err(format!("phải là approve hoặc reject: {other}")),
            };
            let note = args.get(3..).map(|r| r.join(" ")).unwrap_or_default();
            if approve && !feco_server::admin::requester_email_verified(&state, id).await? {
                return Err("người xin chưa xác minh email, chưa duyệt được".into());
            }
            let by = feco_server::roles::ChangedBy {
                subject: None,
                name: reviewer.clone(),
            };
            feco_server::roles::decide(&state, id, approve, &by, &note)
                .await
                .map_err(|e| e.to_string())?;
            println!("đã xử lý yêu cầu {id}");
        }
        "payment-link" => {
            if state.environment.is_production() {
                return Err("chỉ dùng ngoài production".into());
            }
            let request = arg(&args, 1)?
                .parse()
                .map_err(|_| "payment-request-id không hợp lệ")?;
            let charge = payments::charge(&state, request).await.map_err(o_err)?;
            let link = payments::start(
                &state,
                charge.customer,
                request,
                arg(&args, 2)?,
                "127.0.0.1",
                time::OffsetDateTime::now_utc(),
            )
            .await
            .map_err(o_err)?;
            println!(
                "giao dịch {} ({})
{}",
                link.gateway_ref, link.transaction, link.order_url
            );
        }
        "payment-check" => {
            let status = payments::confirm(
                &state,
                arg(&args, 1)?,
                "query",
                time::OffsetDateTime::now_utc(),
            )
            .await
            .map_err(o_err)?;
            println!("trạng thái: {}", status.as_str());
        }
        "refund" => {
            let tx = arg(&args, 1)?
                .parse()
                .map_err(|_| "transaction-id không hợp lệ")?;
            let amount: i64 = arg(&args, 2)?
                .replace(['.', ','], "")
                .parse()
                .map_err(|_| "số tiền phải là số")?;
            let id = payments::request_refund(
                &state,
                tx,
                amount,
                &args[3..].join(" "),
                payments::Requester::Admin(reviewer.clone()),
                None,
            )
            .await
            .map_err(o_err)?;
            let r = payments::refund(&state, id).await.map_err(o_err)?;
            println!("lệnh hoàn {id}: {}", r.label(true));
        }
        "refunds" => {
            for r in payments::open_refunds(&state).await.map_err(o_err)? {
                println!(
                    "{} giao dịch {} {} [{}] cần {} duyệt, đã duyệt {:?} — {}",
                    r.id,
                    r.transaction_id,
                    r.amount_vnd,
                    r.status,
                    r.approvals_needed(),
                    r.approvals,
                    r.reason
                );
            }
        }
        "refund-approve" => {
            let id = arg(&args, 1)?
                .parse()
                .map_err(|_| "refund-id không hợp lệ")?;
            let r = payments::approve_refund(&state, id, &reviewer)
                .await
                .map_err(o_err)?;
            println!("lệnh hoàn {id}: {}", r.label(true));
        }
        "refund-resolve" => {
            let id = arg(&args, 1)?
                .parse()
                .map_err(|_| "refund-id không hợp lệ")?;
            let outcome = payments::Resolution::parse(arg(&args, 2)?)
                .ok_or("kết quả phải là refunded hoặc not_refunded")?;
            let note = args.get(3..).map(|a| a.join(" ")).unwrap_or_default();
            let r = payments::resolve_refund(&state, id, &reviewer, outcome, &note)
                .await
                .map_err(o_err)?;
            println!("lệnh hoàn {id}: {}", r.label(true));
        }
        "payments-due" => {
            let r = payments::process_due(&state, time::OffsetDateTime::now_utc())
                .await
                .map_err(o_err)?;
            println!(
                "đã truy vấn {} giao dịch, {} lệnh hoàn; hủy {} lệnh nạp quá hạn; gửi tiếp {} lệnh rút; làm nốt {} khoản đã thu",
                r.checked, r.refunds_checked, r.topups_expired, r.withdrawals_resumed, r.repaired
            );
        }
        "reconcile" => {
            let now = time::OffsetDateTime::now_utc();
            let day = match args.get(1) {
                Some(d) => time::Date::parse(
                    d,
                    &time::macros::format_description!("[year]-[month]-[day]"),
                )
                .map_err(|_| "ngày phải dạng yyyy-mm-dd")?,
                None => now
                    .to_offset(time::macros::offset!(+7))
                    .date()
                    .previous_day()
                    .ok_or("không có ngày hôm trước")?,
            };
            let m = payments::reconcile(&state, day, now).await.map_err(o_err)?;
            println!("đối soát {day}: {} chênh lệch", m.len());
            for x in m {
                println!(
                    "  {} {} V-Eco {} / cổng {}",
                    x.gateway_ref, x.kind, x.local_amount, x.gateway_amount
                );
            }
        }
        "private" => {
            let app = arg(&args, 1)?;
            let owner = match arg(&args, 2)? {
                "none" => None,
                email => Some(subject_by_email(&state, email).await?),
            };
            if catalog::set_private(&state.db, &state.catalog, app, owner)
                .await
                .map_err(e)?
            {
                println!("đã cập nhật");
            } else {
                println!("không có app này trong danh mục");
            }
        }
        "order-deliver" => {
            let o = orders::by_code(&state.db, arg(&args, 1)?)
                .await
                .map_err(o_err)?;
            let position: i32 = arg(&args, 2)?.parse().map_err(|_| "mốc phải là số")?;
            let d = orders::Delivery {
                app_id: arg(&args, 3)?.to_owned(),
                app_version: arg(&args, 4)?.to_owned(),
                check_report: std::fs::read_to_string(arg(&args, 5)?).map_err(|e| e.to_string())?,
                notes: args.get(6).cloned().unwrap_or_default(),
            };
            orders::deliver(
                &state,
                o.id,
                position,
                &reviewer,
                &d,
                time::OffsetDateTime::now_utc(),
            )
            .await
            .map_err(o_err)?;
            println!("đã bàn giao mốc {position} của {}", o.code);
        }
        "order-message" => {
            let o = orders::by_code(&state.db, arg(&args, 1)?)
                .await
                .map_err(o_err)?;
            orders::post_message(&state, o.id, Some(&reviewer), &args[2..].join(" "))
                .await
                .map_err(o_err)?;
            println!("đã gửi tin nhắn");
        }
        "order-resolve" => {
            let o = orders::by_code(&state.db, arg(&args, 1)?)
                .await
                .map_err(o_err)?;
            let r = match arg(&args, 2)? {
                "continue" => orders::Resolution::Continue,
                "full" => orders::Resolution::FullRefund,
                "partial" => orders::Resolution::PartialRefund(
                    arg(&args, 3)?.parse().map_err(|_| "số tiền phải là số")?,
                ),
                other => {
                    return Err(format!(
                        "kết quả phải là continue, full hoặc partial, không phải {other}"
                    ))
                }
            };
            orders::resolve_dispute(&state, o.id, &reviewer, r)
                .await
                .map_err(o_err)?;
            println!("đã giải quyết tranh chấp và báo cho khách hàng");
        }
        "order-handover" => {
            let o = orders::by_code(&state.db, arg(&args, 1)?)
                .await
                .map_err(o_err)?;
            // Vào nơi lưu tệp riêng tư (container `files` khi dùng Blob), thay bàn giao cũ nếu có.
            feco_server::storage::files_store(&state)
                .put(
                    &orders::handover_key(&o),
                    feco_storage::Source::File(arg(&args, 2)?.into()),
                    &feco_storage::PutOptions::default(),
                )
                .await
                .map_err(|e| e.to_string())?;
            println!("đã lưu gói bàn giao cuối của {}", o.code);
        }
        "order-due" => {
            let n = orders::process_due(&state, time::OffsetDateTime::now_utc())
                .await
                .map_err(o_err)?;
            println!("đã tự nghiệm thu {n} mốc");
        }
        "tuf-enqueue" => tuf_enqueue(&state, &args[1..], &reviewer).await?,
        "storage-migrate" if arg(&args, 1)? == "files" => {
            if state.blob.is_none() {
                return Err("storage-migrate cần FECO_STORAGE=blob (và FECO_DOWNLOADS_BASE_URL, FECO_BLOB_SAS_DIR)".into());
            }
            let report =
                feco_server::storage::migrate_files(&state, |p| eprintln!("  đã chép {p}")).await?;
            for path in &report.missing {
                eprintln!("  không còn trên đĩa (giữ dòng CSDL): {path}");
            }
            println!(
                "xong: chép {} tệp, bỏ qua {} tệp đã có, {} tệp không còn trên đĩa",
                report.copied,
                report.skipped,
                report.missing.len()
            );
        }
        "storage-migrate" => {
            if arg(&args, 1)? != "tuf" {
                return Err(format!(
                    "storage-migrate: phần cần chuyển là `tuf` hoặc `files`\n\n{USAGE}"
                ));
            }
            let Some(blob) = &state.blob else {
                return Err("storage-migrate cần FECO_STORAGE=blob (và FECO_DOWNLOADS_BASE_URL, FECO_BLOB_SAS_DIR)".into());
            };
            let Some(tuf) = state
                .tuf
                .as_ref()
                .filter(|t| !t.repo.as_os_str().is_empty())
            else {
                return Err("storage-migrate tuf cần FECO_TUF_REPO (kho trên đĩa cần chép)".into());
            };
            let src: std::sync::Arc<dyn feco_storage::Store> =
                std::sync::Arc::new(feco_storage::FsStore::new(&tuf.repo));
            let dst: std::sync::Arc<dyn feco_storage::Store> = blob.tuf.clone();
            eprintln!("chép {} → {}", src.describe(), dst.describe());
            // Giữ khóa của hàng đợi ký: bộ xử lý (nếu máy chủ còn chạy) không ký trong lúc chép.
            let report = tuf_queue::with_offline_lock(&state, async {
                feco_server::storage::migrate_tuf(src, dst, |p| eprintln!("  đã chép {p}")).await
            })
            .await
            .map_err(e)??;
            println!(
                "xong: chép {} tệp, bỏ qua {} tệp đã có; kho trên Blob xác minh OK với {} target",
                report.copied, report.skipped, report.targets
            );
        }
        "tuf-offline" => {
            let sub = arg(&args, 1)?;
            if !matches!(sub, "init" | "rotate") {
                return Err(format!(
                    "tuf-offline chỉ dùng cho init và rotate; lệnh ghi khác dùng tuf-enqueue\n\n{USAGE}"
                ));
            }
            let mut tuf_args = args[1..].to_vec();
            // Kho trên Blob: chỉ ra container và tệp SAS của máy chủ nếu người gọi không chỉ.
            if let Some(blob) = &state.blob {
                if !tuf_args.iter().any(|a| a == "--repo") {
                    tuf_args.extend([
                        "--repo".to_owned(),
                        blob.tuf_url(),
                        "--sas-file".to_owned(),
                        blob.config
                            .sas_file(&blob.config.tuf_container)
                            .to_string_lossy()
                            .into_owned(),
                    ]);
                }
            }
            eprintln!("chờ khóa của hàng đợi ký...");
            let status = tuf_queue::with_offline_lock(&state, async {
                // FECO_TUF_OFFLINE: veco-tuf chỉ cho init và rotate ghi kho trên Blob khi được
                // gọi từ đây, lúc đang giữ khóa của hàng đợi ký (design B3.2).
                tokio::process::Command::new(feco_tuf_bin())
                    .args(&tuf_args)
                    .env("FECO_TUF_OFFLINE", "1")
                    .status()
                    .await
            })
            .await
            .map_err(e)?
            .map_err(|e| format!("không chạy được veco-tuf: {e}"))?;
            if !status.success() {
                return Err(format!("veco-tuf {sub} không thành công ({status})"));
            }
        }
        other => return Err(format!("lệnh không hợp lệ: {other}\n\n{USAGE}")),
    }
    Ok(())
}
