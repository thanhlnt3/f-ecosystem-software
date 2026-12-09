#!/usr/bin/env bash
# Môi trường của một lần chạy azure-pipelines-desktop.yml: dev hay prod (thay đổi
# desktop-release-environments).
#
#   nhánh releases                          prod
#   nhánh khác (dev, chạy tay...)           dev
#   tag mà commit của nó nằm trên releases  prod
#   tag khác                                dev
#
# Tag chỉ trỏ tới commit, không mang tên nhánh: commit đã có trên releases (kể cả khi cũng có trên
# dev) là prod. Đẩy nhánh releases trước rồi mới đẩy tag; đẩy tag trước thì commit chưa có trên
# releases và lần chạy thành dev.
#
#   bash scripts/desktop-env.sh                  # trong pipeline: đọc BUILD_SOURCEBRANCH
#   bash scripts/desktop-env.sh refs/tags/v1.2.3.launcher
#
# RELEASES_REF: ref của nhánh releases để so (mặc định refs/remotes/origin/releases). Chưa có
# nhánh releases thì mọi tag là dev. In ra "dev" hoặc "prod"; trong Azure Pipelines (TF_BUILD) còn
# đặt biến đầu ra FECO_DESKTOP_ENV cho các stage sau.
set -euo pipefail

ref="${1:-${BUILD_SOURCEBRANCH:-}}"
releases="${RELEASES_REF:-refs/remotes/origin/releases}"

case "$ref" in
  refs/heads/releases) env=prod ;;
  refs/heads/*) env=dev ;;
  refs/tags/*)
    commit="$(git rev-parse -q --verify "$ref^{commit}" 2>/dev/null || git rev-parse HEAD)"
    if git rev-parse -q --verify "$releases^{commit}" >/dev/null 2>&1 &&
      git merge-base --is-ancestor "$commit" "$releases"; then
      env=prod
    else
      env=dev
    fi
    ;;
  *)
    echo "không biết môi trường cho ref '$ref' (cần refs/heads/... hoặc refs/tags/...)" >&2
    exit 1
    ;;
esac

echo "$env"
if [ -n "${TF_BUILD:-}" ]; then
  echo "##vso[task.setvariable variable=FECO_DESKTOP_ENV;isOutput=true]$env"
fi
