# Thử VietCalendar v0.1.4 trong VietLauncher (Linux)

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

## Gói VietCalendar

```bash
export FECO_EXT_DIR="$PWD/.dev/vietcalendar-ext"
integrations/vietcalendar/build.sh
VIETCALENDAR_VERSION="0.1.4-dev.$(date -u +%Y%m%d%H%M%S)" scripts/dev-apps.sh vietcalendar
```

Hậu tố `dev` giúp phân biệt các lần ký gói trong kho thử nghiệm. Mã nguồn
luôn được kiểm tra theo commit của tag `v0.1.4` trong [README.md](README.md).

## VietLauncher

```bash
scripts/dev-launcher.sh refresh
systemd-run --user --unit vietlauncher-owner --collect --working-directory="$PWD" \
  --setenv="PATH=$PATH" --setenv="DISPLAY=${DISPLAY:-:1}" --setenv="XAUTHORITY=${XAUTHORITY:-$HOME/.Xauthority}" bash -c '
    export FECO_LAUNCHER_CLIENT_ID="$(cat .dev/launcher-client-id)"
    export FECO_LAUNCHER_TUF="$PWD/.dev/tuf/repo"
    export FECO_LAUNCHER_SERVER=http://127.0.0.1:8080/
    export FECO_LAUNCHER_HYDRA=http://127.0.0.1:4444/
    exec cargo run --locked -p feco-launcher --bin vietlauncher
  '
```

1. Bấm **Đăng nhập** và dùng tài khoản quản trị dev cùng mật khẩu trong `.dev/admin-password`.
2. Mở **Cửa hàng → VietCalendar → Cài đặt** (hoặc **Cập nhật**).
3. Mở **Thư viện → VietCalendar → Mở**.
4. App mở thẳng lịch trên máy, không hỏi đăng nhập hay cấp quyền. Tạo sự kiện (`C`), bật/tắt
   âm lịch (`L`), đóng app rồi mở lại và kiểm tra sự kiện còn nguyên.

Liên kết Google, Microsoft cần client ID (xem [README.md](README.md)).

Metadata TUF hết hạn sau một giờ. Từ thư mục gốc repo, chạy
`scripts/dev-launcher.sh refresh`, rồi bấm **Đồng bộ** trong VietLauncher.

## Dừng

Đóng cửa sổ VietCalendar.

```bash
systemctl --user stop vietlauncher-owner veco-dev-server
docker compose -f infra/docker-compose.yml down
```
