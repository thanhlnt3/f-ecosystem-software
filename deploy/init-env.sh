#!/usr/bin/env bash
# Tạo deploy/.env trên máy ảo, với bí mật ngẫu nhiên sinh ngay trên máy (không đi qua repo hay
# máy khác). Chạy một lần cho mỗi môi trường.
#
#   bash deploy/init-env.sh [--force] <dev|production> <tên miền> <email quản trị> [URL SMTP] [KHÓA=GIÁ_TRỊ ...]
#
# URL SMTP (tùy chọn, mật khẩu phải được mã hóa URL), ví dụ Azure Communication Services:
#   smtp://<tên người dùng SMTP>:<mật khẩu>@smtp.azurecomm.net:587
# Bỏ trống thì điền sau vào KRATOS_SMTP_URI và FECO_SMTP_URL trong .env.
#
# KHÓA=GIÁ_TRỊ: đặt hoặc ghi đè bất kỳ biến nào trong .env, ví dụ
#   FECO_TURNSTILE_SITE_KEY=0x4AAA... FECO_IMAGE=myacr.azurecr.io/vietsoft-server:1.22.0
#   FECO_DB_PASSWORD=<giá trị cũ từ Key Vault>   (khôi phục máy ảo, giữ dữ liệu cũ)
#   FECO_STORAGE=blob DOWNLOADS_BASE_URL=https://<tài khoản>.blob.core.windows.net/downloads \
#     AZURE_STORAGE_CONNECTION_STRING='<chuỗi kết nối>'   (kho TUF trên Blob, xem .env.example)
# Biến chưa có trong mẫu được thêm vào cuối tệp.
#
# --force: ghi lại .env đã có (bản cũ chép sang .env.bak-<thời điểm>). Bí mật ngẫu nhiên và các
#   biến khác trong .env cũ được giữ nguyên (mật khẩu CSDL phải khớp volume đã tạo); giá trị từ
#   tham số dòng lệnh và KHÓA=GIÁ_TRỊ thay thế giá trị cũ.
set -euo pipefail

usage() { sed -n '5,20p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 1; }

force=0 positional=() overrides=()
for arg in "$@"; do
  case "$arg" in
    --force) force=1 ;;
    -h|--help) usage ;;
    -*) echo "tùy chọn không rõ: $arg" >&2; usage ;;
    *)
      if [[ "$arg" =~ ^[A-Z_][A-Z0-9_]*= ]]; then overrides+=("$arg"); else positional+=("$arg"); fi
      ;;
  esac
done
[ "${#positional[@]}" -ge 3 ] && [ "${#positional[@]}" -le 4 ] || usage

env_name="${positional[0]}"
domain="${positional[1]}"
admin_email="${positional[2]}"
smtp="${positional[3]:-}"

