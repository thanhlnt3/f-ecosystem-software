#!/usr/bin/env bash
# Sản phẩm và nhãn phiên bản cho một lần chạy desktop.yml (thay đổi github-desktop-release). In ra
# dạng khóa=giá trị cho GITHUB_OUTPUT: launcher, devkit, builder (true|false), label.
#
#   scripts/desktop-plan.sh <ref> <dựng V-Devkit: true|false> <dựng VietBuilder: true|false> <mã lần chạy>
#
# Tag vX.Y.Z dựng cả ba; hậu tố .launcher / .builder / .fdev chỉ dựng một; nhãn là X.Y.Z. Tag sai
# dạng thì dừng. Không phải tag: luôn dựng VietLauncher; nhãn <phiên bản>-<nhánh>.<mã lần chạy>, để mỗi lần chạy có
# thư mục riêng trên Blob.
set -euo pipefail
ref="${1:?cần ref}"
devkit="${2:-false}"
builder="${3:-false}"
run="${4:-0}"
root="$(cd "$(dirname "$0")/.." && pwd)"

launcher=true
case "$ref" in
  refs/tags/*)
    tag="${ref#refs/tags/}"
    # Cùng quy tắc với scripts/version-from-tag.sh.
    if ! [[ "$tag" =~ ^v([0-9]+\.[0-9]+\.[0-9]+)(\.(launcher|builder|fdev))?$ ]]; then
      echo "tag '$tag' không đúng dạng vX.Y.Z hoặc vX.Y.Z.launcher|builder|fdev" >&2
      exit 1
    fi
    label="${BASH_REMATCH[1]}"
    only="${BASH_REMATCH[3]:-}"
    devkit=true builder=true
    case "$only" in
      launcher) devkit=false builder=false ;;
      builder) launcher=false devkit=false ;;
      fdev) launcher=false builder=false ;;
    esac
    ;;
  *)
    version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)"
    branch="${ref#refs/heads/}"
    label="$version-$(tr -c 'A-Za-z0-9\n' '-' <<<"${branch##*/}").$run"
    ;;
esac
printf 'launcher=%s\ndevkit=%s\nbuilder=%s\nlabel=%s\n' "$launcher" "$devkit" "$builder" "$label"
