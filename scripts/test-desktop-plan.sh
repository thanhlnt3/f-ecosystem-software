#!/usr/bin/env bash
# Kiểm scripts/desktop-plan.sh (thay đổi github-desktop-release): tag nào dựng sản phẩm nào, nhãn
# phiên bản, và tag sai dạng bị từ chối.
set -euo pipefail
cd "$(dirname "$0")/.."
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"

expect() { # <mong đợi> <tham số...>
  local want="$1" got
  shift
  got="$(bash scripts/desktop-plan.sh "$@" | cut -d= -f2 | paste -sd' ' -)"
  [ "$got" = "$want" ] || { echo "desktop-plan.sh $*: được '$got', cần '$want'" >&2; exit 1; }
}
#       launcher devkit builder nhãn
expect "true true true 1.2.3" refs/tags/v1.2.3
expect "true false false 1.2.3" refs/tags/v1.2.3.launcher
expect "false false true 1.2.3" refs/tags/v1.2.3.builder
expect "false true false 1.2.3" refs/tags/v1.2.3.fdev
expect "true false false $version-releases.77" refs/heads/releases false false 77
expect "true true false $version-dev.78" refs/heads/dev true false 78
expect "true false true $version-a-b.79" refs/heads/feat/a_b false true 79
for bad in v1.2 v1.2.3-rc1 v1.2.3.other version1; do
  if bash scripts/desktop-plan.sh "refs/tags/$bad" >/dev/null 2>&1; then
    echo "tag $bad phải bị từ chối" >&2
    exit 1
  fi
done
echo "desktop-plan: đạt"