case "$env_name" in dev|staging|production) ;; *) echo "môi trường phải là dev hoặc production" >&2; exit 1 ;; esac
case "$domain" in http*|*/*) echo "tên miền không có https:// hay dấu /" >&2; exit 1 ;; esac
command -v openssl >/dev/null || { echo "cần openssl" >&2; exit 1; }

cd "$(dirname "$0")"
if [ -e .env ] && [ "$force" -ne 1 ]; then
  echo ".env đã có, không ghi đè. Dùng --force để ghi lại (giữ bí mật cũ), hoặc xóa nó." >&2
  exit 1
fi

hex() { openssl rand -hex "$1"; }
umask 077

# Kratos: smtp://... là STARTTLS, không nhận tham số tls.
# vietsoft-server: smtps://... hoặc smtp://...?tls=starttls (production từ chối SMTP không mã hóa).
kratos_smtp="" feco_smtp=""
if [ -n "$smtp" ]; then
  base="${smtp%%\?*}"
  kratos_smtp="$base"
  case "$base" in
    smtps://*) feco_smtp="$base" ;;
    smtp://*)  feco_smtp="${base%/}/?tls=starttls" ;;
    *) echo "URL SMTP phải bắt đầu bằng smtp:// hoặc smtps://" >&2; exit 1 ;;
  esac
fi

challenge=turnstile
[ "$env_name" != production ] && challenge=test

# Mẫu. Giá trị trong nháy đơn: .env của Compose đọc nguyên văn, không thay ${...}.
template="$(cat <<EOF
# Sinh bởi init-env.sh ngày $(date +%F). Bí mật chỉ nằm trên máy này; sao một bản vào Key Vault.
# Các biến tùy chọn khác: xem .env.example.

FECO_ENV=$env_name
FECO_DOMAIN=$domain
ACME_EMAIL=$admin_email
# Jenkins (deploy.sh) cập nhật dòng này mỗi lần triển khai.
FECO_IMAGE=

FECO_DB_PASSWORD=$(hex 24)
KRATOS_DB_PASSWORD=$(hex 24)
HYDRA_DB_PASSWORD=$(hex 24)

KRATOS_SMTP_URI='$kratos_smtp'
FECO_SMTP_URL='$feco_smtp'
EMAIL_FROM_ADDRESS=no-reply@$domain
FECO_EMAIL_FROM='V-Eco <no-reply@$domain>'

KRATOS_SECRET_COOKIE=$(hex 32)
KRATOS_SECRET_CIPHER=$(hex 16)
HYDRA_SECRET_SYSTEM=$(hex 32)
HYDRA_PAIRWISE_SALT=$(hex 32)
# KRATOS_OIDC_PROVIDERS='[...]'

FECO_ADMIN_EMAIL=$admin_email
FECO_ADMIN_PASSWORD=$(hex 12)
FECO_ADMIN_EMAILS=$admin_email
FECO_DATA_KEY=$(openssl rand -base64 32)
FECO_PAIRWISE_SECRET=$(hex 32)

# dev: test; production: turnstile (bắt buộc điền hai khóa bên dưới)
FECO_CHALLENGE_PROVIDER=$challenge
FECO_TURNSTILE_SITE_KEY=
FECO_TURNSTILE_SECRET_KEY=

FECO_LAUNCHER_CLIENT_ID=
FECO_MOBILE_CLIENT_ID=
EOF
)"

# Biến suy ra từ tham số dòng lệnh: luôn lấy giá trị mới, kể cả khi --force.
from_args=" FECO_ENV FECO_DOMAIN ACME_EMAIL EMAIL_FROM_ADDRESS FECO_EMAIL_FROM FECO_ADMIN_EMAIL FECO_ADMIN_EMAILS FECO_CHALLENGE_PROVIDER "
[ -n "$smtp" ] && from_args+="KRATOS_SMTP_URI FECO_SMTP_URL "

# Giá trị cũ (--force): giữ nguyên phần sau dấu =, kể cả dấu nháy.
declare -A old=()
old_keys=()
if [ "$force" -eq 1 ] && [ -e .env ]; then
  backup=".env.bak-$(date +%Y%m%d-%H%M%S)"
  cp -p .env "$backup"
  echo "Đã chép .env cũ sang $backup"
  while IFS= read -r line || [ -n "$line" ]; do
    [[ "$line" =~ ^([A-Z_][A-Z0-9_]*)=(.*)$ ]] || continue
    [ -n "${old[${BASH_REMATCH[1]}]+x}" ] || old_keys+=("${BASH_REMATCH[1]}")
    old["${BASH_REMATCH[1]}"]="${BASH_REMATCH[2]}"
  done < .env
fi

# KHÓA=GIÁ_TRỊ: đặt trong nháy đơn, trừ khi giá trị đã có nháy hoặc chứa nháy đơn.
declare -A over=()
for kv in ${overrides[@]+"${overrides[@]}"}; do
  key="${kv%%=*}" val="${kv#*=}"
  case "$val" in
    \'*\'|\"*\") ;;
    *\'*) val="\"$val\"" ;;
    *) val="'$val'" ;;
  esac
  over["$key"]="$val"
done

declare -A written=()
out=""
while IFS= read -r line; do
  if [[ "$line" =~ ^([A-Z_][A-Z0-9_]*)=(.*)$ ]]; then
    key="${BASH_REMATCH[1]}"
    if [ -n "${over[$key]+x}" ]; then
      line="$key=${over[$key]}"
    elif [ -n "${old[$key]+x}" ] && [[ "$from_args" != *" $key "* ]]; then
      line="$key=${old[$key]}"
    fi
    written["$key"]=1
  fi
  out+="$line"$'\n'
done <<< "$template"

# Biến có trong .env cũ hoặc trong KHÓA=GIÁ_TRỊ nhưng không có trong mẫu: thêm vào cuối.
extra=""
for key in ${old_keys[@]+"${old_keys[@]}"}; do
  [ -n "${written[$key]+x}" ] && continue
  extra+="$key=${over[$key]:-${old[$key]}}"$'\n'
  written["$key"]=1
done
for kv in ${overrides[@]+"${overrides[@]}"}; do
  key="${kv%%=*}"
  [ -n "${written[$key]+x}" ] && continue
  extra+="$key=${over[$key]}"$'\n'
  written["$key"]=1
done
[ -n "$extra" ] && out+=$'\n'"# Biến thêm"$'\n'"$extra"

tmp="$(mktemp .env.tmp.XXXXXX)"
printf '%s' "$out" > "$tmp"
chmod 600 "$tmp"
mv "$tmp" .env
mkdir -p secrets/tuf
# Chạy bằng root (sudo): trả .env, bản sao lưu và secrets/ về chủ của thư mục deploy (người dùng
# mà Jenkins SSH vào), để deploy.sh đọc và ghi được.
if [ "$(id -u)" -eq 0 ]; then
  owner="$(stat -c %u:%g .)"
  chown "$owner" .env .env.bak-* secrets secrets/tuf 2>/dev/null || true
fi

get() { sed -n "s/^$1=//p" .env | tail -n 1 | sed "s/^'\(.*\)'$/\1/; s/^\"\(.*\)\"$/\1/"; }

echo "Đã ghi .env cho $env_name ($domain)."
echo "Mật khẩu quản trị ban đầu: grep FECO_ADMIN_PASSWORD $(pwd)/.env"
missing=()
[ -z "$(get KRATOS_SMTP_URI)" ] && missing+=("KRATOS_SMTP_URI")
[ -z "$(get FECO_SMTP_URL)" ] && missing+=("FECO_SMTP_URL")
if [ "$(get FECO_CHALLENGE_PROVIDER)" = turnstile ]; then
  [ -z "$(get FECO_TURNSTILE_SITE_KEY)" ] && missing+=("FECO_TURNSTILE_SITE_KEY")
  [ -z "$(get FECO_TURNSTILE_SECRET_KEY)" ] && missing+=("FECO_TURNSTILE_SECRET_KEY")
fi
if [ "${#missing[@]}" -gt 0 ]; then
  echo "Còn phải điền trong .env trước khi khởi động:"
  printf '  - %s\n' "${missing[@]}"
fi
