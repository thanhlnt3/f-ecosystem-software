# Sổ tay triển khai và phát hành

Cách VietSoft (F-EcoSystem-Software) được dựng, triển khai và phát hành: máy chủ trên máy ảo Azure qua
Jenkins, ứng dụng desktop qua Azure Pipelines và Blob Storage, bản cập nhật launcher qua kho TUF. Tình
trạng ngày 2026-12-02; hiện mới có môi trường **dev**.

## 1. Tổng quan

```text
                    Repo Azure DevOps "vietsoft" (nhánh dev, releases, tag v*)
                         │                                   │
              Jenkins (Jenkinsfile)                Azure Pipelines (azure-pipelines-desktop.yml)
     dựng ảnh máy chủ ─► casanosregistry             dựng VietLauncher, V-Devkit, VietBuilder
     SSH ─► máy ảo: deploy.sh (docker compose)        × Windows / macOS / Linux
                         │                                   │ stage Publish (SAS token)
                         ▼                                   ▼
   Máy ảo Azure vietsoft-vm-dev (Docker Compose)  Blob Storage vietsoftstoragedev / downloads
   Caddy ─ vietsoft-server ─ Kratos ─ Hydra        vietlauncher/, f-devkit/, f-builder/, latest.json
   ─ ClamAV ─ PostgreSQL 17                                  │
   Kho TUF (volume "tuf") ◄── publish-launcher.sh ───────────┘ (chạy tay trên máy ảo)
                         │
          https://<tên miền>/        cửa hàng web, tài khoản, quản trị, API
          https://<tên miền>/tuf/    kho cập nhật đã ký cho VietLauncher đã cài
```

| Phần | Dựng bởi | Chạy / lưu ở |
| --- | --- | --- |
| Máy chủ (ảnh `vietsoft-server`: `veco-server`, `veco-catalog`, `veco-tuf`) | Jenkins | Docker Compose trên máy ảo |
| VietLauncher (ứng dụng cửa hàng desktop) | Azure Pipelines | Blob `downloads/vietlauncher/`, cập nhật qua TUF |
| F-Devkit (`v-dev`, F-SDK) cho nhà phát triển app bên ngoài | Azure Pipelines | Blob `downloads/f-devkit/` |
| VietBuilder (ứng dụng desktop) | Azure Pipelines | Blob `downloads/f-builder/` |
| Kho TUF (danh sách gói đã ký) | `vietsoft-server` và `veco-tuf` | Volume Docker `tuf` trên máy ảo, Caddy phục vụ ở `/tuf/` |

## 2. Tệp trong repo

| Tệp | Công dụng |
| --- | --- |
| `services/feco-server/Dockerfile` | Ảnh máy chủ (dựng từ thư mục gốc repo) |
| `.dockerignore` | Loại VietBuilder, mobile, integrations và `deploy/` khỏi bản dựng ảnh |
| `Jenkinsfile` | Pipeline máy chủ: dựng, đẩy lên registry, triển khai lên máy ảo |
| `deploy/docker-compose.yml` | Toàn bộ hệ thống trên một máy ảo |
| `deploy/caddy/Caddyfile` | HTTPS và chia đường dẫn |
| `deploy/kratos/kratos.yml`, `deploy/hydra/hydra.yml` | Cấu hình Ory Kratos và Hydra cho staging/production (địa chỉ và bí mật lấy từ `.env`) |
| `deploy/clamav/*.conf` | ClamAV giới hạn 1,5 GB |
| `deploy/postgres/init-ory-dbs.sh` | Tạo CSDL `kratos` và `hydra` ở lần khởi động đầu |
| `deploy/init-env.sh` | Sinh `deploy/.env` với bí mật ngẫu nhiên ngay trên máy ảo |
| `deploy/deploy.sh` | Jenkins chạy trên máy ảo: đổi ảnh, chờ healthy, quay về bản trước |
| `deploy/publish-launcher.sh` | Chạy tay trên máy ảo: ký một phiên bản launcher vào TUF |
| `deploy/.env.example` | Mọi biến, có chú thích |
| `azure-pipelines-desktop.yml` | Pipeline desktop: 9 job dựng và stage Publish |
| `scripts/package-devkit.sh` | Đóng gói F-Devkit |
| `scripts/upload-desktop-builds.sh` | Tải bản dựng lên Blob Storage |
| `infra/kratos/` | Schema danh tính, mẫu email, mapper OIDC (dùng chung với dev) |

## 3. Tài nguyên Azure (dev)

| Tài nguyên | Tên / giá trị | Ghi chú |
| --- | --- | --- |
| Resource group | `casanos` | Subscription `fho-qaci-dev`, vùng Malaysia West |
| Máy ảo | `vietsoft-vm-dev` (`Standard_D2as_v5`, Ubuntu 24.04, 128 GB) | Người dùng `azureuser` |
| DNS công khai | `vietsoft-vm-dev.malaysiawest.cloudapp.azure.com` | DNS name label của IP công khai |
| NSG | `vietsoft-vm-dev-nsg` | `SSH` (22), `allow-web` (80, 443, cổng nguồn `*`) |
| Container registry | `casanosregistry.azurecr.io` | Ảnh `vietsoft-server` |
| Storage account | `vietsoftstoragedev` | Container `downloads`, đọc công khai (Blob) |
| Managed identity | `id-vietsoft-pipeline` | Tạo cho service connection; chưa dùng (cần admin gán quyền) |

Tài khoản của chúng ta tạo được tài nguyên trong `casanos` nhưng không tạo được role assignment hay
app registration trên Entra; việc nào cần các quyền đó phải nhờ admin Azure.

## 4. Hệ thống máy chủ (Docker Compose)

Mọi thứ nằm trong `/workspace/vietsoft` trên máy ảo: `deploy/` và `infra/kratos/`, Jenkins chép từ git
mỗi lần triển khai. Chỉ Caddy mở cổng (80, 443); phần còn lại ở mạng nội bộ `vietsoft`
(172.30.0.0/24).

