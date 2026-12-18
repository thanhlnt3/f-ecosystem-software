#!/usr/bin/env bash
# Azurite cho test BlobStore (thay đổi blob-storage-for-distribution, design B9). Cần Docker.
#
#   scripts/azurite.sh up     chạy Azurite, tạo container tuf/downloads/files/screenshots, tạo SAS bằng
#                             deploy/blob-sas-refresh.sh (ONCE=1) vào .dev/azurite-sas/, rồi in
#                             các biến cần export cho test
#   scripts/azurite.sh sas    chỉ tạo lại SAS (hạn 3 giờ)
#   scripts/azurite.sh down   dừng và xóa Azurite
#
#   eval "$(scripts/azurite.sh up)"
#   cargo test -p feco-tuf          # test hợp đồng Store chạy cả trên Azurite khi có FECO_TEST_AZURITE
#
# Khóa trong chuỗi kết nối dưới đây là khóa công khai, cố định của Azurite (tài liệu Microsoft),
# không phải bí mật. Không dùng script này với tài khoản Azure thật.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"

AZURITE_IMAGE="mcr.microsoft.com/azure-storage/azurite:3.38.0"
AZ_IMAGE="mcr.microsoft.com/azure-cli:2.94.0"
name="${AZURITE_NAME:-feco-azurite}"
net="${AZURITE_NET:-feco-azurite-net}"
port="${AZURITE_PORT:-10000}"
sas_dir="$root/.dev/azurite-sas"
account=devstoreaccount1
key='Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw=='
inner_conn="DefaultEndpointsProtocol=http;AccountName=$account;AccountKey=$key;BlobEndpoint=http://$name:10000/$account;"

# Chép script vào container bằng docker cp thay vì gắn thư mục: Docker trong WSL không gắn được
# thư mục /mnt/c, còn cách này chạy được ở mọi nơi.
az_run() {
  local id
  id="$(docker create --network "$net" -e HOME=/tmp \
    -e AZURE_STORAGE_CONNECTION_STRING="$inner_conn" \
    -e DOWNLOADS_BASE_URL="http://$name:10000/$account/downloads" "$@")"
  docker cp "$root/deploy/blob-sas.sh" "$id:/tmp/blob-sas.sh" >/dev/null
  docker cp "$root/deploy/blob-sas-refresh.sh" "$id:/tmp/blob-sas-refresh.sh" >/dev/null
  local rc=0
  docker start -a "$id" || rc=$?
  if [ "$rc" = 0 ] && [ -n "${AZ_COPY_OUT:-}" ]; then
    mkdir -p "$sas_dir"
    docker cp "$id:/out/." "$sas_dir/" >/dev/null || rc=$?
  fi
  docker rm "$id" >/dev/null
  return "$rc"
}

make_sas() {
  # Tệp có thể mang CRLF khi repo nằm trên Windows: bỏ \r trước khi chạy.
  AZ_COPY_OUT=1 az_run -e BLOB_SAS_DIR=/out -e BLOB_SAS_ALLOW_HTTP=1 -e ONCE=1 "$AZ_IMAGE" bash -c \
    'sed -i "s/\r$//" /tmp/*.sh && bash /tmp/blob-sas-refresh.sh' >&2
}

print_env() {
  echo "export FECO_TEST_AZURITE=1"
  echo "export FECO_TEST_BLOB_BASE_URL=http://127.0.0.1:$port/$account"
  echo "export FECO_TEST_BLOB_SAS_DIR=$sas_dir"
}

case "${1:-}" in
  up)
    docker network inspect "$net" >/dev/null 2>&1 || docker network create "$net" >/dev/null
    if ! docker inspect "$name" >/dev/null 2>&1; then
      docker run -d --name "$name" --network "$net" -p "127.0.0.1:$port:10000" "$AZURITE_IMAGE" \
        azurite-blob --blobHost 0.0.0.0 --skipApiVersionCheck >/dev/null
    elif [ "$(docker inspect -f '{{.State.Running}}' "$name")" != true ]; then
      # Đã có nhưng đang dừng (ví dụ WSL vừa khởi động lại).
      docker start "$name" >/dev/null
    fi
    for _ in $(seq 1 30); do
      curl -s -o /dev/null "http://127.0.0.1:$port/" && break
      sleep 1
    done
    az_run "$AZ_IMAGE" bash -c \
      'for c in tuf downloads files screenshots; do az storage container create -n "$c" -o none --only-show-errors; done' >&2
    make_sas
    print_env
    ;;
  sas)
    make_sas
    print_env
    ;;
  down)
    docker rm -f "$name" >/dev/null 2>&1 || true
    docker network rm "$net" >/dev/null 2>&1 || true
    rm -rf "$sas_dir"
    ;;
  *)
    echo "dùng: $0 up|sas|down" >&2
    exit 2
    ;;
esac
