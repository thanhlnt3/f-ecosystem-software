#!/usr/bin/env bash
# Kiểm thử scripts/desktop-env.sh trên một repo git tạm (thay đổi desktop-release-environments).
#
#   bash scripts/desktop-env-test.sh
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/desktop-env.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
git init -q -b dev
git config user.email ci@example.invalid
git config user.name ci
commit() { git commit -q --allow-empty -m "$1"; }

fail=0
expect() {
  local want="$1" ref="$2" got
  got="$(RELEASES_REF=refs/heads/releases bash "$script" "$ref" 2>/dev/null || echo error)"
  if [ "$got" = "$want" ]; then
    echo "ok    $ref -> $got"
  else
    echo "FAIL  $ref -> $got (cần $want)"
    fail=1
  fi
}

commit "c1"
git tag v1.0.0.launcher
# Chưa có nhánh releases: mọi tag là dev.
expect dev refs/tags/v1.0.0.launcher

git branch releases
commit "c2 chỉ trên dev"
git tag v1.0.1.launcher
# Commit có trên cả dev và releases: prod.
expect prod refs/tags/v1.0.0.launcher
# Commit chỉ trên dev: dev.
expect dev refs/tags/v1.0.1.launcher

git checkout -q releases
git merge -q --ff-only dev
commit "c3 chỉ trên releases"
git tag v1.1.0
# Sau khi dev được gộp vào releases, tag cũ trên commit đó cũng là prod nếu chạy lại.
expect prod refs/tags/v1.0.1.launcher
expect prod refs/tags/v1.1.0

expect prod refs/heads/releases
expect dev refs/heads/dev
expect dev refs/heads/feature/x
expect error refs/pull/1/merge

# Trong Azure Pipelines: đặt biến đầu ra cho stage sau.
out="$(TF_BUILD=True RELEASES_REF=refs/heads/releases bash "$script" refs/tags/v1.1.0)"
if grep -qx '##vso\[task.setvariable variable=FECO_DESKTOP_ENV;isOutput=true\]prod' <<<"$out"; then
  echo "ok    biến đầu ra FECO_DESKTOP_ENV=prod"
else
  echo "FAIL  thiếu biến đầu ra: $out"
  fail=1
fi

exit "$fail"
