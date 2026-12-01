#!/usr/bin/env bash
# Cập nhật một môi trường trên máy ảo sang ảnh vietsoft-server mới. Jenkins gọi qua SSH (Jenkinsfile),
# sau khi đã chép deploy/ và infra/kratos/ của commit cần triển khai vào thư mục triển khai.
#
#   deploy/deploy.sh <ảnh vietsoft-server> [thư mục cấu hình cũ để so sánh]
#
# - Ghi FECO_IMAGE vào deploy/.env (giữ nguyên sau khi chạy lại compose bằng tay).
# - Kéo ảnh, chạy `docker compose up -d`; dịch vụ có tệp cấu hình đổi được tạo lại.
# - Chờ vietsoft-server healthy; không healthy trong 5 phút thì quay về ảnh trước và báo lỗi.
#   Lưu ý: migration CSDL của bản mới không được hoàn tác; quay về chỉ an toàn khi migration
#   tương thích ngược.
set -euo pipefail

image="${1:?thiếu tên ảnh vietsoft-server}"
previous_conf="${2:-}"
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here"

[ -f .env ] || { echo "thiếu deploy/.env (xem deploy/README.md)" >&2; exit 1; }
if [ ! -r .env ] || [ ! -w .env ]; then
  echo "$(id -un) không đọc/ghi được deploy/.env (chủ sở hữu: $(stat -c %U .env))." >&2
  echo "Sửa: sudo chown $(id -un):$(id -gn) $here/.env" >&2
  exit 1
fi

compose() { docker compose "$@"; }

# Kratos, Hydra (uid 10000) và Caddy đọc cấu hình qua bind mount: tệp phải đọc được bởi mọi người
# (không chứa bí mật; bí mật nằm trong .env).
chmod -R a+rX kratos hydra caddy clamav postgres ../infra/kratos 2>/dev/null || true
# Tệp gắn vào container mà thiếu thì Docker tự tạo thư mục rỗng thay vào: dừng sớm, báo rõ.
for f in clamav/clamd.conf clamav/freshclam.conf caddy/Caddyfile postgres/init-ory-dbs.sh \
         kratos/kratos.yml hydra/hydra.yml ../infra/kratos/identity.schema.json; do
  [ -f "$f" ] || { echo "thiếu tệp $f (hoặc là thư mục): chép lại deploy/ và infra/kratos/" >&2; exit 1; }
done

set_image() {
  if grep -q '^FECO_IMAGE=' .env; then
    sed -i "s|^FECO_IMAGE=.*|FECO_IMAGE=$1|" .env
  else
    printf '\nFECO_IMAGE=%s\n' "$1" >> .env
  fi
}

wait_healthy() {
  local id status
  for _ in $(seq 1 60); do
    id="$(compose ps -q vietsoft-server)"
    status="$(docker inspect -f '{{.State.Health.Status}}' "$id" 2>/dev/null || echo starting)"
    [ "$status" = healthy ] && return 0
    sleep 5
  done
  return 1
}

# Dịch vụ cần tạo lại khi tệp cấu hình gắn vào đổi (compose không tự nhận ra).
changed_services() {
  [ -n "$previous_conf" ] && [ -d "$previous_conf" ] || return 0
  diff -rq "$previous_conf/deploy/kratos" kratos >/dev/null 2>&1 \
    && diff -rq "$previous_conf/infra/kratos" ../infra/kratos >/dev/null 2>&1 || echo kratos
  diff -rq "$previous_conf/deploy/hydra" hydra >/dev/null 2>&1 || echo hydra
  diff -rq "$previous_conf/deploy/clamav" clamav >/dev/null 2>&1 || echo clamav
  diff -rq "$previous_conf/deploy/caddy" caddy >/dev/null 2>&1 || echo caddy
}

old_image="$(sed -n 's/^FECO_IMAGE=//p' .env | tail -n 1)"
echo "Ảnh hiện tại: ${old_image:-<chưa có>}"
echo "Ảnh mới:      $image"

set_image "$image"
compose pull --quiet vietsoft-server
compose up -d --remove-orphans

recreate="$(changed_services | tr '\n' ' ')"
if [ -n "${recreate// /}" ]; then
  echo "Cấu hình đổi, tạo lại: $recreate"
  # shellcheck disable=SC2086
  compose up -d --force-recreate --no-deps $recreate
fi

if wait_healthy; then
  echo "vietsoft-server healthy với $image"
  docker image prune -f >/dev/null
  exit 0
fi

echo "vietsoft-server không healthy sau 5 phút. Nhật ký gần nhất:" >&2
compose logs --tail 80 vietsoft-server >&2 || true
if [ -n "$old_image" ]; then
  echo "Quay về $old_image" >&2
  set_image "$old_image"
  compose up -d --no-deps vietsoft-server
fi
exit 1
