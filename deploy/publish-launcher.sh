#!/usr/bin/env bash
# Phát hành một phiên bản VietLauncher vào kho TUF trên máy ảo này, để VietLauncher đã cài tự cập
# nhật (launcher-self-update). Lấy gói từ Blob Storage (container "downloads", do pipeline
# azure-pipelines-desktop.yml tải lên), kiểm SHA-256, rồi đưa vào hàng đợi ký của vietsoft-server
# (`veco-catalog tuf-enqueue`, thay đổi blob-storage-for-distribution B3.2): lệnh in mã yêu cầu,
# chờ tối đa 10 phút và in done hoặc lỗi. Theo dõi hàng đợi ở /admin/tuf-jobs.
#
#   bash deploy/publish-launcher.sh <phiên bản> [nền tảng ...]
#   bash deploy/publish-launcher.sh 1.23.0                     # mọi nền tảng có trong bản đó
#   bash deploy/publish-launcher.sh 1.23.0 windows-x64         # chỉ Windows
#
# <phiên bản> là tên thư mục trong Blob: downloads/f-launcher/<phiên bản>/. VietLauncher chỉ cập nhật
# lên bản có số phiên bản lớn hơn bản đang chạy (semver; "1.23.0-dev.5" nhỏ hơn "1.23.0").
#
# Cấu hình (deploy/.env): DOWNLOADS_BASE_URL (ví dụ
# https://vietsoftstoragedev.blob.core.windows.net/downloads), khóa tài khoản lưu trữ (blob-sas.sh:
# sinh SAS chỉ đọc, hết hạn sau 30 phút, cho lần chạy này), FECO_TUF_SIGN_KEYS (để biết TUF đã
# bật; khóa do máy chủ dùng), FECO_BLOB_TUF_CONTAINER (tùy chọn, mặc định tuf). Chạy lại với
# cùng gói thì yêu cầu xong mà không ký gì; gói khác nội dung cho bản đã phát hành thì yêu cầu
# thất bại (TUF không cho thay nội dung).
# DRY_RUN=1: tải và kiểm gói, in lệnh thêm yêu cầu nhưng không chạy.
set -euo pipefail

version="${1:?cần phiên bản, ví dụ 1.23.0 hoặc v1.23.0}"
version="${version#v}"   # nhận cả tên tag (v1.23.0, v1.23.0.launcher)
version="${version%.launcher}"
shift
platforms=("$@")
[ "${#platforms[@]}" -gt 0 ] || platforms=(windows-x64 macos-arm64 linux-x64)

here="$(cd "$(dirname "$0")" && pwd)"
cd "$here"

