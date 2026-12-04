# Ảnh container của feco-server cho dev và production (deploy/docker-compose.yml).
# Build từ thư mục gốc của repo (workspace Cargo cần mọi crate thành viên):
#
#   docker build -f services/feco-server/Dockerfile -t vietsoft-server:dev .
#
# Ảnh chứa feco-server, feco-catalog (công cụ quản trị danh mục, kiểm DNS email) và feco-tuf
# (vận hành kho TUF, docs/security/tuf-keys.md). Không có bí mật nào trong ảnh: mọi cấu hình đến
# từ biến môi trường và tệp bí mật lúc chạy.

ARG RUST_VERSION=1.97
ARG DEBIAN_RELEASE=trixie

FROM rust:${RUST_VERSION}-slim-${DEBIAN_RELEASE} AS build
# aws-lc-sys (rustls, lettre) biên dịch mã C; cmake để dự phòng khi không dùng bindings dựng sẵn.
RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
# Cache registry và target giữa các lần build (BuildKit); nhị phân được chép ra /out vì thư mục
# cache không nằm trong layer.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked \
        -p feco-server --bin feco-server --bin feco-catalog \
        -p feco-tuf --bin feco-tuf \
    && mkdir /out \
    && cp target/release/feco-server target/release/feco-catalog target/release/feco-tuf /out/

FROM debian:${DEBIAN_RELEASE}-slim
# ca-certificates: rustls-platform-verifier đọc kho chứng thư của hệ thống (cổng thanh toán,
# SMTP, OSV, GitHub). curl: healthcheck.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home-dir /var/lib/vietsoft --shell /usr/sbin/nologin vietsoft \
    && mkdir -p /var/lib/vietsoft/packages/.incoming /var/lib/vietsoft/tuf \
    && chown -R vietsoft:vietsoft /var/lib/vietsoft
COPY --from=build /out/ /usr/local/bin/
USER vietsoft
WORKDIR /var/lib/vietsoft
ENV FECO_HTTP_ADDR=0.0.0.0:8080 \
    FECO_PACKAGE_DIR=/var/lib/vietsoft/packages \
    RUST_LOG=info
EXPOSE 8080
# /healthz không bị chuyển sang HTTPS khi yêu cầu không có X-Forwarded-Proto.
HEALTHCHECK --interval=30s --timeout=5s --start-period=60s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/healthz || exit 1
ENTRYPOINT ["/usr/local/bin/feco-server"]
