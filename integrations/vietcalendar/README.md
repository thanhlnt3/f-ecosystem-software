# Tích hợp VietCalendar với V-Eco

VietCalendar là ứng dụng lịch làm việc và lịch âm Việt Nam (Rust, egui + máy chủ API riêng) cho hệ sinh thái V-Eco. Các tính năng chính:
- xem Ngày, Tuần, Tháng, Năm, Lịch biểu;
- lịch âm Việt Nam (1900–2099), ngày lễ, ngày làm việc bù, lặp lại theo âm lịch và dương lịch;
- mời họp, phản hồi RSVP, tìm lịch đồng nghiệp, đặt phòng họp, nhập/xuất `.ics`;
- thông báo nhắc lịch hệ điều hành và bộ nhớ đệm SQLite ngoại tuyến.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop & máy chủ (`apps/desktop`, `apps/api-rs`) | https://github.com/Qaci-Vietsoft/VietCalendar | `v0.1.2` | `290d88058b1377be0803c9e33244e7799a2dc221` |

- Trong V-Eco, VietCalendar là **app desktop** có **máy chủ riêng** (`apps/api-rs`, PostgreSQL):
  - VietLauncher cài, mở, cập nhật và gỡ `vietcalendar-desktop` như mọi app con.
  - Khi mở từ VietLauncher, app nhận `FECO_LAUNCH_CODE`, `FECO_CLIENT_ID`, `FECO_ISSUER_URL`, `FECO_SERVER_URL`, `FECO_APP_DATA_DIR`, đổi mã qua `fsdk::session_from_launch` (hoặc `fsdk::login_with_browser` qua PKCE khi mở trực tiếp), rồi gửi access token tới `POST /api/auth/feco/exchange` của máy chủ VietCalendar.
  - Máy chủ VietCalendar kiểm tra token qua JWKS hoặc OAuth2 introspection (`FECO_INTROSPECTION_URL`), gọi `GET {FECO_SERVER_URL}v1/me` để lấy `sub` pairwise và `email` đã xác minh (`email_verified = true`), rồi cấp phiên làm việc.
- Hướng dẫn chạy thử nhanh từng bước trên Linux: [`THU-NGHIEM.md`](THU-NGHIEM.md).

## Dựng gói

V-Eco tự dựng gói từ mã nguồn. Cần Rust (1.85+) và Git (trên Windows dùng Git Bash).

```bash
integrations/vietcalendar/build.sh
scripts/dev-apps.sh vietcalendar
```

`build.sh` làm các bước sau:
1. lấy repo `Qaci-Vietsoft/VietCalendar` ở đúng commit trên vào `$FECO_EXT_DIR/vietcalendar/src` (mặc định `~/.feco-dev-ext/vietcalendar/src`; đặt `VIETCALENDAR_SRC` để dùng bản checkout có sẵn ở đúng commit);
2. chạy `cargo build --release --locked -p vietcalendar-desktop`;
3. chạy `v-dev validate` trên `apps/desktop/f-app.toml`;
4. sắp gói vào `~/.feco-dev-ext/vietcalendar/pkg` (hoặc thư mục truyền vào tham số 1) gồm tệp chạy theo nền tảng (`vietcalendar-desktop`, `vietcalendar-desktop.exe` hoặc `VietCalendar.app`), `assets/`, `licenses/` (`LICENSE`, `V-ECO-NOTICE.md`) và `SOURCE.txt`; trên Windows/macOS chạy thêm `v-dev pack`.

`scripts/dev-apps.sh vietcalendar` tạo client OAuth công khai trong Hydra (`redirect_uris`: `http://127.0.0.1:47280/callback`, scope `openid offline_access profile email locale`), ký gói vào kho TUF dev và ghi danh mục V-Store.

Lưu ý trên Windows: nếu tên thư mục người dùng có ký tự đặc biệt hoặc dấu cách, đặt `FECO_EXT_DIR=D:/veco-dev-ext` để tránh lỗi đường dẫn giữa Git Bash và Python.

## Chạy máy chủ VietCalendar trong môi trường dev (cổng tách biệt)

Dùng `docker-compose.yml` của VietCalendar với cổng tách biệt để không đụng hạ tầng V-Eco:
- App/API: `3191` · Mailpit: `8191` (SMTP `1191`) · PostgreSQL: `5591`.

| Biến môi trường (`apps/api-rs`) | Giá trị mẫu (dev) | Ghi chú |
|---|---|---|
| `FECO_ISSUER_URL` | `http://127.0.0.1:4444/` | Khớp `urls.self.issuer` của Hydra (kèm `/` cuối) |
| `FECO_SERVER_URL` | `http://127.0.0.1:8080/` | Địa chỉ `veco-server` để gọi `/v1/me` |
| `FECO_AUDIENCE` | `vietcalendar` | Bắt buộc khi bật `FECO_ISSUER_URL` |
| `FECO_CLIENT_ID` | `<client_id từ Hydra>` | Đối chiếu `client_id` khi token opaque không có `aud` |
| `FECO_INTROSPECTION_URL` | `http://127.0.0.1:4445/admin/oauth2/introspect` | Bắt buộc với token opaque mặc định của Hydra dev |

Biến cho app desktop khi dùng cổng 3191: `VIETCALENDAR_SERVER_URL=http://127.0.0.1:3191` (mặc định `http://127.0.0.1:3000`).

### Trên Windows, không cần Docker

`dev-server.sh` dựng và chạy máy chủ ngay trên máy, cùng cổng như trên (PostgreSQL riêng ở `5591`, dữ liệu trong `.dev/vietcalendar-pg`; thư gửi tới Mailpit của V-Eco ở `1025`):

```bash
integrations/vietcalendar/dev-server.sh build
PG_BIN=~/.local/feco-devtools/pgsql/bin integrations/vietcalendar/dev-server.sh postgres   # chạy nền
integrations/vietcalendar/dev-server.sh api                                               # chạy nền
curl -fsS http://127.0.0.1:3191/healthz
```

Máy chủ chỉ nhận đăng nhập V-Eco (`AUTH_LOCAL_ENABLED=false`) và không nạp dữ liệu mẫu (`SEED_DEMO=0`). Đã thử 16/12/2026: `/healthz` trả `{"ok":true}`, 14 migration chạy xong, `POST /api/v1/auth/feco/exchange` với token giả trả 401.

> Trên Linux, `apps/api-rs/src/feco.rs` chỉ cho phép `https://` hoặc loopback (`127.0.0.1`, `::1`, `localhost`). Tệp `compose.feco-linux.yml` bật `network_mode: host` để container API gọi được `veco-server` và Hydra trên host.

## Đã thử trên máy dev (14/12/2026)

- Quét `Qaci-Vietsoft/VietCalendar@290d88058b1377be0803c9e33244e7799a2dc221` bằng `scripts/scan-integration.sh`: `critical 0`, `high 0`, `medium 16`, `info 0` (xem `SCAN.md`).
- Chạy `integrations/vietcalendar/build.sh` trên Linux x64: dựng `vietcalendar-desktop` bản `--release --locked` và qua `v-dev validate` trên `apps/desktop/f-app.toml`.
- Quy trình kiểm tra tích hợp với `veco-server` và VietLauncher có trong [THU-NGHIEM.md](THU-NGHIEM.md).

## Quét bảo mật và giấy phép

- Kết quả quét: `SCAN.md` (ngoại lệ trong `scan-allow.toml`).
- Giấy phép và nguồn: `NOTICE.md`.