| Dịch vụ | Ảnh | Bộ nhớ | IP cố định | Vai trò |
| --- | --- | --- | --- | --- |
| `caddy` | `caddy:2.10-alpine` | 128 MB | 172.30.0.2 | HTTPS (Let's Encrypt), chia đường dẫn |
| `vietsoft-server` | `casanosregistry.azurecr.io/vietsoft-server:<tag>` | 2 GB | 172.30.0.3 | Web, API, quản trị, việc nền |
| `kratos` (+ `kratos-migrate`) | `oryd/kratos:v1.3.1` | 512 MB | – | Tài khoản, phiên đăng nhập |
| `hydra` (+ `hydra-migrate`) | `oryd/hydra:v2.3.0` | 256 MB | – | OAuth 2.0 / OIDC cho app |
| `clamav` | `clamav/clamav:1.4` | 1,5 GB, 1 CPU | 172.30.0.10 | Engine quét virus thứ hai |
| `postgres` | `postgres:17-alpine` | 2 GB | – | CSDL `vietsoft`, `kratos`, `hydra` |

Caddy chia đường dẫn, một tên miền cho mọi thứ:

| Đường dẫn | Đi tới |
| --- | --- |
| `/.ory/kratos/*` | Kratos public (liên kết xác minh email, callback Google/GitHub) |
| `/oauth2/token` | `vietsoft-server` (phát hiện refresh token dùng lại); từ chính máy chủ thì tới Hydra |
| `/oauth2/*`, `/userinfo`, `/.well-known/openid-configuration`, `/.well-known/jwks.json` | Hydra public |
| `/tuf/*` | Tệp trong volume `tuf` |
| còn lại | `vietsoft-server` |

Cần IP cố định vì ba cấu hình chỉ nhận địa chỉ IP: `FECO_CLAMD_ADDR`, `FECO_TRUSTED_PROXIES` (Caddy)
và `allow_termination_from` của Hydra (Caddy). Volume Docker: `pgdata`, `clamav-db`, `packages`,
`tuf`, `caddy-data`, `caddy-config` (trên máy ảo có tiền tố `vietsoft_`).

## 5. Dựng máy ảo lần đầu

```bash
# Docker Engine kèm plugin compose (2.24 trở lên); azureuser trong nhóm docker
sudo usermod -aG docker azureuser
# swap 2 GB
sudo fallocate -l 2G /swapfile && sudo chmod 600 /swapfile && sudo mkswap /swapfile && sudo swapon /swapfile
echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab
# thư mục (phải khớp DEPLOY_DIR trong Jenkinsfile)
sudo mkdir -p /workspace/vietsoft && sudo chown azureuser:azureuser /workspace/vietsoft
```

Sau đó chép `deploy/` và `infra/kratos/` từ repo một lần (về sau Jenkins làm), tạo `.env` (mục 6) và
mở cổng 80, 443 trong NSG với **cổng nguồn `*`**. Mọi tệp cấu hình được gắn vào container phải có
**trước** lần `docker compose up` đầu tiên, nếu không Docker tạo một thư mục rỗng của root ở chỗ đó
(xem mục 12).

## 6. Cấu hình và bí mật (`deploy/.env`)

Toàn bộ cấu hình và bí mật của một môi trường nằm trong một tệp, `deploy/.env` (quyền 600, chủ
`azureuser`). Docker Compose đọc tệp này và chỉ chuyển cho mỗi dịch vụ biến nó cần. Sinh tệp ngay trên
máy ảo để bí mật không đi qua git hay chat:

```bash
cd /workspace/vietsoft/deploy
bash init-env.sh dev vietsoft-vm-dev.malaysiawest.cloudapp.azure.com <email-quan-tri> 'smtp://<user>:<mat-khau-ma-hoa-url>@smtp.azurecomm.net:587'
# đổi hoặc thêm giá trị về sau, giữ bí mật cũ (tệp cũ được chép sang .env.bak-<thời điểm>):
bash init-env.sh --force dev <ten-mien> <email-quan-tri> FECO_TURNSTILE_SITE_KEY=... FECO_TURNSTILE_SECRET_KEY=...
docker compose config --quiet && echo OK
```

- `FECO_ENV` là `dev` hoặc `production`. Với tệp compose này, `dev` hoạt động như staging: không bật
  được ngoại lệ passkey, mọi bí mật bắt buộc phải có.
- Mật khẩu CSDL chỉ có tác dụng khi volume `pgdata` được tạo.
- Sao mọi bí mật vào Azure Key Vault: máy ảo là bản duy nhất còn lại.
- Tên biến `FECO_*` do mã máy chủ đọc, không được đổi tên.

### Đăng nhập bằng Google (và GitHub)

Ory Kratos lo việc đăng nhập bằng tài khoản ngoài; website hiện nút **Google** ngay khi có nhà cung
cấp được cấu hình. Không cấu hình thì không có nút. `infra/kratos/oidc/mapper.jsonnet` chép email và
tên vào tài khoản, chỉ nhận email Google đã xác minh và coi email đó là đã xác minh trên F-Eco. Đăng
ký bằng Google thì đăng nhập luôn; nếu email đã có tài khoản mật khẩu, Kratos hỏi mật khẩu đó một
lần để liên kết hai tài khoản.

1. **Google Cloud Console** (console.cloud.google.com), một project như `vietsoft-dev`:
   - **OAuth consent screen:** kiểu người dùng External, tên app, email hỗ trợ; scope mặc định
     (`openid`, `email`, `profile`). Khi app còn ở chế độ *Testing*, thêm các tài khoản Google được
     đăng nhập vào **Test users**; tài khoản khác bị báo "access blocked".
   - **Credentials > Create credentials > OAuth client ID:** loại **Web application**; để trống
     *Authorized JavaScript origins*; **Authorized redirect URIs**, đúng từng ký tự (kết thúc bằng
     `id` của nhà cung cấp):
     `https://vietsoft-vm-dev.malaysiawest.cloudapp.azure.com/.ory/kratos/self-service/methods/oidc/callback/google`
   - Chép **Client ID** và **Client secret**. Secret là mật khẩu: chỉ để trong `.env` trên máy ảo và
     trong Key Vault, không bao giờ đưa vào repo hay chat, và không để tệp `client_secret_….json` tải
     về nằm trong thư mục làm việc. Nếu đã lộ, dùng **Reset secret**.
2. **Trên máy ảo**, một dòng trong `.env` (nháy đơn, một dòng), rồi tạo lại Kratos:

```bash
cd /workspace/vietsoft/deploy
cat >> .env <<'EOF'
KRATOS_OIDC_PROVIDERS='[{"id":"google","provider":"google","label":"Google","client_id":"<CLIENT_ID>","client_secret":"<CLIENT_SECRET>","mapper_url":"file:///etc/config/kratos/oidc/mapper.jsonnet","scope":["openid","email","profile"]}]'
EOF
docker compose up -d kratos
docker compose logs --tail 30 kratos | grep -i -E "error|oidc"
```

**3. Thử:** mở `/login`; nút **Google** xuất hiện; đăng nhập bằng một tài khoản thử.

| Hiện tượng | Nguyên nhân |
| --- | --- |
| Không có nút Google | Dòng `.env` không được đọc hoặc JSON sai; xem `docker compose logs kratos` |
| Google báo `redirect_uri_mismatch` | Redirect URI trong Google khác địa chỉ ở trên (phải khớp hoàn toàn) |
| Google báo "access blocked" / "app not verified" | Tài khoản chưa là test user khi app còn ở chế độ Testing |
| Quay về website với lỗi | `docker compose logs --since 10m kratos` |

**GitHub** làm tương tự: một GitHub OAuth App có callback kết thúc bằng `/callback/github`, và thêm
một đối tượng thứ hai trong mảng JSON với `"id":"github"`, `"provider":"github"` và scope
`["user:email"]`. Khi đổi tên miền, cập nhật các redirect URI. Muốn công bố app Google cho mọi người
cần tên miền riêng và trang chính sách quyền riêng tư.

## 7. CI/CD máy chủ bằng Jenkins

Pipeline multibranch trên repo Azure DevOps, `Jenkinsfile` ở thư mục gốc.

| Nhánh | Môi trường | Duyệt |
| --- | --- | --- |
| `dev` | máy ảo dev | tự động |
| `releases` | máy ảo production | nhóm `releases-approvers`, chờ tối đa 24 giờ |

**Thiết lập Jenkins:** credentials `acr-credentials` (Username with password, đẩy và kéo trên
`casanosregistry`), `vietsoft-vm-dev-ssh-key` và `vietsoft-vm-prod-ssh-key` (SSH Username with private
key, người dùng `azureuser`); global properties `VIETSOFT_DEV_VM_HOST` và `VIETSOFT_PROD_VM_HOST` (chỉ
tên máy, Jenkinsfile tự thêm `azureuser@`). Plugin: Pipeline, Multibranch, Git, Credentials Binding,
SSH Agent, Timestamper. Agent cần Docker có `buildx`.

**Một lần chạy làm gì:**

1. Dựng `services/feco-server/Dockerfile`, gắn tag `<phiên bản>-<nhánh>-<build>-<commit>`, đẩy lên.
2. SSH vào máy ảo (`StrictHostKeyChecking=accept-new`), `docker login` bằng cùng tài khoản registry
   (mật khẩu qua stdin), lưu cấu hình hiện tại vào `.previous/`, chép `deploy/` và `infra/kratos/` (chỉ
   tệp đã commit: `.env` và `secrets/` giữ nguyên).
3. Chạy `deploy/deploy.sh <ảnh>`: kiểm `.env` và mọi tệp được gắn, cho đọc được tệp cấu hình, ghi
   `FECO_IMAGE` vào `.env`, `docker compose up -d`, tạo lại Kratos/Hydra/ClamAV/Caddy khi cấu hình
   của chúng đổi, chờ `vietsoft-server` healthy tối đa 5 phút, không được thì quay về ảnh trước.
   Migration CSDL không được hoàn tác.

## 8. Dựng ứng dụng desktop bằng Azure Pipelines

Pipeline từ `azure-pipelines-desktop.yml` (stage **Build** và **Publish** ở
`ci/desktop-stages.yml`). Chạy khi: nhánh `releases`, tag `v*`, hoặc bấm **Run pipeline** (ví dụ
trên `dev`).

**Dev rồi prod.** Mọi lần chạy dựng và tải lên **dev** trước. Lần chạy từ tag đi tiếp tới **prod**:

```
Build (dev) → Publish (dev) → Approve (prod) → Build (prod) → Publish (prod)
```

- **Approve (prod)** chỉ bắt đầu khi dev đã tải lên thành công, và chờ người duyệt của môi trường
  `vietsoft-prod` (Pipelines > Environments > vietsoft-prod > Approvals and checks; 24 giờ, quá hạn
  thì các stage prod bị hủy, bản dev vẫn đã tải lên).
- Prod được dựng lại, vì launcher mang sẵn địa chỉ máy chủ, client ID và root TUF bên trong. Một tag
  phát hành cùng phiên bản cho cả hai.
- Lần chạy không từ tag (nhánh `releases`, **Run pipeline** trên `dev`) dừng sau dev và không nhắc tới
  tài nguyên của prod.

Stage **Build** (9 job trên agent của Microsoft):

| Sản phẩm | Windows x64 | macOS | Linux x64 |
| --- | --- | --- | --- |
| VietLauncher | `.zip` | `.dmg` + `.zip`, cùng `VietLauncher.app` (Apple Silicon) | `.zip` |
| F-Devkit | `.zip` | `.tar.gz` (Apple Silicon) | `.tar.gz` |
| VietBuilder | `.msi` + `.zip` portable | `.dmg` + `.zip` của CLI (universal) | `.tar.gz` |

- **Dựng sản phẩm nào** do tag quyết định, hoặc do các ô đánh dấu khi lần chạy không từ tag:

  | Lần chạy | Dựng |
  | --- | --- |
  | tag `vX.Y.Z` (ví dụ `v1.2.3`) | VietLauncher + V-Devkit + VietBuilder |
  | tag `vX.Y.Z.launcher` | chỉ VietLauncher |
  | tag `vX.Y.Z.builder` | chỉ VietBuilder |
  | tag `vX.Y.Z.fdev` | chỉ F-Devkit |
  | không phải tag (nhánh `releases`, hoặc **Run pipeline** trên `dev`) | VietLauncher, cộng V-Devkit / VietBuilder khi đánh dấu **Build V-Devkit** / **Build VietBuilder** |

  Phiên bản là phần số của tag (`v1.2.3.launcher` là `1.2.3`). Tag khác dạng (`v1.2`, `v1.2.3.app`,
  `v1.2.3-rc.1`) làm lần chạy dừng. Ô đánh dấu vẫn thêm sản phẩm khi chạy từ tag. VietBuilder giữ phiên
  bản riêng trong tên tệp (`f-builder-0.6.0-…`); thư mục trên Blob dùng phiên bản của tag.
- Launcher được dựng kèm cấu hình bên trong (task 6.6): địa chỉ máy chủ `LAUNCHER_SERVER_URL` và
  client ID Hydra `LAUNCHER_CLIENT_ID` lấy từ group `vietsoft-<env>`, `1.root.json` của TUF lấy từ
  secure file `vietsoft-<env>-1.root.json` (Library > Secure files). Hydra dùng địa chỉ máy chủ, TUF ở
  `<máy chủ>/tuf/`. Biến môi trường `FECO_LAUNCHER_*` vẫn ghi đè được; thiếu giá trị thì hiện cửa sổ
  báo lỗi thay vì thoát im lặng.
- VietBuilder được dựng kèm cùng địa chỉ máy chủ (`LAUNCHER_SERVER_URL` → `F_BUILDER_FECO_SERVER` lúc
  biên dịch) làm mặc định cho **Nộp lên F-Store**; tham số `server` của công cụ và biến môi trường
  `FDEV_SERVER` vẫn ghi đè, bản dựng không có thì dùng `http://127.0.0.1:8080/`. VietBuilder vốn đã chỉ
  vẽ bằng DirectX 12 trên Windows.
- Trên Windows, launcher vẽ cửa sổ **chỉ bằng DirectX 12** (`window_options` trong
  `clients/feco-launcher/src/main.rs`). Mặc định thư viện đồ họa (`wgpu`) khởi động cả Vulkan và
  OpenGL, tức nạp driver của hãng GPU; driver Intel cũ (`igvk64.dll`, `ig9icd64.dll`) sập trong đó
  trước khi có cửa sổ, không có thông báo nào (mã thoát `0xC0000005`). DX12 có sẵn trong Windows
  10/11 và kèm WARP, trình vẽ phần mềm cho máy không có GPU dùng được, nên không mất gì.
  `WGPU_BACKEND=vulkan` hoặc `gl` vẫn ép backend khác để thử. macOS (Metal) và Linux (Vulkan/OpenGL)
  không đổi. Windows 7/8.1 không có DX12 nên không được hỗ trợ.
- Gói launcher là `.zip` trên mọi nền tảng: launcher chỉ giải nén bản cập nhật dạng zip, nên một tệp
  vừa là bản tải về vừa là gói TUF. macOS có thêm DMG chứa cùng `VietLauncher.app`, chỉ để cài lần đầu (mục 11).
- VietBuilder cho macOS dựng universal vì agent macOS của Azure là Intel, và script đóng gói chạy thử
  CLI trong DMG.
- Chưa ký mã (Windows SmartScreen cảnh báo; máy Mac khác chặn DMG).
- Agent macOS của Microsoft chạy ở Hoa Kỳ (Azure DevOps hiện cảnh báo về nơi xử lý dữ liệu).
- Gói miễn phí: một job song song, mỗi job tối đa 60 phút; VietBuilder cần lâu hơn.

**Dựng song song.** Các job dựng không phụ thuộc nhau, nên chạy cùng lúc ngay khi tổ chức có hơn
một parallel job (Organization settings > Pipelines > Parallel jobs); không cần sửa YAML. Với một
job Microsoft-hosted miễn phí, chúng xếp hàng lần lượt: một lần chạy đủ mất 1 giờ 50 phút dù job
lâu nhất chỉ khoảng 35 phút.

| Cách | Chi phí | Tác dụng |
| --- | --- | --- |
| Mua thêm parallel job Microsoft-hosted | khoảng 40 USD/tháng mỗi job, qua Azure subscription gắn với tổ chức (Billing) | Mỗi job mua thêm cho chạy thêm một job cùng lúc; job được chạy tối đa 360 phút |
| Agent tự quản (self-hosted) | khoảng 15 USD/tháng mỗi parallel job thêm, cộng máy (macOS cần máy Mac thật) | Máy riêng giữ sẵn cache Rust nên từng job cũng nhanh hơn; phải tự bảo trì |
| Giữ một job | miễn phí | Dùng các ô đánh dấu: chỉ dựng launcher là 3 job, khoảng 35 phút |

### Thiết lập Library (Pipelines > Library)

Pipeline đọc cấu hình từ một variable group và một secure file cho mỗi môi trường (`<env>` là `dev`
hoặc `prod`), cộng môi trường `vietsoft-prod` để duyệt. Tạo bộ của prod **trước** lần chạy tag đầu
tiên, nếu không Azure từ chối khởi động lần chạy đó.

1. **Variable group:** Pipelines > Library > **+ Variable group**, tên `vietsoft-dev` (và
   `vietsoft-prod`), thêm:

   | Biến | Giá trị cho dev | Giá trị cho prod | Bí mật | Dùng ở |
   | --- | --- | --- | --- | --- |
   | `STORAGE_ACCOUNT` | `vietsoftstoragedev` | `vietsoftstorageprod` | không | stage Publish |
   | `DOWNLOADS_SAS` | SAS token của container `downloads` (bước 4) | như vậy, cho tài khoản prod | **có** (biểu tượng ổ khóa) | stage Publish |
   | `LAUNCHER_SERVER_URL` | `https://vietsoft-vm-dev.malaysiawest.cloudapp.azure.com/` | `https://vietsoft-vm-prod.australiaeast.cloudapp.azure.com/` | không | dựng launcher |
   | `LAUNCHER_CLIENT_ID` | client ID của launcher trong Hydra của dev (bước 5) | của prod (bước 5) | không | dựng launcher |

   Bấm **Save**. Sau khi khóa, giá trị bí mật hiện thành `********`; không bao giờ dán vào YAML, commit
   hay chat.
2. **Quyền cho pipeline:** trong group, **Pipeline permissions** > **+** > pipeline desktop (hoặc bấm
   **View > Permit** khi lần chạy đầu hỏi). Không dùng *Open access*. Tùy chọn: **Approvals and checks
   > Branch control** chỉ cho `refs/heads/dev`, `refs/heads/releases`, `refs/tags/v*`.
3. **Secure file:** Library > **Secure files** > **+ Secure file**, tải lên `1.root.json` của TUF giữ từ
   buổi tạo khóa, đặt tên đúng `vietsoft-dev-1.root.json` (prod: `vietsoft-prod-1.root.json`, từ buổi
   tạo khóa của prod; chỉ `1.root.json` công khai, không bao giờ là khóa). Cấp quyền cho pipeline
   như bước 2.
4. **SAS token** cho `DOWNLOADS_SAS` (quyền read, add, create, write; chỉ container `downloads`; chỉ
   HTTPS). Tạo container một lần, rồi tạo token; dán kết quả vào biến:

```powershell
az storage container create --account-name vietsoftstoragedev -n downloads --public-access blob --auth-mode login
$end = (Get-Date).ToUniversalTime().AddDays(180).ToString("yyyy-MM-ddTHH:mmZ")
$key = az storage account keys list -g casanos -n vietsoftstoragedev --query "[0].value" -o tsv
az storage container generate-sas --account-name vietsoftstoragedev --account-key $key `
  -n downloads --permissions racw --expiry $end --https-only -o tsv
```

   Token hiện tại hết hạn ngày **2027-05-31**. Gia hạn: chạy lại ba dòng cuối, thay giá trị
   `DOWNLOADS_SAS` (giữ khóa) và **Save**.
5. **Client ID của launcher** cho `LAUNCHER_CLIENT_ID`: đăng ký launcher trong Hydra trên máy ảo (lệnh
   bên dưới) và chép `client_id` in ra; đặt cùng giá trị cho máy chủ là `FECO_LAUNCHER_CLIENT_ID`.
   Hydra của mỗi môi trường có client riêng, nên ID của dev và prod khác nhau.
6. **Duyệt:** Pipelines > **Environments** > **New environment**, tên `vietsoft-prod` (resource
   *None*). **Approvals and checks** > **Approvals**: thêm người duyệt phát hành, thời hạn 24 giờ. Cấp
   quyền cho pipeline như bước 2. Stage **Approve (prod)** chờ ở đây trước khi dựng bản prod.

| Lỗi trong pipeline | Cách sửa |
| --- | --- |
| Lần chạy chờ với "needs permission to access a resource" | **View > Permit** (bước 2) |
| `LAUNCHER_SERVER_URL` / `LAUNCHER_CLIENT_ID` "chưa đặt trong vietsoft-<env>" | Thiếu biến hoặc sai tên trong group (bước 1) |
| `Secure file … could not be found` | Chưa tải tệp, hoặc tên khác `vietsoft-<env>-1.root.json` (bước 3) |
| Lần chạy không khởi động: "Variable group vietsoft-prod could not be found" | Chưa có group của prod; tạo nó (bước 1) |
| Lần chạy dừng ở **Approve (prod)** | Đang chờ người duyệt; mở lần chạy > **Review** > **Approve** |
| `AuthenticationFailed` khi tải lên | SAS token hết hạn hoặc sai (bước 4) |
| `AuthorizationPermissionMismatch` khi tải lên | Token thiếu quyền read; tạo lại với `racw` (bước 4) |

```bash
cd /workspace/vietsoft/deploy
docker compose exec vietsoft-server curl -s -X POST http://hydra:4445/admin/clients \
  -H 'content-type: application/json' \
  -d '{"client_name":"VietLauncher","grant_types":["authorization_code","refresh_token"],
       "response_types":["code"],"scope":"openid offline_access profile",
       "redirect_uris":["http://127.0.0.1:47201/callback"],"token_endpoint_auth_method":"none"}'
