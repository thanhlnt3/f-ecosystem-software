#!/usr/bin/env bash
# Tải bản dựng desktop (VietLauncher, V-Devkit, VietBuilder) lên Azure Blob Storage, container "downloads", cho người dùng tải về.
# Pipeline azure-pipelines-desktop.yml (stage Publish) gọi sau khi đã tải các artifact về.
#
#   scripts/upload-desktop-builds.sh <thư mục artifact> <nhãn phiên bản>
#
# <thư mục artifact> chứa các thư mục f-launcher-*, f-devkit-*, f-builder-* (mỗi nền tảng một thư
# mục, như "download: current" của Azure Pipelines). Mỗi sản phẩm được tải lên
#   downloads/<thư mục>/<nhãn phiên bản>/<tệp>
# ghi đè tệp cùng tên nếu đã có (chạy lại cùng một phiên bản thay bản cũ), rồi ghi
#   downloads/<thư mục>/latest.json   (phiên bản, tệp, kích thước, SHA-256, URL; ghi đè mỗi lần)
# <thư mục>: vietlauncher (artifact f-launcher-*), f-devkit, f-builder.
#
# Biến môi trường: STORAGE_ACCOUNT, DOWNLOADS_SAS (SAS của container "downloads", quyền add,
# create, write; không in ra nhật ký). DRY_RUN=1: chỉ in việc sẽ làm, không gọi Azure.
set -euo pipefail
src="${1:?cần thư mục artifact}"
label="${2:?cần nhãn phiên bản}"
account="${STORAGE_ACCOUNT:?thiếu STORAGE_ACCOUNT}"
container="downloads"
base_url="https://$account.blob.core.windows.net/$container"
# Python chạy được thật (trên Windows, `python3` có thể là lối tắt mở Microsoft Store).
py=""
for cand in python3 python; do
  if command -v "$cand" >/dev/null && "$cand" -c "import sys" >/dev/null 2>&1; then py="$cand"; break; fi
done
[ -n "$py" ] || { echo "cần Python 3" >&2; exit 1; }
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

if [ "${DRY_RUN:-0}" != 1 ]; then
  : "${DOWNLOADS_SAS:?thiếu DOWNLOADS_SAS}"
  sas="${DOWNLOADS_SAS#\?}"
fi

az_blob() {
  if [ "${DRY_RUN:-0}" = 1 ]; then echo "DRY_RUN: az storage blob $*"; return 0; fi
  az storage blob "$@" --account-name "$account" --sas-token "$sas" --only-show-errors
}

# <tiền tố artifact>:<thư mục trên Blob>
for entry in f-launcher:vietlauncher f-devkit:f-devkit f-builder:f-builder; do
  artifact="${entry%%:*}"
  product="${entry#*:}"
  stage="$work/$product"
  mkdir -p "$stage"
  shopt -s nullglob
  dirs=("$src"/"$artifact"-*/)
  shopt -u nullglob
  if [ "${#dirs[@]}" -eq 0 ]; then
    echo "bỏ qua $product: không có artifact"
    continue
  fi
  for d in "${dirs[@]}"; do
    # SHA256SUMS.txt của từng nền tảng trùng tên nhau: gộp lại thành một tệp bên dưới.
    find "$d" -maxdepth 1 -type f ! -name SHA256SUMS.txt -exec cp {} "$stage/" \;
  done

  "$py" - "$stage" "$product" "$label" "$base_url/$product/$label" > "$work/$product.latest.json" <<'PY'
import hashlib, json, os, sys
stage, product, label, url = sys.argv[1:5]
files, sums = [], []
for name in sorted(os.listdir(stage)):
    path = os.path.join(stage, name)
    if name.endswith(".sha256"):
        continue
    digest = hashlib.sha256(open(path, "rb").read()).hexdigest()
    sums.append(f"{digest}  {name}")
    files.append({"name": name, "size": os.path.getsize(path), "sha256": digest, "url": f"{url}/{name}"})
with open(os.path.join(stage, "SHA256SUMS.txt"), "w", newline="\n") as f:
    f.write("\n".join(sums) + "\n")
json.dump({"product": product, "version": label, "files": files}, sys.stdout, indent=2)
print()
PY

  echo "== $product $label: $(find "$stage" -type f | wc -l | tr -d ' ') tệp"
  az_blob upload-batch -d "$container" -s "$stage" --destination-path "$product/$label" --overwrite true
  az_blob upload -c "$container" -n "$product/latest.json" -f "$work/$product.latest.json" --overwrite true \
    --content-type application/json --content-cache-control "no-cache, max-age=60"
  echo "$base_url/$product/latest.json"
  find "$stage" -type f -printf "  $base_url/$product/$label/%f\n" | sort
done
