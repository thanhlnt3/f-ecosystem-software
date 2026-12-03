#!/usr/bin/env bash
# Chép gói app nhà phát triển nộp lên F-Store (f-dev publish, cổng nhà phát triển) vào Blob Storage,
# container "downloads", cạnh f-launcher/, f-builder/, f-devkit/ của pipeline:
#
#   <FECO_PACKAGE_DIR>/<app>/<phiên bản>/<nền tảng>.zip
#     -> downloads/<app>/<phiên bản>/<app>-<phiên bản>-<nền tảng>.zip
#
# Bản trên đĩa máy ảo vẫn là bản máy chủ dùng; Blob là bản thêm. Mọi phiên bản đã tải lên được chép
# (nháp, chờ duyệt, bị từ chối, đã phát hành): container "downloads" phải riêng tư. Không chép mã
# nguồn (source.zip), tệp của đơn hàng (orders/), tệp đính kèm chat (chat/) hay tệp đang nhận
# (.incoming/). Không xóa gì trên Blob.
#
#   sudo bash deploy/sync-store-downloads.sh            # root: đọc volume Docker; cron gọi mỗi 15 phút
#   DRY_RUN=1 sudo bash deploy/sync-store-downloads.sh  # chỉ in việc sẽ làm
#
# Cấu hình (deploy/.env): DOWNLOADS_BASE_URL (https://<tài khoản>.blob.core.windows.net/downloads) và
# khóa tài khoản lưu trữ (blob-sas.sh); mỗi tệp tải lên bằng một SAS mới, quyền create/write, hết hạn
# sau 30 phút. Cần Azure CLI (az). Tệp đã chép được ghi vào
# /var/lib/vietsoft-store-downloads/uploaded (đường dẫn, kích thước, thời điểm sửa): chỉ tệp mới hoặc
# đã đổi được tải lại.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
cd "$here"

env_value() {
  local v="${!1:-}"
  if [ -z "$v" ] && [ -r .env ]; then
    v="$(sed -n "s/^$1=//p" .env | tail -n 1 | sed "s/^'\(.*\)'$/\1/; s/^\"\(.*\)\"$/\1/")"
  fi
  printf '%s' "$v"
}
. "$here/blob-sas.sh"
base_url="$(env_value DOWNLOADS_BASE_URL)"
[ -n "$base_url" ] || { echo "thiếu DOWNLOADS_BASE_URL trong deploy/.env" >&2; exit 1; }
case "$base_url" in https://*) ;; *) echo "DOWNLOADS_BASE_URL phải là https://" >&2; exit 1 ;; esac
base_url="${base_url%/}"

project="$(sed -n 's/^name: *//p' docker-compose.yml | head -n 1)"
[ -n "$project" ] || { echo "không đọc được name: trong docker-compose.yml" >&2; exit 1; }
src="$(docker volume inspect -f '{{.Mountpoint}}' "${project}_packages")" ||
  { echo "không có volume ${project}_packages" >&2; exit 1; }
[ -r "$src" ] || { echo "không đọc được $src (chạy bằng sudo)" >&2; exit 1; }

state_dir="${STATE_DIR:-/var/lib/vietsoft-store-downloads}"
mkdir -p "$state_dir"
done_file="$state_dir/uploaded"
touch "$done_file"

# Không chạy chồng lên lần trước (lần đầu có thể lâu).
exec 9>"$state_dir/lock"
flock -n 9 || { echo "lần chép trước chưa xong, bỏ qua"; exit 0; }

# Tải một tệp lên bằng Put Blob (tối đa 5000 MiB một lần; gói F-Store tối đa 2 GiB), với SAS mới
# chỉ cho lần tải này (create/write, 30 phút; Azure kiểm SAS lúc bắt đầu yêu cầu).
put_blob() {
  local file="$1" url="$2" sas
  sas="$(blob_sas cw 30)" || return 1
  curl -fsS --retry 3 -X PUT -T "$file" \
    -H "x-ms-version: 2021-08-06" -H "x-ms-blob-type: BlockBlob" \
    -H "x-ms-blob-content-type: application/zip" \
    "$url?$sas" -o /dev/null
}

uploaded=0 skipped=0 failed=0
# <app>/<phiên bản>/<nền tảng>.zip đúng ba cấp; tên app và nền tảng như feco-manifest cho phép.
while IFS= read -r -d '' path; do
  rel="${path#"$src"/}"
  IFS=/ read -r app version file <<<"$rel"
  platform="${file%.zip}"
  [[ "$app" =~ ^[a-z0-9][a-z0-9-]*$ ]] || continue
  [[ "$version" =~ ^[0-9A-Za-z.+-]+$ ]] || continue
  [[ "$platform" =~ ^[a-z]+-[a-z0-9]+$ ]] || continue
  case "$app" in chat|orders) continue ;; esac

  key="$rel $(stat -c '%s %Y' "$path")"
  if grep -qxF "$key" "$done_file"; then
    skipped=$((skipped + 1))
    continue
  fi
  name="$app-$version-$platform.zip"
  url="$base_url/$app/$version/$name"
  if [ "${DRY_RUN:-0}" = 1 ]; then
    echo "DRY_RUN: $rel -> $url"
    continue
  fi
  if put_blob "$path" "$url"; then
    echo "$(date -u +%FT%TZ) đã chép $rel -> $app/$version/$name"
    # Bỏ dòng cũ của cùng tệp (tải lại sau khi đổi), thêm dòng mới.
    awk -v r="$rel" '$1 != r' "$done_file" > "$done_file.tmp"
    echo "$key" >> "$done_file.tmp"
    mv "$done_file.tmp" "$done_file"
    uploaded=$((uploaded + 1))
  else
    echo "$(date -u +%FT%TZ) không chép được $rel" >&2
    failed=$((failed + 1))
  fi
done < <(find "$src" -mindepth 3 -maxdepth 3 -type f -name '*.zip' ! -name source.zip ! -path '*/.incoming/*' -print0)

echo "$(date -u +%FT%TZ) xong: $uploaded tệp mới, $skipped tệp đã có, $failed lỗi"
[ "$failed" -eq 0 ]