# rồi đặt cùng client_id cho máy chủ: bash init-env.sh --force ... FECO_LAUNCHER_CLIENT_ID=<client_id>
```

Stage **Publish** chạy khi mọi job của lần chạy thành công, trên `dev`, `releases` hoặc tag `v*`, với variable
group `vietsoft-dev` (Library): `STORAGE_ACCOUNT` và `DOWNLOADS_SAS` (bí mật). Stage này chạy
`scripts/upload-desktop-builds.sh` (mục 9).

### VietBuilder: máy chủ cho "Nộp lên V-Store" (`F_BUILDER_FECO_SERVER`)

VietBuilder chạy độc lập, khởi động không cần máy chủ. Chỉ **Nộp lên V-Store**
(`clients/f-builder/crates/ai/src/rebuild/store.rs`) gọi V-Eco, qua API cổng nhà phát triển (cùng các
lời gọi với `v-dev publish`).

- **Địa chỉ lấy từ đâu**, chỗ nào có trước thì dùng: tham số `server` của công cụ; biến môi trường
  `FDEV_SERVER` trên máy người dùng; địa chỉ **đóng gói trong bản phát hành**; không có thì
  `http://127.0.0.1:8080/` (máy chủ riêng của nhà phát triển). Chỉ nhận HTTPS (hoặc máy này).
