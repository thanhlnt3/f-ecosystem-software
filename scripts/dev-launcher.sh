#!/usr/bin/env bash
# Môi trường dev cho VietLauncher (README, bước 7). Cần Hydra đang chạy (bước 2).
#
#   scripts/dev-launcher.sh setup     # khóa + kho TUF cục bộ, client OAuth của launcher, của Demo
#                                     # App (thử đăng nhập một lần, README bước 5) và app mẫu V-SDK
#   scripts/dev-launcher.sh remove-demo  # gỡ Demo App khỏi kho TUF và danh mục (môi trường dev cũ)
#   scripts/dev-launcher.sh refresh   # ký lại timestamp (hết hạn sau 1 giờ)
#   scripts/dev-launcher.sh publish-self [PHIÊN-BẢN]  # dựng VietLauncher bản release có cấu hình máy
#                                     # dev đóng gói sẵn rồi ký vào kho (trang /download, thử tự cập
#                                     # nhật; mặc định phiên bản trong Cargo.toml)
#   scripts/dev-launcher.sh env       # in biến môi trường cho veco-server, launcher và app mẫu V-SDK
#
# Demo App không còn nằm trong kho ứng dụng (thay đổi platform-roles); app mẫu Ghi chú, Bấm giờ
# cùng lệnh publish, revoke dùng chúng đã gỡ (thay đổi remove-store-apps). Thêm app vào kho bằng
# scripts/dev-apps.sh (cần PostgreSQL đang chạy để ghi danh mục V-Store).
#
# Mọi thứ nằm trong .dev/ (không commit). Khóa ở đây chỉ dùng cho dev.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && (pwd -W 2>/dev/null || pwd))"
DEV="$ROOT/.dev"
KEYS="$DEV/tuf/keys"
REPO="$DEV/tuf/repo"
HYDRA_ADMIN="${HYDRA_ADMIN:-http://127.0.0.1:4445}"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
PY="$(command -v python3 || command -v python)"

exe() { if [[ -f "$1.exe" ]]; then echo "$1.exe"; else echo "$1"; fi; }

build() {
  cargo build -q --manifest-path "$ROOT/Cargo.toml" -p feco-tuf >&2
  cargo build -q --manifest-path "$ROOT/Cargo.toml" -p feco-server --bin veco-catalog >&2
  TUF="$(exe "$TARGET_DIR/debug/veco-tuf")"
  CATALOG="$(exe "$TARGET_DIR/debug/veco-catalog")"
}

# Ghi vào danh mục Store; không chặn nếu PostgreSQL chưa chạy.
catalog() { FECO_ENV="${FECO_ENV:-dev}" "$CATALOG" "$@" || echo "(bỏ qua danh mục: PostgreSQL chưa chạy?)" >&2; }

platform() {
  local os arch
  case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) os=windows ;;
    Darwin) os=macos ;;
    *) os=linux ;;
  esac
  case "$(uname -m)" in
    x86_64 | amd64) arch=x64 ;;
    arm64 | aarch64) arch=arm64 ;;
    *) arch="$(uname -m)" ;;
  esac
  echo "$os-$arch"
}

k() { echo "$KEYS/$1.pk8"; }
RELEASE_KEYS() { echo "$(k targets),$(k snapshot),$(k timestamp)"; }

