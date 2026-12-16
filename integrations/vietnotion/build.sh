#!/usr/bin/env bash
# Dựng VietNotion desktop (Windows x64, vỏ Tauri 2) từ mã nguồn tại commit trong README.md, rồi sắp
# gói vào THƯ-MỤC-GÓI (mặc định $FECO_EXT_DIR/vietnotion/pkg). Ký vào kho TUF dev bằng
# scripts/dev-apps.sh vietnotion.
#
#   integrations/vietnotion/build.sh [THƯ-MỤC-GÓI]
#
# VIETNOTION_SRC: bản checkout có sẵn ở đúng commit. Biến chung: xem integrations/lib.sh.
# Không cần Node: desktop/dist đã có trong repo, cửa sổ mở bản web VietNotion. Tính năng
# tauri/custom-protocol thay cho `tauri build` để app nạp dist đã nhúng thay vì máy chủ dev.
# Máy chạy cần WebView2 Runtime (có sẵn trên Windows 11 và Windows 10 đã cập nhật Edge).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
source "$here/../lib.sh"
out="${1:-$ext/vietnotion/pkg}"

pin="$(pinned "$here/README.md")"
read -r repo commit <<< "$pin"
src="$(fetch_src vietnotion "$repo" "$commit" VIETNOTION_SRC)"
target="$(cargo_release vietnotion "$src/desktop/src-tauri/Cargo.toml" --features tauri/custom-protocol)"

start_pkg "$out"
cp "$target/release/vietnotion-desktop.exe" "$out/"
add_vcruntime "$out"
cp "$src/LICENSE" "$out/licenses/LICENSE"
cp "$src/desktop/src-tauri/icons/128x128.png" "$out/assets/vietnotion-128.png"
cp "$here/NOTICE.md" "$out/licenses/V-ECO-NOTICE.md"
source_txt "$out" VietNotion "$repo" "$commit" MIT
echo "đã dựng VietNotion $repo (${commit:0:12}) vào $out:" >&2
ls "$out" >&2