- **Pipeline đóng gói sẵn:** ba job VietBuilder đặt `F_BUILDER_FECO_SERVER` từ `LAUNCHER_SERVER_URL`
  (group `vietsoft-dev`); trình biên dịch đọc bằng `option_env!`. Biến trong Library không tự tới máy
  người dùng: chỉ giá trị được biên dịch vào mới tới. Khi biến chưa đặt, bước dựng bỏ nó và VietBuilder
  giữ mặc định cục bộ.
- **Token nhà phát triển** (`fdev_…`): tạo trên website ở `/developer` > tokens (chỉ hiện một lần).
  VietBuilder lấy từ lời gọi nộp (rồi lưu vào kho bảo mật của hệ điều hành), từ kho đó, hoặc từ
  `FDEV_TOKEN`; không có thì dừng trước khi tải lên.
- **Nộp làm gì:** lần gọi đầu ghi bản nháp `app/f-app.toml` (dòng đầu `# F-BUILDER-DRAFT`) để người
  dùng xem lại; sau khi họ xóa dòng đó, lần gọi sau kiểm tra theo quy tắc của `f-app.toml`, đóng gói
  chương trình đã dựng (hiện chỉ tệp chạy chính) và tải lên. Phiên bản chờ duyệt ở `/admin/reviews`;
  khi được duyệt, máy chủ ký vào TUF và launcher hiện nó trong cửa hàng. Dự án từng chạy chế độ đọc sâu
  không bao giờ được nộp; chỉ dự án Sẵn sàng, từ Windows hoặc macOS.
- **Điều kiện trên máy chủ:** tài khoản nhà phát triển, app đã tạo trong `/developer` với cùng `id`
  như trong `f-app.toml`, và một token.

### Dựng bằng GitHub Actions

