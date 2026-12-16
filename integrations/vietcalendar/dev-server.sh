#!/usr/bin/env bash
# Máy chủ VietCalendar cho môi trường dev, không cần Docker (dùng trên Windows).
#   integrations/vietcalendar/dev-server.sh build     # dựng apps/api-rs từ mã nguồn đã ghim
#   integrations/vietcalendar/dev-server.sh postgres  # PostgreSQL riêng ở 127.0.0.1:5591
#   integrations/vietcalendar/dev-server.sh api       # API ở 127.0.0.1:3191, đăng nhập bằng V-Eco
# Cần: mã nguồn ở $VIETCALENDAR_SRC (mặc định ~/.feco-dev-ext/vietcalendar/src, do build.sh lấy),
# PG_BIN (thư mục có initdb, postgres, createdb), Hydra 4444/4445, veco-server 8080, Mailpit SMTP 1025,
# và .dev/vietcalendar-client-id (do scripts/dev-apps.sh vietcalendar tạo).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
src="${VIETCALENDAR_SRC:-${FECO_EXT_DIR:-$HOME/.feco-dev-ext}/vietcalendar/src}"
target="${CARGO_TARGET_DIR:-$src/target}"
bin="${PG_BIN:-}"; [ -n "$bin" ] && bin="$bin/"
data="$root/.dev/vietcalendar-pg"
# Mật khẩu chỉ dùng cho dev, giống docker-compose.yml của VietCalendar.
db_url=postgresql://vietcalendar:vietcalendar@127.0.0.1:5591/vietcalendar

case "${1:-}" in
  build)
    [ "$(git -C "$src" rev-parse HEAD)" = "$(sed -n 's/.*`\([0-9a-f]\{40\}\)`.*/\1/p' "$root/integrations/vietcalendar/README.md" | head -1)" ] ||
      { echo "mã nguồn ở $src không đúng commit ghim: chạy integrations/vietcalendar/build.sh" >&2; exit 1; }
    (cd "$src" && CARGO_TARGET_DIR="$target" cargo build --release --locked -p vietcalendar-api) >&2
    echo "$target/release/vietcalendar-api"
    ;;
  postgres)
    if [ ! -f "$data/PG_VERSION" ]; then
      mkdir -p "$data"
      pwfile="$(mktemp)"; printf 'vietcalendar' > "$pwfile"
      "${bin}initdb" -D "$data" -U vietcalendar --pwfile="$pwfile" -A scram-sha-256 -E UTF8 --locale=C >/dev/null
      rm -f "$pwfile"
      "${bin}pg_ctl" -D "$data" -o "-p 5591 -c listen_addresses=127.0.0.1" -w start >/dev/null
      PGPASSWORD=vietcalendar "${bin}createdb" -h 127.0.0.1 -p 5591 -U vietcalendar vietcalendar
      "${bin}pg_ctl" -D "$data" -w stop >/dev/null
    fi
    exec "${bin}postgres" -D "$data" -p 5591 -c listen_addresses=127.0.0.1
    ;;
  api)
    export DATABASE_URL="$db_url" HOST=127.0.0.1 PORT=3191 PUBLIC_URL=http://127.0.0.1:3191
    export SEED_DEMO="${SEED_DEMO:-0}" AUTH_LOCAL_ENABLED=false
    export SMTP_HOST=127.0.0.1 SMTP_PORT="${SMTP_PORT:-1025}" SMTP_SECURITY=plain
    export FECO_ISSUER_URL="${HYDRA_PUBLIC:-http://127.0.0.1:4444}/"
    export FECO_SERVER_URL="${FECO_SERVER_URL:-http://127.0.0.1:8080/}"
    export FECO_AUDIENCE=vietcalendar
    export FECO_CLIENT_ID="$(cat "$root/.dev/vietcalendar-client-id")"
    export FECO_INTROSPECTION_URL="${HYDRA_ADMIN:-http://127.0.0.1:4445}/admin/oauth2/introspect"
    exec "${VIETCALENDAR_API_BIN:-$target/release/vietcalendar-api}"
    ;;
  *)
    echo "dùng: $0 build|postgres|api" >&2; exit 2 ;;
esac
