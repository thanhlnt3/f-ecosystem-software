#!/usr/bin/env bash
# Repo V-Eco không chứa mã nguồn hay bản vá của app con (thay đổi subapp-code-independence).
# integrations/<app>/ chỉ được có: tài liệu (*.md), script dựng hoặc lấy gói (*.sh), cấu hình quét
# (*.toml), cấu hình chạy máy chủ của app (compose*.yml) và tệp ghim không đuôi viết hoa
# (MENTOR_COMMIT, DESKTOP_PACKAGE). Tệp khác (*.patch, *.rs, *.ts, *.py, *.json...) làm script thất bại.
#
#   scripts/check-integrations.sh
set -euo pipefail
cd "$(dirname "$0")/.."

bad=0
while IFS= read -r f; do
  name="${f##*/}"
  case "$name" in
    *.md | *.sh | *.toml | compose*.yml | compose*.yaml) continue ;;
  esac
  if [[ "$name" =~ ^[A-Z][A-Z0-9_]*$ ]]; then
    continue
  fi
  echo "integrations: $f không phải tệp tích hợp được phép (mã hay bản vá của app con phải ở repo của app)" >&2
  bad=1
done < <(git ls-files integrations)

if [[ "$bad" != 0 ]]; then
  exit 1
fi
echo "integrations: chỉ có tài liệu, script, cấu hình và tệp ghim"