`.github/workflows/desktop.yml` làm cùng việc với pipeline Azure: dựng VietLauncher, V-Devkit, VietBuilder rồi tải lên container `downloads`. Cùng quy tắc tag, cùng thư mục trên Blob; tag đi dev trước, chờ duyệt, rồi dựng lại và tải lên prod. Workflow không phát hành vào kho TUF: vẫn chạy `deploy/publish-launcher.sh` trên máy ảo (mục 11).

**Phiên bản tự động:** khi một pull request được gộp vào `dev`, `auto-tag.yml` lấy tag có phiên bản lớn nhất, tăng số cuối và thêm hậu tố `.launcher` (`v1.2.3` → `v1.2.4.launcher`), tạo tag ở commit vừa gộp và chạy `desktop.yml` từ tag đó. Tag này chỉ dựng VietLauncher (VietBuilder, VietDev dựng bằng tag đẩy tay), và đi cùng luồng như tag đẩy tay: dev, chờ duyệt, prod. Đẩy thẳng lên nhánh thì không tạo tag, gộp vào `releases` cũng vậy: phiên bản đã có tag khi vào `dev`, bản prod chỉ cần duyệt lần chạy đó. Muốn tăng số giữa hoặc số đầu, đẩy tay một tag như `v1.3.0`; lần tự động sau tiếp từ đó.

Chỉ để **một** trong hai pipeline nhận tag. Nếu cả hai cùng chạy một tag, bản sau ghi đè tệp của bản trước với mã băm khác.

Thiết lập một lần, cần quyền quản trị repo (Settings):

| Ở đâu | Tên | Giá trị |
|---|---|---|
| Secrets and variables > Actions > Variables | `DEV_LAUNCHER_SERVER_URL`, `PROD_LAUNCHER_SERVER_URL` | như `LAUNCHER_SERVER_URL` của Library |
| như trên | `DEV_LAUNCHER_CLIENT_ID`, `PROD_LAUNCHER_CLIENT_ID` | như `LAUNCHER_CLIENT_ID` |
| như trên | `DEV_TUF_ROOT_JSON`, `PROD_TUF_ROOT_JSON` | nội dung tệp `1.root.json` của môi trường |
| Environments > `vietsoft-dev` | biến `STORAGE_ACCOUNT`, bí mật `DOWNLOADS_SAS` | tài khoản Blob và SAS của dev |
| Environments > `vietsoft-prod` | Required reviewers | người duyệt; không đặt bí mật ở đây |
| Environments > `vietsoft-prod-upload` | biến `STORAGE_ACCOUNT`, bí mật `DOWNLOADS_SAS` | tài khoản Blob và SAS của prod |

- GitHub tự tạo môi trường còn thiếu mà **không** có người duyệt: tạo `vietsoft-prod` và đặt người duyệt trước khi đẩy tag đầu tiên.
- Giới hạn `vietsoft-dev` cho `dev`, `releases` và tag `v*`; `vietsoft-prod`, `vietsoft-prod-upload` chỉ cho tag `v*` (Deployment branches and tags). Ai có quyền ghi cũng tạo được tag `v*` và chạy được workflow đọc bí mật của prod. Muốn chặn, đặt Required reviewers cho cả `vietsoft-prod-upload` (mỗi lần lên prod duyệt hai lần). Ruleset cấm tạo tag `v*` thì chặn luôn `auto-tag.yml`, trừ khi nó được phép bỏ qua.
- Các biến là giá trị công khai, nằm sẵn trong launcher. Chỉ `DOWNLOADS_SAS` là bí mật, và chỉ job tải lên đọc nó.
- `auto-tag.yml` cần `desktop.yml` có trên nhánh mặc định (`main`); trước đó tag vẫn được tạo nhưng bước chạy dựng báo lỗi.
- Chạy tay: Actions > desktop > Run workflow (chỉ hiện khi tệp đã có trên nhánh mặc định). Nhánh khác `dev` và `releases` chỉ dựng thử, không tải lên.

## 9. Bản tải về trên Blob Storage

```text
downloads/vietlauncher/<nhãn>/VietLauncher-<phiên bản>-<nền tảng>.zip (+ .sha256), SHA256SUMS.txt
downloads/f-devkit/<nhãn>/…
downloads/f-builder/<nhãn>/…
downloads/<sản phẩm>/latest.json      phiên bản, tệp, kích thước, SHA-256, URL
downloads/<app>/<phiên bản>/<app>-<phiên bản>-<nền tảng>.zip   gói app F-Store (vietsoft-server ghi)
```

- `<nhãn>`: với tag `vX.Y.Z` là phiên bản của tag (`1.23.0`); còn lại là `<phiên bản trong Cargo.toml>-<nhánh>.<buildId>`.
- Chạy lại cùng phiên bản thì **ghi đè** tệp của phiên bản đó (ví dụ thêm V-Devkit hay VietBuilder cho một tag về sau); `latest.json` được thay mỗi lần chạy (cache ngắn). Việc này không đổi bản launcher đã ký vào TUF: launcher đã cài vẫn dùng tệp đã ký, nên muốn đổi bản launcher đã phát hành thì dựng tag mới thay vì ghi đè.
- Địa chỉ: `https://vietsoftstoragedev.blob.core.windows.net/downloads/...`. Container **riêng tư**:
  đọc cần SAS (máy ảo sinh SAS ngắn hạn từ khóa tài khoản, xem bên dưới).
- **SAS token:** chỉ cho `downloads`, quyền add/create/write, **hết hạn 2027-05-31**. Gia hạn trước
  ngày đó và thay `DOWNLOADS_SAS` trong variable group (giữ đánh dấu bí mật). Nếu tải lên lỗi
  `AuthorizationPermissionMismatch`, sinh token với quyền `racw`.
- Service connection federated (`id-vietsoft-pipeline`) sẽ bỏ được token nhưng cần admin gán `Reader`
  trên `casanos` và `Storage Blob Data Contributor` trên `downloads`.

### Gói app F-Store trên Blob

Với `FECO_STORAGE=blob`, `vietsoft-server` ghi thẳng lên Blob, không còn cron chép:

```text
gói nhà phát triển  ->  downloads/<app>/<phiên bản>/<app>-<phiên bản>-<nền tảng>.zip
mã nguồn nộp kèm     ->  files/source/<app>/<phiên bản>/source.zip
tệp đơn, bàn giao    ->  files/orders/<mã đơn>/...
đính kèm chat        ->  files/chat/<hội thoại>/...
```

- Gói được kiểm trên tệp tạm (volume `incoming`) rồi tải lên và xóa tệp tạm. Kiểm
  tra tự động đọc gói từ Blob; phát hành chép gói từ `downloads` sang `tuf` bằng Copy Blob phía máy
  chủ.
- `downloads` phải **riêng tư**: có cả gói chưa duyệt. Tệp riêng tư nằm trong `files`, không bao giờ
  cạnh bản tải về. App id `vietlauncher`, `f-launcher`, `f-devkit` bị cấm ở cổng nhà phát triển (thư mục của
  pipeline); app có id trùng sản phẩm khác (ví dụ `f-builder`) dùng chung thư mục phiên bản, khác
  tên tệp.
- Máy chủ chỉ đọc SAS ngắn hạn của từng container do container `blob-sas` ghi vào
  `/run/blob-sas`; khóa tài khoản chỉ nằm trong `deploy/.env` (quyền 600) cho `blob-sas` và
  `publish-launcher.sh`. Lộ khóa thì Portal > Access keys > **Rotate key**, rồi cập nhật `.env`.
  Thiết lập một lần: cài Azure CLI (MIT) cho `publish-launcher.sh`, lấy chuỗi kết nối ở Portal >
  tài khoản lưu trữ > **Access keys** > key1 > Connection string, đặt vào `.env`:

  ```bash
  curl -sL https://aka.ms/InstallAzureCLIDeb | sudo bash && az version
  cd /workspace/vietsoft/deploy
  bash init-env.sh --force dev <tên miền> <email> 'AZURE_STORAGE_CONNECTION_STRING=<chuỗi kết nối>'
  ```

