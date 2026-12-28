#!/usr/bin/env bash
# Dựng VietPDF (Windows x64) từ mã nguồn tại commit trong README.md, rồi sắp gói vào THƯ-MỤC-GÓI.
# Gói gồm VietPDF.exe, vcruntime140.dll và mọi tệp giấy phép; V-Eco ký thư mục này thành gói TUF
# bằng scripts/dev-apps.sh vietpdf.
#
#   integrations/vietpdf/build.sh THƯ-MỤC-GÓI
#
# VIETPDF_SRC: bản checkout VietPDF có sẵn (phải ở đúng commit trong README.md), thay cho việc tải.
# VIETPDF_EXE: pdfcraft.exe đã dựng sẵn, bỏ qua bước dựng (chỉ để thử trên máy dev).
# Đặt CARGO_TARGET_DIR để dùng chung thư mục dựng; CARGO_BUILD_JOBS để giới hạn số luồng.
set -euo pipefail

out="${1:?cách dùng: $0 THƯ-MỤC-GÓI}"
here="$(cd "$(dirname "$0")" && pwd)"
read -r repo commit <<< "$(sed -nE 's#.*https://github\.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+) \| `[A-Za-z0-9._/-]+` \| `([0-9a-f]{40})`.*#\1 \2#p' "$here/README.md" | head -1)"
[[ -n "${commit:-}" ]] || { echo "không đọc được repo và commit từ README.md" >&2; exit 1; }
fonts_commit="$(sed -nE 's#^ *`([0-9a-f]{40})` \(commit upstream.*#\1#p' "$here/README.md" | head -1)"
[[ -n "$fonts_commit" ]] || { echo "không đọc được commit craft-fonts từ README.md" >&2; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

fetch() { # fetch REPO COMMIT THƯ-MỤC
  git -C "$work" init -q "$3"
  git -C "$work/$3" config core.autocrlf false
  git -C "$work/$3" fetch -q --depth 1 "https://github.com/$1.git" "$2"
  git -C "$work/$3" checkout -q FETCH_HEAD
}

if [[ -n "${VIETPDF_SRC:-}" ]]; then
  src="$(cd "$VIETPDF_SRC" && pwd)"
  have="$(git -C "$src" rev-parse HEAD)"
  [[ "$have" == "$commit" ]] || { echo "VIETPDF_SRC ở commit $have, README.md ghim $commit" >&2; exit 1; }
else
  fetch "$repo" "$commit" vietpdf
  src="$work/vietpdf"
fi

# Font: .cargo/config.toml của VietPDF đặt CRAFT_FONTS_DIR = ../craft-fonts (tính từ gốc repo).
fonts="$(dirname "$src")/craft-fonts"
if [[ -d "$fonts/.git" ]] && [[ "$(git -C "$fonts" rev-parse HEAD)" == "$fonts_commit" ]]; then
  :
elif [[ -z "${VIETPDF_SRC:-}" ]]; then
  fetch storytold/craft-fonts "$fonts_commit" craft-fonts
else
  echo "cần craft-fonts tại $fonts ở commit $fonts_commit" >&2
  exit 1
fi

if [[ -n "${VIETPDF_EXE:-}" ]]; then
  exe="$VIETPDF_EXE"
  echo "dùng tệp chạy dựng sẵn: $exe (chỉ để thử trên máy dev)" >&2
else
  target="${CARGO_TARGET_DIR:-$src/target}"
  target="$(mkdir -p "$target" && cd "$target" && pwd)" # tuyệt đối, vì cargo chạy trong $src
  # Chạy cargo trong thư mục nguồn: cargo chỉ đọc .cargo/config.toml (CRAFT_I18N_DIR, CRAFT_FONTS_DIR) theo thư mục
  # đang đứng, không theo --manifest-path; thiếu nó, bản dựng không có bản dịch và giao diện chỉ còn tiếng Anh.
  # CRAFT_I18N_REQUIRED=1 làm bước dựng dừng nếu thiếu bản dịch.
  (cd "$src" && CARGO_TARGET_DIR="$target" CRAFT_I18N_REQUIRED=1 cargo build --release --locked -p pdfcraft)
  exe="$target/release/pdfcraft.exe"
fi
[[ -f "$exe" ]] || { echo "không thấy $exe" >&2; exit 1; }

vcrt="${SYSTEMROOT:-C:/Windows}/System32/vcruntime140.dll"
[[ -f "$vcrt" ]] || { echo "không thấy $vcrt (cài Microsoft Visual C++ Redistributable x64)" >&2; exit 1; }

rm -rf "$out"
mkdir -p "$out/licenses/fonts" "$out/licenses/third-party"
cp "$exe" "$out/VietPDF.exe"
cp "$vcrt" "$out/"
# Giấy phép: VietPDF và pdfcraft (MIT hoặc Apache-2.0), thành phần bên thứ ba, font, logo.
cp "$src/LICENSE-MIT" "$src/LICENSE-APACHE" "$src/NOTICE" "$src/ATTRIBUTION.md" "$out/licenses/"
cp -r "$src/licenses/." "$out/licenses/third-party/"
cp "$src/docs/brand/LICENSE-brand.txt" "$out/licenses/"
for dir in "$fonts"/fonts/*/; do
  name="$(basename "$dir")"
  for f in "$dir"OFL*.txt "$dir"LICENSE*; do
    [[ -f "$f" ]] && cp "$f" "$out/licenses/fonts/$name-$(basename "$f")"
  done
done
cp "$here/NOTICE.md" "$out/licenses/V-ECO-NOTICE.md"
printf 'VietPDF: https://github.com/%s tại commit %s\nFont: https://github.com/storytold/craft-fonts tại commit %s\nDựng từ mã nguồn của pdfcraft: https://github.com/storytold/pdfcraft\n' \
  "$repo" "$commit" "$fonts_commit" > "$out/SOURCE.txt"
echo "đã dựng VietPDF $repo (${commit:0:12}) vào $out:" >&2
ls "$out" >&2
