# Triển khai V-Eco trên một máy ảo

Toàn cảnh (Jenkins, Azure Pipelines, Blob Storage, TUF, xử lý sự cố): [docs/ops/deployment.md](../docs/ops/deployment.md)
([English](../docs/en/ops/deployment.md)).

Dev và production mỗi môi trường chạy trên một máy ảo Linux (ví dụ Azure `Standard_D2as_v5`,
2 vCPU, 8 GiB, Ubuntu 24.04) với toàn bộ hệ thống trong Docker Compose:

| Dịch vụ | Ảnh | Giới hạn bộ nhớ | Ghi chú |
| --- | --- | --- | --- |
| `caddy` | `caddy:2.10-alpine` | 128 MB | Mở cổng 80/443, TLS Let's Encrypt tự động |
| `vietsoft-server` | build từ `services/feco-server/Dockerfile` | 2 GB | |
| `kratos` | `oryd/kratos:v1.3.1` | 512 MB | Tài khoản, phiên đăng nhập |
| `hydra` | `oryd/hydra:v2.3.0` | 256 MB | OAuth 2.0 / OIDC cho app con |
| `clamav` | `clamav/clamav:1.4` | 1,5 GB, 1 CPU | Engine quét thứ hai, bắt buộc ở production |
| `postgres` | `postgres:17-alpine` | 2 GB | CSDL `vietsoft`, `kratos`, `hydra` |

Mọi thứ dùng một tên miền (`FECO_DOMAIN`); Caddy chia theo đường dẫn (xem đầu
`docker-compose.yml`). VietLauncher dùng `FECO_LAUNCHER_TUF=https://<FECO_DOMAIN>/tuf`.

## 1. Chuẩn bị máy ảo

```bash
# Docker Engine và plugin compose (>= 2.24): https://docs.docker.com/engine/install/ubuntu/
sudo usermod -aG docker "$USER"

# Swap 2 GB làm biên an toàn
sudo fallocate -l 2G /swapfile && sudo chmod 600 /swapfile
sudo mkswap /swapfile && sudo swapon /swapfile
echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab

# Thư mục triển khai phải khớp DEPLOY_DIR trong Jenkinsfile.
sudo mkdir -p /workspace/vietsoft && sudo chown "$USER" /workspace/vietsoft
# Lấy deploy/ và infra/kratos/ lần đầu (sau đó Jenkins chép bản mới mỗi lần triển khai):
git clone <repo> /tmp/vietsoft && cp -a /tmp/vietsoft/deploy /tmp/vietsoft/infra /workspace/vietsoft/ && rm -rf /tmp/vietsoft
cd /workspace/vietsoft/deploy
```

Tường lửa (NSG): chỉ mở 80, 443 (TCP và UDP) ra Internet; SSH chỉ từ IP quản trị. Bản ghi DNS
`A` của `FECO_DOMAIN` trỏ tới IP tĩnh của máy ảo trước khi khởi động Caddy.

## 2. Cấu hình và bí mật

Mọi cấu hình và bí mật của một môi trường nằm trong một tệp `deploy/.env`; Docker Compose tự đọc
tệp này và chỉ chuyển cho mỗi dịch vụ những biến nó cần. `init-env.sh` sinh `.env` với bí mật
ngẫu nhiên ngay trên máy ảo:

```bash
bash init-env.sh dev dev.example.com ops@example.com 'smtp://<user>:<mật khẩu mã hóa URL>@smtp.azurecomm.net:587'
# production:
bash init-env.sh production example.com ops@example.com 'smtp://...'
```

Thêm `KHÓA=GIÁ_TRỊ` sau các tham số để đặt hoặc ghi đè bất kỳ biến nào (ví dụ
`FECO_TURNSTILE_SITE_KEY=...`, hoặc `FECO_DB_PASSWORD=...` lấy từ Key Vault khi dựng lại máy ảo
trên dữ liệu cũ). `--force` ghi lại `.env` đã có: chép bản cũ sang `.env.bak-<thời điểm>`, giữ
nguyên bí mật và biến cũ, chỉ thay các giá trị suy ra từ tham số dòng lệnh và các `KHÓA=GIÁ_TRỊ`:

