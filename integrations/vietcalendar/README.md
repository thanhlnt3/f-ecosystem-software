# Tích hợp VietCalendar với F-Eco

VietCalendar là ứng dụng lịch làm việc và lịch âm Việt Nam cho hệ sinh thái F-Eco. Mã nguồn gốc: https://github.com/XyzHuy/vietcalendar (commit ghim trong `VIETCALENDAR_COMMIT`).

## Kiến trúc

VietCalendar gồm hai phần chính:
- **App desktop** (`apps/desktop`, Rust + `egui`/`eframe`): giao diện lịch (Ngày, Tuần, Tháng, Năm, Lịch biểu), lịch âm 1900–2099, tìm người, đặt phòng họp, nhắc lịch hệ điều hành và bộ nhớ đệm SQLite ngoại tuyến.
- **Máy chủ riêng** (`apps/api-rs`, Rust + PostgreSQL): lưu trữ lịch, sự kiện, lời mời và xác thực phiên VietCalendar.

### Đăng nhập qua F-Eco OIDC

1. Khi mở từ F-Launcher, app desktop nhận `FECO_LAUNCH_CODE`, `FECO_CLIENT_ID`, `FECO_ISSUER_URL`, `FECO_SERVER_URL`, `FECO_APP_DATA_DIR` từ launcher và đổi mã qua `fsdk::session_from_launch` (hoặc dùng `fsdk::login_with_browser` qua PKCE nếu mở trực tiếp).
2. App gửi access token F-Eco tới máy chủ VietCalendar (`POST /api/auth/feco/exchange`).
3. Máy chủ VietCalendar kiểm tra token qua JWKS hoặc OAuth2 introspection (`FECO_INTROSPECTION_URL`), gọi `GET {FECO_SERVER_URL}v1/me` để lấy `sub` pairwise và `email` đã xác minh (`email_verified = true`), rồi cấp phiên làm việc của VietCalendar.

> **Lưu ý cấu hình client:** `apps/desktop/src/auth.rs` gọi `fsdk::Config::from_env()` mà chưa gắn `.scopes("openid offline_access profile email")`, nên nếu không đặt `FSDK_SCOPES="openid offline_access profile email"`, F-SDK chỉ xin `openid offline_access profile` và `/v1/me` sẽ không trả về `email` cho `apps/api-rs`.

## Dựng gói desktop

`integrations/vietcalendar/build.sh` tải mã nguồn tại đúng commit trong `VIETCALENDAR_COMMIT` vào thư mục ngoài kho F-Eco (`~/.feco-dev-ext/vietcalendar/src`), dựng `vietcalendar-desktop`, chạy `f-dev validate` trên `apps/desktop/f-app.toml`, và chạy `f-dev pack` cho các nền tảng khai báo trong manifest (`windows-x64`, `macos-arm64`, `macos-x64`; trên Linux `build.sh` vẫn xuất gói dev `linux-x64` để đưa vào kho TUF cục bộ):

```bash
integrations/vietcalendar/build.sh
```

## Chạy máy chủ VietCalendar trong môi trường dev (cổng tách biệt)

Dùng `docker-compose.yml` của kho VietCalendar với tên project và cổng tách biệt (không đụng cổng `3000`/`5432`/`8025` của máy chủ khác):

- App/API: `3191`
- Mailpit: `8191` (SMTP `1191`)
- PostgreSQL: `5591`

```bash
APP_PORT=3191 MAILPIT_PORT=8191 POSTGRES_PORT=5591 SMTP_PORT=1191 \
  PUBLIC_URL=http://127.0.0.1:3191 \
  docker compose -p vietcal-feco-e2e -f /đường/dẫn/vietcalendar/docker-compose.yml up -d --build --wait
```

### Biến môi trường cần cho máy chủ VietCalendar (`apps/api-rs`)

| Biến | Giá trị mẫu (dev) | Ghi chú |
|---|---|---|
| `FECO_ISSUER_URL` | `http://127.0.0.1:4444/` | Khớp `urls.self.issuer` của Hydra (kèm `/` cuối) |
| `FECO_SERVER_URL` | `http://127.0.0.1:8080/` | Địa chỉ `feco-server` để gọi `/v1/me` |
| `FECO_AUDIENCE` | `vietcalendar` | Bắt buộc khi bật `FECO_ISSUER_URL` |
| `FECO_CLIENT_ID` | `<client_id từ Hydra>` | Dùng để đối chiếu `client_id` khi token opaque không có `aud` |
| `FECO_INTROSPECTION_URL` | `http://127.0.0.1:4445/admin/oauth2/introspect` | Bắt buộc với token opaque mặc định của Hydra dev |

> Lưu ý mạng Docker trên Linux: `apps/api-rs/src/feco.rs` chỉ cho phép `https://` hoặc địa chỉ loopback (`127.0.0.1`, `::1`, `localhost`). Khi chạy `api-rs` trong container cùng `feco-server`/Hydra trên host, cần `network_mode: host` (hoặc chạy `api-rs` trực tiếp trên host trỏ tới Postgres cổng `5591`).

### Biến môi trường cần cho app desktop (`vietcalendar-desktop`)

| Biến | Giá trị mẫu (dev) | Ghi chú |
|---|---|---|
| `VIETCALENDAR_SERVER_URL` | `http://127.0.0.1:3191` | Mặc định trong app là `http://127.0.0.1:3000` |
| `FSDK_SCOPES` | `openid offline_access profile email` | Cần `email` để `exchange_feco` nhận `email_verified = true` |

## Đưa vào kho TUF và danh mục F-Store dev

Sau khi chạy hạ tầng F-Eco, `feco-server` và `scripts/dev-launcher.sh setup`:

```bash
integrations/vietcalendar/build.sh
scripts/dev-apps.sh vietcalendar
```

Lệnh này tạo client OAuth công khai trong Hydra (`redirect_uris`: `http://127.0.0.1:47280/callback`, scope `openid offline_access profile email`), ký gói vào kho TUF dev, ghi app vào danh mục F-Store và in biến môi trường cần đặt cho máy chủ VietCalendar.

## Quét bảo mật và giấy phép

- Kết quả quét: `SCAN.md` (ngoại lệ trong `scan-allow.toml`).
- Giấy phép và nguồn: `NOTICE.md`.
