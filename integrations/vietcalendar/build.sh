#!/usr/bin/env bash
# Dựng gói desktop VietCalendar từ mã nguồn tại commit ghim trong VIETCALENDAR_COMMIT
# (nằm ngoài kho F-Eco để Cargo không coi là thành viên workspace).
#
#   integrations/vietcalendar/build.sh [THƯ-MỤC-GÓI]
#
# Tùy chọn môi trường:
#   FECO_EXT_DIR       Thư mục chứa mã nguồn và gói ngoài repo (mặc định ~/.feco-dev-ext)
#   VIETCALENDAR_REPO  URL git của VietCalendar (mặc định https://github.com/XyzHuy/vietcalendar.git)
#   VIETCALENDAR_SRC   Dùng sẵn thư mục mã nguồn đã checkout đúng commit (bỏ qua git fetch)
#   FDEV_BIN           Đường dẫn tới f-dev (mặc định tự tìm hoặc cargo build -p f-dev)
#   CARGO_TARGET_DIR   Thư mục target dùng chung cho Cargo
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
ext="${FECO_EXT_DIR:-$HOME/.feco-dev-ext}"
out="${1:-$ext/vietcalendar/pkg}"
dist="${VIETCALENDAR_DIST:-$ext/vietcalendar/dist}"
commit="$(tr -d '\r\n' < "$here/VIETCALENDAR_COMMIT")"
repo_url="${VIETCALENDAR_REPO:-https://github.com/XyzHuy/vietcalendar.git}"
src="${VIETCALENDAR_SRC:-$ext/vietcalendar/src}"

if [[ -z "${VIETCALENDAR_SRC:-}" ]]; then
  if [[ ! -f "$src/.feco-commit" || "$(cat "$src/.feco-commit")" != "$commit" ]]; then
    rm -rf "$src"
    mkdir -p "$src"
    git -C "$src" init -q
    git -C "$src" config core.autocrlf false
    git -C "$src" fetch -q --depth 1 "$repo_url" "$commit"
    git -C "$src" checkout -q FETCH_HEAD
    printf '%s\n' "$commit" > "$src/.feco-commit"
  fi
fi

target="${CARGO_TARGET_DIR:-$ext/vietcalendar/target}"
RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}" \
  CARGO_TARGET_DIR="$target" \
  cargo build --manifest-path "$src/Cargo.toml" -p vietcalendar-desktop --release --locked

fdev="${FDEV_BIN:-$(command -v f-dev || true)}"
if [[ -z "$fdev" ]]; then
  cargo build --manifest-path "$root/Cargo.toml" -p f-dev -q
  fdev="$root/target/debug/f-dev"
  [[ -f "$fdev.exe" ]] && fdev="$fdev.exe"
fi

"$fdev" validate --manifest "$src/apps/desktop/f-app.toml"

rm -rf "$out" "$dist"
mkdir -p "$out/assets" "$dist"

os_name="$(uname -s)"
case "$os_name" in
  MINGW*|MSYS*|CYGWIN*|Windows_NT*)
    plat="windows-x64"
    bin_name="vietcalendar-desktop.exe"
    cp "$target/release/$bin_name" "$out/$bin_name"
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

cp "$src/apps/desktop/LICENSE" "$out/LICENSE"
cp "$src/apps/desktop/assets/vietcalendar-icon.svg" "$out/assets/"
cp "$src/apps/desktop/assets/vietcalendar-icon-128.png" "$out/assets/"
cp "$here/NOTICE.md" "$out/NOTICE.md"
printf 'VietCalendar: https://github.com/XyzHuy/vietcalendar tại commit %s\nGiấy phép: MIT\n' "$commit" > "$out/SOURCE.txt"

# f-dev pack đóng gói các nền tảng khai báo trong f-app.toml (windows-x64, macos-arm64, macos-x64).
if [[ "$plat" == "windows-x64" || "$plat" == "macos-arm64" || "$plat" == "macos-x64" ]]; then
  pack_stage="$(mktemp -d)"
  trap 'rm -rf "$pack_stage"' EXIT
  mkdir -p "$pack_stage/$plat"
  cp -a "$out/." "$pack_stage/$plat/"
  "$fdev" pack --manifest "$src/apps/desktop/f-app.toml" --package "$pack_stage" --out "$dist"
else
  echo "Đã dựng gói dev $plat vào $out (bỏ qua f-dev pack vì f-app.toml chỉ khai báo windows/macos)." >&2
fi

echo "Đã dựng VietCalendar ($plat, ${commit:0:12}) vào $out" >&2
