#!/usr/bin/env bash
# Dựng app desktop VietMeet (Windows x64) từ mã nguồn tại commit trong README.md, rồi sắp gói vào
# THƯ-MỤC-GÓI (mặc định $FECO_EXT_DIR/vietmeet/pkg). Ký vào kho TUF dev bằng
# scripts/dev-apps.sh vietmeet.
#
#   integrations/vietmeet/build.sh [THƯ-MỤC-GÓI]
#
# VIETMEET_SRC: bản checkout có sẵn ở đúng commit. Biến chung: xem integrations/lib.sh.
#
# Lưu ý: crate livekit (webrtc-sys) tải thư viện libwebrtc dựng sẵn khi dựng, trừ khi đặt
# LK_CUSTOM_WEBRTC trỏ tới bản tự dựng. Cần chủ dự án cho phép trước khi chạy (QUESTIONS.md).
# VietMeet đặt +crt-static cho x86_64-pc-windows-msvc nên phải dựng với --target.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
source "$here/../lib.sh"
out="${1:-$ext/vietmeet/pkg}"

if [[ -z "${LK_CUSTOM_WEBRTC:-}" && "${VIETMEET_ALLOW_PREBUILT_WEBRTC:-}" != "1" ]]; then
  echo "VietMeet cần libwebrtc: đặt LK_CUSTOM_WEBRTC, hoặc VIETMEET_ALLOW_PREBUILT_WEBRTC=1 khi đã được phép tải bản dựng sẵn" >&2
  exit 2
fi

pin="$(pinned "$here/README.md")"
read -r repo commit <<< "$pin"
src="$(fetch_src vietmeet "$repo" "$commit" VIETMEET_SRC)"
triple=x86_64-pc-windows-msvc
target="$(cargo_release vietmeet "$src/Cargo.toml" -p desktop --target "$triple")"

start_pkg "$out"
cp "$target/$triple/release/desktop.exe" "$out/VietMeet.exe"
cp "$src/apps/desktop/assets/fonts/OFL-be-vietnam-pro.txt" "$out/licenses/"
cp "$src/apps/desktop/assets/vietmeet-icon-128.png" "$out/assets/"
# Giấy phép của libwebrtc (WebRTC và các thành phần đi kèm, gồm FFmpeg LGPL: QUESTIONS.md 193).
lic=""
for f in "$target"/release/build/scratch-*/out/livekit_webrtc/livekit/*/*/LICENSE.md; do
  [[ -f "$f" ]] && lic="$f"
done
[[ -n "${LK_CUSTOM_WEBRTC:-}" && -f "$LK_CUSTOM_WEBRTC/LICENSE.md" ]] && lic="$LK_CUSTOM_WEBRTC/LICENSE.md"
[[ -n "$lic" ]] || { echo "không thấy LICENSE.md của libwebrtc" >&2; exit 1; }
cp "$lic" "$out/licenses/libwebrtc-LICENSE.md"
cp "$here/NOTICE.md" "$out/licenses/V-ECO-NOTICE.md"
source_txt "$out" VietMeet "$repo" "$commit" "chưa có giấy phép (mã của công ty, QUESTIONS.md)"
echo "đã dựng VietMeet $repo (${commit:0:12}) vào $out:" >&2
ls "$out" >&2
