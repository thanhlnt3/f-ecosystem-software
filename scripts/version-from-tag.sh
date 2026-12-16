#!/usr/bin/env bash
# Lần chạy pipeline từ một tag vX.Y.Z: lấy phiên bản từ tag thay vì Cargo.toml. Ghi phiên bản đó vào
# [workspace.package] của Cargo.toml và vào các gói của workspace trong Cargo.lock, để chương trình
# (VietLauncher so phiên bản của chính nó với kho TUF), tên tệp và thư mục trên Blob cùng một số.
#
#   bash scripts/version-from-tag.sh            # trong pipeline: đọc BUILD_SOURCEBRANCH
#   bash scripts/version-from-tag.sh v1.2.3     # chạy tay
#
# Không phải tag (nhánh dev, releases...): không làm gì, phiên bản vẫn lấy từ Cargo.toml.
# Tag phải đúng dạng vX.Y.Z (X Y Z là số), có thể kèm .launcher, .builder hoặc .fdev; sai dạng thì dừng.
# Chỉ đổi gói của workspace (gói không có "source" trong Cargo.lock), không đổi thư viện bên ngoài,
# nên `cargo build --locked` vẫn chạy được mà không cần mạng.
set -euo pipefail

ref="${1:-${BUILD_SOURCEBRANCH:-}}"
case "$ref" in
  refs/tags/*) tag="${ref#refs/tags/}" ;;
  v*) tag="$ref" ;;
  *) echo "không phải tag ($ref): giữ phiên bản trong Cargo.toml"; exit 0 ;;
esac
# vX.Y.Z dựng cả ba sản phẩm; hậu tố .launcher / .builder / .fdev chỉ dựng một sản phẩm
# (azure-pipelines-desktop.yml). Phiên bản là phần số.
if ! [[ "$tag" =~ ^v([0-9]+\.[0-9]+\.[0-9]+)(\.(launcher|builder|fdev))?$ ]]; then
  echo "tag '$tag' không đúng dạng vX.Y.Z hoặc vX.Y.Z.launcher|builder|fdev (ví dụ v0.0.1, v1.2.3.launcher, v12.3.567.fdev)" >&2
  exit 1
fi
new="${BASH_REMATCH[1]}"

root="$(cd "$(dirname "$0")/.." && pwd)"
toml="$root/Cargo.toml"
lock="$root/Cargo.lock"
old="$(awk '/^\[/ { in_pkg = ($0 == "[workspace.package]"); next } in_pkg && $1 == "version" { gsub(/[" ]/, "", $3); print $3; exit }' "$toml")"
[ -n "$old" ] || { echo "không đọc được [workspace.package] version trong Cargo.toml" >&2; exit 1; }

if [ "$old" = "$new" ]; then
  echo "phiên bản $new (Cargo.toml đã khớp tag $tag)"
  exit 0
fi

# Cargo.toml: chỉ dòng version trong [workspace.package].
perl -0pi -e 's/(\[workspace\.package\][^\[]*?\nversion = ")\Q'"$old"'\E(")/${1}'"$new"'${2}/' "$toml"
# Cargo.lock: mỗi khối [[package]] không có "source" (gói của workspace) có version cũ.
perl -0pi -e '
  my ($old, $new) = ("'"$old"'", "'"$new"'");
  s{(\[\[package\]\]\nname = "[^"]+"\nversion = ")\Q$old\E("\n)(?!source = )}{$1$new$2}g;
' "$lock"

got="$(awk '/^\[/ { in_pkg = ($0 == "[workspace.package]"); next } in_pkg && $1 == "version" { gsub(/[" ]/, "", $3); print $3; exit }' "$toml")"
[ "$got" = "$new" ] || { echo "không ghi được phiên bản $new vào Cargo.toml" >&2; exit 1; }
echo "phiên bản $new từ tag $tag (Cargo.toml trước đó: $old); Cargo.lock: $(grep -c "^version = \"$new\"" "$lock") gói"
