# Thử nghiệm nhanh F-Eco + VietCalendar cục bộ

> Lưu ý: dựng VietCalendar từ nguồn (`integrations/vietcalendar/build.sh`) cần quyền đọc repo private `XyzHuy/vietcalendar`.

## 1. Khởi động hai hệ thống (nếu chưa chạy)

```bash
cd /home/huy_vu/orca/workspaces/f-ecosystem-software/cutlassfish   # thư mục gốc repo F-Eco (nhánh integrate/vietcalendar)

# F-Eco
docker compose -f infra/docker-compose.yml up -d --wait
scripts/dev-launcher.sh setup            # tạo .dev/launcher-client-id, kho TUF (chạy một lần)
# Chạy feco-server ở một terminal riêng và để nó chạy (Ctrl+C để tắt):
FECO_ENV=dev FECO_LAUNCHER_CLIENT_ID="$(cat .dev/launcher-client-id)" cargo run -p feco-server
# Mở terminal khác, cd lại thư mục trên, rồi:
integrations/vietcalendar/build.sh
scripts/dev-apps.sh vietcalendar

# VietCalendar server (cổng tách biệt 3191/8191/5591)
APP_PORT=3191 MAILPIT_PORT=8191 POSTGRES_PORT=5591 SMTP_PORT=1191 \
  PUBLIC_URL=http://127.0.0.1:3191 \
  docker compose -p vietcal-feco-e2e -f ~/.feco-dev-ext/vietcalendar/src/docker-compose.yml up -d --build --wait
```

- Địa chỉ đang mở: F-Eco `http://127.0.0.1:8080`, Mailpit F-Eco `http://127.0.0.1:8025`, VietCalendar `http://127.0.0.1:3191`, Mailpit VietCalendar `http://127.0.0.1:8191`.

## 2. Mở F-Launcher và thử VietCalendar

```bash
cd /home/huy_vu/orca/workspaces/f-ecosystem-software/cutlassfish   # thư mục gốc repo F-Eco (nhánh integrate/vietcalendar)
export FECO_LAUNCHER_CLIENT_ID="$(cat .dev/launcher-client-id)"
export FECO_LAUNCHER_TUF="$PWD/.dev/tuf/repo"
export FECO_LAUNCHER_SERVER=http://127.0.0.1:8080/
export FECO_LAUNCHER_HYDRA=http://127.0.0.1:4444/
export VIETCALENDAR_SERVER_URL=http://127.0.0.1:3191
cargo run -p feco-launcher
```

1. **Đăng nhập F-Launcher:** bấm **Đăng nhập** -> đăng nhập `admin@f-eco.local` với mật khẩu trong tệp `.dev/admin-password`.
2. **Cài đặt:** vào **Cửa hàng** -> chọn **VietCalendar** -> bấm **Cài đặt**.
3. **Mở & SSO:** vào **Thư viện** -> bấm **Mở** VietCalendar -> đồng ý cấp quyền ở lần đầu -> app tự đăng nhập SSO và tải **Lịch cá nhân**.
4. **Dùng thử:** tạo sự kiện (`C`), bật/tắt lịch âm (`L`), chuyển xem Ngày/Tuần/Tháng/Năm.
5. **Gỡ cài đặt:** quay lại **Thư viện** trong F-Launcher -> menu `...` của VietCalendar -> **Gỡ cài đặt**.

## 3. Dừng và dọn dẹp

```bash
cd /home/huy_vu/orca/workspaces/f-ecosystem-software/cutlassfish   # thư mục gốc repo F-Eco (nhánh integrate/vietcalendar)
pkill -f "feco-server" || true
pkill -f "vietcalendar-api" || true
docker compose -f infra/docker-compose.yml down -v
docker compose -p vietcal-feco-e2e -f ~/.feco-dev-ext/vietcalendar/src/docker-compose.yml down -v
```