create_client() {
  local id body="$DEV/client.json"
  # Gửi qua file UTF-8: trên Windows, tham số dòng lệnh của curl bị đổi sang bảng mã ANSI
  # và làm hỏng chữ có dấu.
  printf '%s' "$1" > "$body"
  id="$(curl -sf -X POST "$HYDRA_ADMIN/admin/clients" -H 'content-type: application/json; charset=utf-8' \
    --data-binary "@$body" | sed -n 's/.*"client_id":"\([^"]*\)".*/\1/p')"
  rm -f "$body"
  [[ -n "$id" ]] || { echo "không tạo được client trong Hydra ($HYDRA_ADMIN)" >&2; exit 1; }
  echo "$id"
}

# Tạo client nếu file chưa có client ID, hoặc client đó không còn trong Hydra (Hydra dev giữ
# dữ liệu trong bộ nhớ nên khởi động lại là mất).
ensure_client() {
  local file="$DEV/$1" id
  id="$(cat "$file" 2>/dev/null || true)"
  if [[ -n "$id" ]] && curl -sf -o /dev/null "$HYDRA_ADMIN/admin/clients/$id"; then
    return
  fi
  create_client "$2" > "$file"
}

setup() {
  build
  mkdir -p "$KEYS"
  for name in root-1 root-2 root-3 targets snapshot timestamp; do
    [[ -f "$(k "$name")" ]] || "$TUF" keygen "$(k "$name")" >/dev/null
  done
  if [[ ! -f "$REPO/metadata/1.root.json" ]]; then
    "$TUF" init --repo "$REPO" --root "$(k root-1),$(k root-2),$(k root-3)" --targets "$(k targets)" \
      --snapshot "$(k snapshot)" --timestamp "$(k timestamp)" --sign "$(k root-1),$(k root-2),$(RELEASE_KEYS)"
  fi
  ensure_client launcher-client-id '{"client_name":"VietLauncher","grant_types":["authorization_code","refresh_token"],
      "response_types":["code"],"scope":"openid offline_access profile",
      "redirect_uris":["http://127.0.0.1:47201/callback"],"token_endpoint_auth_method":"none"}'
  # VietLauncher di động (mobile-launcher): client công khai, chuyển hướng về scheme của app.
  ensure_client mobile-client-id '{"client_name":"VietLauncher di động","grant_types":["authorization_code","refresh_token"],
      "response_types":["code"],"scope":"openid offline_access profile",
      "redirect_uris":["vn.feco.launcher:/oauth2redirect"],"token_endpoint_auth_method":"none"}'
  ensure_client demo-client-id '{"client_name":"Demo App","grant_types":["authorization_code","refresh_token"],
      "response_types":["code"],"scope":"openid offline_access profile email locale phone",
      "redirect_uris":["http://127.0.0.1:9999/cb"],"token_endpoint_auth_method":"none",
      "subject_type":"pairwise","policy_uri":"https://demo.example/privacy",
      "metadata":{"developer":"V-Eco (app mẫu)","scopes":{
        "profile":{"required":true,"purpose_vi":"Hiển thị tên của bạn trong app","purpose_en":"Show your name in the app"},
        "email":{"required":false,"purpose_vi":"Gửi thông báo về tài khoản","purpose_en":"Send account notifications"}}}}'
  # App mẫu V-SDK (sdk/*/examples): nhận kết quả đăng nhập ở địa chỉ loopback mặc định của V-SDK.
  ensure_client sdk-client-id '{"client_name":"QuanLyKho (app mẫu V-SDK)","grant_types":["authorization_code","refresh_token"],
      "response_types":["code"],"scope":"openid offline_access profile email purchases",
      "redirect_uris":["http://127.0.0.1:47280/callback"],"token_endpoint_auth_method":"none",
      "subject_type":"pairwise","policy_uri":"https://demo.example/privacy",
      "metadata":{"developer":"V-Eco (app mẫu)","scopes":{
        "profile":{"required":true,"purpose_vi":"Hiển thị tên của bạn trong app","purpose_en":"Show your name in the app"},
        "purchases":{"required":true,"purpose_vi":"Kiểm tra bạn có quyền dùng app","purpose_en":"Check that you may use the app"}}}}'
  echo "Thêm app vào kho bằng scripts/dev-apps.sh mentor, vietpdf, binhai hoặc github (docs/github-apps.md)." >&2
  env_vars
}

# Gỡ Demo App khỏi kho TUF (không thu hồi: máy đã cài vẫn mở được) và khỏi danh mục V-Store.
remove_demo() {
  build
  "$TUF" remove --repo "$REPO" --app feco-demo-app --sign "$(RELEASE_KEYS)" || true
  catalog remove feco-demo-app "Gỡ app thử nghiệm khỏi kho ứng dụng"
}

