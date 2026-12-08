# Thử nghiệm nhanh F-Eco + VietCalendar trên máy

Cần **3 cửa sổ terminal**. Terminal 1 và 2 chạy server và phải **để mở suốt** lúc thử; đóng chúng là server tắt.

Mọi lệnh đều chạy trong thư mục gốc repo F-Eco (nhánh `integrate/vietcalendar`):

```bash
cd <thư-mục-repo-F-Eco>
```

> Dựng VietCalendar từ mã nguồn cần quyền đọc repo private `XyzHuy/vietcalendar` (đăng nhập `gh auth login`).

## Terminal 1 – Hạ tầng và máy chủ F-Eco (để chạy, không đóng)

```bash
cd <thư-mục-repo-F-Eco>
docker compose -f infra/docker-compose.yml up -d --wait     # Postgres, Kratos, Hydra, Mailpit
scripts/dev-launcher.sh setup                               # chỉ cần lần đầu: khóa, kho TUF, .dev/launcher-client-id
FECO_ENV=dev FECO_LAUNCHER_CLIENT_ID="$(cat .dev/launcher-client-id)" \
  FECO_TUF_REPO="$PWD/.dev/tuf/repo" \
  FECO_TUF_SIGN_KEYS="$PWD/.dev/tuf/keys/targets.pk8,$PWD/.dev/tuf/keys/snapshot.pk8,$PWD/.dev/tuf/keys/timestamp.pk8" \
  cargo run -p feco-server --bin feco-server
```

Chờ tới dòng `feco-server đang chạy`. Để nguyên terminal này.

## Terminal 2 – Dựng gói VietCalendar và chạy server VietCalendar

```bash
cd <thư-mục-repo-F-Eco>
integrations/vietcalendar/build.sh          # dựng gói từ commit đã ghim (lần đầu mất vài phút)
scripts/dev-apps.sh vietcalendar            # đưa VietCalendar vào kho app dev (Cửa hàng)

APP_PORT=3191 MAILPIT_PORT=8191 POSTGRES_PORT=5591 SMTP_PORT=1191 \
  PUBLIC_URL=http://127.0.0.1:3191 \
  docker compose -p vietcal-feco-e2e -f ~/.feco-dev-ext/vietcalendar/src/docker-compose.yml up -d --build --wait
```

Server VietCalendar chạy nền trong Docker; terminal này dùng xong có thể đóng.

Địa chỉ: F-Eco http://127.0.0.1:8080 · Mailpit F-Eco http://127.0.0.1:8025 · VietCalendar http://127.0.0.1:3191 (kiểm tra `/healthz`) · Mailpit VietCalendar http://127.0.0.1:8191

## Terminal 3 – Mở F-Launcher (để chạy khi đang thử)

```bash
cd <thư-mục-repo-F-Eco>
export FECO_LAUNCHER_CLIENT_ID="$(cat .dev/launcher-client-id)"
export FECO_LAUNCHER_TUF="$PWD/.dev/tuf/repo"
export FECO_LAUNCHER_SERVER=http://127.0.0.1:8080/
export FECO_LAUNCHER_HYDRA=http://127.0.0.1:4444/
export VIETCALENDAR_SERVER_URL=http://127.0.0.1:3191
cargo run -p feco-launcher
```

Trong F-Launcher:

1. **Đăng nhập:** bấm **Đăng nhập** ở góc dưới trái → trình duyệt mở trang F-Eco → `admin@f-eco.local`, mật khẩu trong tệp `.dev/admin-password`.
2. **Cài:** **Cửa hàng** → **VietCalendar** → **Cài đặt** (đã cài bản cũ thì bấm **Cập nhật**).
3. **Mở:** **Thư viện** → **Mở** VietCalendar → lần đầu đồng ý cấp quyền → app tự đăng nhập, hiện avatar và **Lịch cá nhân**.
4. **Thử:** tạo sự kiện (phím `C`), bật/tắt âm lịch (phím `L`), đổi chế độ xem Ngày/Tuần/Tháng/Năm.
5. **Gỡ:** **Thư viện** → menu `...` của VietCalendar → **Gỡ cài đặt**.

Nếu F-Launcher báo "Dữ liệu phân phối của máy chủ đã hết hạn": metadata TUF chỉ có hạn 1 giờ. Với lệnh ở Terminal 1 (có `FECO_TUF_REPO`, `FECO_TUF_SIGN_KEYS`), máy chủ tự ký lại mỗi 5 phút; nếu vẫn báo, chạy `scripts/dev-launcher.sh refresh` rồi bấm **Đồng bộ**.

Nếu bấm Đăng nhập báo "127.0.0.1 refused to connect": Terminal 1 chưa chạy `feco-server` (hoặc đã bị đóng).

## Dừng và dọn dẹp

1. Đóng F-Launcher; ở Terminal 1 bấm `Ctrl+C` để tắt `feco-server`.
2. Tắt các container (thêm `-v` nếu muốn xóa luôn dữ liệu thử):

```bash
cd <thư-mục-repo-F-Eco>
docker compose -f infra/docker-compose.yml down
docker compose -p vietcal-feco-e2e -f ~/.feco-dev-ext/vietcalendar/src/docker-compose.yml down
```