```bash
bash init-env.sh --force production example.com ops@example.com FECO_TURNSTILE_SITE_KEY=0x4AAA... FECO_TURNSTILE_SECRET_KEY=0x4AAA...
```

Sau đó điền phần script báo còn thiếu (production: khóa Cloudflare Turnstile), thêm biến tùy chọn
theo `.env.example` (đăng nhập Google/GitHub, cổng thanh toán...), và sao các bí mật
vào Key Vault để khôi phục được khi mất máy ảo. Mật khẩu CSDL trong `.env` chỉ có tác dụng lúc tạo
volume `pgdata` lần đầu; đổi sau đó phải đổi cả trong PostgreSQL.

Bí mật không đưa vào repo. Dev và production dùng vault, khóa và
tên miền gửi email riêng. Dev chỉ được dùng sandbox của cổng thanh toán; `vietsoft-server` từ chối
khởi động nếu cấu hình sai (mã thoát 78, xem `docker compose logs vietsoft-server`).

Thư mục `secrets/tuf/` chỉ dùng cho khóa ký TUF (tệp khóa, không đặt được trong `.env`).

## 3. Ảnh vietsoft-server

Build trên máy ảo 2 vCPU mất khá lâu và chiếm bộ nhớ của các dịch vụ đang chạy. Nên build ở máy
khác hoặc CI rồi đẩy lên registry, và đặt `FECO_IMAGE` trong `.env`:

```bash
# Ở thư mục gốc repo
docker build -f services/feco-server/Dockerfile -t <registry>.azurecr.io/vietsoft-server:1.22.0 .
docker push <registry>.azurecr.io/vietsoft-server:1.22.0
```

Không đặt `FECO_IMAGE` thì `docker compose up --build` build tại chỗ.

## 4. Khởi động

```bash
docker compose pull     # bỏ qua nếu build tại chỗ
docker compose up -d
docker compose ps
curl -fsS https://<FECO_DOMAIN>/healthz
```

Lần đầu: PostgreSQL tạo CSDL `kratos`, `hydra` (`postgres/init-ory-dbs.sh`), rồi
`kratos-migrate`, `hydra-migrate` chạy migration; `vietsoft-server` tự chạy migration của mình. ClamAV
cần vài phút tải chữ ký; trong lúc đó lượt quét báo lỗi engine và được thử lại sau, không bao giờ
coi là sạch.

Cập nhật phiên bản: đổi `FECO_IMAGE`, rồi `docker compose up -d`, hoặc
`bash deploy.sh <ảnh>` (chờ healthy, không healthy thì quay về ảnh trước).

## Triển khai bằng Jenkins

`Jenkinsfile` ở gốc repo (pipeline multibranch): nhánh `dev` lên dev, nhánh `releases` lên
production sau khi nhóm `releases-approvers` duyệt. Mỗi lần chạy:

1. Build ảnh từ `services/feco-server/Dockerfile`, gắn tag `<phiên bản>-<nhánh>-<build>-<commit>`,
   đẩy lên Azure Container Registry.
2. SSH vào máy ảo, `docker login` bằng credential `acr-credentials` (Username with password), chép `deploy/` và
   `infra/kratos/` của commit đó vào `/workspace/vietsoft` (không đụng `.env`, `secrets/`); thư mục là `DEPLOY_DIR` trong `Jenkinsfile`.
3. Chạy `deploy/deploy.sh <ảnh>`: ghi `FECO_IMAGE` vào `.env`, `docker compose up -d`, tạo lại
   Kratos/Hydra/ClamAV/Caddy nếu cấu hình của chúng đổi, chờ `vietsoft-server` healthy (tối đa 5 phút),
   không được thì quay về ảnh trước. Migration CSDL không được hoàn tác, nên migration phải tương
   thích ngược với bản trước.

Biến toàn cục và credentials cần tạo trong Jenkins được liệt kê ở đầu `Jenkinsfile`. Agent cần
Docker có `buildx` và Azure CLI. Máy ảo cần đăng ký khóa SSH của Jenkins; tệp `known_hosts` lấy
bằng `ssh-keyscan <máy ảo>` và kiểm vân tay với `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`
trên máy ảo.