# Giá trị từ .env (biến môi trường cùng tên được ưu tiên).
env_value() {
  local v="${!1:-}"
  if [ -z "$v" ] && [ -r .env ]; then
    v="$(sed -n "s/^$1=//p" .env | tail -n 1 | sed "s/^'\(.*\)'$/\1/; s/^\"\(.*\)\"$/\1/")"
  fi
  printf '%s' "$v"
}
. "$here/blob-sas.sh"
base_url="$(env_value DOWNLOADS_BASE_URL)"
keys="$(env_value FECO_TUF_SIGN_KEYS)"
[ -n "$base_url" ] || { echo "thiếu DOWNLOADS_BASE_URL trong deploy/.env" >&2; exit 1; }
[ -n "$keys" ] || { echo "TUF chưa bật: thiếu FECO_TUF_SIGN_KEYS trong deploy/.env" >&2; exit 1; }
# Kho TUF trên Blob: container tuf cùng tài khoản với downloads (máy chủ đọc bằng SAS của nó).
tuf_container="$(env_value FECO_BLOB_TUF_CONTAINER)"
repo="${base_url%/}"
repo="${repo%/*}/${tuf_container:-tuf}"
case "$version" in */*|*..*|"") echo "phiên bản không hợp lệ: $version" >&2; exit 1 ;; esac
# Chỉ bản phát hành từ tag vX.Y.Z: thư mục, tên tệp và phiên bản trong chương trình cùng một số.
# Bản dev (1.22.0-dev.<build>) mang chương trình 1.22.0, nên phát hành nó sẽ tạo một 1.22.0 giả.
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "chỉ phát hành được bản X.Y.Z dựng từ tag vX.Y.Z (nhận: $version)" >&2
  exit 1
fi

src="${base_url%/}/f-launcher/$version"
work="$(mktemp -d)"
in_container="/tmp/publish-launcher-$$"
cleanup() {
  rm -rf "$work"
  docker compose exec -T -u 0 vietsoft-server rm -rf "$in_container" >/dev/null 2>&1 || true
}
trap cleanup EXIT

sas="$(blob_sas r 30)" || { echo "không sinh được SAS đọc Blob" >&2; exit 1; }
q="?$sas"   # SAS không được in ra
echo "Nguồn: $src"
curl -fsS --retry 3 -o "$work/SHA256SUMS.txt" "$src/SHA256SUMS.txt$q" ||
  { echo "không tải được $src/SHA256SUMS.txt (phiên bản chưa được tải lên Blob?)" >&2; exit 1; }

[ "${DRY_RUN:-0}" = 1 ] || docker compose exec -T vietsoft-server mkdir -p "$in_container"
published=0
for platform in "${platforms[@]}"; do
  # Tên tệp người dùng tải về luôn là VietLauncher-<phiên bản>-<nền tảng>.zip (thay đổi
  # vietlauncher-file-name). Bản dựng trước thay đổi đó nằm trên Blob với tên f-launcher-…: vẫn nhận,
  # nhưng ký vào kho bằng tên mới.
  name="VietLauncher-$version-$platform.zip"
  src_name=""
  for cand in "$name" "f-launcher-$version-$platform.zip"; do
    if grep -q "  $cand\$" "$work/SHA256SUMS.txt"; then src_name="$cand"; break; fi
  done
  if [ -z "$src_name" ]; then
    echo "-- $platform: không có $name trong bản $version, bỏ qua"
    continue
  fi
  echo "-- $platform: tải $src_name"
  curl -fsS --retry 3 -o "$work/$src_name" "$src/$src_name$q"
  (cd "$work" && grep "  $src_name\$" SHA256SUMS.txt | sha256sum -c --quiet -) ||
    { echo "SHA-256 của $src_name không khớp SHA256SUMS.txt: dừng" >&2; exit 1; }
  [ "$src_name" = "$name" ] || mv "$work/$src_name" "$work/$name"

  case "$platform" in windows-*) ext=".exe" ;; *) ext="" ;; esac
  # Tệp chạy phải có trong gói đúng đường dẫn, nếu không bản cập nhật không chạy được. Thư mục trong
  # gói theo tên tệp trên Blob; bản dựng trước khi đổi tên chương trình thành vietlauncher có tệp
  # `feco-launcher`.
  folder="${src_name%.zip}"
  entry="$(python3 -c 'import sys, zipfile
names = set(zipfile.ZipFile(sys.argv[1]).namelist())
print(next((e for e in sys.argv[2:] if e in names), ""))' "$work/$name" \
    "$folder/vietlauncher$ext" "$folder/feco-launcher$ext")"
  [ -n "$entry" ] || { echo "$name không chứa vietlauncher$ext: dừng" >&2; exit 1; }

  sha="$(grep "  $src_name\$" "$work/SHA256SUMS.txt" | cut -d' ' -f1)"
  cmd=(veco-catalog tuf-enqueue publish --file "$in_container/$name" --name "$name" --sha256 "$sha"
       --app feco-launcher --version "$version" --platform "$platform"
       --title VietLauncher --entry "$entry")
  if [ "${DRY_RUN:-0}" = 1 ]; then
    echo "DRY_RUN: docker compose exec vietsoft-server ${cmd[*]}"
    continue
  fi
  docker compose cp "$work/$name" "vietsoft-server:$in_container/$name" >/dev/null
  # Lệnh chờ bộ xử lý ký xong nên tệp trong container còn tới lúc đó.
  if out="$(docker compose exec -T -e FECO_REVIEWER=publish-launcher vietsoft-server "${cmd[@]}" 2>&1)"; then
    echo "   $(head -n 1 <<<"$out"): đã phát hành $name"
    published=$((published + 1))
  else
    echo "$out" >&2
    echo "không phát hành được $name" >&2
    exit 1
  fi
done

echo "Xong: $published gói đã phát hành."
[ "${DRY_RUN:-0}" = 1 ] || docker compose exec -T vietsoft-server veco-tuf status --repo "$repo" --sas-file /run/blob-sas/tuf.sas
