#!/usr/bin/env bash
# Đóng gói VietLauncher cho macOS (Apple Silicon):
#
#   dist/VietLauncher-<phiên bản>-macos-arm64.dmg   cài lần đầu: kéo VietLauncher.app vào Applications
#   dist/VietLauncher-<phiên bản>-macos-arm64.zip   cùng VietLauncher.app, để ký vào kho TUF (tự cập nhật)
#   kèm .sha256 của từng tệp
#
#   clients/feco-launcher/packaging/macos/package.sh [--with-apps]
#
# --with-apps  đóng kèm các app trong apps.json (fetch-apps.py): cài được từ Cửa hàng dù kho chưa có bản
#              macOS. Chỉ dùng cho bản thử nội bộ tới khi QUESTIONS.md 230 được trả lời.
#
# Biến môi trường:
#   FECO_LAUNCHER_BUILTIN_*  cấu hình đóng gói sẵn (xem build.rs); bắt buộc có máy chủ, client ID và
#                            root.json, vì app mở từ Finder không nhận biến môi trường của shell
#   CARGO_TARGET_DIR, DIST   mặc định target/ và dist/ của repo
#   APPS_CACHE               nơi giữ tệp phát hành đã tải (mặc định $CARGO_TARGET_DIR/macos-apps-cache)
#   MACOS_SIGN_IDENTITY      chứng thư Developer ID; mặc định "-" là ký ad-hoc: máy khác tải về sẽ bị
#                            Gatekeeper chặn ở lần mở đầu. Script chưa notarize (cần tài khoản Apple Developer)
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../../../.." && pwd)"
target=aarch64-apple-darwin
platform=macos-arm64
identity="${MACOS_SIGN_IDENTITY:--}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
export MACOSX_DEPLOYMENT_TARGET=11.0   # khớp LSMinimumSystemVersion trong Info.plist.in
dist="${DIST:-$root/dist}"
work="$CARGO_TARGET_DIR/macos-package"

with_apps=0
case "${1:-}" in
  "") ;;
  --with-apps) with_apps=1 ;;
  *) echo "tham số lạ: $1" >&2; exit 2 ;;
esac
for var in SERVER CLIENT_ID ROOT_FILE; do
  name="FECO_LAUNCHER_BUILTIN_$var"
  [ -n "${!name:-}" ] || { echo "thiếu $name" >&2; exit 1; }
done

version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)"
commit="$(git -C "$root" rev-parse --short=12 HEAD 2>/dev/null || echo unknown)"
# Máy CI sửa phiên bản trong Cargo.toml theo tag (version-from-tag.sh): không tính là bản dựng có sửa đổi.
[ -n "${CI:-}${TF_BUILD:-}" ] || [ -z "$(git -C "$root" status --porcelain 2>/dev/null)" ] || commit="$commit-dirty"
name="VietLauncher-$version-$platform"
rm -rf "${CARGO_TARGET_DIR:?}/macos-package"
mkdir -p "$work" "$dist"

unset FECO_LAUNCHER_BUNDLED_FILE
if [ "$with_apps" = 1 ]; then
  python3 -I "$here/fetch-apps.py" "$work/apps" "${APPS_CACHE:-$CARGO_TARGET_DIR/macos-apps-cache}"
  mv "$work/apps/bundled.json" "$work/bundled.json"
  export FECO_LAUNCHER_BUNDLED_FILE="$work/bundled.json"
fi

cd "$root"
cargo build --release --locked -p feco-launcher --target "$target"

app="$work/$name/VietLauncher.app"
res="$app/Contents/Resources"
mkdir -p "$app/Contents/MacOS" "$res/licenses"
cp "$CARGO_TARGET_DIR/$target/release/vietlauncher" "$app/Contents/MacOS/"
cp "$here/VietLauncher.icns" "$res/"
cp LICENSE-MIT LICENSE-APACHE "$res/licenses/"
cargo run -q --locked -p feco-license-check --bin veco-sbom -- feco-launcher "$target" "$res/licenses"
if [ "$with_apps" = 1 ]; then cp -R "$work/apps" "$res/apps"; fi
sed -e "s/@VERSION@/$version/g" -e "s/@SHORT_VERSION@/${version%%-*}/g" -e "s/@BUILD_COMMIT@/$commit/g" \
  "$here/Info.plist.in" > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"

stamp=--timestamp
[ "$identity" != "-" ] || stamp=--timestamp=none
codesign --force --sign "$identity" "$stamp" --options runtime --entitlements "$here/entitlements.plist" "$app"
codesign --verify --strict --deep "$app"

# ditto và hdiutil -ov ghi đè tệp cũ cùng tên.
(cd "$work" && ditto -c -k --norsrc --noextattr --noacl --keepParent "$name" "$dist/$name.zip")

stage="$work/dmg"
mkdir "$stage"
ditto "$app" "$stage/VietLauncher.app"
ln -s /Applications "$stage/Applications"
# hdiutil thỉnh thoảng báo "Resource busy" trên máy CI: thử lại vài lần.
for attempt in 1 2 3 4 5; do
  if hdiutil create -quiet -srcfolder "$stage" -volname VietLauncher -fs HFS+ -format UDZO -ov "$dist/$name.dmg"; then break; fi
  [ "$attempt" != 5 ] || { echo "hdiutil create lỗi 5 lần" >&2; exit 1; }
  sleep $((attempt * 5))
done
codesign --force --sign "$identity" "$stamp" "$dist/$name.dmg"
hdiutil verify -quiet "$dist/$name.dmg"
for ext in zip dmg; do (cd "$dist" && shasum -a 256 "$name.$ext" > "$name.$ext.sha256"); done
ls -lh "$dist/$name".*
