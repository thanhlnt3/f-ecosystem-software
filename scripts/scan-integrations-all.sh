#!/usr/bin/env bash
# Quét lại mọi app bên ngoài đã tích hợp ở đúng commit đã ghi (thay đổi chat-and-source-scan, design
# S3; dependency-rescan, design R5):
# - BinhAI Office: repo và commit trong bảng của integrations/binhai-office/README.md;
# - VietPDF: repo và commit trong bảng của integrations/vietpdf/README.md;
# - VietCalendar: repo và commit trong bảng của integrations/vietcalendar/README.md;
# - VietMail: commit của gói Windows trong integrations/vietmail/DESKTOP_PACKAGE;
# - VietSlide, VietMeet, VietNotion, VietCell, VietWord: repo và commit trong bảng của
#   integrations/<app>/README.md (scan-allow.toml nếu có).
# Thoát mã khác 0 nếu một lần quét có phát hiện critical chưa được cho phép trong
# integrations/<app>/scan-allow.toml, hoặc quét lỗi. Báo cáo ở .dev/scans/*/scan-report.md.
# Dùng trong job integration-scan của ci.yml và workflow integration-scan.yml (hằng tuần).
# Không quét Mentor (17/12/2026): repo nguồn katD2707/agent-mentor-maximum-experience trả 404 nên không
# tải được mã ở commit ghim; chủ dự án yêu cầu bỏ Mentor khỏi job quét (QUESTIONS.md 220). Quét tay
# khi repo trở lại: scripts/scan-integration.sh <repo> <commit> integrations/mentor/scan-allow.toml.
set -u
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root" || exit 1
status=0
read -r repo commit <<< "$(sed -nE 's#.*https://github\.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+) \| `([0-9a-f]{40})`.*#\1 \2#p' integrations/binhai-office/README.md | head -1)"
if [ -z "${commit:-}" ]; then
  echo "không đọc được repo và commit BinhAI Office từ README" >&2
  exit 1
fi
scripts/scan-integration.sh "$repo" "$commit" integrations/binhai-office/scan-allow.toml || status=1
read -r repo commit <<< "$(sed -nE 's#.*https://github\.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+) \| `[A-Za-z0-9._/-]+` \| `([0-9a-f]{40})`.*#\1 \2#p' integrations/vietpdf/README.md | head -1)"
if [ -z "${commit:-}" ]; then
  echo "không đọc được repo và commit VietPDF từ README" >&2
  exit 1
fi
scripts/scan-integration.sh "$repo" "$commit" integrations/vietpdf/scan-allow.toml || status=1
read -r repo commit <<< "$(sed -nE 's#.*https://github\.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+) \| `[A-Za-z0-9._/-]+` \| `([0-9a-f]{40})`.*#\1 \2#p' integrations/vietcalendar/README.md | head -1)"
if [ -z "${commit:-}" ]; then
  echo "không đọc được repo và commit VietCalendar từ README" >&2
  exit 1
fi
scripts/scan-integration.sh "$repo" "$commit" integrations/vietcalendar/scan-allow.toml || status=1
scripts/scan-integration.sh Qaci-Vietsoft/VietMail \
  "$(sed -n 's/^commit=//p' integrations/vietmail/DESKTOP_PACKAGE | tr -d '\r\n')" integrations/vietmail/scan-allow.toml || status=1
for app in vietslide vietmeet vietnotion vietcell vietword; do
  read -r repo commit <<< "$(sed -nE 's#.*https://github\.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+) \| `[A-Za-z0-9._/-]+` \| `([0-9a-f]{40})`.*#\1 \2#p' "integrations/$app/README.md" | head -1)"
  if [ -z "${commit:-}" ]; then
    echo "không đọc được repo và commit $app từ README" >&2
    exit 1
  fi
  allow=()
  [ -f "integrations/$app/scan-allow.toml" ] && allow=("integrations/$app/scan-allow.toml")
  scripts/scan-integration.sh "$repo" "$commit" "${allow[@]}" || status=1
done
exit "$status"
