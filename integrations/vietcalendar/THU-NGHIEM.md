# Thử nghiệm nhanh V-Eco + VietCalendar trong V-Launcher (Linux)

Cần **3 cửa sổ terminal** (Terminal 1 để chạy suốt lúc thử). Các bước theo đúng hướng dẫn của repo: `README.md` (mục *Hướng dẫn chạy hệ thống* bước 2, 3, 6, 13), `scripts/dev-launcher.sh` và `scripts/dev-apps.sh`. Repo `Qaci-Vietsoft/VietCalendar` là công khai, không cần đăng nhập GitHub.

## Terminal 1 – Hạ tầng V-Eco, kho TUF và `veco-server` (để chạy, không đóng)

Theo `README.md` bước 2, 3, 6 (`infra/docker-compose.yml`, `scripts/dev-launcher.sh setup`, `cargo run -p feco-server`):

```bash
cd <thư-mục-repo-V-Eco>
docker compose -f infra/docker-compose.yml up -d --wait
scripts/dev-launcher.sh setup
FECO_ENV=dev FECO_LAUNCHER_CLIENT_ID="$(cat .dev/launcher-client-id)" \
  FECO_TUF_REPO="$PWD/.dev/tuf/repo" \
  FECO_TUF_SIGN_KEYS="$PWD/.dev/tuf/keys/targets.pk8,$PWD/.dev/tuf/keys/snapshot.pk8,$PWD/.dev/tuf/keys/timestamp.pk8" \
  cargo run -p feco-server --bin veco-server
```

Chờ tới dòng `veco-server đang chạy`, rồi để nguyên terminal này.

## Terminal 2 – Dựng gói VietCalendar, ký vào kho dev và chạy server VietCalendar

Theo `integrations/vietcalendar/README.md` và `scripts/dev-apps.sh vietcalendar`:

```bash
cd <thư-mục-repo-V-Eco>
integrations/vietcalendar/build.sh
VIETCALENDAR_VERSION="0.1.2-dev.$(date +%Y%m%d%H%M%S)" scripts/dev-apps.sh vietcalendar
APP_PORT=3191 MAILPIT_PORT=8191 POSTGRES_PORT=5591 SMTP_PORT=1191 \
  PUBLIC_URL=http://127.0.0.1:3191 \
  FECO_VIETCALENDAR_CLIENT_ID="$(cat .dev/vietcalendar-client-id)" \
  docker compose -p vietcal-feco-e2e \
    -f ~/.feco-dev-ext/vietcalendar/src/docker-compose.yml \
    -f integrations/vietcalendar/compose.feco-linux.yml up -d --build --wait
```

Server VietCalendar chạy nền ở `http://127.0.0.1:3191` (`/healthz`); terminal này dùng xong có thể đóng.

## Terminal 3 – Mở V-Launcher

Theo `README.md` bước 6 và `scripts/dev-launcher.sh env` (kèm `VIETCALENDAR_SERVER_URL` trỏ tới server ở Terminal 2):

```bash
cd <thư-mục-repo-V-Eco>
export FECO_LAUNCHER_CLIENT_ID="$(cat .dev/launcher-client-id)"
export FECO_LAUNCHER_TUF="$PWD/.dev/tuf/repo"
export FECO_LAUNCHER_SERVER=http://127.0.0.1:8080/
export FECO_LAUNCHER_HYDRA=http://127.0.0.1:4444/
export VIETCALENDAR_SERVER_URL=http://127.0.0.1:3191
cargo run -p feco-launcher
```

Trong V-Launcher:
1. **Đăng nhập:** bấm **Đăng nhập** → `admin@f-eco.local`, mật khẩu trong `.dev/admin-password`.
2. **Cài / Cập nhật:** **Cửa hàng** → **VietCalendar** → **Cài đặt** (hoặc **Cập nhật**).
3. **Mở:** **Thư viện** → **Mở** VietCalendar → đồng ý cấp quyền lần đầu → app tự đăng nhập và hiện lịch (từ `v0.1.2`, mục đăng nhập trong VietCalendar đổi tên thành **Đăng nhập V-Eco** khi đăng nhập trực tiếp ngoài V-Launcher).
4. **Thử & Gỡ:** tạo sự kiện (`C`), bật/tắt âm lịch (`L`), rồi **Thư viện** → `...` → **Gỡ cài đặt**.

> Nếu V-Launcher báo metadata TUF hết hạn (hạn 1 giờ), chạy `scripts/dev-launcher.sh refresh` rồi bấm **Đồng bộ**.

## Dừng và dọn dẹp

Đóng V-Launcher, bấm `Ctrl+C` ở Terminal 1, rồi tắt các container (thêm `-v` nếu muốn xóa dữ liệu thử, theo `README.md` bước 13):

```bash
cd <thư-mục-repo-V-Eco>
docker compose -f infra/docker-compose.yml down
docker compose -p vietcal-feco-e2e \
  -f ~/.feco-dev-ext/vietcalendar/src/docker-compose.yml \
  -f integrations/vietcalendar/compose.feco-linux.yml down
```
