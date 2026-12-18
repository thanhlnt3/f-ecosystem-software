#!/usr/bin/env bash
# Làm mới SAS ngắn hạn cho các container Blob mà vietsoft-server dùng (design B6 của thay đổi
# blob-storage-for-distribution). Chạy trong container blob-sas (ảnh mcr.microsoft.com/azure-cli):
# SDK Azure cho Rust không ký được bằng khóa tài khoản, nên az tạo SAS từ chuỗi kết nối, và máy chủ
# chỉ đọc SAS. Script không tự ký gì.
#
#   blob-sas-refresh.sh          vòng lặp: làm mới mọi container, ngủ, lặp lại
#   ONCE=1 blob-sas-refresh.sh   làm mới một lần rồi thoát (test, kiểm trên máy ảo)
#   blob-sas-refresh.sh check    healthcheck: đủ tệp và SAS còn hạn trên BLOB_SAS_MIN_LEFT phút
#
# Cấu hình (biến môi trường):
#   DOWNLOADS_BASE_URL                    https://<tài khoản>.blob.core.windows.net/downloads
#   AZURE_STORAGE_CONNECTION_STRING       hoặc AZURE_STORAGE_CONNECTION_STRING_FILE (Docker secret)
#   FECO_BLOB_TUF_CONTAINER   (tuf)       FECO_BLOB_FILES_CONTAINER (files)
#   FECO_BLOB_SCREENSHOTS_CONTAINER (screenshots)
#   BLOB_SAS_DIR              (/run/blob-sas)  nơi ghi <container>.sas
#   BLOB_SAS_MINUTES          (180)       hạn của mỗi SAS
#   BLOB_SAS_REFRESH_SECONDS  (1800)      khoảng giữa hai lần làm mới
#   BLOB_SAS_MIN_LEFT         (60)        healthcheck: số phút còn hạn tối thiểu
#   BLOB_SAS_ALLOW_HTTP=1                 chỉ cho Azurite khi test
#   FECO_STORAGE              (không đặt) khác blob (ví dụ fs): chỉ chờ, không tạo SAS
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# Đọc biến môi trường; với biến X còn đọc được tệp X_FILE (Docker secret). Không in giá trị.
env_value() {
  local name="$1" file_var="${1}_FILE"
  if [ -n "${!name:-}" ]; then
    printf '%s' "${!name}"
  elif [ -n "${!file_var:-}" ] && [ -r "${!file_var}" ]; then
    tr -d '\r\n' < "${!file_var}"
  fi
}

# shellcheck source=deploy/blob-sas.sh
. "$here/blob-sas.sh"

dir="${BLOB_SAS_DIR:-/run/blob-sas}"
minutes="${BLOB_SAS_MINUTES:-180}"
interval="${BLOB_SAS_REFRESH_SECONDS:-1800}"
min_left="${BLOB_SAS_MIN_LEFT:-60}"

downloads_container() {
  local base
  base="$(env_value DOWNLOADS_BASE_URL)"
  base="${base%/}"
  printf '%s' "${base##*/}"
}

# "<container> <quyền>" mỗi dòng. Quyền theo design B6: tuf và downloads không xóa (downloads dùng
# chung với pipeline desktop); files xóa được; screenshots (ảnh chụp màn hình theo khóa băm, thay
# đổi screenshots-on-blob) không xóa.
containers() {
  local downloads
  downloads="$(downloads_container)"
  [ -n "$downloads" ] || { echo "thiếu DOWNLOADS_BASE_URL" >&2; return 1; }
  printf '%s racwl\n' "${FECO_BLOB_TUF_CONTAINER:-tuf}"
  printf '%s racwl\n' "$downloads"
  printf '%s racwdl\n' "${FECO_BLOB_FILES_CONTAINER:-files}"
  printf '%s racwl\n' "${FECO_BLOB_SCREENSHOTS_CONTAINER:-screenshots}"
}

# Hạn (giây epoch) của SAS trong tệp, từ tham số se=; rỗng nếu không đọc được.
sas_expiry() {
  local se
  se="$(tr '&' '\n' < "$1" 2>/dev/null | sed -n 's/^se=//p' | head -n1)"
  se="${se//%3A/:}"
  [ -n "$se" ] || return 0
  date -u -d "$se" +%s 2>/dev/null || true
}

refresh_all() {
  local list c perms sas failed=0
  list="$(containers)" || return 1
  mkdir -p "$dir"
  while read -r c perms; do
    if sas="$(blob_sas "$perms" "$minutes" "$c")"; then
      # Ghi tệp tạm rồi mv: máy chủ không bao giờ đọc phải tệp ghi dở.
      (umask 022 && printf '%s' "$sas" > "$dir/.$c.sas.tmp")
      mv -f "$dir/.$c.sas.tmp" "$dir/$c.sas"
      echo "$(date -u +%FT%TZ) đã làm mới SAS cho container $c ($perms, $minutes phút)"
    else
      echo "$(date -u +%FT%TZ) lỗi khi tạo SAS cho container $c" >&2
      failed=1
    fi
  done <<< "$list"
  return "$failed"
}

check() {
  local list c perms exp now
  list="$(containers)" || return 1
  now="$(date -u +%s)"
  while read -r c perms; do
    [ -s "$dir/$c.sas" ] || { echo "thiếu $dir/$c.sas" >&2; return 1; }
    exp="$(sas_expiry "$dir/$c.sas")"
    [ -n "$exp" ] || { echo "không đọc được hạn của $c.sas" >&2; return 1; }
    [ "$exp" -gt $((now + min_left * 60)) ] ||
      { echo "SAS của $c còn dưới $min_left phút" >&2; return 1; }
  done <<< "$list"
}

# Container blob-sas trên máy chủ chưa dùng Blob (FECO_STORAGE=fs): không cần SAS; chỉ chờ, và
# healthcheck đạt để vietsoft-server khởi động được. FECO_STORAGE không đặt: chạy như thường.
idle=0
[ -z "${FECO_STORAGE:-}" ] || [ "$FECO_STORAGE" = blob ] || idle=1

case "${1:-}" in
  check) [ "$idle" = 1 ] && exit 0; check; exit ;;
  "") ;;
  *) echo "dùng: $0 [check]" >&2; exit 2 ;;
esac

if [ "$idle" = 1 ]; then
  echo "FECO_STORAGE=$FECO_STORAGE: không dùng Blob, không tạo SAS"
  exec sleep infinity
fi

if [ "${ONCE:-}" = 1 ]; then
  refresh_all
  exit
fi

while true; do
  # Lỗi (mạng, az) không dừng vòng lặp: SAS cũ còn hạn, lần sau thử lại sớm hơn.
  if refresh_all; then
    sleep "$interval"
  else
    sleep 60
  fi
done
