#!/usr/bin/env bash
# Sắp gói veco-local-ai: runtime (từ build.sh), mô hình GGUF (kiểm SHA-256 ghim trong README.md),
# giấy phép của mô hình và local-ai.json mà VietLauncher đọc.
#
#   integrations/local-ai/package.sh THƯ-MỤC-GÓI THƯ-MỤC-RUNTIME MÔ-HÌNH.gguf GIẤY-PHÉP-MÔ-HÌNH
set -euo pipefail

out="${1:?cách dùng: $0 THƯ-MỤC-GÓI THƯ-MỤC-RUNTIME MÔ-HÌNH.gguf GIẤY-PHÉP-MÔ-HÌNH}"
runtime="${2:?thiếu THƯ-MỤC-RUNTIME}" model="${3:?thiếu MÔ-HÌNH.gguf}" license="${4:?thiếu GIẤY-PHÉP-MÔ-HÌNH}"
here="$(cd "$(dirname "$0")" && pwd)"
file="$(basename "$model")"
sha="$(sed -nE "s#.*\`$file\`, [0-9 ]+ byte \| SHA-256 \`([0-9a-f]{64})\`.*#\1#p" "$here/README.md" | head -1)"
[[ -n "$sha" ]] || { echo "README.md không ghim mô hình $file" >&2; exit 1; }
echo "$sha  $model" | sha256sum -c - >/dev/null || { echo "$file sai SHA-256 (README.md ghim $sha)" >&2; exit 1; }
grep -q "Apache License" "$license" || { echo "$license không phải giấy phép Apache-2.0" >&2; exit 1; }

exe=llama-server
[[ -f "$runtime/llama-server.exe" ]] && exe=llama-server.exe
[[ -f "$runtime/$exe" ]] || { echo "không thấy $runtime/$exe: chạy build.sh trước" >&2; exit 1; }

rm -rf "$out"
mkdir -p "$out/models" "$out/licenses"
cp "$runtime/$exe" "$out/$exe"
cp "$runtime"/licenses/* "$out/licenses/"
cp "$license" "$out/licenses/LICENSE-Qwen3.5-9B.txt"
# Liên kết cứng khi cùng ổ đĩa (tránh chép 5,7 GB), không thì chép.
ln "$model" "$out/models/$file" 2>/dev/null || cp "$model" "$out/models/$file"
cat > "$out/local-ai.json" <<EOF
{
  "runtime": "$exe",
  "models": [
    {
      "id": "qwen3.5-9b",
      "name": "Qwen3.5 9B",
      "file": "models/$file",
      "license": "Apache-2.0",
      "min_ram_gb": 12,
      "min_vram_gb": 0,
      "context": 8192
    }
  ]
}
EOF
cp "$here/README.md" "$out/README.md"
echo "đã sắp gói $out"
