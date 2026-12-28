#!/usr/bin/env bash
# Kiểm scripts/next-version.sh và scripts/auto-tag.sh (thay đổi github-desktop-release) với `gh` giả.
set -euo pipefail
cd "$(dirname "$0")/.."
fail() { echo "$*" >&2; exit 1; }

next() { printf '%s\n' "$@" | bash scripts/next-version.sh; }
[ "$(next v1.2.3)" = v1.2.4 ] || fail "v1.2.3"
[ "$(next v1.2.9 v1.2.10 v1.2.2)" = v1.2.11 ] || fail "so theo số, không theo chữ"
[ "$(next v1.9.9 v1.10.0.launcher nightly v2.0.0-rc1)" = v1.10.1 ] || fail "hậu tố và tag khác dạng"
if next nightly >/dev/null 2>&1; then fail "không có tag nào phải báo lỗi"; fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cat > "$work/gh" <<'GH'
#!/usr/bin/env bash
# gh giả: PULLS, $STATE/tags (JSON), $STATE/log; RACE=1: lần tạo tag đầu tiên bị lần gộp khác giành mất.
case "$*" in
  *"/pulls") cat "$STATE/pulls" ;;
  *matching-refs*) cat "$STATE/tags" ;;
  *"/git/refs"*)
    ref="$(sed -E 's/.*ref=(refs[^ ]+).*/\1/' <<<"$*")"
    sha="$(sed -E 's/.*sha=([^ ]+).*/\1/' <<<"$*")"
    if [ -f "$STATE/race" ]; then rm "$STATE/race"; sha=other; rc=1; else echo "tag $ref" >> "$STATE/log"; rc=0; fi
    jq --arg r "$ref" --arg s "$sha" '. + [{ref: $r, object: {sha: $s}}]' "$STATE/tags" > "$STATE/t" && mv "$STATE/t" "$STATE/tags"
    exit "$rc" ;;
  "workflow run"*) echo "run $*" >> "$STATE/log" ;;
  *) exit 9 ;;
esac
GH
printf '#!/bin/sh\n' > "$work/sleep"
chmod +x "$work/gh" "$work/sleep"
export STATE="$work" GH_REPO=o/r GITHUB_SHA=abc GITHUB_REF_NAME=dev
run() { : > "$work/log"; PATH="$work:$PATH" bash scripts/auto-tag.sh >/dev/null; cat "$work/log"; }
reset() { echo '[{"ref":"refs/tags/v1.2.3","object":{"sha":"old"}}]' > "$work/tags"; }
merged='[{"number":7,"merged_at":"x","merge_commit_sha":"abc","base":{"ref":"dev"}}]'

# Tag tự động có hậu tố .launcher: chỉ dựng VietLauncher (chủ dự án yêu cầu ngày 22/12/2026).
echo "$merged" > "$work/pulls"; reset
want=$'tag refs/tags/v1.2.4.launcher\nrun workflow run desktop.yml --ref v1.2.4.launcher'
[ "$(run)" = "$want" ] || fail "gộp PR phải tạo v1.2.4.launcher và chạy desktop.yml"
[ "$(run)" = "run workflow run desktop.yml --ref v1.2.4.launcher" ] || fail "chạy lại phải dùng lại tag cũ"
reset; touch "$work/race"
[ "$(run)" = $'tag refs/tags/v1.2.5.launcher\nrun workflow run desktop.yml --ref v1.2.5.launcher' ] || fail "hai lần gộp cùng lúc"
# Tag .launcher trước đó (tự động hay đẩy tay) được tính khi tăng số.
echo '[{"ref":"refs/tags/v1.2.3","object":{"sha":"old"}},{"ref":"refs/tags/v1.2.7.launcher","object":{"sha":"old2"}}]' > "$work/tags"
[ "$(run)" = $'tag refs/tags/v1.2.8.launcher\nrun workflow run desktop.yml --ref v1.2.8.launcher' ] || fail "tăng từ tag .launcher lớn nhất"
reset
for p in '[]' "${merged/\"x\"/null}" "${merged/abc/def}" "${merged/dev/main}"; do
  echo "$p" > "$work/pulls"
  [ -z "$(run)" ] || fail "không phải gộp PR vào nhánh này thì không tạo tag: $p"
done
# Gộp pull request vào releases: không tạo tag.
echo "${merged/dev/releases}" > "$work/pulls"; reset
[ -z "$(GITHUB_REF_NAME=releases run)" ] || fail "gộp PR vào releases không được tạo tag"
echo "auto-tag: đạt"
