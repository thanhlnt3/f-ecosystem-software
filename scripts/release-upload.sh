#!/usr/bin/env bash
# Đưa các tệp gói lên bản phát hành NHÁP của tag đang dựng (release.yml). Tệp đính kèm bản phát
# hành không tính vào hạn mức lưu artifact của GitHub Actions, nên bản phát hành không phụ thuộc
# hạn mức đó (repo riêng tư dùng hết hạn mức thì upload-artifact hỏng).
#
#   GH_TOKEN=... GITHUB_REF_NAME=v1.25.0 scripts/release-upload.sh dist/*.zip
#
# Các job dựng chạy song song: job nào tới trước thì tạo bản nháp, job sau dùng lại bản đó.
set -euo pipefail
tag="${GITHUB_REF_NAME:?cần GITHUB_REF_NAME (tag v*)}"
[ "$#" -gt 0 ] || { echo "không có tệp để đưa lên" >&2; exit 1; }
for f in "$@"; do
  [ -f "$f" ] || { echo "không thấy tệp: $f" >&2; exit 1; }
done
if ! gh release view "$tag" >/dev/null 2>&1; then
  gh release create "$tag" --draft --title "V-Eco ${tag#v}" --notes "Đang dựng bản phát hành…" \
    || gh release view "$tag" >/dev/null # job khác vừa tạo xong
fi
for attempt in 1 2 3; do
  if gh release upload "$tag" "$@" --clobber; then
    exit 0
  fi
  echo "đưa lên lần $attempt không được, thử lại" >&2
  sleep $((attempt * 10))
done
exit 1
