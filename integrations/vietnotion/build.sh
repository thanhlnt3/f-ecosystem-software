#!/usr/bin/env bash
# Dựng gói desktop VietNotion từ mã nguồn tại commit trong README.md, rồi sắp gói vào THƯ-MỤC-GÓI.
# Mã nguồn và thư mục dựng nằm ngoài repo V-Eco ($FECO_EXT_DIR, mặc định ~/.feco-dev-ext) để Cargo
# không coi là thành viên workspace. Ký gói vào kho TUF dev bằng scripts/dev-apps.sh vietnotion.
#
#   integrations/vietnotion/build.sh [THƯ-MỤC-GÓI]
#
# Tùy chọn môi trường:
#   FECO_EXT_DIR     Thư mục chứa mã nguồn và gói ngoài repo (mặc định ~/.feco-dev-ext)
#   VIETNOTION_SRC   Bản checkout VietNotion có sẵn (phải ở đúng commit trong README.md)
#   VDEV_BIN         Đường dẫn tới v-dev (mặc định tự tìm hoặc cargo build -p f-dev --bin v-dev)
#
# Cần Rust (1.85+), Node.js (22+) và Git. Windows cần WebView2 (có sẵn trên Windows 10/11).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
ext="${FECO_EXT_DIR:-$HOME/.feco-dev-ext}"
out="${1:-$ext/vietnotion/pkg}"
dist="${VIETNOTION_DIST:-$ext/vietnotion/dist}"

read -r repo commit <<< "$(sed -nE 's#.*https://github\.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+) \| `[A-Za-z0-9._/-]+` \| `([0-9a-f]{40})`.*#\1 \2#p' "$here/README.md" | head -1)"
[[ -n "${commit:-}" ]] || { echo "không đọc được repo và commit từ README.md" >&2; exit 1; }

if [[ -n "${VIETNOTION_SRC:-}" ]]; then
  src="$(cd "$VIETNOTION_SRC" && pwd)"
  have="$(git -C "$src" rev-parse HEAD)"
  [[ "$have" == "$commit" ]] || { echo "VIETNOTION_SRC ở commit $have, README.md ghim $commit" >&2; exit 1; }
else
  src="$ext/vietnotion/src"
  if [[ ! -f "$src/.feco-commit" || "$(cat "$src/.feco-commit")" != "$repo@$commit" ]]; then
    rm -rf "$src"
    mkdir -p "$src"
    git -C "$src" init -q
    git -C "$src" config core.autocrlf false
    git -C "$src" fetch -q --depth 1 "https://github.com/$repo.git" "$commit"
    git -C "$src" checkout -q FETCH_HEAD
    printf '%s@%s\n' "$repo" "$commit" > "$src/.feco-commit"
  fi
fi

shell="$src/desktop"
target="$shell/src-tauri/target"
os_name="$(uname -s)"

# Thư viện npm đúng package-lock.json, không chạy script cài đặt (Tauri CLI lấy tệp chạy qua
# optionalDependencies). Tauri CLI dựng vỏ bằng cargo --locked, rồi chép giao diện vào tệp chạy.
(cd "$shell" && npm ci --ignore-scripts --no-audit --no-fund)
case "$os_name" in
  Darwin*) bundle_args=(--bundles app) ;;
  *) bundle_args=(--no-bundle) ;;
esac
(cd "$shell" && RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}" npx tauri build "${bundle_args[@]}" -- --locked)

vdev="${VDEV_BIN:-${FDEV_BIN:-$(command -v v-dev || true)}}"
if [[ -z "$vdev" ]]; then
  cargo build --manifest-path "$root/Cargo.toml" -p f-dev --bin v-dev -q
  vdev="$root/target/debug/v-dev"
  [[ -f "$vdev.exe" ]] && vdev="$vdev.exe"
fi

"$vdev" validate --manifest "$shell/f-app.toml"

rm -rf "$out" "$dist"
mkdir -p "$out/assets" "$out/licenses" "$dist"

case "$os_name" in
  MINGW*|MSYS*|CYGWIN*|Windows_NT*)
    plat="windows-x64"
    cp "$target/release/vietnotion-desktop.exe" "$out/vietnotion-desktop.exe"
    vcrt="${SYSTEMROOT:-C:/Windows}/System32/vcruntime140.dll"
    [[ -f "$vcrt" ]] && cp "$vcrt" "$out/"
    ;;
  Darwin*)
    if [[ "$(uname -m)" == "x86_64" ]]; then plat="macos-x64"; else plat="macos-arm64"; fi
    cp -a "$target/release/bundle/macos/VietNotion.app" "$out/VietNotion.app"
    ;;
  *)
    plat="linux-x64"
    cp "$target/release/vietnotion-desktop" "$out/vietnotion-desktop"
    ;;
esac

cp "$src/LICENSE" "$out/licenses/LICENSE"
cp "$here/NOTICE.md" "$out/licenses/V-ECO-NOTICE.md"
cp "$shell/src-tauri/icons/128x128.png" "$out/assets/vietnotion-icon-128.png"
printf 'VietNotion: https://github.com/%s tại commit %s\nGiấy phép: MIT\n' "$repo" "$commit" > "$out/SOURCE.txt"

# v-dev pack đòi đủ gói cho mọi nền tảng khai trong f-app.toml, mà một máy chỉ dựng được nền tảng của
# nó: đóng gói bằng bản manifest tạm chỉ giữ nền tảng này (windows-x64, macos-arm64, macos-x64).
if [[ "$plat" == "windows-x64" || "$plat" == "macos-arm64" || "$plat" == "macos-x64" ]]; then
  pack_stage="$(mktemp -d)"
  trap 'rm -rf "$pack_stage"' EXIT
  mkdir -p "$pack_stage/pkg/$plat"
  cp -a "$out/." "$pack_stage/pkg/$plat/"
  awk -v os="${plat%-*}" -v arch="${plat#*-}" '
    function flush() { if (inblk && blk ~ ("os = \"" os "\"") && blk ~ ("arch = \"" arch "\"")) printf "%s", blk; blk = ""; inblk = 0 }
    /^\[\[platforms\]\]/ { flush(); inblk = 1; blk = $0 "\n"; next }
    /^\[/ { flush(); print; next }
    { if (inblk) blk = blk $0 "\n"; else print }
    END { flush() }
  ' "$shell/f-app.toml" > "$pack_stage/f-app.toml"
  "$vdev" pack --manifest "$pack_stage/f-app.toml" --package "$pack_stage/pkg" --out "$dist"
else
  echo "Đã dựng gói dev $plat vào $out (bỏ qua v-dev pack vì f-app.toml chỉ khai báo windows/macos)." >&2
fi

echo "Đã dựng VietNotion $repo ($plat, ${commit:0:12}) vào $out:" >&2
ls "$out" >&2
