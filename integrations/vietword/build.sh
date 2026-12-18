#!/usr/bin/env bash
# Dựng VietWord (Windows x64) từ mã nguồn tại commit trong README.md, rồi sắp gói vào THƯ-MỤC-GÓI
# (mặc định $FECO_EXT_DIR/vietword/pkg). Ký vào kho TUF dev bằng scripts/dev-apps.sh vietword.
#
#   integrations/vietword/build.sh [THƯ-MỤC-GÓI]
#
# VIETWORD_SRC: bản checkout có sẵn ở đúng commit. Biến chung: xem integrations/lib.sh.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
source "$here/../lib.sh"
out="${1:-$ext/vietword/pkg}"

pin="$(pinned "$here/README.md")"
read -r repo commit <<< "$pin"
src="$(fetch_src vietword "$repo" "$commit" VIETWORD_SRC)"
target="$(cargo_release vietword "$src/Cargo.toml" -p vw-app)"

start_pkg "$out"
cp "$target/release/vietword.exe" "$out/VietWord.exe"
add_vcruntime "$out"
# Font Be Vietnam Pro: ở vw-app trước, ở vw-layout từ khi tách phần dàn trang (commit fa5a0d3).
ofl=""
for f in "$src"/crates/vw-layout/assets/fonts/OFL.txt "$src"/crates/vw-app/assets/fonts/OFL.txt; do
  [[ -f "$f" ]] && { ofl="$f"; break; }
done
[[ -n "$ofl" ]] || { echo "không thấy OFL.txt của font Be Vietnam Pro" >&2; exit 1; }
cp "$ofl" "$out/licenses/OFL-be-vietnam-pro.txt"
cp "$here/NOTICE.md" "$out/licenses/V-ECO-NOTICE.md"
source_txt "$out" VietWord "$repo" "$commit" "chưa có giấy phép (mã của công ty, QUESTIONS.md)"
echo "đã dựng VietWord $repo (${commit:0:12}) vào $out:" >&2
ls "$out" >&2
