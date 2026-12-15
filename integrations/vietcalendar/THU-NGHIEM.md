# Thử V-Eco và VietCalendar v0.1.2 trong VietLauncher (Linux)

Chạy các lệnh từ thư mục gốc repo V-Eco. Dùng Docker Compose cho hạ tầng và
`systemd-run --user` để các chương trình tiếp tục chạy khi đóng terminal.

## Hạ tầng V-Eco, kho TUF và máy chủ

```bash
docker compose -f infra/docker-compose.yml up -d --wait
scripts/dev-launcher.sh setup
systemd-run --user --unit veco-dev-server --collect --working-directory="$PWD" \
  --setenv="PATH=$PATH" bash -c '
    export FECO_ENV=dev FECO_LAUNCHER_CLIENT_ID="$(cat .dev/launcher-client-id)"
    export FECO_TUF_REPO="$PWD/.dev/tuf/repo"
    export FECO_TUF_SIGN_KEYS="$PWD/.dev/tuf/keys/targets.pk8,$PWD/.dev/tuf/keys/snapshot.pk8,$PWD/.dev/tuf/keys/timestamp.pk8"
    exec cargo run --locked -p feco-server --bin veco-server
  '
```

Chờ `curl -fsS http://127.0.0.1:8080/healthz` thành công. Xem tiến độ với
`journalctl --user -u veco-dev-server -f`.

## Gói VietCalendar và máy chủ VietCalendar

```bash
export VIETCALENDAR_SRC="${VIETCALENDAR_SRC:-${FECO_EXT_DIR:-$HOME/.feco-dev-ext}/vietcalendar/src}"
export FECO_EXT_DIR="$PWD/.dev/vietcalendar-ext"
if [[ ! -d "$VIETCALENDAR_SRC" ]]; then
  unset VIETCALENDAR_SRC
fi
integrations/vietcalendar/build.sh
export VIETCALENDAR_SRC="${VIETCALENDAR_SRC:-$FECO_EXT_DIR/vietcalendar/src}"
VIETCALENDAR_VERSION="0.1.2-dev.$(date -u +%Y%m%d%H%M%S)" scripts/dev-apps.sh vietcalendar
APP_PORT=3191 MAILPIT_PORT=8191 POSTGRES_PORT=5591 SMTP_PORT=1191 \
  PUBLIC_URL=http://127.0.0.1:3191 \
  FECO_VIETCALENDAR_CLIENT_ID="$(cat .dev/vietcalendar-client-id)" \
  docker compose -p vietcal-feco-e2e \
    -f "$VIETCALENDAR_SRC/docker-compose.yml" \
    -f integrations/vietcalendar/compose.feco-linux.yml up -d --build --wait
curl -fsS http://127.0.0.1:3191/healthz
```

Hậu tố `dev` giúp phân biệt các lần ký gói trong kho thử nghiệm. Mã nguồn
luôn được kiểm tra theo commit của tag `v0.1.2` trong [README.md](README.md).

## VietLauncher

```bash
scripts/dev-launcher.sh refresh
systemd-run --user --unit vietlauncher-owner --collect --working-directory="$PWD" \
  --setenv="PATH=$PATH" --setenv="DISPLAY=${DISPLAY:-:1}" --setenv="XAUTHORITY=${XAUTHORITY:-$HOME/.Xauthority}" bash -c '
    export FECO_LAUNCHER_CLIENT_ID="$(cat .dev/launcher-client-id)"
    export FECO_LAUNCHER_TUF="$PWD/.dev/tuf/repo"
    export FECO_LAUNCHER_SERVER=http://127.0.0.1:8080/
    export FECO_LAUNCHER_HYDRA=http://127.0.0.1:4444/
    export VIETCALENDAR_SERVER_URL=http://127.0.0.1:3191
    exec cargo run --locked -p feco-launcher --bin vietlauncher
  '
```

1. Bấm **Đăng nhập** và dùng tài khoản quản trị dev cùng mật khẩu trong `.dev/admin-password`.
2. Mở **Cửa hàng → VietCalendar → Cài đặt** (hoặc **Cập nhật**).
3. Mở **Thư viện → VietCalendar → Mở** và đồng ý cấp quyền nếu được hỏi.
4. Kiểm tra app đang đăng nhập qua V-Eco. Tạo sự kiện (`C`), xác nhận nó xuất hiện
   trên máy chủ VietCalendar và bật/tắt âm lịch (`L`).

Metadata TUF hết hạn sau một giờ. Từ thư mục gốc repo, chạy
`scripts/dev-launcher.sh refresh`, rồi bấm **Đồng bộ** trong VietLauncher.

## Dừng

Đóng cửa sổ VietCalendar. Dùng cùng đường dẫn `VIETCALENDAR_SRC` như lúc khởi động.

```bash
systemctl --user stop vietlauncher-owner veco-dev-server
docker compose -p vietcal-feco-e2e \
  -f "$VIETCALENDAR_SRC/docker-compose.yml" \
  -f integrations/vietcalendar/compose.feco-linux.yml down
docker compose -f infra/docker-compose.yml down
```
