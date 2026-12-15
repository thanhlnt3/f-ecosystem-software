#!/usr/bin/env bash
# Dựng VietCell (Windows x64) từ mã nguồn tại commit trong README.md, rồi sắp gói vào THƯ-MỤC-GÓI
# (mặc định $FECO_EXT_DIR/vietcell/pkg). Ký vào kho TUF dev bằng scripts/dev-apps.sh vietcell.
#
#   integrations/vietcell/build.sh [THƯ-MỤC-GÓI]
#
# VIETCELL_SRC: bản checkout có sẵn ở đúng commit. Biến chung: xem integrations/lib.sh.
# VietCell khai rust-version 1.100: đặt RUSTUP_TOOLCHAIN=1.100.1 (hoặc stable khi stable ≥ 1.100).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
source "$here/../lib.sh"
out="${1:-$ext/vietcell/pkg}"

pin="$(pinned "$here/README.md")"
read -r repo commit <<< "$pin"
src="$(fetch_src vietcell "$repo" "$commit" VIETCELL_SRC)"
target="$(cargo_release vietcell "$src/Cargo.toml" -p vietcell -p vietcell-cli)"

start_pkg "$out"
cp "$target/release/vietcell.exe" "$target/release/vietcell-cli.exe" "$out/"
add_vcruntime "$out"
cp "$src/ATTRIBUTION.md" "$src/licences.toml" "$out/licenses/"
mkdir -p "$out/licenses/third-party"
for f in "$src"/third_party/*/LICENSE* "$src"/third_party/*/NOTICE*; do
  [[ -f "$f" ]] && cp "$f" "$out/licenses/third-party/$(basename "$(dirname "$f")")-$(basename "$f")"
done
cp "$src/assets/fonts/OFL.txt" "$out/licenses/OFL-be-vietnam-pro.txt"
cp "$here/NOTICE.md" "$out/licenses/V-ECO-NOTICE.md"
source_txt "$out" VietCell "$repo" "$commit" "MIT OR Apache-2.0 (Cargo.toml của VietCell)"
echo "đã dựng VietCell $repo (${commit:0:12}) vào $out:" >&2
ls "$out" >&2
