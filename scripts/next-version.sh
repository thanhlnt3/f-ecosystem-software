#!/usr/bin/env bash
# Tag phiên bản tiếp theo: đọc danh sách tag từ stdin (mỗi dòng một tag), lấy phiên bản lớn nhất và
# tăng số cuối. Tính cả tag có hậu tố .launcher / .builder / .fdev; bỏ qua tag khác dạng.
#
#   printf 'v1.2.3\nv1.2.10.launcher\n' | scripts/next-version.sh     # v1.2.11
set -euo pipefail
latest="$(sed -nE 's/^v([0-9]+\.[0-9]+\.[0-9]+)(\.(launcher|builder|fdev))?$/\1/p' | sort -t. -k1,1n -k2,2n -k3,3n | tail -n 1)"
[ -n "$latest" ] || { echo "chưa có tag vX.Y.Z nào để tăng; tạo tag đầu tiên bằng tay" >&2; exit 1; }
echo "v${latest%.*}.$((10#${latest##*.} + 1))"