- Tệp ghi trước khi chuyển sang Blob (dòng CSDL còn đường dẫn trên đĩa): dừng `vietsoft-server`,
  chạy `veco-catalog storage-migrate files`, chạy lại máy chủ. Lệnh không ghi đè nội dung khác, giữ
  tệp trên đĩa, chạy lại an toàn.
- Script cron `sync-store-downloads.sh` cũ đã bỏ. Máy ảo đã cài nó thì xóa
  `/etc/cron.d/vietsoft-store-downloads`; `/var/log/vietsoft-store-downloads.log` và
  `/var/lib/vietsoft-store-downloads/` xóa được.

### Ảnh chụp màn hình trên Blob

Ảnh mô tả sản phẩm nằm trong container **`screenshots`** (riêng tư), khóa theo nội dung:
`screenshots/<app>/<sha256>.<png|jpg|webp>`. CSDL chỉ giữ khóa, loại, kích thước và chú thích; máy chủ
đọc ảnh từ Blob và trả ở `/upcoming/<app>/shots/<n>?v=<8 ký tự sha256>` (trình duyệt giữ một năm).
Ảnh nạp trước thay đổi này còn nằm trong CSDL và vẫn hiện như cũ.

- Tạo container một lần cho mỗi tài khoản lưu trữ (dev và prod), **không** bật đọc công khai:
  `az storage container create --name screenshots --connection-string "$AZURE_STORAGE_CONNECTION_STRING"`.
  `blob-sas` tự cấp SAS `racwl` (không xóa) cho container này; đổi tên bằng
  `FECO_BLOB_SCREENSHOTS_CONTAINER`.
- Nạp ảnh (kiểm định dạng theo nội dung, PNG/JPEG/WebP, ≤ 2 MB, ≤ 4096 px, ≤ 8 ảnh, chú thích ≤ 200
  ký tự; một ảnh lỗi thì không đổi gì):
  - phần mềm sắp ra mắt: trường `"screenshots": [{"file": "shots/a.png", "alt": "..."}]` trong
    tệp của `veco-catalog add-upcoming`;
  - app đã lên kệ (hay bất kỳ app nào): `veco-catalog set-screenshots --app <app> shots.json`, tệp
    là mảng cùng dạng, đường dẫn tương đối với tệp JSON. Lệnh chỉ thay ảnh; `[]` là xóa ảnh.

  ```bash
  docker compose cp shots/ vietsoft-server:/tmp/shots
  docker compose exec vietsoft-server veco-catalog set-screenshots --app vietmail /tmp/shots/shots.json
  ```

- `add-app` hay phát hành phiên bản mới với `"screenshots": []` **giữ** ảnh đang có; muốn đổi hay
  xóa ảnh thì dùng `set-screenshots`.

## 10. Kho cập nhật TUF

VietLauncher đã cài chỉ cài hoặc cập nhật gói có tên và chữ ký trong kho này. Kho **chỉ nằm trên máy
ảo**.

| Thành phần | Ở đâu |
| --- | --- |
| Kho | Volume `tuf` → `/var/lib/vietsoft/tuf` trong `vietsoft-server`, `/srv/tuf` (chỉ đọc) trong Caddy, `https://<tên miền>/tuf/` |
| Khóa trực tuyến `targets`, `snapshot`, `timestamp` | `deploy/secrets/tuf/*.pk8` trên máy ảo (chủ uid 10001), gắn chỉ đọc vào `/run/secrets/tuf` |
| Khóa root (3, cần 2 để ký) | Ngoài máy ảo, giữ chung một chỗ cho dev; chỉ cần khi xoay khóa và gia hạn root |
| `1.root.json` | Giữ cùng khóa root; phải đóng gói vào launcher (task 6.6) |

`.env` bật kho: `FECO_TUF_REPO=/var/lib/vietsoft/tuf` và
`FECO_TUF_SIGN_KEYS=/run/secrets/tuf/targets.pk8,/run/secrets/tuf/snapshot.pk8,/run/secrets/tuf/timestamp.pk8`.
Máy chủ ký lại `snapshot` và `timestamp` khi khởi động và mỗi 5 phút (timestamp hết hạn sau 1 giờ),
và ký các app của nhà phát triển đã được duyệt. Khởi động lại hay triển khai lại đều giữ nguyên (volume,
bind mount, `.env`). Nếu máy chủ dừng quá một giờ, launcher từ chối cập nhật cho tới khi máy chủ chạy
lại; máy chủ ký lại ngay khi khởi động. `docker compose down -v` **xóa** kho: không bao giờ dùng `-v`.

```bash
cd /workspace/vietsoft/deploy
docker compose exec vietsoft-server veco-tuf status --repo /var/lib/vietsoft/tuf
curl -fsS https://vietsoft-vm-dev.malaysiawest.cloudapp.azure.com/tuf/metadata/timestamp.json | head -c 200
```

### Tạo khóa và kho (một lần cho mỗi môi trường)

Quy trình rút gọn cho dev, chạy trên máy ảo bằng `azureuser` trong `/workspace/vietsoft/deploy`, khi
máy chủ đang chạy. Production cần buổi ký thật theo `docs/security/tuf-keys.md` (máy không nối mạng,
ba người giữ khóa, biên bản). Chạy **từng lệnh một** và kiểm kết quả. `veco-tuf` có trong ảnh máy chủ;
dùng `docker run --network none`, không dùng `docker compose run` (lệnh này chép cả IP cố định của máy
chủ và lỗi "Address already in use").

```bash
cd /workspace/vietsoft/deploy
mkdir -p ~/tuf-ceremony/keys && chmod 700 ~/tuf-ceremony
IMG="$(docker inspect vietsoft-vietsoft-server-1 --format '{{.Config.Image}}')"
tuf() { docker run --rm --network none --user "$(id -u):$(id -g)" \
          -v "$HOME/tuf-ceremony:/c" --entrypoint veco-tuf "$IMG" "$@"; }

# 1. Sáu khóa: 3 root (cần 2 để ký), targets, snapshot, timestamp. Mỗi lệnh in key ID.
for n in root-1 root-2 root-3 targets snapshot timestamp; do tuf keygen /c/keys/$n.pk8; done
ls -l ~/tuf-ceremony/keys

# 2. Dựng kho (root do 2 trong 3 khóa root ký)
tuf init --repo /c/repo \
  --root /c/keys/root-1.pk8,/c/keys/root-2.pk8,/c/keys/root-3.pk8 \
  --targets /c/keys/targets.pk8 --snapshot /c/keys/snapshot.pk8 --timestamp /c/keys/timestamp.pk8 \
  --sign /c/keys/root-1.pk8,/c/keys/root-2.pk8,/c/keys/targets.pk8,/c/keys/snapshot.pk8,/c/keys/timestamp.pk8
ls ~/tuf-ceremony/repo/metadata

# 3. Chép kho vào volume tuf, chủ là người dùng của máy chủ (uid 10001)
docker compose cp ~/tuf-ceremony/repo/. vietsoft-server:/var/lib/vietsoft/tuf/
docker compose exec -u 0 vietsoft-server chown -R 10001:10001 /var/lib/vietsoft/tuf

# 4. Khóa trực tuyến cho máy chủ
sudo mkdir -p secrets/tuf
sudo cp ~/tuf-ceremony/keys/{targets,snapshot,timestamp}.pk8 secrets/tuf/
sudo chown -R 10001:10001 secrets/tuf && sudo chmod 700 secrets/tuf && sudo chmod 400 secrets/tuf/*.pk8
```

**Bước 5. Trước khi xóa bất cứ thứ gì, chép khóa và `1.root.json` ra khỏi máy ảo** (PowerShell trên máy
của bạn). Cất 3 khóa root chung một chỗ trong Key Vault hoặc trình quản lý mật khẩu, sao lưu khóa
trực tuyến ở đó, và giữ `1.root.json`: tệp này thành secure file `vietsoft-dev-1.root.json` (mục 8).
Thiếu 2 trong 3 khóa root thì không bao giờ xoay khóa hay gia hạn kho được (root hết hạn sau 365
ngày).

