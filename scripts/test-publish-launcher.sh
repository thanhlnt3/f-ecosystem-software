#!/usr/bin/env bash
# Kiểm deploy/publish-launcher.sh (DRY_RUN, curl và az giả, không gọi Azure hay Docker; thay đổi
# launcher-macos-app-bundle): bản macOS ký zip chứa VietLauncher.app để tự cập nhật và ký DMG với nền
# tảng riêng, không có --entry, để VietLauncher đã cài không nhận DMG làm bản cập nhật.
set -euo pipefail
cd "$(dirname "$0")/.."
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
blob="$work/blob/downloads/vietlauncher/1.2.3"
mkdir -p "$blob" "$work/bin"
python3 - "$blob" <<'PY'
import hashlib, pathlib, sys, zipfile
blob = pathlib.Path(sys.argv[1])
for platform, exe in [("macos-arm64", "VietLauncher.app/Contents/MacOS/vietlauncher"),
                      ("linux-x64", "vietlauncher"), ("windows-x64", "vietlauncher.exe")]:
    base = f"VietLauncher-1.2.3-{platform}"
    with zipfile.ZipFile(blob / f"{base}.zip", "w") as z:
        z.writestr(f"{base}/{exe}", "x")
(blob / "VietLauncher-1.2.3-macos-arm64.dmg").write_text("dmg")
sums = [f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in sorted(blob.iterdir())]
(blob / "SHA256SUMS.txt").write_text("".join(sums))
PY
# curl giả: chép tệp trong $BLOB theo đường dẫn của URL (bỏ SAS).
cat > "$work/bin/curl" <<'SH'
#!/usr/bin/env bash
while [ $# -gt 0 ]; do case "$1" in -o) out="$2"; shift ;; https://*) url="$1" ;; esac; shift; done
path="${url#https://acct.example/}"
cp "$BLOB/${path%%\?*}" "$out"
SH
printf '#!/bin/sh\necho sas\n' > "$work/bin/az"
printf '#!/bin/sh\necho 2026-01-01T00:00Z\n' > "$work/bin/date"
printf '#!/bin/sh\necho "docker không được chạy khi DRY_RUN" >&2; exit 1\n' > "$work/bin/docker"
chmod +x "$work/bin/"*

publish() {
  BLOB="$work/blob" PATH="$work/bin:$PATH" DRY_RUN=1 DOWNLOADS_BASE_URL=https://acct.example/downloads \
    FECO_TUF_SIGN_KEYS=x AZURE_STORAGE_CONNECTION_STRING=x bash deploy/publish-launcher.sh "$@"
}
out="$(publish v1.2.3.launcher)"
fail() { echo "$1; kết quả:" >&2; echo "$out" >&2; exit 1; }
line() { grep -- "--name $1 " <<<"$out" || fail "không ký $1"; }
has() { grep -qF -- "$2" <<<"$1" || fail "thiếu '$2'"; }

zip="$(line VietLauncher-1.2.3-macos-arm64.zip)"
has "$zip" "--platform macos-arm64 "
has "$zip" "--entry VietLauncher-1.2.3-macos-arm64/VietLauncher.app/Contents/MacOS/vietlauncher"
dmg="$(line VietLauncher-1.2.3-macos-arm64.dmg)"
has "$dmg" "--app feco-launcher --version 1.2.3 --platform macos-arm64-dmg "
if grep -q -- "--entry" <<<"$dmg"; then fail "DMG không được có --entry"; fi
has "$(line VietLauncher-1.2.3-windows-x64.zip)" "--entry VietLauncher-1.2.3-windows-x64/vietlauncher.exe"
has "$(line VietLauncher-1.2.3-linux-x64.zip)" "--entry VietLauncher-1.2.3-linux-x64/vietlauncher"

# Chỉ một nền tảng: không ký DMG của macOS.
out="$(publish 1.2.3 windows-x64)"
if grep -q macos <<<"$out"; then fail "ký cả macOS khi chỉ chọn Windows"; fi

# Bản dựng trước có tên vietlauncher-…, f-launcher-… trên Blob: vẫn ký, bằng tên VietLauncher-….
for old in vietlauncher:1.2.4 f-launcher:1.2.5; do
  v="${old#*:}"
  dir="$work/blob/downloads/vietlauncher/$v"
  mkdir -p "$dir"
  python3 - "$dir" "${old%:*}-$v-windows-x64" <<'PY'
import hashlib, pathlib, sys, zipfile
d, base = pathlib.Path(sys.argv[1]), sys.argv[2]
with zipfile.ZipFile(d / f"{base}.zip", "w") as z:
    z.writestr(f"{base}/vietlauncher.exe", "x")
(d / "SHA256SUMS.txt").write_text(f"{hashlib.sha256((d / f'{base}.zip').read_bytes()).hexdigest()}  {base}.zip\n")
PY
  out="$(publish "$v")"
  has "$(line "VietLauncher-$v-windows-x64.zip")" "--entry ${old%:*}-$v-windows-x64/vietlauncher.exe"
done

# Tệp trên Blob không khớp SHA256SUMS.txt: dừng.
echo sua > "$blob/VietLauncher-1.2.3-macos-arm64.dmg"
if out="$(publish 1.2.3 macos-arm64 2>&1)"; then fail "DMG bị sửa mà vẫn ký"; fi
has "$out" "SHA-256 của VietLauncher-1.2.3-macos-arm64.dmg không khớp"
echo "publish-launcher.sh: ok"
