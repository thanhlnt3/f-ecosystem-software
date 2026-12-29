#!/usr/bin/env bash
# Kiểm tra mã nguồn, các gói Windows x64, macOS và Linux x64 trước khi đưa vào kho dev.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
field() { sed -n "s/^$1=//p" "$here/DESKTOP_PACKAGE" | tr -d '\r\n'; }
version="$(field version)"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
release="https://github.com/Qaci-Vietsoft/VietMail/releases/download/v$version"
for key in sha256 macos_sha256 linux_sha256; do
  [[ "$(field "$key")" =~ ^[0-9a-f]{64}$ ]] || exit 1
done
[[ "$(field url)" == "$release/vietmail-$version-windows-x64.zip" ]] || exit 1
[[ "$(field macos_url)" == "$release/vietmail-$version-macos-arm64.zip" ]] || exit 1
[[ "$(field linux_url)" == "$release/vietmail-$version-linux-x64.zip" ]] || exit 1
"$here/../../scripts/scan-integration.sh" Qaci-Vietsoft/VietMail "$(field commit)" "$here/scan-allow.toml"

out="${1:-${FECO_EXT_DIR:-$HOME/.feco-dev-ext}/vietmail}"
mkdir -p "$out"
tmp="$(mktemp "$out/.vietmail.XXXXXXXX")"
trap 'rm -f "$tmp"' EXIT
py="$(command -v python3 || command -v python)"

# fetch NỀN-TẢNG URL SHA256: tải gói, kiểm SHA-256, danh sách tệp và CRC.
fetch() {
  local zip="$out/vietmail-$version-$1.zip"
  curl -fsSL --proto '=https' --retry 2 -o "$tmp" "$2"
  "$py" -X utf8 -I - "$tmp" "$3" "$1" <<'PY'
import hashlib
import stat
import sys
import zipfile

path, sha, platform = sys.argv[1:]
with open(path, "rb") as package:
    if hashlib.sha256(package.read()).hexdigest() != sha:
        sys.exit("SHA-256 của gói VietMail không khớp")
    with zipfile.ZipFile(package) as archive:
        names = archive.namelist()
        if platform == "windows-x64":
            expected = ["vietmail-desktop.exe", "vietmail-cli.exe", "vietmail-mcp.exe", "OFL-be-vietnam-pro.txt"]
            valid = sorted(names) == sorted(expected)
        elif platform == "linux-x64":
            expected = ["vietmail-desktop", "vietmail-cli", "vietmail-mcp", "vietmail.png",
                        "OFL-be-vietnam-pro.txt", "THIRD-PARTY-NOTICES.md"]
            valid = sorted(names) == sorted(expected)
        else:
            programs = {f"VietMail.app/Contents/MacOS/vietmail-{name}" for name in ("desktop", "cli", "mcp")}
            valid = programs | {"VietMail.app/Contents/Info.plist"} <= set(names)
            valid = valid and all(name.startswith("VietMail.app/") for name in names)
            # VietLauncher từ chối gói có liên kết tượng trưng.
            valid = valid and not any(stat.S_ISLNK(item.external_attr >> 16) for item in archive.infolist())
        if not valid or archive.testzip() is not None:
            sys.exit("Nội dung ZIP VietMail không hợp lệ")
PY
  mv -f "$tmp" "$zip"
  echo "$zip"
}

fetch windows-x64 "$(field url)" "$(field sha256)"
# Gói macOS chạy trên cả chip Apple và Intel; VietLauncher hiện có bản cho chip Apple (macos-arm64).
fetch macos-arm64 "$(field macos_url)" "$(field macos_sha256)"
fetch linux-x64 "$(field linux_url)" "$(field linux_sha256)"