## 5. Sau khi triển khai

- `docker stats`: nếu `clamav` thường trên ≈ 1,3 GB hoặc khởi động lại liên tục, tăng `mem_limit`
  của nó lên 2 GB (bớt của `vietsoft-server` hoặc `postgres`).
- CPU trên ≈ 70% lúc cao điểm: đổi cỡ máy ảo lên `D4as_v5`.
- Đăng ký client OAuth của VietLauncher và app di động trong Hydra
  (`docker compose exec hydra hydra create client --endpoint http://127.0.0.1:4445 ...`),
  rồi đặt `FECO_LAUNCHER_CLIENT_ID`, `FECO_MOBILE_CLIENT_ID`.
- Kiểm tên miền gửi email: `docker compose exec vietsoft-server veco-catalog mail-dns <tên miền> <selector DKIM>`.

## Phát hành VietLauncher để bản đã cài tự cập nhật

Pipeline desktop (GitHub `desktop.yml` hoặc `azure-pipelines-desktop.yml`) tải gói VietLauncher
(`VietLauncher-<phiên bản>-<nền tảng>.zip`) lên Blob Storage, `downloads/vietlauncher/<phiên bản>/`. Để
VietLauncher đã cài nhận bản đó, ký nó vào kho TUF trên máy ảo (gói luôn ký bằng tên `VietLauncher-…`, kể cả
bản dựng trước có tên `vietlauncher-…` hay `f-launcher-…`; đó là tên tệp người dùng tải từ trang `/download`):

```bash
cd /workspace/vietsoft/deploy
bash publish-launcher.sh 1.23.0              # mọi nền tảng có trong bản 1.23.0
bash publish-launcher.sh 1.23.0 windows-x64  # chỉ một nền tảng
```

Bản macOS có thêm DMG (để cài lần đầu): script ký DMG cùng lúc, và trang `/download` đưa DMG cho người dùng Mac.
Cập nhật máy chủ lên bản có trang tải DMG trước khi chạy script.

Script tải gói từ `DOWNLOADS_BASE_URL` (đặt trong `.env`), kiểm SHA-256 theo `SHA256SUMS.txt`, kiểm
gói có tệp chạy, rồi đưa yêu cầu vào hàng đợi ký của máy chủ (`veco-catalog tuf-enqueue publish`, app
`feco-launcher`, khóa trong `secrets/tuf/`). Lệnh in mã yêu cầu, chờ tối đa 10 phút và in `done` hoặc
lỗi; hàng đợi xem ở `/admin/tuf-jobs`. Chạy lại với bản đã có trong kho thì xong mà không ký gì.
Dựng kho hay xoay khóa dùng `veco-catalog tuf-offline init|rotate …` (chờ lượt ký đang chạy). VietLauncher thấy bản mới ở lần đồng bộ sau (mỗi giờ),
tải nền và hiện nút "Khởi động lại để cập nhật". Chỉ bản có số phiên bản lớn hơn bản đang chạy mới
được cập nhật, nên mỗi lần phát hành phải tăng `version` trong `Cargo.toml` (ví dụ tag `v1.23.0`).

Không đăng ký VietLauncher bằng `veco-catalog add-app`: launcher tìm bản của mình trong kho TUF, còn
danh mục trong cơ sở dữ liệu là cửa hàng web, nơi VietLauncher không nên hiện như một app.

## Chưa có trong thư mục này

- **Sao lưu PostgreSQL có khôi phục theo thời điểm** (WAL-G hoặc pgBackRest lên Blob Storage,
  14 ngày, design.md). Volume `pgdata` hiện chỉ được bảo vệ bởi snapshot đĩa. Phải bổ sung trước
  khi production nhận dữ liệu thật; diễn tập bằng `scripts/backup-drill.sh`.
- **CDN cho kho TUF**: Caddy phục vụ `/tuf/` từ volume `tuf` trên máy ảo (kho chỉ nằm trên máy ảo; sao lưu bằng snapshot đĩa).
- **Tạo hạ tầng Azure** (máy ảo, đĩa, IP, NSG, Blob Storage, Key Vault) bằng IaC (task 1.4).
