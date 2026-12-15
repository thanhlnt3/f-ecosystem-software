#!/usr/bin/env bash
# Dựng llama-server (llama.cpp, chỉ CPU) từ mã nguồn tại tag ghim trong README.md, rồi chép file chạy
# và giấy phép vào THƯ-MỤC-RA. Không tải giao diện web hay thư viện nào khác lúc dựng.
#
#   integrations/local-ai/build.sh THƯ-MỤC-RA
#
# LLAMA_CPP_TARBALL: tarball đã tải sẵn (vẫn kiểm SHA-256).
# LLAMA_SERVER_EXE: llama-server đã dựng sẵn từ đúng mã nguồn này, bỏ qua bước dựng (chỉ để thử trên
#   máy dev).
# LOCAL_AI_NATIVE=1: dựng cho đúng CPU của máy này.
set -euo pipefail

out="${1:?cách dùng: $0 THƯ-MỤC-RA}"
here="$(cd "$(dirname "$0")" && pwd)"
tag="$(sed -nE 's#.*tag `(v[0-9.]+)`, commit `[0-9a-f]{40}`.*#\1#p' "$here/README.md" | head -1)"
sha="$(sed -nE 's#.*tag `v[0-9.]+`.*tarball SHA-256 `([0-9a-f]{64})`.*#\1#p' "$here/README.md" | head -1)"
[[ -n "$tag" && -n "$sha" ]] || { echo "không đọc được tag và SHA-256 từ README.md" >&2; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
tarball="${LLAMA_CPP_TARBALL:-$work/llama.cpp.tar.gz}"
if [[ -z "${LLAMA_CPP_TARBALL:-}" ]]; then
  curl -fsSL --retry 3 -o "$tarball" "https://codeload.github.com/ggml-org/llama.cpp/tar.gz/refs/tags/$tag"
fi
echo "$sha  $tarball" | sha256sum -c - >/dev/null || { echo "tarball sai SHA-256 (README.md ghim $sha)" >&2; exit 1; }
tar -xzf "$tarball" -C "$work"
src="$(find "$work" -maxdepth 1 -type d -name 'llama.cpp-*' | head -1)"
[[ -d "$src" ]] || { echo "tarball không có thư mục llama.cpp-*" >&2; exit 1; }

exe_name=llama-server
case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) exe_name=llama-server.exe ;; esac

if [[ -n "${LLAMA_SERVER_EXE:-}" ]]; then
  exe="$LLAMA_SERVER_EXE"
  echo "dùng file chạy dựng sẵn: $exe (chỉ để thử trên máy dev)" >&2
else
  native=OFF cpu=(-DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON)
  [[ "${LOCAL_AI_NATIVE:-0}" == 1 ]] && native=ON cpu=()
  flags=(-DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=$native "${cpu[@]}"
    -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DLLAMA_BUILD_TOOLS=ON -DLLAMA_BUILD_SERVER=ON
    -DLLAMA_BUILD_APP=OFF -DLLAMA_BUILD_UI=OFF -DLLAMA_USE_PREBUILT_UI=OFF -DLLAMA_OPENSSL=OFF
    -DLLAMA_CONNECT=OFF -DLLAMA_LLGUIDANCE=OFF -DLLAMA_BUILD_NUMBER=0)
  build="$work/build"
  if [[ "$exe_name" == *.exe ]] && ! command -v cl >/dev/null; then
    # Windows: lấy môi trường MSVC từ vcvars64.bat của Visual Studio (vswhere tìm bản có công cụ C++).
    vswhere="${ProgramFiles(x86):-C:/Program Files (x86)}/Microsoft Visual Studio/Installer/vswhere.exe"
    vs="$("$vswhere" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | tr -d '\r')"
    [[ -n "$vs" ]] || { echo "không thấy Visual Studio có công cụ C++" >&2; exit 1; }
    cm="$vs/Common7/IDE/CommonExtensions/Microsoft/CMake"
    bat="$work/build.bat"
    {
      echo "@echo off"
      echo "call \"$vs\\VC\\Auxiliary\\Build\\vcvars64.bat\" >nul || exit /b 1"
      echo "set \"PATH=$cm\\CMake\\bin;$cm\\Ninja;%PATH%\""
      echo "cmake -S \"$(cygpath -w "$src")\" -B \"$(cygpath -w "$build")\" -G Ninja ${flags[*]} || exit /b 1"
      echo "cmake --build \"$(cygpath -w "$build")\" --target llama-server || exit /b 1"
    } > "$bat"
    cmd //c "$(cygpath -w "$bat")"
  else
    cmake -S "$src" -B "$build" "${flags[@]}"
    cmake --build "$build" --target llama-server -j "$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)"
  fi
  exe="$build/bin/$exe_name"
fi
[[ -f "$exe" ]] || { echo "không thấy $exe" >&2; exit 1; }

mkdir -p "$out/licenses"
cp "$exe" "$out/$exe_name"
cp "$src/LICENSE" "$out/licenses/LICENSE-llama.cpp.txt"
cp "$src/licenses/LICENSE-jsonhpp" "$out/licenses/LICENSE-nlohmann-json.txt"
cp "$src/vendor/cpp-httplib/LICENSE" "$out/licenses/LICENSE-cpp-httplib.txt"
cp "$src/vendor/hash/rotate-bits/LICENSE.md" "$out/licenses/LICENSE-rotate-bits.md"
cp "$src/vendor/hash/xxhash/LICENSE" "$out/licenses/LICENSE-xxhash.txt"
cp "$src/vendor/hash/sha256/LICENSE" "$out/licenses/LICENSE-sha256.txt"
# Giấy phép nằm trong chính tệp header: chép phần cuối (khối giấy phép) của tệp.
tail -n 45 "$src/vendor/stb/stb_image.h" > "$out/licenses/LICENSE-stb_image.txt"
tail -n 50 "$src/vendor/miniaudio/miniaudio.h" > "$out/licenses/LICENSE-miniaudio.txt"
head -n 30 "$src/vendor/sheredom/subprocess.h" > "$out/licenses/LICENSE-subprocess.txt"
head -n 5 "$src/vendor/hash/sha1/sha1.c" > "$out/licenses/LICENSE-sha1.txt"
echo "đã dựng $out/$exe_name từ llama.cpp $tag"
