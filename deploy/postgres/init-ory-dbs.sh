#!/bin/sh
# Tạo cơ sở dữ liệu và người dùng riêng cho Kratos và Hydra. Ảnh postgres chỉ chạy tệp này khi
# volume dữ liệu còn trống (lần khởi động đầu tiên).
set -eu

psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" \
  -v kratos_pw="$KRATOS_DB_PASSWORD" -v hydra_pw="$HYDRA_DB_PASSWORD" <<'SQL'
CREATE ROLE kratos LOGIN PASSWORD :'kratos_pw';
CREATE DATABASE kratos OWNER kratos;
CREATE ROLE hydra LOGIN PASSWORD :'hydra_pw';
CREATE DATABASE hydra OWNER hydra;
-- Mỗi dịch vụ chỉ kết nối được vào cơ sở dữ liệu của mình.
REVOKE CONNECT ON DATABASE vietsoft FROM PUBLIC;
REVOKE CONNECT ON DATABASE kratos FROM PUBLIC;
REVOKE CONNECT ON DATABASE hydra FROM PUBLIC;
SQL
