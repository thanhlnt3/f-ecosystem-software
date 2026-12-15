#!/usr/bin/env bash
# Dựng VietMail (Windows x64) từ mã nguồn tại commit trong README.md, rồi sắp gói vào THƯ-MỤC-GÓI
# (mặc định $FECO_EXT_DIR/vietmail/pkg). Ký vào kho TUF dev bằng scripts/dev-apps.sh vietmail.
#
#   integrations/vietmail/build.sh [THƯ-MỤC-GÓI]
#
# VIETMAIL_SRC: bản checkout có sẵn ở đúng commit. Biến chung: xem integrations/lib.sh.
# Không nhúng khóa Google hay Gemini vào bản dựng (giống scripts/package-launcher.ps1 của VietMail).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
source "$here/../lib.sh"
out="${1:-$ext/vietmail/pkg}"

pin="$(pinned "$here/README.md")"
read -r repo commit <<< "$pin"
src="$(fetch_src vietmail "$repo" "$commit" VIETMAIL_SRC)"
unset VIETMAIL_GOOGLE_CLIENT_ID VIETMAIL_GOOGLE_CLIENT_SECRET VIETMAIL_GEMINI_API_KEY
target="$(cargo_release vietmail "$src/Cargo.toml" -p vietmail-ui-egui --bin vietmail-desktop)"

start_pkg "$out"
cp "$target/release/vietmail-desktop.exe" "$out/"
add_vcruntime "$out"
cp "$src/crates/ui-egui/assets/fonts/OFL-be-vietnam-pro.txt" "$out/licenses/"
cp "$src/f-app.toml" "$out/licenses/f-app.toml"
cp "$here/NOTICE.md" "$out/licenses/V-ECO-NOTICE.md"
source_txt "$out" VietMail "$repo" "$commit" "Proprietary (f-app.toml của VietMail)"
echo "đã dựng VietMail $repo (${commit:0:12}) vào $out:" >&2
ls "$out" >&2
