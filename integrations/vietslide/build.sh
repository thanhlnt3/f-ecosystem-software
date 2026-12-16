#!/usr/bin/env bash
# Dựng VietSlide (Windows x64) từ mã nguồn tại commit trong README.md, rồi sắp gói vào THƯ-MỤC-GÓI
# (mặc định $FECO_EXT_DIR/vietslide/pkg). Ký vào kho TUF dev bằng scripts/dev-apps.sh vietslide.
#
#   integrations/vietslide/build.sh [THƯ-MỤC-GÓI]
#
# VIETSLIDE_SRC: bản checkout có sẵn ở đúng commit. Biến chung: xem integrations/lib.sh.
# Giống build-vietslide.ps1 của VietSlide: dựng gói `deckcraft` trong deckcraft-base/ (bản fork
# DeckCraft là app phát hành), đổi tên thành VietSlide.exe, kèm giấy phép và từ điển chính tả.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
source "$here/../lib.sh"
out="${1:-$ext/vietslide/pkg}"

pin="$(pinned "$here/README.md")"
read -r repo commit <<< "$pin"
src="$(fetch_src vietslide "$repo" "$commit" VIETSLIDE_SRC)"
base="$src/deckcraft-base"
target="$(cargo_release vietslide "$base/Cargo.toml" -p deckcraft)"

start_pkg "$out"
cp "$target/release/deckcraft.exe" "$out/VietSlide.exe"
add_vcruntime "$out"
for f in LICENSE-MIT LICENSE-APACHE NOTICE ATTRIBUTION.md VIETSLIDE_FORK.md; do
  [[ -f "$base/$f" ]] && cp "$base/$f" "$out/licenses/"
done
cp -r "$base/licenses/." "$out/licenses/"
[[ -f "$src/THIRD_PARTY_NOTICES.md" ]] && cp "$src/THIRD_PARTY_NOTICES.md" "$out/licenses/"
[[ -f "$base/docs/brand/LICENSE-brand.txt" ]] && cp "$base/docs/brand/LICENSE-brand.txt" "$out/licenses/"
mkdir -p "$out/licenses/fonts"
for f in "$src"/craft-fonts/*/OFL*.txt; do
  [[ -f "$f" ]] && cp "$f" "$out/licenses/fonts/$(basename "$(dirname "$f")")-$(basename "$f")"
done
[[ -d "$base/assets/dictionaries" ]] && cp -r "$base/assets/dictionaries" "$out/"
cp "$base/assets/app-icon/vietslide-128.png" "$out/assets/"
cp "$here/NOTICE.md" "$out/licenses/V-ECO-NOTICE.md"
source_txt "$out" VietSlide "$repo" "$commit" "MIT OR Apache-2.0"
echo "đã dựng VietSlide $repo (${commit:0:12}) vào $out:" >&2
ls "$out" >&2
