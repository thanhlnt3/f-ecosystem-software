#!/usr/bin/env bash
# Dựng gói desktop VietCalendar từ mã nguồn tại commit trong README.md, rồi sắp gói vào THƯ-MỤC-GÓI.
# Mã nguồn và thư mục dựng nằm ngoài repo V-Eco ($FECO_EXT_DIR, mặc định ~/.feco-dev-ext) để Cargo
# không coi là thành viên workspace. Ký gói vào kho TUF dev bằng scripts/dev-apps.sh vietcalendar.
#
#   integrations/vietcalendar/build.sh [THƯ-MỤC-GÓI]
#
# Tùy chọn môi trường:
#   FECO_EXT_DIR       Thư mục chứa mã nguồn và gói ngoài repo (mặc định ~/.feco-dev-ext)
#   VIETCALENDAR_SRC   Bản checkout VietCalendar có sẵn (phải ở đúng commit trong README.md)
#   VDEV_BIN           Đường dẫn tới v-dev (mặc định tự tìm hoặc cargo build -p f-dev --bin v-dev)
#   CARGO_TARGET_DIR   Thư mục target dùng chung cho Cargo
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
ext="${FECO_EXT_DIR:-$HOME/.feco-dev-ext}"
out="${1:-$ext/vietcalendar/pkg}"
dist="${VIETCALENDAR_DIST:-$ext/vietcalendar/dist}"

read -r repo commit <<< "$(sed -nE 's#.*https://github\.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+) \| `[A-Za-z0-9._/-]+` \| `([0-9a-f]{40})`.*#\1 \2#p' "$here/README.md" | head -1)"
[[ -n "${commit:-}" ]] || { echo "không đọc được repo và commit từ README.md" >&2; exit 1; }

if [[ -n "${VIETCALENDAR_SRC:-}" ]]; then
  src="$(cd "$VIETCALENDAR_SRC" && pwd)"
  have="$(git -C "$src" rev-parse HEAD)"
  [[ "$have" == "$commit" ]] || { echo "VIETCALENDAR_SRC ở commit $have, README.md ghim $commit" >&2; exit 1; }
else
  src="$ext/vietcalendar/src"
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

target="${CARGO_TARGET_DIR:-$ext/vietcalendar/target}"
RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}" \
  CARGO_TARGET_DIR="$target" \
  cargo build --manifest-path "$src/Cargo.toml" -p vietcalendar-desktop --release --locked

vdev="${VDEV_BIN:-${FDEV_BIN:-$(command -v v-dev || true)}}"
if [[ -z "$vdev" ]]; then
  cargo build --manifest-path "$root/Cargo.toml" -p f-dev --bin v-dev -q
  vdev="$root/target/debug/v-dev"
  [[ -f "$vdev.exe" ]] && vdev="$vdev.exe"
fi

"$vdev" validate --manifest "$src/apps/desktop/f-app.toml"

rm -rf "$out" "$dist"
mkdir -p "$out/assets" "$out/licenses" "$dist"

os_name="$(uname -s)"
case "$os_name" in
  MINGW*|MSYS*|CYGWIN*|Windows_NT*)
    plat="windows-x64"
    bin_name="vietcalendar-desktop.exe"
    cp "$target/release/$bin_name" "$out/$bin_name"
    vcrt="${SYSTEMROOT:-C:/Windows}/System32/vcruntime140.dll"
    [[ -f "$vcrt" ]] && cp "$vcrt" "$out/"
    ;;
  Darwin*)
    arch_name="$(uname -m)"
    if [[ "$arch_name" == "x86_64" ]]; then plat="macos-x64"; else plat="macos-arm64"; fi
    mkdir -p "$out/VietCalendar.app/Contents/MacOS" "$out/VietCalendar.app/Contents/Resources"
    cp "$target/release/vietcalendar-desktop" "$out/VietCalendar.app/Contents/MacOS/vietcalendar-desktop"
    ;;
  *)
    plat="linux-x64"
    cp "$target/release/vietcalendar-desktop" "$out/vietcalendar-desktop"
    ;;
esac

cp "$src/apps/desktop/LICENSE" "$out/licenses/LICENSE"
cp "$here/NOTICE.md" "$out/licenses/V-ECO-NOTICE.md"
cp "$src/apps/desktop/assets/vietcalendar-icon.svg" "$out/assets/"
cp "$src/apps/desktop/assets/vietcalendar-icon-128.png" "$out/assets/"
printf 'VietCalendar: https://github.com/%s tại commit %s\nGiấy phép: MIT\n' "$repo" "$commit" > "$out/SOURCE.txt"

# v-dev pack đóng gói các nền tảng khai báo trong f-app.toml (windows-x64, macos-arm64, macos-x64).
if [[ "$plat" == "windows-x64" || "$plat" == "macos-arm64" || "$plat" == "macos-x64" ]]; then
  pack_stage="$(mktemp -d)"
  trap 'rm -rf "$pack_stage"' EXIT
  mkdir -p "$pack_stage/$plat"
  cp -a "$out/." "$pack_stage/$plat/"
  # f-app.toml khai cả windows và macos; một máy chỉ dựng được gói của nền tảng mình nên v-dev pack
  # báo thiếu nền tảng kia. Gói dev cho scripts/dev-apps.sh đã ở $out, nên lỗi pack chỉ là cảnh báo.
  "$vdev" pack --manifest "$src/apps/desktop/f-app.toml" --package "$pack_stage" --out "$dist" \
    || echo "cảnh báo: v-dev pack cần gói của mọi nền tảng trong f-app.toml; gói dev ở $out" >&2
else
  echo "Đã dựng gói dev $plat vào $out (bỏ qua v-dev pack vì f-app.toml chỉ khai báo windows/macos)." >&2
fi

echo "Đã dựng VietCalendar $repo ($plat, ${commit:0:12}) vào $out:" >&2
ls "$out" >&2