```powershell
mkdir $HOME\vietsoft-tuf-dev
scp "azureuser@vietsoft-vm-dev.malaysiawest.cloudapp.azure.com:~/tuf-ceremony/keys/*.pk8" $HOME\vietsoft-tuf-dev\
scp azureuser@vietsoft-vm-dev.malaysiawest.cloudapp.azure.com:~/tuf-ceremony/repo/metadata/1.root.json $HOME\vietsoft-tuf-dev\
```

**Bước 6. Quay lại máy ảo, trong `deploy/`:** xóa bản tạm, bật TUF và kiểm tra.

```bash
cd /workspace/vietsoft/deploy
shred -u ~/tuf-ceremony/keys/*.pk8 && rm -rf ~/tuf-ceremony
grep -q '^FECO_TUF_REPO=' .env || cat >> .env <<'EOF'
FECO_TUF_REPO=/var/lib/vietsoft/tuf
FECO_TUF_SIGN_KEYS=/run/secrets/tuf/targets.pk8,/run/secrets/tuf/snapshot.pk8,/run/secrets/tuf/timestamp.pk8
EOF
docker compose up -d vietsoft-server
docker compose exec vietsoft-server env | grep FECO_TUF
docker compose exec vietsoft-server ls -l /run/secrets/tuf/
docker compose exec vietsoft-server veco-tuf status --repo /var/lib/vietsoft/tuf
```

`status` phải báo "xác minh OK". Khoảng một giờ sau chạy lại: `timestamp` phải lớn hơn v1, nghĩa là
máy chủ tự ký lại.

Làm lại từ đầu (chỉ khi chưa phát hành gì và chưa launcher nào tin root này): làm rỗng volume bằng
`docker compose exec -u 0 vietsoft-server sh -c 'rm -rf /var/lib/vietsoft/tuf/* /var/lib/vietsoft/tuf/.feco-tuf.lock'`,
xóa `secrets/tuf/*.pk8` bằng `sudo`, rồi lặp lại từ bước 1.

## 11. Phát hành bản cập nhật launcher

1. Merge vào `releases` và đẩy tag `vX.Y.Z` trên commit đó, ví dụ `v1.23.0`. Tag là phiên bản:
   `scripts/version-from-tag.sh` ghi `X.Y.Z` vào `Cargo.toml` và `Cargo.lock` trước khi dựng, nên chương
   trình, tên tệp và thư mục trên Blob cùng mang số đó. Chỉ nhận `v` + ba số (`v0.0.1`, `v1.2.3`,
   `v12.3.567`); dạng khác (`v1.2`, `v1.2.3-rc.1`) làm lần chạy dừng. Launcher chỉ cập nhật lên bản
   **lớn hơn**, nên mỗi tag phải lớn hơn tag trước. Chỉ phát hành launcher thì gắn tag
   `vX.Y.Z.launcher` (mục 8).
2. Pipeline desktop dựng và tải lên `downloads/vietlauncher/1.23.0/`.
3. Trên máy ảo, ký vào TUF:

```bash
cd /workspace/vietsoft/deploy
DRY_RUN=1 bash publish-launcher.sh 1.23.0   # chỉ tải và kiểm
bash publish-launcher.sh 1.23.0             # mọi nền tảng của 1.23.0
```

Script đọc `DOWNLOADS_BASE_URL` trong `.env`, kiểm từng zip theo `SHA256SUMS.txt` và kiểm gói có
`VietLauncher-<phiên bản>-<nền tảng>/vietlauncher(.exe)` (macOS: `VietLauncher.app` trong thư mục đó), rồi đưa yêu cầu phát hành app
`feco-launcher` vào hàng đợi ký (`veco-catalog tuf-enqueue publish`). Lệnh in mã yêu cầu, chờ tối đa
10 phút và in `done` hoặc lỗi; theo dõi ở `/admin/tuf-jobs` (Quản trị hệ thống). Chạy lại với bản đã
phát hành thì xong mà không ký gì. Launcher đã cài thấy bản mới ở lần đồng bộ sau (mỗi
giờ), tải nền và hiện nút "Khởi động lại để cập nhật". Launcher **không** được đăng ký vào danh mục
web (`veco-catalog add-app`): nó đọc phiên bản của chính mình từ TUF.

Bản macOS có thêm `VietLauncher-<phiên bản>-macos-arm64.dmg` để cài lần đầu. Script ký tệp này với nền tảng
`macos-arm64-dmg`: trang `/download` đưa DMG cho người dùng Mac, còn VietLauncher đã cài vẫn cập nhật bằng zip. Triển
khai máy chủ có trang tải DMG trước khi chạy script; máy chủ cũ hiện DMG thành một dòng "macOS (arm64-dmg)".

### Phát hành app từ trang web

Trang `/manage-apps` (vai trò Người duyệt) thêm app và phát hành phiên bản mới, không cần SSH.

- **Dev**: "Thêm app" (tên, mã app, logo, liên kết GitHub, mô tả…). App hiện "Sắp ra mắt". 8 app
  VietSoft đang có được thêm sẵn liên kết GitHub khi máy chủ khởi động. Máy chủ kiểm GitHub Releases mỗi giờ (hoặc
  khi bấm "Kiểm tra ngay"), chép gói mới về; bấm "Phát hành" ở phiên bản muốn đưa lên.
- **Prod**: đặt `FECO_APP_RELEASES_FROM=https://<tên miền dev>` trong `.env` rồi
  `docker compose up -d vietsoft-server`. Trang chỉ liệt kê phiên bản đã phát hành ở dev và phát hành đúng tệp
  đó. App chưa có ở prod nằm ở đầu trang với nút "Nhập từ dev".
- Đặt `FECO_GITHUB_TOKEN` trên dev: token chỉ đọc, không cần quyền nào với repo công khai. Không có token thì
  GitHub chỉ cho 60 yêu cầu mỗi giờ.
- Trang là mục "Quản lý ứng dụng" trên header, chỉ Người duyệt thấy, và cần đăng nhập bằng passkey. Trên dev có thể
  đặt `FECO_ADMIN_PASSKEY_OPTIONAL=true` để dùng mật khẩu (mở luôn cả bảng quản trị `/admin`); máy production từ chối
  khởi động nếu bật.
- Mỗi tệp trong gói được tới 400 MB (giới hạn quét virus, `clamav/clamd.conf`).
- Mã nguồn có mật khẩu hay khóa cố định, hoặc thư viện có lỗ hổng, chỉ hiện cảnh báo kèm tên tệp: xem tệp đó rồi hãy
  phát hành. Mã có dấu hiệu độc hại thì bị chặn.

Quy tắc release cho mọi app:

- tag `v<phiên bản>`, ba số, lớn hơn bản trước (`v1.2.0`); bản thử thêm `-beta.1`;
- tệp `<mã app>-<phiên bản>-<nền tảng>.zip`, chữ thường, không có `v`: `vietmeet-1.2.0-windows-x64.zip`,
  `vietmeet-1.2.0-macos-arm64.zip`, `vietmeet-1.2.0-linux-x64.zip`;
- zip chứa chính app đã dựng, không phải bộ cài, tối đa 2 GB; tên tệp chạy giữ nguyên giữa các bản; zip macOS
  chứa `.app` đã ký;
- tạo release ở dạng nháp, tải đủ tệp rồi mới công bố; không thay tệp đã công bố.

Tên cũ của VietCalendar, VietCell, VietMail, VietNotion, VietPDF, VietSlide và VietWord vẫn được nhận (bảng `LEGACY` trong
`services/feco-server/src/app_releases.rs`); xóa dòng của app khi nhóm đã chuyển sang quy tắc.

