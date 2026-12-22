#!/usr/bin/env bash
# Kiểm scripts/upload-desktop-builds.sh (DRY_RUN, không gọi Azure): artifact f-launcher-* lên thư mục
# vietlauncher/ của container downloads, f-devkit-* và f-builder-* giữ tên.
set -euo pipefail
cd "$(dirname "$0")/.."
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/f-launcher-linux-x64" "$work/f-devkit-linux-x64"
echo launcher > "$work/f-launcher-linux-x64/vietlauncher-1.2.3-linux-x64.zip"
echo devkit > "$work/f-devkit-linux-x64/f-devkit-1.2.3-linux-x64.tar.gz"

out="$(DRY_RUN=1 STORAGE_ACCOUNT=acct bash scripts/upload-desktop-builds.sh "$work" 1.2.3)"
need() { grep -qF -- "$1" <<<"$out" || { echo "thiếu '$1' trong:" >&2; echo "$out" >&2; exit 1; }; }
need "--destination-path vietlauncher/1.2.3"
need "-n vietlauncher/latest.json"
need "https://acct.blob.core.windows.net/downloads/vietlauncher/1.2.3/vietlauncher-1.2.3-linux-x64.zip"
need "--destination-path f-devkit/1.2.3"
need "bỏ qua f-builder"
if grep -q "f-launcher/" <<<"$out"; then echo "còn tải lên thư mục f-launcher/:" >&2; echo "$out" >&2; exit 1; fi
echo "upload-desktop-builds.sh: ok"
