#!/usr/bin/env bash
# Bước của .github/workflows/auto-tag.yml: nếu commit vừa đẩy là kết quả gộp một pull request vào
# nhánh này thì tạo tag tiếp theo (scripts/next-version.sh) có hậu tố .launcher (chủ dự án yêu cầu
# ngày 22/12/2026: chỉ dựng VietLauncher, ví dụ v1.26.5.launcher) và chạy desktop.yml từ tag đó.
#
# Biến: GH_TOKEN, GH_REPO, GITHUB_SHA, GITHUB_REF_NAME.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${GH_REPO:?}" "${GITHUB_SHA:?}" "${GITHUB_REF_NAME:?}"

# Chỉ dev tạo tag; gộp vào releases không tạo phiên bản mới.
if [ "$GITHUB_REF_NAME" != dev ]; then
  echo "::notice::chỉ nhánh dev tự tạo tag (nhận: $GITHUB_REF_NAME)"
  exit 0
fi

# GitHub gắn commit với pull request sau khi gộp vài giây.
pr=""
for wait in 0 5 10; do
  sleep "$wait"
  pr="$(gh api "repos/$GH_REPO/commits/$GITHUB_SHA/pulls" |
    jq -r --arg sha "$GITHUB_SHA" --arg base "$GITHUB_REF_NAME" \
      '[.[] | select(.merged_at != null and .merge_commit_sha == $sha and .base.ref == $base) | .number][0] // empty')"
  [ -z "$pr" ] || break
done
if [ -z "$pr" ]; then
  echo "::notice::$GITHUB_SHA không phải kết quả gộp pull request vào $GITHUB_REF_NAME: không tạo tag"
  exit 0
fi

# <tag> <commit> của mọi tag v*.
tags() {
  gh api --paginate "repos/$GH_REPO/git/matching-refs/tags/v" | jq -r '.[] | (.ref | ltrimstr("refs/tags/")) + " " + .object.sha'
}

tag=""
for attempt in 1 2 3 4 5; do
  list="$(tags)"
  # Chạy lại sau khi đã tạo tag: dùng lại tag của commit này.
  tag="$(awk -v sha="$GITHUB_SHA" '$2 == sha { print $1 }' <<<"$list" | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+(\.launcher)?$' | tail -n 1 || true)"
  [ -z "$tag" ] || break
  next="$(cut -d' ' -f1 <<<"$list" | bash scripts/next-version.sh).launcher"
  if gh api "repos/$GH_REPO/git/refs" -f ref="refs/tags/$next" -f sha="$GITHUB_SHA" >/dev/null; then
    tag="$next"
    break
  fi
  echo "không tạo được $next (lần $attempt); có thể lần gộp khác vừa tạo, thử lại"
  sleep 3
done
[ -n "$tag" ] || { echo "::error::không tạo được tag (kiểm tra ruleset của tag v*)"; exit 1; }

gh workflow run desktop.yml --ref "$tag"
echo "::notice::PR #$pr → $tag, đã chạy desktop.yml"