# Dựng VietLauncher bản release rồi ký vào kho dev, mã app dành riêng feco-launcher (thay đổi
# launcher-self-update). VietLauncher đang chạy bản cũ hơn sẽ tải bản này sau lần đồng bộ tới và hỏi
# khởi động lại để cập nhật. Gói này cũng là tệp tải từ trang /download của máy dev, nên phải chạy
# được ngay khi giải nén: đóng gói sẵn máy chủ, Hydra, client ID và root.json của kho dev (thay đổi
# vietlauncher-dev-download). Biến môi trường lúc chạy (.dev/run-launcher.ps1) vẫn được ưu tiên.
publish_self() {
  build
  local version="${1:-$(sed -nE 's/^version = "([^"]+)"/\1/p' "$ROOT/Cargo.toml" | head -1)}"
  local bin plat zipname zipfile pkg
  [[ -s "$DEV/launcher-client-id" ]] || { echo "chưa có $DEV/launcher-client-id: chạy $0 setup" >&2; exit 1; }
  FECO_LAUNCHER_BUILTIN_SERVER="http://127.0.0.1:8080/" \
    FECO_LAUNCHER_BUILTIN_HYDRA="http://127.0.0.1:4444/" \
    FECO_LAUNCHER_BUILTIN_CLIENT_ID="$(tr -d '[:space:]' < "$DEV/launcher-client-id")" \
    FECO_LAUNCHER_BUILTIN_ROOT_FILE="$REPO/metadata/1.root.json" \
    cargo build -q --release --manifest-path "$ROOT/Cargo.toml" -p feco-launcher >&2
  bin="$(exe "$TARGET_DIR/release/vietlauncher")"
  [[ -f "$bin" ]] || { echo "không dựng được $bin" >&2; exit 1; }
  plat="$(platform)"
  # Tên tệp người dùng tải về (thay đổi vietlauncher-file-name); mã app vẫn là feco-launcher.
  zipname="VietLauncher-$version-$plat.zip"
  zipfile="$DEV/uploads/$zipname"
  pkg="$(mktemp -d)"
  cp "$bin" "$pkg/"
  mkdir -p "$DEV/uploads"
  rm -f "$zipfile"
  "$PY" -c 'import sys, zipfile, pathlib
src, out = pathlib.Path(sys.argv[1]), sys.argv[2]
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    for f in sorted(src.rglob("*")):
        if f.is_file():
            z.write(f, f.relative_to(src).as_posix())' "$pkg" "$zipfile"
  rm -rf "$pkg"
  "$TUF" publish --repo "$REPO" --file "$zipfile" --name "$zipname" --app feco-launcher \
    --version "$version" --platform "$plat" --title "VietLauncher" --entry "$(basename "$bin")" \
    --sign "$(RELEASE_KEYS)"
  echo "đã ký VietLauncher $version ($plat) vào kho dev" >&2
}

refresh() {
  build
  "$TUF" refresh --repo "$REPO" --sign "$(k snapshot),$(k timestamp)"
}

env_vars() {
  local repo_native="$REPO"
  command -v cygpath >/dev/null && repo_native="$(cygpath -w "$REPO")"
  cat <<EOF

# veco-server (thêm vào lệnh chạy ở bước 3):
export FECO_LAUNCHER_CLIENT_ID=$(cat "$DEV/launcher-client-id")
export FECO_MOBILE_CLIENT_ID=$(cat "$DEV/mobile-client-id")

# VietLauncher di động (clients/feco-mobile, chạy trên Android emulator):
#   flutter run --dart-define=FECO_CLIENT_ID=$(cat "$DEV/mobile-client-id") #     --dart-define=FECO_SERVER=http://10.0.2.2:8080/ --dart-define=FECO_ISSUER=http://10.0.2.2:4444/

# VietLauncher:
export FECO_LAUNCHER_CLIENT_ID=$(cat "$DEV/launcher-client-id")
export FECO_LAUNCHER_TUF='$repo_native'
# Bản release không có địa chỉ mặc định: đặt rõ máy chủ và Hydra của máy dev.
export FECO_LAUNCHER_SERVER=http://127.0.0.1:8080/
export FECO_LAUNCHER_HYDRA=http://127.0.0.1:4444/
cargo run -p feco-launcher

# App mẫu V-SDK (README, bước 8):
export FECO_CLIENT_ID=$(cat "$DEV/sdk-client-id")
export FECO_ISSUER_URL=http://127.0.0.1:4444/
export FECO_SERVER_URL=http://127.0.0.1:8080/
export FSDK_SCOPES="openid offline_access profile purchases"
EOF
}

# `source scripts/dev-launcher.sh` (ví dụ từ scripts/dev-apps.sh) chỉ nạp các hàm trên.
[[ "${BASH_SOURCE[0]}" != "$0" ]] && return 0

case "${1:-}" in
  setup) setup ;;
  remove-demo) remove_demo ;;
  refresh) refresh ;;
  publish-self) publish_self "${2:-}" ;;
  env) env_vars ;;
  *) sed -n '2,15p' "$0"; exit 2 ;;
esac
