# Hàm dùng chung cho integrations/<app>/build.sh của các app Rust của VietSoft (VietSlide, VietMail,
# VietMeet, VietNotion, VietCell, VietWord). Nạp bằng `source "$here/../lib.sh"`.
#
# Mã nguồn tải về và gói nằm ngoài repo V-Eco ($FECO_EXT_DIR, mặc định ~/.feco-dev-ext), để Cargo
# không coi là thành viên workspace và để mã bên ngoài không lẫn vào repo.
#
# Biến môi trường chung:
#   FECO_EXT_DIR       thư mục chứa mã nguồn và gói (mặc định ~/.feco-dev-ext)
#   CARGO_TARGET_DIR   thư mục dựng dùng chung (mặc định $FECO_EXT_DIR/<app>/target)
#   RUSTUP_TOOLCHAIN   bộ công cụ Rust (mặc định stable, bỏ qua rust-toolchain.toml của app)

ext="${FECO_EXT_DIR:-$HOME/.feco-dev-ext}"

# pinned README: in "owner/repo commit" từ bảng Mã nguồn trong README.md của bản tích hợp.
pinned() {
  local line
  line="$(sed -nE 's#.*https://github\.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+) \| `[A-Za-z0-9._/-]+` \| `([0-9a-f]{40})`.*#\1 \2#p' "$1" | head -1)"
  [[ -n "$line" ]] || { echo "không đọc được repo và commit từ $1" >&2; return 1; }
  echo "$line"
}

# fetch_src APP REPO COMMIT [BIẾN-SRC]: in đường dẫn mã nguồn ở đúng commit. Có bản checkout sẵn
# (biến môi trường tên BIẾN-SRC) thì kiểm commit; không thì tải vào $ext/APP/src (chỉ tải lại khi đổi
# commit).
fetch_src() {
  local app="$1" repo="$2" commit="$3" var="${4:-}" src have
  if [[ -n "$var" && -n "${!var:-}" ]]; then
    src="$(cd "${!var}" && pwd)"
    have="$(git -C "$src" rev-parse HEAD)"
    [[ "$have" == "$commit" ]] || { echo "$var ở commit $have, README.md ghim $commit" >&2; return 1; }
    echo "$src"
    return 0
  fi
  src="$ext/$app/src"
  if [[ ! -f "$src/.feco-commit" || "$(cat "$src/.feco-commit")" != "$repo@$commit" ]]; then
    rm -rf "$src"
    mkdir -p "$src"
    git -C "$src" init -q
    git -C "$src" config core.autocrlf false
    git -C "$src" fetch -q --depth 1 "https://github.com/$repo.git" "$commit"
    git -C "$src" checkout -q FETCH_HEAD
    printf '%s@%s\n' "$repo" "$commit" > "$src/.feco-commit"
  fi
  echo "$src"
}

# cargo_release APP MANIFEST [đối số cargo...]: dựng bản release --locked, in thư mục chứa tệp chạy.
# Chạy cargo trong thư mục của MANIFEST để cargo đọc .cargo/config.toml của app (cargo tìm cấu
# hình theo thư mục hiện tại, không theo --manifest-path; VietMeet cần +crt-static ở đó).
# Lỗi dựng trả mã khác 0 (lệnh gọi trong $(...) không kế thừa set -e).
cargo_release() {
  local app="$1" manifest="$2"
  shift 2
  local target="${CARGO_TARGET_DIR:-$ext/$app/target}"
  (cd "$(dirname "$manifest")" &&
    RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}" CARGO_TARGET_DIR="$target" \
      cargo build --manifest-path "$(basename "$manifest")" --release --locked "$@") >&2 || return 1
  echo "$target"
}

# start_pkg THƯ-MỤC-GÓI: tạo lại thư mục gói rỗng với licenses/ và assets/.
start_pkg() {
  rm -rf "$1"
  mkdir -p "$1/licenses" "$1/assets"
}

# add_vcruntime THƯ-MỤC-GÓI: thêm vcruntime140.dll (Microsoft cho phép đi kèm app) trên Windows.
add_vcruntime() {
  local vcrt="${SYSTEMROOT:-C:/Windows}/System32/vcruntime140.dll"
  [[ -f "$vcrt" ]] || { echo "không thấy $vcrt (cài Microsoft Visual C++ Redistributable x64)" >&2; return 1; }
  cp "$vcrt" "$1/"
}

# source_txt THƯ-MỤC-GÓI TÊN REPO COMMIT GIẤY-PHÉP: ghi SOURCE.txt.
source_txt() {
  printf '%s: https://github.com/%s tại commit %s\nGiấy phép: %s\n' "$2" "$3" "$4" "$5" > "$1/SOURCE.txt"
}
