#!/usr/bin/env bash
# Kiểm tra mã nguồn và gói Windows x64 trước khi đưa vào kho dev.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
field() { sed -n "s/^$1=//p" "$here/DESKTOP_PACKAGE" | tr -d '\r\n'; }
version="$(field version)"
sha="$(field sha256)"
url="$(field url)"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$sha" =~ ^[0-9a-f]{64}$ ]] || exit 1
[[ "$url" == "https://github.com/Qaci-Vietsoft/VietMail/releases/download/v$version/VietMail-v$version-windows-x64.zip" ]] || exit 1
"$here/../../scripts/scan-integration.sh" Qaci-Vietsoft/VietMail "$(field commit)" "$here/scan-allow.toml"

out="${1:-${FECO_EXT_DIR:-$HOME/.feco-dev-ext}/vietmail}"
mkdir -p "$out"
zip="$out/vietmail-$version-windows-x64.zip"
tmp="$(mktemp "$out/.vietmail.XXXXXXXX")"
trap 'rm -f "$tmp"' EXIT
curl -fsSL --proto '=https' --retry 2 -o "$tmp" "$url"
py="$(command -v python3 || command -v python)"
"$py" -X utf8 -I - "$tmp" "$sha" <<'PY'
import hashlib
import sys
import zipfile

with open(sys.argv[1], "rb") as package:
    if hashlib.sha256(package.read()).hexdigest() != sys.argv[2]:
        sys.exit("SHA-256 của gói VietMail không khớp")
    with zipfile.ZipFile(package) as archive:
        expected = ["vietmail-desktop.exe", "vietmail-cli.exe", "vietmail-mcp.exe", "OFL-be-vietnam-pro.txt"]
        if sorted(archive.namelist()) != sorted(expected) or archive.testzip() is not None:
            sys.exit("Nội dung ZIP VietMail không hợp lệ")
PY
mv -f "$tmp" "$zip"
echo "$zip"
