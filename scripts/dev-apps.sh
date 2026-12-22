#!/usr/bin/env bash
# Đưa thêm app vào môi trường dev của VietLauncher (thay đổi improve-launcher-experience, task 3.2).
# Cần đã chạy `scripts/dev-launcher.sh setup` (kho TUF, khóa) và Hydra đang chạy.
#
#   scripts/dev-apps.sh github <owner/repo> <tag-hoặc-commit> --id ID --name TÊN --bin FILE \
#       --license SPDX [--summary MÔ-TẢ] [--category NHÓM] [--developer TÊN] [--terminal] \
#       [--description GIỚI-THIỆU] [--features "A|B|C"] [--website URL] [--notes GHI-CHÚ]
#       [--icon LOGO.png]
#                                   # tải mã nguồn đúng tag/commit, dựng, đóng gói kèm giấy phép
#                                   # gốc, ký TUF, ghi danh mục (xem docs/github-apps.md)
#   scripts/dev-apps.sh binhai      # app web BinhAI Office (tĩnh, không đăng nhập): gói app web,
#                                   # danh mục (integrations/binhai-office/README.md)
#   scripts/dev-apps.sh vietpdf     # app desktop VietPDF (gói dựng bằng integrations/vietpdf/build.sh)
#   scripts/dev-apps.sh local-ai    # gói Local AI veco-local-ai (repo VietAI ở E:/F-Eco/VietAI)
#   scripts/dev-apps.sh local-ai-model qwen3.5-4b|ministral-3-8b
#                                   # gói mô hình thêm veco-local-ai-<mã> cho Local AI
#   scripts/dev-apps.sh vietcalendar # app desktop VietCalendar (gói dựng bằng
#                                   # integrations/vietcalendar/build.sh)
#   scripts/dev-apps.sh vietmail    # VietMail: ZIP phát hành của tác giả ghim SHA-256 (PR #5), quét
#                                   # nguồn, ký nguyên ZIP; client OAuth công khai
#   scripts/dev-apps.sh vietslide   # app VietSoft dựng bằng integrations/<app>/build.sh: VietSlide,
#   scripts/dev-apps.sh vietmeet    # VietMeet, VietNotion, VietCell, VietWord
#   scripts/dev-apps.sh vietnotion
#   scripts/dev-apps.sh vietcell
#   scripts/dev-apps.sh vietword
#   scripts/dev-apps.sh mentor      # Mentor: client OAuth phía máy chủ, target web; có
#                                   # MENTOR_DESKTOP_ZIP thì thêm target desktop; logo, danh mục; in biến
#                                   # môi trường cho gateway Mentor (integrations/mentor/README.md).
#                                   # MENTOR_DESKTOP_VERSION: phiên bản riêng của bản desktop;
#                                   # MENTOR_SKIP_WEB=1: chỉ đăng bản desktop
#
# Mã nguồn tải về và bản dựng nằm ngoài repo, trong $FECO_EXT_DIR (mặc định ~/.feco-dev-ext), để
# Cargo không coi chúng là một phần workspace của V-Eco. Chỉ dùng cho dev: bản phát hành thật đi
# qua v-dev, kiểm duyệt và máy chủ ký (docs/integration-guide.md).
set -euo pipefail
# shellcheck source=dev-launcher.sh
source "$(dirname "$0")/dev-launcher.sh"

EXT="${FECO_EXT_DIR:-$HOME/.feco-dev-ext}"

need_repo() {
  [[ -f "$REPO/metadata/1.root.json" ]] || {
    echo "chưa có kho TUF dev: chạy scripts/dev-launcher.sh setup trước" >&2
    exit 1
  }
}

# Đóng gói thư mục $1 thành zip $2 (scripts/zip-dir.py). Đường dẫn đưa sang Python ở dạng C:/...
# để Python của Windows đọc được cả khi tên thư mục người dùng có dấu cách hoặc dấu nháy.
win_path() { cygpath -m "$1" 2>/dev/null || echo "$1"; }
zip_dir() {
  "$PY" -I "$(win_path "$ROOT/scripts/zip-dir.py")" "$(win_path "$1")" "$(win_path "$2")"
}

# JSON an toàn cho một chuỗi.
json_str() { "$PY" -X utf8 -I -c 'import json,sys; print(json.dumps(sys.argv[1], ensure_ascii=False))' "$1"; }

# Nội dung trang chi tiết của app sắp phát hành (đặt trước khi gọi publish_app). WEB_URL khác rỗng
# thì app là app web: target nền tảng `web`, launcher mở địa chỉ này bằng trình duyệt.
DESCRIPTION="" FEATURES="" WEBSITE="" NOTES="" ICON="" WEB_URL=""

