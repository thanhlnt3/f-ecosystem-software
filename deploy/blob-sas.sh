# Thư viện cho các script trên máy ảo (source, không chạy trực tiếp): sinh SAS ngắn hạn cho
# container Blob của DOWNLOADS_BASE_URL bằng Azure CLI (az), từ khóa tài khoản lưu trữ trong
# deploy/.env. SAS do az ký; script không tự ký gì.
#
#   . "$here/blob-sas.sh"
#   sas="$(blob_sas rcw 30)"     # quyền read/create/write, hết hạn sau 30 phút
#
# Cấu hình (deploy/.env, chỉ máy ảo; không bao giờ đưa vào repo):
#   DOWNLOADS_BASE_URL               https://<tài khoản>.blob.core.windows.net/downloads
#   AZURE_STORAGE_CONNECTION_STRING  chuỗi kết nối của tài khoản lưu trữ, hoặc thay bằng cặp:
#   AZURE_STORAGE_ACCOUNT, AZURE_STORAGE_KEY
# Cần hàm env_value của script gọi (đọc biến môi trường rồi .env).

blob_sas() {
  local perms="${1:?cần quyền, ví dụ r hoặc rcw}" minutes="${2:-30}"
  local base container conn account key start expiry out
  base="$(env_value DOWNLOADS_BASE_URL)"
  base="${base%/}"
  container="${base##*/}"
  [ -n "$container" ] || { echo "thiếu DOWNLOADS_BASE_URL trong deploy/.env" >&2; return 1; }
  command -v az >/dev/null ||
    { echo "chưa cài Azure CLI (az): docs/ops/deployment.md mục 9" >&2; return 1; }
  conn="$(env_value AZURE_STORAGE_CONNECTION_STRING)"
  account="$(env_value AZURE_STORAGE_ACCOUNT)"
  key="$(env_value AZURE_STORAGE_KEY)"
  # Bắt đầu sớm 5 phút để chịu lệch giờ; hết hạn sau <minutes> phút.
  start="$(date -u -d '-5 minutes' +%Y-%m-%dT%H:%MZ)"
  expiry="$(date -u -d "+$minutes minutes" +%Y-%m-%dT%H:%MZ)"
  local args=(storage container generate-sas --name "$container" --permissions "$perms"
              --start "$start" --expiry "$expiry" --https-only --output tsv --only-show-errors)
  # Khóa đi qua biến môi trường của az, không nằm trên dòng lệnh (ps không thấy).
  if [ -n "$conn" ]; then
    out="$(AZURE_STORAGE_CONNECTION_STRING="$conn" az "${args[@]}")" || return 1
  elif [ -n "$account" ] && [ -n "$key" ]; then
    out="$(AZURE_STORAGE_ACCOUNT="$account" AZURE_STORAGE_KEY="$key" az "${args[@]}")" || return 1
  else
    echo "thiếu AZURE_STORAGE_CONNECTION_STRING (hoặc AZURE_STORAGE_ACCOUNT và AZURE_STORAGE_KEY) trong deploy/.env" >&2
    return 1
  fi
  [ -n "$out" ] || { echo "az không trả SAS" >&2; return 1; }
  printf '%s' "${out#\?}"
}