### Ra mắt phần mềm sắp ra mắt

Phần mềm sắp ra mắt (nạp bằng `veco-catalog add-upcoming`) lên Store **cùng lúc** gói đầu tiên của nó
được ký vào TUF, nên web và VietLauncher không lệch nhau và không có bước "ra mắt" riêng để quên.

1. Tạo OAuth client của app trong Hydra (như app khác) và ghi lại `client_id`.
2. Viết `app.json` theo `docs/catalog-app.example.json`, `id` trùng mã phần mềm sắp ra mắt, có
   `client_id` và `license`. Trường nào điền thì dùng giá trị điền; tên, nhà phát triển, mô tả ngắn,
   mô tả, danh mục và ảnh để trống thì lấy từ thông tin đã nạp lúc sắp ra mắt. Không có
   `"icon_file"` thì app nhận logo đã thiết kế (`assets/logos/upcoming/<id>-128.png`), nên thường chỉ
   cần thêm `price_vnd`.

   Sau khi lên kệ, `veco-catalog add-app` sửa được từng phần: tệp chỉ cần `id` và các trường muốn
   đổi, ví dụ `{"id": "vietword", "description": "..."}`. Trường không có hoặc để chuỗi rỗng giữ giá
   trị đang có (giá `0` là miễn phí, không phải để trống).
3. Chép gói và `app.json` vào container, ký từng nền tảng với `--launch`:

```bash
docker compose cp vietword/ vietsoft-server:/tmp/vietword
docker compose exec vietsoft-server veco-catalog tuf-enqueue publish \
  --file /tmp/vietword/vietword-1.0.0-windows-x64.zip --name vietword-1.0.0-windows-x64.zip \
  --app vietword --version 1.0.0 --platform windows-x64 --title VietWord --entry vietword.exe \
  --launch /tmp/vietword/app.json
```

Lệnh từ chối ngay (không xếp gì) khi thiếu `client_id`/`license`, `id` khác `--app`, hay app đã bị
gỡ. Khi in `done`: app đã ở `/store/vietword`, `/upcoming/vietword` chuyển hướng tới đó, phần mềm rời
trang chủ và `/v1/upcoming`; VietLauncher thấy app ở lần đồng bộ sau. Khi không còn phần mềm sắp ra
mắt nào, mục "Sắp ra mắt" biến khỏi header trong vòng 1 phút. Ký thêm nền tảng khác vẫn dùng
`--launch` (chỉ thêm phiên bản). Ký lỗi thì phần mềm vẫn ở trạng thái sắp ra mắt.

## 12. Vận hành và xử lý sự cố

```bash
cd /workspace/vietsoft/deploy
docker compose ps
docker compose logs -f --tail 50 vietsoft-server caddy
curl -fsS https://vietsoft-vm-dev.malaysiawest.cloudapp.azure.com/healthz
grep -E '^FECO_ADMIN_(EMAIL|PASSWORD)=' .env     # quản trị viên mặc định (cần passkey cho /admin)
```

| Hiện tượng | Nguyên nhân và cách sửa |
| --- | --- |
| `error mounting … not a directory` | Thiếu tệp cấu hình được gắn, Docker tạo thư mục của root. `docker compose down`, `sudo rm -rf` thư mục đó, chép tệp thật, chạy lại. |
| Kratos/Hydra `permission denied` | Tệp cấu hình được chép với quyền 600; hai dịch vụ chạy bằng uid 10000. `chmod -R a+rX` các thư mục cấu hình (`deploy.sh` đã làm). |
| Jenkins báo `sed: can't read .env: Permission denied` | `.env` thuộc root sau khi chạy `init-env.sh` bằng sudo. `sudo chown azureuser:azureuser .env` (script nay tự sửa chủ sở hữu). |
| Trình duyệt bị chuyển tới `http://kratos:4433/...` | `FECO_KRATOS_PUBLIC_URL` phải là địa chỉ công khai `https://<tên miền>/.ory/kratos/` (đã sửa trong compose). |
| Cổng 80/443 hết thời gian chờ dù có rule NSG | Rule đặt cổng nguồn. Cổng nguồn phải là `*`; kiểm bằng `az network watcher test-ip-flow`. |
| Caddy không có chứng thư | Cổng 80 đóng hoặc DNS sai; sửa xong thì `docker compose restart caddy`. |
| `docker compose run … Address already in use` | `run` chép cả IP cố định của dịch vụ. Lệnh dùng một lần thì dùng `docker run --rm --network none … <ảnh>`. |
| Pipeline desktop: `Bad CPU type in executable` | Bản macOS chỉ arm64 được chạy thử trên agent Intel; VietBuilder dựng universal. |
| Pipeline desktop: `package ID … did not match` | VietBuilder phải dựng trong `clients/f-builder` (workspace riêng). |
| Launcher trên Windows không mở gì, không thông báo, `err.txt` trống | Sập ở mã máy trước khi có cửa sổ. Xem mã thoát (`$p = Start-Process .\feco-launcher.exe -PassThru -Wait; $p.ExitCode`) và Event Viewer > Application, sự kiện 1000: `0xC0000005` trong `igvk64.dll` hoặc `ig9icd64.dll` là driver Vulkan/OpenGL của Intel. Bản từ 0.0.2 chỉ dùng DX12; bản cũ hơn thì đặt `WGPU_BACKEND=dx12` (`setx WGPU_BACKEND dx12` cho tài khoản người dùng). |
| Launcher hiện "VietLauncher không khởi động được" | Cửa sổ lỗi khởi động: nội dung nêu thiếu hay sai cấu hình nào (cấu hình đóng gói sẵn, `1.root.json`). |
| Bật xác thực hai lớp (hoặc đổi mật khẩu, thêm passkey) hiện "Đã có lỗi xảy ra / Không hoàn tất được yêu cầu"; nhật ký máy chủ có `Kratos trả mã không mong đợi status=403 … session_refresh_required` | Phiên đăng nhập cũ hơn 15 phút (`privileged_session_max_age` trong `deploy/kratos/kratos.yml`), Kratos yêu cầu nhập lại mật khẩu. Trước commit `25e6c2c` máy chủ không theo liên kết của Kratos nên hiện lỗi này; từ đó chuyển sang bước "xác nhận mật khẩu" rồi quay về cài đặt. Máy chủ bản cũ: đăng xuất, đăng nhập lại và làm xong trong 15 phút. |
| Xác thực hai lớp: "The provided authentication code is invalid" | Mã đã được kiểm và không khớp. Mỗi lần mở trang cài đặt tạo một khóa bí mật **mới**: xóa các mục F-Eco cũ trong ứng dụng xác thực, tải lại trang, quét mã QR đang hiện và nhập mã 6 số hiện tại (không phải chuỗi bí mật dưới mã QR). Giờ của điện thoại và máy chủ phải khớp: bật giờ tự động trên điện thoại; `timedatectl` trên máy ảo phải báo "System clock synchronized: yes". |

## 13. Việc còn thiếu

- Sao lưu PostgreSQL có khôi phục theo thời điểm (WAL-G hoặc pgBackRest) và snapshot đĩa máy ảo.
  Với `FECO_STORAGE=blob`, gói app F-Store, tệp riêng tư và kho TUF nằm trên Blob (mục 9, 10).
- Không có kiểm thử trước khi triển khai (repo ở Azure DevOps nên `.github/workflows` không chạy).
- Launcher: cấu hình đã được đóng gói sẵn (mục 8); chưa ký mã, chưa có bộ cài
  (task 6.6); client OAuth của mobile chưa đăng ký trong Hydra.
- Chưa cấu hình SMTP cho email xác minh và khôi phục mật khẩu trên dev.
- Chưa ký mã (Authenticode, Apple Developer ID); bộ cài VietBuilder vẫn ghi tên nhà sản xuất của bản gốc.
- Ngoại lệ license ClamAV chưa được duyệt (QUESTIONS.md 35); chưa tạo môi trường production.