# publish_app ID TÊN VERSION THƯ-MỤC-HOẶC-ZIP FILE-CHẠY CLIENT-ID-TUF SUMMARY CATEGORY DEVELOPER LICENSE \
#             SOURCE TERMINAL CATALOG-CLIENT-ID [SHA256-ZIP]
publish_app() {
  local id="$1" name="$2" version="$3" pkg="$4" entry="$5" tuf_client="$6" summary="$7"
  local category="$8" developer="$9" license="${10}" source_url="${11}" terminal="${12}"
  local catalog_client="${13}" zip_sha="${14:-}"
  local plat zipname zipfile
  plat="$(platform)"
  [[ -n "$WEB_URL" ]] && plat=web
  zipname="$id-$version-$plat.zip"
  zipfile="$DEV/uploads/$zipname"
  # Mỗi phiên bản chỉ ký một lần: chạy lại script thì không ký lại phiên bản đã có trong kho
  # TUF, nhưng vẫn ghi danh mục (để chạy lại được khi lần trước PostgreSQL chưa chạy).
  if grep -qs "\"$zipname\"" "$REPO"/metadata/*targets.json && [[ -f "$zipfile" ]]; then
    if [[ -n "$zip_sha" ]]; then
      verify_zip "$zipfile" "$zip_sha"
    fi
    echo "$id $version đã có trong kho TUF, chỉ cập nhật tên, mô tả và danh mục" >&2
    # Tên, mô tả đổi được mà không đổi tệp đã ký: máy đã cài không phải tải lại.
    local listing=(set-listing --repo "$REPO" --app "$id" --title "$name" --summary "$summary"
      --sign "$(RELEASE_KEYS)")
    [[ -n "$DESCRIPTION" ]] && listing+=(--description "$DESCRIPTION")
    [[ -n "$FEATURES" ]] && listing+=(--features "$FEATURES")
    "$TUF" "${listing[@]}" >&2
    catalog_entry
    return 0
  fi
  mkdir -p "$DEV/uploads"
  rm -f "$zipfile"
  if [[ -n "$zip_sha" ]]; then
    # Giữ nguyên SHA-256 của gói phát hành đã kiểm tra.
    cp "$pkg" "$zipfile"
    verify_zip "$zipfile" "$zip_sha"
  else
    zip_dir "$pkg" "$zipfile"
  fi
  local args=(publish --repo "$REPO" --file "$zipfile" --name "$zipname" --app "$id" --version "$version"
    --platform "$plat" --title "$name" --entry "$entry" --summary "$summary" --category "$category"
    --developer "$developer" --license "$license" --sign "$(RELEASE_KEYS)")
  [[ -n "$DESCRIPTION" ]] && args+=(--description "$DESCRIPTION")
  [[ -n "$FEATURES" ]] && args+=(--features "$FEATURES")
  [[ -n "$WEBSITE" ]] && args+=(--website "$WEBSITE")
  [[ -n "$NOTES" ]] && args+=(--release-notes "$NOTES")
  [[ -n "$ICON" ]] && args+=(--icon "$ICON")
  [[ -n "$WEB_URL" ]] && args+=(--web-url "$WEB_URL")
  [[ -n "$tuf_client" ]] && args+=(--client-id "$tuf_client")
  [[ -n "$source_url" ]] && args+=(--source "$source_url")
  [[ "$terminal" == "true" ]] && args+=(--terminal true)
  "$TUF" "${args[@]}"
  catalog_entry
}

# Ghi app và phiên bản vào danh mục Store (dùng biến cục bộ của publish_app).
catalog_entry() {
  local json="$DEV/catalog-$id.json" extra=""
  # Trường tùy chọn dựng trước: trong heredoc, dấu nháy bên trong ${VAR:+...} bị bash bỏ đi.
  [[ -n "$WEB_URL" ]] && extra+=",\"web_url\":$(json_str "$WEB_URL")"
  [[ -n "$ICON" ]] && extra+=",\"icon_file\":$(json_str "$(cygpath -m "$ICON" 2>/dev/null || echo "$ICON")")"
  # Ảnh màn hình: SCREENSHOTS là các URL ảnh cách nhau bằng |, trang cửa hàng web hiện theo thứ tự.
  local shots="" shot
  if [[ -n "${SCREENSHOTS:-}" ]]; then
    IFS='|' read -ra _shots <<< "$SCREENSHOTS"
    for shot in "${_shots[@]}"; do shots+="${shots:+,}$(json_str "$shot")"; done
  fi
  cat > "$json" <<EOF
{"id":"$id","client_id":"$catalog_client","name":$(json_str "$name"),
 "developer":$(json_str "$developer"),"developer_verified":false,"first_party":false,
 "summary":$(json_str "$summary"),
 "description":$(json_str "${DESCRIPTION:-$summary}${source_url:+ Mã nguồn: $source_url}"),
 "category":"$category","price_vnd":0,"license":$(json_str "$license"),"screenshots":[$shots]$extra}
EOF
  catalog add-app "$json"
  catalog release "$id" "$version" "$plat" "$(wc -c < "$zipfile" | tr -d ' ')" "$zipname" \
    "${NOTES:-Bản dựng dev lúc $(date '+%H:%M %d/%m/%Y')}"
}

# Tải, dựng và phát hành một app mã nguồn mở từ GitHub.
github() {
  need_repo
  local repo="${1:?cần owner/repo}" ref="${2:?cần tag hoặc commit}"
  shift 2
  local id="" name="" bin="" license="" summary="" category="other" developer="" terminal="false"
  DESCRIPTION="" FEATURES="" WEBSITE="" NOTES="" ICON=""
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --id) id="$2"; shift 2 ;;
      --name) name="$2"; shift 2 ;;
      --bin) bin="$2"; shift 2 ;;
      --license) license="$2"; shift 2 ;;
      --summary) summary="$2"; shift 2 ;;
      --category) category="$2"; shift 2 ;;
      --developer) developer="$2"; shift 2 ;;
      --terminal) terminal="true"; shift ;;
      --description) DESCRIPTION="$2"; shift 2 ;;
      --features) FEATURES="$2"; shift 2 ;;
      --website) WEBSITE="$2"; shift 2 ;;
      --notes) NOTES="$2"; shift 2 ;;
      --icon) ICON="$2"; shift 2 ;;
      *) echo "tham số lạ: $1" >&2; exit 2 ;;
    esac
  done
  [[ -n "$id" && -n "$name" && -n "$bin" && -n "$license" ]] || {
    echo "cần --id, --name, --bin, --license" >&2
    exit 2
  }
  developer="${developer:-${repo%%/*}}"
  build
  local src="$EXT/src/$id" out="$EXT/build/$id" pkg="$EXT/pkg/$id"
  # 1. Tải mã nguồn đúng tag hoặc commit (không dùng nhánh: bản dựng phải lặp lại được).
  if [[ ! -f "$src/.feco-ref" || "$(cat "$src/.feco-ref")" != "$repo@$ref" ]]; then
    rm -rf "$src"
    mkdir -p "$src"
    local url="https://codeload.github.com/$repo/tar.gz/$ref"
    echo "tải $url" >&2
    curl -sSfL "$url" | tar -xz -C "$src" --strip-components=1
    echo "$repo@$ref" > "$src/.feco-ref"
  fi
  # 2. Dựng bằng toolchain stable (bỏ qua rust-toolchain của dự án), đúng Cargo.lock của dự án.
  (cd "$src" && RUSTUP_TOOLCHAIN=stable CARGO_TARGET_DIR="$out" cargo build -q --release --locked) >&2
  # 3. Đóng gói: file chạy, giấy phép gốc, nguồn gốc.
  rm -rf "$pkg"
  mkdir -p "$pkg/bin" "$pkg/licenses"
  local exe
  exe="$(exe "$out/release/$bin")"
  cp "$exe" "$pkg/bin/"
  local found=0 f
  for f in "$src"/LICENSE* "$src"/LICENCE* "$src"/COPYING* "$src"/NOTICE* "$src"/COPYRIGHT*; do
    [[ -f "$f" ]] && cp "$f" "$pkg/licenses/" && found=1
  done
  [[ "$found" == 1 ]] || { echo "$repo không có file giấy phép ở thư mục gốc: dừng" >&2; exit 1; }
  printf 'Dựng từ https://github.com/%s tại %s\nGiấy phép: %s\n' "$repo" "$ref" "$license" \
    > "$pkg/SOURCE.txt"
  # 4. Client OAuth chỉ để có mục trong danh mục; target TUF không có client_id nên launcher mở
  #    app mà không xin mã khởi chạy (app không dùng V-SDK).
  ensure_client "$id-client-id" "{\"client_name\":$(json_str "$name"),\"grant_types\":[\"authorization_code\"],
    \"response_types\":[\"code\"],\"scope\":\"openid\",\"redirect_uris\":[\"http://127.0.0.1:9/unused\"],
    \"token_endpoint_auth_method\":\"none\",\"metadata\":{\"developer\":$(json_str "$developer")}}"
  local version="${ref#v}"
  [[ "$version" =~ ^[0-9]+\.[0-9]+ ]] || version="0.0.0-git.${ref:0:12}"
  publish_app "$id" "$name" "$version" "$pkg" "bin/$(basename "$exe")" "" "$summary" "$category" \
    "$developer" "$license" "https://github.com/$repo" "$terminal" "$(cat "$DEV/$id-client-id")"
}

# App web BinhAI Office (thay đổi binhai-office-integration): app tĩnh, không cần đăng nhập. Gói
# chỉ có thông tin app; bản dựng từ mã nguồn (integrations/binhai-office/build.sh) được phục vụ ở
# http://localhost:5180 (đặt BINHAI_URL để đổi).
binhai() {
  need_repo
  build
  local id=binhai-office name="BinhAI Office" version="${BINHAI_VERSION:-0.1.0}"
  local front="${BINHAI_URL:-http://localhost:5180/}"
  local pkg="$EXT/pkg/$id"
  rm -rf "$pkg"
  mkdir -p "$pkg"
  "$PY" -X utf8 -I -c 'import json,sys; json.dump({"name": sys.argv[1], "url": sys.argv[2]}, open(sys.argv[3], "w", encoding="utf-8"), ensure_ascii=False)' \
    "$name" "$front" "$pkg/webapp.json"
  printf 'BinhAI Office: https://github.com/binhtran89/Demo_CraftAnything\nGói này chỉ chứa thông tin app web; ứng dụng chạy trong trình duyệt.\n' > "$pkg/NOTICE.txt"
  WEB_URL="$front"
  ICON=""
  WEBSITE=""
  DESCRIPTION="BinhAI Office là bản thử giao diện của một phòng AI làm việc trên máy tính: người dùng ra lệnh bằng tiếng Việt, 18 agent chia việc theo 8 quy trình, tự kiểm tra rồi gửi kết quả chờ duyệt, và văn phòng 3D phản ánh trạng thái công việc. Bản này chạy hoàn toàn trong trình duyệt với dữ liệu mô phỏng, không gọi dịch vụ AI và không cần tài khoản."
  FEATURES="Ra lệnh bằng tiếng Việt, tự phân loại quy trình|18 agent, 8 quy trình, bước kiểm tra chất lượng và phê duyệt|Văn phòng 3D theo dõi công việc|Xuất kết quả ra Markdown, Word, Excel|Dữ liệu lưu trên trình duyệt, không gửi ra ngoài"
  NOTES="Bản tích hợp đầu tiên: dựng từ mã nguồn tại commit 86a1fa3, đã quét bảo mật (integrations/binhai-office/SCAN.md)."
  publish_app "$id" "$name" "$version" "$pkg" "webapp.json" "" \
    "Bản thử phòng AI với 18 agent và văn phòng 3D, chạy trong trình duyệt." productivity "binhtran89" \
    "Chưa công bố giấy phép (tác giả cho phép V-Eco tích hợp)" "https://github.com/binhtran89/Demo_CraftAnything" \
    "false" "web-binhai-office"
  WEB_URL=""
  cat >&2 <<ENVEOF

Đã đưa BinhAI Office vào kho TUF và danh mục dev. Dựng và phục vụ app (integrations/binhai-office):
  integrations/binhai-office/build.sh "$EXT/binhai-office/site" --verify-dist
  python -m http.server 5180 --bind 127.0.0.1 --directory "$EXT/binhai-office/site"
ENVEOF
}

# App desktop VietPDF (Viện QACI): xem, sửa, ký PDF tiếng Việt, chạy offline, không cần đăng nhập.
# Gói dựng từ mã nguồn bằng integrations/vietpdf/build.sh (đặt VIETPDF_PKG nếu gói nằm chỗ khác).
vietpdf() {
  need_repo
  build
  local id=vietpdf name="VietPDF" version="${VIETPDF_VERSION:-0.2.3}"
  local pkg="${VIETPDF_PKG:-$EXT/vietpdf/pkg}"
  [[ -f "$pkg/VietPDF.exe" ]] || { echo "chưa có gói: chạy integrations/vietpdf/build.sh $pkg" >&2; exit 1; }
  ICON="$ROOT/assets/logos/vietpdf-128.png"
  WEBSITE="https://github.com/Qaci-Vietsoft/VietPDF"
  DESCRIPTION="VietPDF là trình xem và chỉnh sửa PDF tiếng Việt của VietSoft, chạy offline: tìm tiếng Việt không dấu, chú thích và ký bằng chữ có dấu, điền biểu mẫu, sắp xếp trang, nén cả thư mục dưới dung lượng mục tiêu, tạo PDF từ ảnh, xuất ảnh, bảo vệ bằng mật khẩu AES-256, JavaScript trong PDF tắt mặc định. Trợ lý AI hỏi đáp có trích dẫn trang bằng khóa API Gemini, Claude hoặc OpenAI của bạn (khóa giữ trong kho bảo mật của máy); AI bên ngoài điều khiển VietPDF qua MCP."
  FEATURES="Tìm tiếng Việt không dấu (gõ bach dang ra Bạch Đằng)|Trợ lý AI hỏi đáp tài liệu, trích dẫn số trang|Chú thích, điền biểu mẫu, ký bằng chữ có dấu|Sắp xếp, thay, xoay, xóa trang|Nén cả thư mục dưới dung lượng mục tiêu, tạo PDF từ ảnh|Bảo vệ bằng mật khẩu AES-256, JavaScript tắt mặc định|Giao diện tiếng Việt, chạy offline"
  local shots_base="${VIETPDF_SHOTS_BASE:-https://raw.githubusercontent.com/Qaci-Vietsoft/VietPDF/mvp-wave1/docs/store}"
  local SCREENSHOTS="$shots_base/1-man-hinh-chinh.png|$shots_base/2-tim-khong-dau.png|$shots_base/3-tro-ly-ai.png|$shots_base/4-ky-ten.png|$shots_base/5-sap-xep-trang.png"
  NOTES="VietPDF 0.2.3 Refine UI AI (nhánh mvp-wave1, commit d1d1bcc): cấu hình Trợ lý AI kiểu VietSlide, thẻ Tài khoản AI của bạn cho Codex, Claude Code, Gemini CLI với nút Cài đặt (tự cài cả Node.js nếu thiếu), Đăng nhập, Dùng; khóa API ở Tùy chọn khác; Kiểm tra kết nối; khung chat Kết nối AI một chạm; tên tệp tiếng Việt kiểu macOS hiện đủ dấu; giao diện theo thiết kế VietSoft (thanh điều hướng, ribbon, Trợ lý AI dạng chat), nén cả thư mục theo dung lượng, chia sẻ bình luận qua XFDF, sửa lỗi nhấp nháy chữ đỏ khi đặt mật khẩu, bỏ tùy chọn không có tác dụng; dữ liệu trong thư mục của VietLauncher."
  publish_app "$id" "$name" "$version" "$pkg" "VietPDF.exe" "" "Xem, sửa, ký PDF tiếng Việt, chạy offline." productivity "Viện QACI" \
    "MIT OR Apache-2.0" "https://github.com/Qaci-Vietsoft/VietPDF" "false" "desktop-vietpdf"
}

# Gói Local AI (spec local-ai): runtime llama-server và mô hình mặc định, dựng và sắp trong repo
# VietAI (mặc định E:/F-Eco/VietAI, đổi bằng VIETAI_DIR; LOCAL_AI_PKG nếu gói nằm chỗ khác).
# VietLauncher không mở gói này như app: runtime chạy khi app con cần AI.
local_ai() {
  need_repo
  build
  local id=veco-local-ai name="Local AI" version="${LOCAL_AI_VERSION:-0.1.0}"
  local vietai="${VIETAI_DIR:-/e/F-Eco/VietAI}"
  local pkg="${LOCAL_AI_PKG:-$vietai/dist/$version}" exe=llama-server
  [[ -f "$pkg/llama-server.exe" ]] && exe=llama-server.exe
  [[ -f "$pkg/local-ai.json" && -f "$pkg/$exe" ]] || { echo "chưa có gói $pkg: chạy scripts/build.sh và scripts/package.sh trong $vietai" >&2; exit 1; }
  ICON=""
  DESCRIPTION="AI mở trọng số chạy ngay trên máy bạn cho mọi app con của V-Eco, khi bạn chọn \"Trên máy này\" trong tài khoản. Có sẵn Qwen3.5 9B; cài thêm mô hình khác trong Cửa hàng và chọn trong Cài đặt của VietLauncher, hoặc để VietLauncher tự chọn theo phần cứng. Chạy khi app cần, tắt khi rảnh. Câu hỏi không rời khỏi máy."
  FEATURES="Chạy trên máy bạn, không gửi dữ liệu ra ngoài|Có sẵn Qwen3.5 9B (Apache-2.0), cần 12 GB RAM|Chọn mô hình trọng số mở khác trong Cài đặt|Tự chạy khi app cần, tắt sau 10 phút rảnh"
  NOTES="Bản đầu: llama.cpp v1.1.1 dựng từ mã nguồn (chỉ CPU), mô hình Qwen3.5-9B Q4_K_M."
  publish_app "$id" "$name" "$version" "$pkg" "$exe" "" \
    "AI chạy trên máy bạn cho các app V-Eco." productivity "V-Eco" \
    "MIT AND Apache-2.0" "https://github.com/ggml-org/llama.cpp" "false" "veco-local-ai"
}

# Gói mô hình thêm cho Local AI (thay đổi local-ai-model-choice): chỉ có mô hình và giấy phép,
# chạy bằng runtime của gói Local AI. Sắp gói bằng scripts/package-model.sh MÃ trong repo VietAI.
local_ai_model() {
  need_repo
  build
  local model="${1:-}" title license_note size
  case "$model" in
    qwen3.5-4b)
      title="Qwen3.5 4B" size="2,7 GB"
      license_note="Qwen3.5 4B (Alibaba Cloud, Apache-2.0), cần 8 GB RAM" ;;
    ministral-3-8b)
      title="Ministral 3 8B" size="5,2 GB"
      license_note="Ministral 3 8B Instruct (Mistral AI, Apache-2.0), cần 12 GB RAM" ;;
    *) echo "dùng: $0 local-ai-model qwen3.5-4b|ministral-3-8b" >&2; exit 2 ;;
  esac
  local id="veco-local-ai-$model" name="$title cho Local AI" version="${LOCAL_AI_MODEL_VERSION:-0.1.0}"
  local vietai="${VIETAI_DIR:-/e/F-Eco/VietAI}"
  local pkg="${LOCAL_AI_PKG:-$vietai/dist/models/$model/$version}"
  [[ -f "$pkg/local-ai.json" ]] || { echo "chưa có gói $pkg: chạy scripts/package-model.sh $model trong $vietai" >&2; exit 1; }
  ICON=""
  DESCRIPTION="Mô hình trọng số mở $title ($size) cho Local AI. Cần gói \"Local AI\". Sau khi cài, chọn mô hình trong Cài đặt → AI cho app của VietLauncher, hoặc để \"Tự động theo phần cứng\"."
  FEATURES="$license_note|Chạy bằng runtime của Local AI, câu hỏi không rời khỏi máy|Chọn trong Cài đặt → AI cho app → Mô hình"
  NOTES="Bản đầu: $title Q4_K_M (GGUF của unsloth, ghim SHA-256 trong README của VietAI)."
  publish_app "$id" "$name" "$version" "$pkg" "local-ai.json" "" \
    "Mô hình $title cho Local AI ($size)." productivity "V-Eco" \
    "Apache-2.0" "https://huggingface.co/unsloth" "false" "$id"
}

# App desktop VietCalendar (integrations/vietcalendar): lịch làm việc & lịch âm Việt Nam.
# Gói dựng từ mã nguồn bằng integrations/vietcalendar/build.sh (đặt VIETCALENDAR_PKG nếu gói nằm chỗ khác).
vietcalendar() {
  need_repo
  build
  local id=vietcalendar name="VietCalendar" version="${VIETCALENDAR_VERSION:-0.1.2}"
  local pkg="${VIETCALENDAR_PKG:-$EXT/vietcalendar/pkg}"
  local entry="vietcalendar-desktop"
  [[ -f "$pkg/vietcalendar-desktop.exe" ]] && entry="vietcalendar-desktop.exe"
  [[ -d "$pkg/VietCalendar.app" ]] && entry="VietCalendar.app/Contents/MacOS/vietcalendar-desktop"
  [[ -e "$pkg/$entry" ]] || { echo "chưa có gói: chạy integrations/vietcalendar/build.sh $pkg" >&2; exit 1; }
  ensure_client "$id-client-id" "{\"client_name\":$(json_str "$name"),\"grant_types\":[\"authorization_code\",\"refresh_token\"],
    \"response_types\":[\"code\"],\"scope\":\"openid offline_access profile email locale\",
    \"redirect_uris\":[\"http://127.0.0.1:47280/callback\"],\"token_endpoint_auth_method\":\"none\",
    \"subject_type\":\"pairwise\",\"policy_uri\":\"https://vietcalendar.vietsoft.example/privacy\",
    \"metadata\":{\"developer\":\"VietCalendar Contributors\",\"scopes\":{
      \"profile\":{\"required\":true,\"purpose_vi\":\"Hiển thị tên và thông tin tài khoản của bạn trong VietCalendar\",\"purpose_en\":\"Show your name and account info in VietCalendar\"},
      \"email\":{\"required\":true,\"purpose_vi\":\"Nhận và gửi lời mời họp qua email nội bộ\",\"purpose_en\":\"Receive and send meeting invitations via email\"},
      \"locale\":{\"required\":false,\"purpose_vi\":\"Đồng bộ múi giờ và ngôn ngữ hiển thị\",\"purpose_en\":\"Sync timezone and display language\"}}}}"
  local client
  client="$(cat "$DEV/$id-client-id")"
  ICON="$pkg/assets/vietcalendar-icon-128.png"
  WEBSITE="https://github.com/Qaci-Vietsoft/VietCalendar"
  DESCRIPTION="VietCalendar là ứng dụng lịch gốc trên máy tính cho hệ sinh thái V-Eco: lịch âm Việt Nam (1900–2099), ngày lễ và ngày làm việc bù, lặp lại theo âm lịch và dương lịch, mời họp và phản hồi RSVP, tìm lịch đồng nghiệp, đặt phòng họp, nhập/xuất .ics, thông báo nhắc lịch và bộ nhớ đệm SQLite ngoại tuyến."
  FEATURES="Xem Ngày, Tuần, Tháng, Năm và Lịch biểu|Lịch âm Việt Nam chính xác (mùng 1, rằm, tháng nhuận)|Tìm người và so sánh lịch đồng nghiệp|Mời khách, trả lời RSVP và đặt phòng họp|Thông báo nhắc nhở gốc trên hệ điều hành|Bộ nhớ đệm SQLite ngoại tuyến"
  NOTES="Bản 0.1.2: dựng từ mã nguồn tại commit ghim trong integrations/vietcalendar, tích hợp V-Eco OIDC và đóng gói cho VietLauncher."
  publish_app "$id" "$name" "$version" "$pkg" "$entry" "$client" \
    "Lịch làm việc & lịch âm Việt Nam cho hệ sinh thái V-Eco." productivity \
    "VietCalendar Contributors" "MIT" "https://github.com/Qaci-Vietsoft/VietCalendar" "false" "$client"
  cat >&2 <<ENVEOF

Đã đưa VietCalendar vào kho TUF và danh mục dev.
Biến môi trường cho máy chủ VietCalendar (apps/api-rs):
  FECO_ISSUER_URL=${HYDRA_PUBLIC:-http://127.0.0.1:4444}/
  FECO_SERVER_URL=${FECO_SERVER_URL:-http://127.0.0.1:8080/}
  FECO_AUDIENCE=vietcalendar
  FECO_CLIENT_ID=$client
  FECO_INTROSPECTION_URL=${HYDRA_ADMIN:-http://127.0.0.1:4445}/admin/oauth2/introspect
Biến môi trường khi mở app desktop (nếu dùng máy chủ dev cổng 3191):
  VIETCALENDAR_SERVER_URL=http://127.0.0.1:3191
ENVEOF
}

# App của VietSoft (Qaci-Vietsoft) dựng bằng integrations/<app>/build.sh (chủ dự án yêu cầu 16/12/2026).
# vietsoft_app ID TÊN VERSION FILE-CHẠY SUMMARY LICENSE [CLIENT-ID-TUF]
vietsoft_app() {
  local id="$1" name="$2" version="$3" entry="$4" summary="$5" license="$6" client="${7:-}"
  local var="${id^^}_PKG"
  local pkg="${!var:-$EXT/$id/pkg}"
  [[ -f "$pkg/$entry" ]] || { echo "chưa có gói: chạy integrations/$id/build.sh $pkg" >&2; exit 1; }
  ICON=""
  local png
  for png in "$pkg"/assets/*-128.png; do [[ -f "$png" ]] && ICON="$png"; done
  WEBSITE="https://github.com/Qaci-Vietsoft/$name"
  publish_app "$id" "$name" "$version" "$pkg" "$entry" "$client" "$summary" productivity \
    "Viện QACI (VietSoft)" "$license" "$WEBSITE" "false" "${client:-desktop-$id}"
}

vietslide() {
  need_repo
  build
  DESCRIPTION="VietSlide là ứng dụng soạn thảo và trình chiếu bài thuyết trình (.pptx, .deckcraft) viết bằng Rust, tối ưu cho tiếng Việt: xuất PDF, ODP và ảnh, kiểm tra chính tả tiếng Việt, trợ lý AI và kết nối MCP/CLI cho AI agent. Dựng từ mã nguồn tại commit ghim trong integrations/vietslide."
  FEATURES="Mở và lưu .pptx tương thích PowerPoint|Trình chiếu, ghi chú người thuyết trình|Xuất PDF, ODP, ảnh|Kiểm tra chính tả tiếng Việt|Trợ lý AI và kết nối MCP/CLI"
  NOTES="Bản 0.2.1-beta (main tại commit 0829276, sau tag v0.2-beta): sửa giao diện theo đợt kiểm tra chất lượng (ribbon có thanh cuộn, chế độ master, hộp thoại Album ảnh và Ngôn ngữ, bản dịch còn thiếu), từ chối tệp .pptx hỏng và liên kết không an toàn, âm thanh khi xuất MP4 và lời thuyết minh ghi âm không còn lệch hoặc mất. Gộp v0.2-beta: thiết kế bài từ một câu mô tả, lịch sử phiên bản, ghi hình màn hình. Dựng từ mã nguồn cho VietLauncher."
  vietsoft_app vietslide VietSlide "${VIETSLIDE_VERSION:-0.2.1-beta}" VietSlide.exe \
    "Soạn và trình chiếu bài thuyết trình tiếng Việt." "MIT OR Apache-2.0"
}

vietmeet() {
  # libwebrtc dựng sẵn của LiveKit có FFmpeg (LGPL-2.1+) liên kết tĩnh: ngoại lệ đã duyệt (QUESTIONS.md 193,
  # third_party/license-exceptions.toml). Biến xác nhận tránh phát hành nhầm khi đổi bản libwebrtc.
  if [ "${VIETMEET_ALLOW_LGPL_FFMPEG:-}" != 1 ]; then
    echo "VietMeet có FFmpeg LGPL liên kết tĩnh (ngoại lệ QUESTIONS.md 193): đặt VIETMEET_ALLOW_LGPL_FFMPEG=1 để xác nhận phát hành" >&2
    exit 2
  fi
  need_repo
  build
  DESCRIPTION="VietMeet là ứng dụng họp trực tuyến cho hệ sinh thái VietSoft/V-Eco (bản PoC): tạo hoặc vào phòng bằng mã, họp 2–4 người có hình, tiếng, chia sẻ màn hình và chat tiếng Việt. Cần máy chủ VietMeet (api-rs, PostgreSQL, LiveKit)."
  FEATURES="Tạo và vào phòng họp bằng mã|Họp 2–4 người có hình và tiếng|Chia sẻ màn hình|Chat tiếng Việt trong phòng|Gọi riêng 1:1|Ghi hình cuộc họp|Gửi và xem tệp trong phòng"
  NOTES="Bản 0.1.2 (MVP mốc M1 đến M17, commit 88c4094 trên main): thêm ghi hình cuộc họp có thông báo cho người tham gia, gọi riêng 1:1, chỉnh camera và micro ngay trong cuộc họp, gửi tệp (xem trước ảnh và PDF, bình luận, phiên bản), trạng thái trực tuyến và thông báo, trang chính sách cho quản trị viên. Dựng từ mã nguồn cho VietLauncher. Cần máy chủ VietMeet."
  vietsoft_app vietmeet VietMeet "${VIETMEET_VERSION:-0.1.2}" VietMeet.exe \
    "Họp trực tuyến và chat nhóm tiếng Việt (PoC)." "Proprietary"
}

vietnotion() {
  need_repo
  build
  DESCRIPTION="VietNotion là không gian làm việc tri thức tiếng Việt: ghi chú theo khối, bảng dữ liệu, tìm kiếm không dấu, trợ lý AI che thông tin định danh. Bản máy tính mở VietNotion trong cửa sổ riêng (cần mạng và WebView2)."
  FEATURES="Ghi chú theo khối|Bảng dữ liệu|Tìm kiếm tiếng Việt không dấu|Trợ lý AI che thông tin định danh|Dùng khoá Claude, OpenAI, Gemini riêng|Sửa chung thời gian thực|Hướng dẫn sử dụng ngay trong app"
  NOTES="Bản 1.7.0 (tag VietNotion-v1.7): hướng dẫn sử dụng ngay trong app, tour ngắn tự mở lần đầu và khoanh đúng chỗ trên giao diện (tìm kiếm, cây trang, mẫu và xuất dữ liệu, Hỏi VietNotion; trong trang: lệnh /, nhận xét, chia sẻ và sửa chung, lịch sử, trợ lý AI), xem lại bằng nút Hướng dẫn. Gồm cả bản 1.6: trợ lý AI dùng khoá Claude, OpenAI, Gemini riêng (vẫn che thông tin định danh), chọn màu nhấn. Dựng từ mã nguồn cho VietLauncher."
  vietsoft_app vietnotion VietNotion "${VIETNOTION_VERSION:-1.7.0}" vietnotion-desktop.exe \
    "Ghi chú và không gian làm việc tri thức tiếng Việt." "MIT"
}

vietcell() {
  need_repo
  build
  DESCRIPTION="VietCell là ứng dụng bảng tính viết thuần Rust, tương thích hành vi Microsoft Excel, tiếng Việt là ngôn ngữ hạng nhất: mở và lưu XLSX, ODS, CSV, tính công thức, chạy ngoại tuyến. Kèm công cụ dòng lệnh vietcell-cli."
  FEATURES="Mở và lưu XLSX, ODS, CSV|Tính công thức tương thích Excel|Định dạng số và ngày kiểu Việt Nam|Chạy ngoại tuyến|Công cụ dòng lệnh vietcell-cli"
  NOTES="Bản 2026.12.17 (tag handoff-2026.12.17-4cd98e8): ghi chú ô, định dạng có điều kiện, điền chuỗi, biểu đồ, cố định hàng cột, dán đặc biệt, in và xuất PDF/CSV, khôi phục tệp, phím tắt kiểu Excel, trợ lý công thức AI (người dùng tự nhập khóa). Dựng từ mã nguồn cho VietLauncher."
  vietsoft_app vietcell VietCell "${VIETCELL_VERSION:-0.1.0-preview.20261217}" vietcell.exe \
    "Bảng tính tiếng Việt tương thích Excel." "MIT OR Apache-2.0"
}

vietword() {
  need_repo
  build
  DESCRIPTION="VietWord là trình soạn thảo văn bản của bộ VietSoft viết bằng Rust: mở và lưu .docx tương thích Microsoft Word, kiểm tra chính tả, tìm không dấu, sắp xếp theo chữ cái tiếng Việt, mẫu văn bản theo Nghị định 30."
  FEATURES="Mở và lưu .docx tương thích Word|Kiểm tra chính tả tiếng Việt|Tìm không dấu|Mẫu văn bản theo Nghị định 30|Trộn thư theo 4 bước|Trợ lý AI"
  NOTES="Bản phát hành đầu tiên của VietWord (tag v0.1.0, commit c7f8230; số hiệu 0.1.2 trong kho V-Eco): thẻ Gửi thư trộn thư theo 4 bước, trợ lý AI trong khung bên cạnh như VietSlide dùng gói ChatGPT, Claude Code đã đăng nhập, khóa API riêng hoặc mô hình trên máy (Ollama, LM Studio), tài liệu chỉ đổi khi bấm Chèn hoặc Áp dụng. Dựng từ mã nguồn cho VietLauncher."
  vietsoft_app vietword VietWord "${VIETWORD_VERSION:-0.1.2}" VietWord.exe \
    "Soạn thảo văn bản tiếng Việt, tương thích .docx." "Proprietary"
}

# Mentor (thay đổi mentor-integration): một app, hai target. Target `web` mở thẳng đăng nhập V-Eco
# của gateway Mentor; target desktop (Windows) lấy từ gói `mentor-<phiên bản>-windows-x64.zip` do CI
# của V-Eco dựng (đặt MENTOR_DESKTOP_ZIP). Mã Mentor không nằm trong gói web.
mentor() {
  need_repo
  build
  local id=mentor name="Mentor" version="${MENTOR_VERSION:-0.2.2}"
  local front="${MENTOR_WEB:-http://localhost:5173}" back="${MENTOR_API:-http://localhost:8100}"
  local secret_file="$DEV/mentor-client-secret" id_file="$DEV/mentor-client-id" client
  # Client phía máy chủ: secret do script tạo, chỉ lưu trong .dev/ (không commit).
  [[ -s "$secret_file" ]] || "$PY" -X utf8 -I -c 'import secrets; print(secrets.token_urlsafe(32))' > "$secret_file"
  client="$(cat "$id_file" 2>/dev/null || true)"
  if [[ -z "$client" ]] || ! curl -sf -o /dev/null "$HYDRA_ADMIN/admin/clients/$client"; then
    create_client "{\"client_name\":\"Mentor\",\"client_secret\":$(json_str "$(cat "$secret_file" | tr -d '\r\n')"),
      \"grant_types\":[\"authorization_code\"],\"response_types\":[\"code\"],
      \"scope\":\"openid profile\",
      \"redirect_uris\":[\"$back/api/auth/feco/callback\"],\"token_endpoint_auth_method\":\"client_secret_basic\",
      \"subject_type\":\"pairwise\",\"policy_uri\":\"$front/\",
      \"metadata\":{\"developer\":\"katD2707\",\"scopes\":{
        \"profile\":{\"required\":true,\"purpose_vi\":\"Hiện tên của bạn trong Mentor\",\"purpose_en\":\"Show your name in Mentor\"}}}}" \
      > "$id_file"
    client="$(cat "$id_file")"
  fi
  local pkg="$EXT/pkg/$id"
  local license="Chưa công bố giấy phép (tác giả cho phép V-Eco tích hợp)"
  local source="https://github.com/katD2707/agent-mentor-maximum-experience"
  local summary="Học tập cho học sinh lớp 1 tới đại học và giáo viên: khóa học, luyện tập, hỏi đáp, kế hoạch học."
  ICON="$ROOT/assets/logos/mentor-128.png"
  WEBSITE=""
  DESCRIPTION="Mentor là ứng dụng học tập cho học sinh từ lớp 1 tới đại học và cho giáo viên. Học sinh có khóa học, luyện tập, hỏi đáp với trợ lý Mực và theo dõi tiến độ; giáo viên đưa tài liệu lên và duyệt khóa học do AI soạn. Bản web đăng nhập bằng tài khoản V-Eco. Bản desktop Windows tự chứa (gateway chạy cùng ứng dụng), tạo tài khoản Mentor ngay trên máy; khóa học tải từ danh mục của Mentor trên Google Drive, tính năng AI dùng khóa do người dùng nhập."
  FEATURES="Khóa học theo độ tuổi, bài học từng bước|Luyện tập có ôn tập ngắt quãng|Hỏi đáp với trợ lý Mực|Kế hoạch học và nhắc giờ học|Giáo viên soạn khóa học cùng AI|Đăng nhập bằng tài khoản V-Eco"
  NOTES="Bản tích hợp đầu tiên với V-Eco: đăng nhập bằng tài khoản V-Eco (bản vá trong repo Mentor-VEco)."
  # Target desktop trước: catalog_entry của target web ghi web_url sau cùng.
  # Bản desktop có thể khác phiên bản bản web (ví dụ desktop 0.2.4 tự chứa, web 0.2.2 đã vá đăng nhập V-Eco).
  local desktop_version="${MENTOR_DESKTOP_VERSION:-$version}"
  if [[ -n "${MENTOR_DESKTOP_ZIP:-}" ]]; then
    [[ -f "$MENTOR_DESKTOP_ZIP" ]] || { echo "không thấy $MENTOR_DESKTOP_ZIP" >&2; exit 1; }
    rm -rf "$pkg"
    mkdir -p "$pkg"
    "$PY" -X utf8 -I -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' "$MENTOR_DESKTOP_ZIP" "$pkg"
    [[ -f "$pkg/Mentor.exe" ]] || { echo "gói desktop thiếu Mentor.exe" >&2; exit 1; }
    WEB_URL=""
    local web_notes="$NOTES"
    NOTES="${MENTOR_DESKTOP_NOTES:-$NOTES}"
    publish_app "$id" "$name" "$desktop_version" "$pkg" "Mentor.exe" "" "$summary" education "katD2707" \
      "$license" "$source" "false" "$client"
    NOTES="$web_notes"
  fi
  if [[ "${MENTOR_SKIP_WEB:-}" == 1 ]]; then
    rm -rf "$pkg"
    return 0
  fi
  rm -rf "$pkg"
  mkdir -p "$pkg"
  WEB_URL="$back/api/auth/feco/login?return=$front"
  "$PY" -X utf8 -I -c 'import json,sys; json.dump({"name": sys.argv[1], "url": sys.argv[2]}, open(sys.argv[3], "w", encoding="utf-8"), ensure_ascii=False)' \
    "$name" "$WEB_URL" "$pkg/webapp.json"
  printf 'Mentor: %s\nGói này chỉ chứa thông tin app web; ứng dụng chạy trong trình duyệt.\n' "$source" > "$pkg/NOTICE.txt"
  publish_app "$id" "$name" "$version" "$pkg" "webapp.json" "" "$summary" education "katD2707" \
    "$license" "$source" "false" "$client"
  WEB_URL=""
  cat >&2 <<ENVEOF

Đã đưa Mentor vào kho TUF và danh mục dev. Chạy gateway Mentor (đã áp bản vá) với các biến sau
(client secret nằm trong $secret_file, không commit):
  MENTOR_ENV=dev
  PUBLIC_BASE_URL=$back
  WEB_ORIGIN=$front
  FECO_ISSUER_URL=${HYDRA_PUBLIC:-http://127.0.0.1:4444}/
  FECO_SERVER_URL=${FECO_SERVER_URL:-http://127.0.0.1:8080/}
  FECO_CLIENT_ID=$client
  FECO_CLIENT_SECRET=<nội dung tệp $secret_file>
ENVEOF
}

verify_zip() {
  local actual
  actual="$(sha256sum "$1" | cut -c1-64)"
  [[ "$actual" == "$2" ]] || { echo "Sai SHA-256: $1" >&2; exit 1; }
}

vietmail() {
  [[ "$(platform)" == windows-x64 ]] || { echo "VietMail chỉ hỗ trợ Windows x64" >&2; exit 1; }
  need_repo
  local id=vietmail name="VietMail" version pkg client sha
  sha="$(sed -n 's/^sha256=//p' "$ROOT/integrations/vietmail/DESKTOP_PACKAGE" | tr -d '\r\n')"
  version="$(sed -n 's/^version=//p' "$ROOT/integrations/vietmail/DESKTOP_PACKAGE" | tr -d '\r\n')"
  pkg="$EXT/vietmail/vietmail-$version-windows-x64.zip"
  "$ROOT/integrations/vietmail/fetch-desktop.sh" "$EXT/vietmail"
  build
  ensure_client "$id-client-id" "{\"client_name\":$(json_str "$name"),\"grant_types\":[\"authorization_code\",\"refresh_token\"],
    \"response_types\":[\"code\"],\"scope\":\"openid offline_access profile email\",
    \"redirect_uris\":[\"http://127.0.0.1:47280/callback\"],\"token_endpoint_auth_method\":\"none\",
    \"subject_type\":\"pairwise\",\"policy_uri\":\"https://vietsoft.vn/privacy/vietmail\",
    \"metadata\":{\"developer\":\"Qaci-Vietsoft\",\"scopes\":{
      \"profile\":{\"required\":true,\"purpose_vi\":\"Hiển thị tên tài khoản VietSoft của bạn trong VietMail\",\"purpose_en\":\"Display your VietSoft account name in VietMail\"},
      \"email\":{\"required\":false,\"purpose_vi\":\"Gợi ý địa chỉ email VietSoft khi thiết lập hộp thư\",\"purpose_en\":\"Suggest your VietSoft email address when setting up a mailbox\"}}}}"
  client="$(cat "$DEV/$id-client-id")"
  WEBSITE="https://github.com/Qaci-Vietsoft/VietMail"
  DESCRIPTION="VietMail hỗ trợ đọc và soạn thư ngoại tuyến trên Windows, kèm trợ lý AI qua Claude Code trên máy hoặc khóa API. Kết nối Gmail bằng mật khẩu ứng dụng hoặc mở hộp thư mẫu để thử."
  FEATURES="Đồng bộ IMAP/SMTP|Tự lưu nháp|Hoàn tác gửi trong 5 giây|Tìm tiếng Việt không dấu"
  NOTES="Bản thử nghiệm Windows x64 chưa ký Authenticode. Tài khoản VietSoft và hộp thư được kết nối riêng."
  publish_app "$id" "$name" "$version" "$pkg" "vietmail-desktop.exe" "$client" \
    "Ứng dụng thư điện tử cho Windows, hỗ trợ Gmail và IMAP/SMTP." productivity \
    "Qaci-Vietsoft" "Proprietary" "$WEBSITE" "false" "$client" "$sha"
}

case "${1:-}" in
  binhai) binhai ;;
  vietpdf) vietpdf ;;
  local-ai) local_ai ;;
  local-ai-model) local_ai_model "${2:-}" ;;
  vietcalendar) vietcalendar ;;
  vietslide) vietslide ;;
  vietmail) vietmail ;;
  vietmeet) vietmeet ;;
  vietnotion) vietnotion ;;
  vietcell) vietcell ;;
  vietword) vietword ;;
  mentor) mentor ;;
  github) shift; github "$@" ;;
  *) sed -n '2,30p' "$0"; exit 2 ;;
esac
