#!/usr/bin/env bash
# Chạy hạ tầng dev trực tiếp trên máy (không cần Docker), dùng cấu hình trong infra/.
# Cần sẵn các chương trình trong PATH, hoặc đặt KRATOS_BIN, HYDRA_BIN, MAILPIT_BIN,
# PG_BIN (thư mục chứa initdb và postgres).
#   scripts/dev-local.sh mailpit   # SMTP 127.0.0.1:1025, web http://127.0.0.1:8025
#   scripts/dev-local.sh kratos    # public 127.0.0.1:4433, admin 127.0.0.1:4434
#   scripts/dev-local.sh hydra     # public 127.0.0.1:4444, admin 127.0.0.1:4445
#   scripts/dev-local.sh postgres  # 127.0.0.1:5432, người dùng feco, CSDL feco
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
case "${1:-}" in
  mailpit)
    exec "${MAILPIT_BIN:-mailpit}" --smtp 127.0.0.1:1025 --listen 127.0.0.1:8025
    ;;
  kratos)
    # Kratos trên Windows không đọc được file:///C:/..., nên cấu hình được sinh lại
    # với mọi tệp tham chiếu nhúng dạng base64:// (scripts/inline-kratos-config.py).
    native_root="$root"
    if command -v cygpath >/dev/null; then native_root="$(cygpath -m "$root")"; fi
    py="$(command -v python3 || command -v python)"
    mkdir -p "$root/infra/.data"
    local_cfg="$native_root/infra/.data/kratos.local.yml"
    "$py" "$native_root/scripts/inline-kratos-config.py" "$native_root/infra/kratos" "$local_cfg"
    # Danh tính lưu trong SQLite ở infra/.data để còn sau khi khởi động lại (đặt
    # FECO_DEV_MEMORY=1 để dùng bộ nhớ như trước).
    if [ "${FECO_DEV_MEMORY:-}" = 1 ]; then
      export DSN=memory
    else
      export DSN="sqlite://$native_root/infra/.data/kratos.sqlite?_fk=true"
      "${KRATOS_BIN:-kratos}" migrate sql -e --yes >/dev/null
    fi
    # Email xác minh và khôi phục (thay đổi distribution-upkeep-and-real-email, design D5): SMTP
    # thật lấy từ FECO_SMTP_URL hoặc tệp bí mật .dev/smtp-url (không commit), ví dụ Gmail với mật
    # khẩu ứng dụng: smtps://<tài khoản>%40gmail.com:<mật khẩu ứng dụng>@smtp.gmail.com:465
    # Địa chỉ gửi từ FECO_EMAIL_FROM hoặc .dev/smtp-from. Không có thì dùng Mailpit như trước.
    # Không in URL ra màn hình: URL có mật khẩu.
    smtp_url="${FECO_SMTP_URL:-}"
    if [ -z "$smtp_url" ] && [ -s "$root/.dev/smtp-url" ]; then
      smtp_url="$(tr -d '
' < "$root/.dev/smtp-url")"
    fi
    smtp_from="${FECO_EMAIL_FROM:-}"
    if [ -z "$smtp_from" ] && [ -s "$root/.dev/smtp-from" ]; then
      smtp_from="$(tr -d '
' < "$root/.dev/smtp-from")"
    fi
    if [ -n "$smtp_url" ]; then
      export COURIER_SMTP_CONNECTION_URI="$smtp_url"
      echo "Kratos gửi email qua SMTP đã cấu hình (FECO_SMTP_URL hoặc .dev/smtp-url)" >&2
    else
      export COURIER_SMTP_CONNECTION_URI="smtp://127.0.0.1:1025/?disable_starttls=true"
    fi
    if [ -n "$smtp_from" ]; then
      export COURIER_SMTP_FROM_ADDRESS="$smtp_from"
      export COURIER_SMTP_FROM_NAME="V-Eco"
    fi
    extra=()
    # FECO_KRATOS_E2E_OIDC=1: thêm nhà cung cấp OIDC giả cho E2E (infra/kratos/kratos.e2e-oidc.yml).
    if [ "${FECO_KRATOS_E2E_OIDC:-}" = 1 ]; then
      "$py" "$native_root/scripts/inline-kratos-config.py" "$native_root/infra/kratos"         "$native_root/infra/.data/kratos.e2e-oidc.local.yml" kratos.e2e-oidc.yml
      extra=(--config "$native_root/infra/.data/kratos.e2e-oidc.local.yml")
    else
      # Đăng nhập bằng Google (Gmail) khi có client OAuth của Google: FECO_GOOGLE_CLIENT_ID,
      # FECO_GOOGLE_CLIENT_SECRET hoặc tệp bí mật .dev/google-oidc-client-id,
      # .dev/google-oidc-client-secret (README, mục "Đăng nhập bằng Google").
      google_cfg="$native_root/infra/.data/kratos.google.local.yml"
      rm -f "$google_cfg"
      if "$py" -I "$native_root/scripts/kratos-google-config.py" "$native_root" "$google_cfg"; then
        extra=(--config "$google_cfg")
      fi
    fi
    exec "${KRATOS_BIN:-kratos}" serve --config "$local_cfg" "${extra[@]}" --dev --watch-courier
    ;;
  hydra)
    native_root="$root"
    if command -v cygpath >/dev/null; then native_root="$(cygpath -m "$root")"; fi
    if [ "${FECO_DEV_MEMORY:-}" = 1 ]; then
      export DSN=memory
    else
      mkdir -p "$root/infra/.data"
      export DSN="sqlite://$native_root/infra/.data/hydra.sqlite?_fk=true"
      "${HYDRA_BIN:-hydra}" migrate sql up -e --yes >/dev/null
    fi
    exec "${HYDRA_BIN:-hydra}" serve all --config "$native_root/infra/hydra/hydra.yml" --dev
    ;;
  postgres)
    # Giống dịch vụ postgres trong infra/docker-compose.yml (mật khẩu chỉ dùng cho dev).
    bin="${PG_BIN:-}"; [ -n "$bin" ] && bin="$bin/"
    data="$root/infra/.data/pg"
    if [ ! -f "$data/PG_VERSION" ]; then
      mkdir -p "$data"
      pwfile="$(mktemp)"; printf 'feco-dev-only' > "$pwfile"
      "${bin}initdb" -D "$data" -U feco --pwfile="$pwfile" -A scram-sha-256 -E UTF8 --locale=C >/dev/null
      rm -f "$pwfile"
      "${bin}pg_ctl" -D "$data" -o "-p 5432 -c listen_addresses=127.0.0.1" -w start >/dev/null
      PGPASSWORD=feco-dev-only "${bin}createdb" -h 127.0.0.1 -U feco feco
      "${bin}pg_ctl" -D "$data" -w stop >/dev/null
    fi
    exec "${bin}postgres" -D "$data" -p 5432 -c listen_addresses=127.0.0.1
    ;;
  *)
    echo "dùng: $0 mailpit|kratos|hydra|postgres" >&2; exit 2
    ;;
esac
