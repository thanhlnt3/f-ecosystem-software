#!/usr/bin/env bash
# Đóng gói bộ công cụ cho nhà phát triển app (V-Devkit) cho một nền tảng, từ các tệp đã dựng bằng
#   cargo build --release --locked -p f-dev -p fsdk-c --target <target>
# Kết quả: dist/f-devkit-<phiên bản>-<nền tảng>.zip (Windows) hoặc .tar.gz, gồm v-dev, V-SDK (C ABI
# kèm header và ví dụ; Python, TypeScript, Rust dạng mã nguồn), hướng dẫn tích hợp, giấy phép,
# THIRD_PARTY_NOTICES và SBOM. Cùng nội dung phần SDK của scripts/package-release.sh, không có
# chương trình máy chủ (máy chủ nằm trong ảnh Docker).
#
#   scripts/package-devkit.sh <target triple> <tên nền tảng> [thư mục target]
#   scripts/package-devkit.sh x86_64-pc-windows-msvc windows-x64
set -euo pipefail
target="${1:?cần target triple, ví dụ x86_64-pc-windows-msvc}"
platform="${2:?cần tên nền tảng, ví dụ windows-x64}"
root="$(cd "$(dirname "$0")/.." && pwd)"
build="${3:-${CARGO_TARGET_DIR:-$root/target}}/$target/release"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)"
name="f-devkit-$version-$platform"
out="$root/dist/$name"
# `python` trước: trên Windows, `python3` có thể là lối tắt mở Microsoft Store thay vì Python thật.
py="$(command -v python || command -v python3)"

case "$target" in
  *windows*) exe=".exe"; lib="fsdk_c.dll"; extra_lib="fsdk_c.dll.lib" ;;
  *apple*) exe=""; lib="libfsdk_c.dylib"; extra_lib="" ;;
  *) exe=""; lib="libfsdk_c.so"; extra_lib="" ;;
esac

rm -rf "$out" "$out.zip" "$out.tar.gz"
mkdir -p "$out/bin" "$out/sdk/c/include" "$out/sdk/c/lib" "$out/docs" "$out/notices" "$out/sbom"

cp "$build/v-dev$exe" "$out/bin/"

# V-SDK: C ABI (header + thư viện), Python (gọi qua C ABI), TypeScript, mã nguồn Rust.
cp "$root/sdk/c/include/fsdk.h" "$out/sdk/c/include/"
cp "$build/$lib" "$out/sdk/c/lib/"
if [ -n "$extra_lib" ] && [ -f "$build/$extra_lib" ]; then cp "$build/$extra_lib" "$out/sdk/c/lib/"; fi
cp -r "$root/sdk/c/examples" "$out/sdk/c/"
mkdir -p "$out/sdk/python" "$out/sdk/typescript" "$out/sdk/rust"
cp -r "$root/sdk/python/fsdk" "$root/sdk/python/examples" "$root/sdk/python/pyproject.toml" "$out/sdk/python/"
cp -r "$root/sdk/typescript/src" "$root/sdk/typescript/examples" "$root/sdk/typescript/package.json" "$out/sdk/typescript/"
cp -r "$root/sdk/rust/src" "$root/sdk/rust/Cargo.toml" "$out/sdk/rust/"
find "$out/sdk" -name "__pycache__" -type d -prune -exec rm -rf {} +

# Tài liệu cho nhà phát triển app và giấy phép.
cp "$root/docs/integration-guide.md" "$root/docs/catalog-app.example.json" "$out/docs/"
cp "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$out/"

# THIRD_PARTY_NOTICES và SBOM theo cây phụ thuộc thật của từng sản phẩm (task 15.5).
for pkg in f-dev fsdk fsdk-c; do
  (cd "$root" && cargo run -q --locked -p feco-license-check --bin veco-sbom -- "$pkg" "$target" "$out/sbom")
done
mv "$out"/sbom/*THIRD_PARTY_NOTICES.md "$out/notices/"

cd "$root/dist"
case "$target" in
  *windows*) "$py" -m zipfile -c "$name.zip" "$name"; archive="$name.zip" ;;
  *) tar -czf "$name.tar.gz" "$name"; archive="$name.tar.gz" ;;
esac
rm -rf "$name"
"$py" - "$archive" <<'PY'
import hashlib, sys
path = sys.argv[1]
digest = hashlib.sha256(open(path, "rb").read()).hexdigest()
open(path + ".sha256", "w", newline="\n").write(f"{digest}  {path}\n")
print(f"{digest}  {path}")
PY
