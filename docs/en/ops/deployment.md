# Deployment and release runbook

> English translation of [the Vietnamese original](../../ops/deployment.md). If they differ, the Vietnamese version is authoritative.

How VietSoft (F-EcoSystem-Software) is built, deployed and released: the server on an Azure VM
through Jenkins, the desktop apps through Azure Pipelines and Blob Storage, and launcher updates
through the TUF repository. Status as of 2026-12-02; only the **dev** environment exists so far.

## 1. Overview

```text
                    Azure DevOps repo "vietsoft" (branch dev, releases, tags v*)
                         │                                   │
              Jenkins (Jenkinsfile)                Azure Pipelines (azure-pipelines-desktop.yml)
     build server image ─► casanosregistry           build VietLauncher, V-Devkit, VietBuilder
     SSH ─► VM: deploy.sh (docker compose)            × Windows / macOS / Linux
                         │                                   │ Publish stage (SAS token)
                         ▼                                   ▼
   Azure VM vietsoft-vm-dev (Docker Compose)      Blob Storage vietsoftstoragedev / downloads
   Caddy ─ vietsoft-server ─ Kratos ─ Hydra        vietlauncher/, f-devkit/, f-builder/, latest.json
   ─ ClamAV ─ PostgreSQL 17                                  │
   TUF repository (volume "tuf") ◄── publish-launcher.sh ────┘ (by hand on the VM)
                         │
          https://<domain>/          web store, accounts, admin, API
          https://<domain>/tuf/      signed update repository for installed F-Launchers
```

| Part | Built by | Runs / stored at |
| --- | --- | --- |
| Server (`vietsoft-server` image: `veco-server`, `veco-catalog`, `veco-tuf`) | Jenkins | Docker Compose on the VM |
| VietLauncher (desktop store app) | Azure Pipelines | Blob `downloads/vietlauncher/`, updates through TUF |
| F-Devkit (`v-dev`, F-SDK) for third-party app developers | Azure Pipelines | Blob `downloads/f-devkit/` |
| VietBuilder (desktop app) | Azure Pipelines | Blob `downloads/f-builder/` |
| TUF repository (signed list of packages) | `vietsoft-server` and `veco-tuf` | Docker volume `tuf` on the VM, served by Caddy at `/tuf/` |

## 2. Files in the repository

| File | Purpose |
| --- | --- |
| `services/feco-server/Dockerfile` | Server image (built from the repository root) |
| `.dockerignore` | Keeps VietBuilder, mobile, integrations and `deploy/` out of the image build |
| `Jenkinsfile` | Server pipeline: build, push to the registry, deploy to the VM |
| `deploy/docker-compose.yml` | The whole stack on one VM |
| `deploy/caddy/Caddyfile` | HTTPS and routing by path |
| `deploy/kratos/kratos.yml`, `deploy/hydra/hydra.yml` | Staging/production config of Ory Kratos and Hydra (URLs and secrets come from `.env`) |
| `deploy/clamav/*.conf` | ClamAV limited to 1.5 GB |
| `deploy/postgres/init-ory-dbs.sh` | Creates the `kratos` and `hydra` databases on first start |
| `deploy/init-env.sh` | Generates `deploy/.env` with random secrets on the VM |
| `deploy/deploy.sh` | Run by Jenkins on the VM: switch image, wait for healthy, roll back |
| `deploy/publish-launcher.sh` | Run by hand on the VM: sign a launcher version into TUF |
| `deploy/.env.example` | Every variable, with comments |
| `azure-pipelines-desktop.yml` | Desktop pipeline: 9 build jobs and the Publish stage |
| `scripts/package-devkit.sh` | Packages F-Devkit |
| `scripts/upload-desktop-builds.sh` | Uploads the builds to Blob Storage |
| `infra/kratos/` | Identity schema, email templates, OIDC mapper (shared with dev) |

## 3. Azure resources (dev)

| Resource | Name / value | Notes |
| --- | --- | --- |
| Resource group | `casanos` | Subscription `fho-qaci-dev`, region Malaysia West |
| VM | `vietsoft-vm-dev` (`Standard_D2as_v5`, Ubuntu 24.04, 128 GB) | User `azureuser` |
| Public DNS | `vietsoft-vm-dev.malaysiawest.cloudapp.azure.com` | DNS name label on the VM's public IP |
| NSG | `vietsoft-vm-dev-nsg` | `SSH` (22), `allow-web` (80, 443, source port `*`) |
| Container registry | `casanosregistry.azurecr.io` | Image `vietsoft-server` |
| Storage account | `vietsoftstoragedev` | Container `downloads`, public read (Blob) |
| Managed identity | `id-vietsoft-pipeline` | Created for a service connection; unused (needs an admin to assign roles) |

Our account can create resources in `casanos` but cannot create role assignments or Entra app
registrations; anything that needs those goes through an Azure admin.

## 4. Server stack (Docker Compose)

Everything lives in `/workspace/vietsoft` on the VM: `deploy/` and `infra/kratos/`, copied from git by
Jenkins on every deploy. Only Caddy opens ports (80, 443); the rest is on the internal network
`vietsoft` (172.30.0.0/24).

| Service | Image | Memory | Fixed IP | Role |
| --- | --- | --- | --- | --- |
| `caddy` | `caddy:2.10-alpine` | 128 MB | 172.30.0.2 | HTTPS (Let's Encrypt), routing |
| `vietsoft-server` | `casanosregistry.azurecr.io/vietsoft-server:<tag>` | 2 GB | 172.30.0.3 | Web, API, admin, background jobs |
| `kratos` (+ `kratos-migrate`) | `oryd/kratos:v1.3.1` | 512 MB | – | Accounts, sessions |
| `hydra` (+ `hydra-migrate`) | `oryd/hydra:v2.3.0` | 256 MB | – | OAuth 2.0 / OIDC for apps |
| `clamav` | `clamav/clamav:1.4` | 1.5 GB, 1 CPU | 172.30.0.10 | Second virus scanner |
| `postgres` | `postgres:17-alpine` | 2 GB | – | Databases `vietsoft`, `kratos`, `hydra` |

Routing in Caddy, one domain for everything:

| Path | Goes to |
| --- | --- |
| `/.ory/kratos/*` | Kratos public (email verification links, Google/GitHub callback) |
| `/oauth2/token` | `vietsoft-server` (refresh-token reuse detection); from the server itself, Hydra |
| `/oauth2/*`, `/userinfo`, `/.well-known/openid-configuration`, `/.well-known/jwks.json` | Hydra public |
| `/tuf/*` | Files of the `tuf` volume |
| everything else | `vietsoft-server` |

The fixed IPs exist because three settings accept only IP addresses: `FECO_CLAMD_ADDR`,
`FECO_TRUSTED_PROXIES` (Caddy) and Hydra's `allow_termination_from` (Caddy). Docker volumes:
`pgdata`, `clamav-db`, `packages`, `tuf`, `caddy-data`, `caddy-config` (on the VM they are prefixed
`vietsoft_`).

## 5. First-time VM setup

```bash
# Docker Engine with the compose plugin (2.24 or newer); azureuser in the docker group
sudo usermod -aG docker azureuser
# 2 GB swap
sudo fallocate -l 2G /swapfile && sudo chmod 600 /swapfile && sudo mkswap /swapfile && sudo swapon /swapfile
echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab
# folders (must match DEPLOY_DIR in the Jenkinsfile)
sudo mkdir -p /workspace/vietsoft && sudo chown azureuser:azureuser /workspace/vietsoft
```

Then copy `deploy/` and `infra/kratos/` from the repository once (Jenkins does it afterwards), create
`.env` (section 6) and open ports 80 and 443 in the NSG with **source port `*`**. Every mounted
config file must exist **before** the first `docker compose up`, otherwise Docker creates an empty
root-owned directory in its place (see section 12).

## 6. Configuration and secrets (`deploy/.env`)

All configuration and secrets of one environment live in one file, `deploy/.env` (mode 600, owner
`azureuser`). Docker Compose reads it and passes each service only the variables it needs. Generate
it on the VM, so secrets never pass through git or chat:

```bash
cd /workspace/vietsoft/deploy
bash init-env.sh dev vietsoft-vm-dev.malaysiawest.cloudapp.azure.com <admin-email> 'smtp://<user>:<url-encoded-pass>@smtp.azurecomm.net:587'
# change or add values later, keeping existing secrets (old file backed up as .env.bak-<time>):
bash init-env.sh --force dev <domain> <admin-email> FECO_TURNSTILE_SITE_KEY=... FECO_TURNSTILE_SECRET_KEY=...
docker compose config --quiet && echo OK
```

- `FECO_ENV` is `dev` or `production`. With this compose file `dev` behaves like staging: the
  passkey exception cannot be switched on, and every required secret must be set.
- Database passwords only take effect when the `pgdata` volume is created.
- Copy every secret to Azure Key Vault: the VM is the only other copy.
- The `FECO_*` names are read by the server code and must not be renamed.

### Sign-in with Google (and GitHub)

Ory Kratos handles external sign-in; the website shows a **Google** button as soon as a provider is
configured. Without one, there is no button. `infra/kratos/oidc/mapper.jsonnet` copies the email and
name into the account, only accepts an email Google has verified, and counts it as verified on
F-Eco. Signing up with Google signs the user in at once; if the email already has a password
account, Kratos asks for that password once to link the two.

1. **Google Cloud Console** (console.cloud.google.com), a project such as `vietsoft-dev`:
   - **OAuth consent screen:** user type External, app name, support email; default scopes
     (`openid`, `email`, `profile`). While the app is in *Testing*, add the Google accounts that
     may sign in under **Test users**; others get "access blocked".
   - **Credentials > Create credentials > OAuth client ID:** type **Web application**; leave
     *Authorized JavaScript origins* empty; **Authorized redirect URIs**, exactly (ending in the
     provider `id`):
     `https://vietsoft-vm-dev.malaysiawest.cloudapp.azure.com/.ory/kratos/self-service/methods/oidc/callback/google`
   - Copy the **Client ID** and **Client secret**. The secret is a password: keep it only in the VM's
     `.env` and in Key Vault, never in the repository or a chat, and do not leave the downloaded
     `client_secret_….json` lying in a work folder. If it was exposed, use **Reset secret**.
2. **On the VM**, one line in `.env` (single quotes, one line), then recreate Kratos:

```bash
cd /workspace/vietsoft/deploy
cat >> .env <<'EOF'
KRATOS_OIDC_PROVIDERS='[{"id":"google","provider":"google","label":"Google","client_id":"<CLIENT_ID>","client_secret":"<CLIENT_SECRET>","mapper_url":"file:///etc/config/kratos/oidc/mapper.jsonnet","scope":["openid","email","profile"]}]'
EOF
docker compose up -d kratos
docker compose logs --tail 30 kratos | grep -i -E "error|oidc"
```

**3. Test:** open `/login`; a **Google** button appears; sign in with a test user.

| Symptom | Cause |
| --- | --- |
| No Google button | The `.env` line was not read or is not valid JSON; see `docker compose logs kratos` |
| Google: `redirect_uri_mismatch` | The redirect URI in Google differs from the one above (exact match) |
| Google: "access blocked" / "app not verified" | The account is not a test user while the app is in Testing |
| Back on the site with an error | `docker compose logs --since 10m kratos` |

**GitHub** works the same way: a GitHub OAuth App whose callback ends in `/callback/github`, and a
second object in the JSON array with `"id":"github"`, `"provider":"github"` and scope
`["user:email"]`. When the domain changes, update the redirect URIs. Publishing the Google app for
everyone needs your own domain and a privacy-policy page.

## 7. Server CI/CD with Jenkins

Multibranch pipeline on the Azure DevOps repository, `Jenkinsfile` at the root.

| Branch | Environment | Approval |
| --- | --- | --- |
| `dev` | dev VM | automatic |
| `releases` | production VM | group `releases-approvers`, 24 h timeout |

**Jenkins setup:** credentials `acr-credentials` (Username with password, push and pull on
`casanosregistry`), `vietsoft-vm-dev-ssh-key` and `vietsoft-vm-prod-ssh-key` (SSH Username with
private key, user `azureuser`); global properties `VIETSOFT_DEV_VM_HOST` and `VIETSOFT_PROD_VM_HOST`
(host name only, the Jenkinsfile adds `azureuser@`). Plugins: Pipeline, Multibranch, Git, Credentials
Binding, SSH Agent, Timestamper. The agent needs Docker with `buildx`.

**What one run does:**

1. Build `services/feco-server/Dockerfile`, tag `<version>-<branch>-<build>-<commit>`, push.
2. SSH to the VM (`StrictHostKeyChecking=accept-new`), `docker login` with the same registry account
   (password over stdin), save the current config to `.previous/`, copy `deploy/` and
   `infra/kratos/` (only committed files: `.env` and `secrets/` are untouched).
3. Run `deploy/deploy.sh <image>`: checks `.env` and every mounted file, makes configs readable,
   writes `FECO_IMAGE` into `.env`, `docker compose up -d`, recreates Kratos/Hydra/ClamAV/Caddy when
   their config changed, waits up to 5 minutes for `vietsoft-server` to be healthy, otherwise rolls
   back to the previous image. Database migrations are not rolled back.

## 8. Desktop builds with Azure Pipelines

Pipeline from `azure-pipelines-desktop.yml` (stages **Build** and **Publish** in
`ci/desktop-stages.yml`). Triggers: branch `releases`, tags `v*`, or **Run pipeline** by hand (for
example on `dev`).

**Dev, then prod.** Every run builds and publishes **dev** first. A run from a tag then continues
to **prod**:

```
Build (dev) → Publish (dev) → Approve (prod) → Build (prod) → Publish (prod)
```

- **Approve (prod)** starts only after the dev upload succeeded, and waits for an approver of the
  `vietsoft-prod` environment (Pipelines > Environments > vietsoft-prod > Approvals and checks;
  24 h, otherwise the prod stages are cancelled and dev stays published).
- Prod is built again, because the launcher carries its server address, client ID and TUF root
  inside. One tag releases the same version to both.
- Runs that are not from a tag (branch `releases`, **Run pipeline** on `dev`) stop after dev and
  never mention the prod resources.

Stage **Build** (9 jobs on Microsoft-hosted agents):

| Product | Windows x64 | macOS | Linux x64 |
| --- | --- | --- | --- |
| VietLauncher | `.zip` | `.dmg` + `.zip`, same `VietLauncher.app` (Apple Silicon) | `.zip` |
| F-Devkit | `.zip` | `.tar.gz` (Apple Silicon) | `.tar.gz` |
| VietBuilder | `.msi` + portable `.zip` | `.dmg` + CLI `.zip` (universal) | `.tar.gz` |

- **What gets built** depends on the tag, or on the checkboxes when the run is not from a tag:

  | Run | Builds |
  | --- | --- |
  | tag `vX.Y.Z` (e.g. `v1.2.3`) | VietLauncher + V-Devkit + VietBuilder |
  | tag `vX.Y.Z.launcher` | VietLauncher only |
  | tag `vX.Y.Z.builder` | VietBuilder only |
  | tag `vX.Y.Z.fdev` | F-Devkit only |
  | not a tag (branch `releases`, or **Run pipeline** on `dev`) | VietLauncher, plus V-Devkit / VietBuilder when **Build V-Devkit** / **Build VietBuilder** is ticked |

  The version is the tag's numbers (`v1.2.3.launcher` is `1.2.3`). Any other tag (`v1.2`,
  `v1.2.3.app`, `v1.2.3-rc.1`) stops the run. Checkboxes still add products on a tag run. VietBuilder
  keeps its own version in its file names (`f-builder-0.6.0-…`); its Blob folder uses the tag's.
- The launcher is built with its configuration inside (task 6.6): server address
  `LAUNCHER_SERVER_URL` and Hydra client ID `LAUNCHER_CLIENT_ID` from the `vietsoft-<env>` group,
  and the TUF `1.root.json` from the secure file `vietsoft-<env>-1.root.json` (Library > Secure
  files). Hydra
  uses the server address and TUF `<server>/tuf/`. `FECO_LAUNCHER_*` environment variables still
  override them; a missing value shows an error window instead of exiting silently.
- VietBuilder is built with the same server address (`LAUNCHER_SERVER_URL` → `F_BUILDER_FECO_SERVER`
  at compile time) as the default for **Submit to F-Store**; the tool's `server` parameter and the
  `FDEV_SERVER` environment variable still override it, and a build without it uses
  `http://127.0.0.1:8080/`. VietBuilder already draws with DirectX 12 only on Windows.
- On Windows the launcher draws its window with **DirectX 12 only** (`window_options` in
  `clients/feco-launcher/src/main.rs`). By default the graphics library (`wgpu`) also starts Vulkan
  and OpenGL, which load the GPU maker's driver; old Intel drivers (`igvk64.dll`, `ig9icd64.dll`)
  crash in them before any window, with no message (exit code `0xC0000005`). DX12 is built into
  Windows 10/11 and includes WARP, a software renderer for PCs without a usable GPU, so nothing is
  lost. `WGPU_BACKEND=vulkan` or `gl` still forces another backend for testing. macOS (Metal) and
  Linux (Vulkan/OpenGL) are unchanged. Windows 7/8.1 have no DX12 and are not supported.
- Launcher packages are `.zip` everywhere: the launcher only unpacks zip updates, so the same file
  is the download and the TUF package.
- VietBuilder for macOS is universal because Azure's hosted macOS agents are Intel and the packaging
  script runs the CLI from the DMG as a check.
- Nothing is code-signed yet (SmartScreen warns on Windows; other Macs block the DMG).
- Hosted macOS agents run in the United States (Azure DevOps shows a data-location warning).
- Free tier: one parallel job and 60-minute jobs; VietBuilder needs longer.

**Parallel builds.** The build jobs do not depend on each other, so they run at the same time as
soon as the organization has more than one parallel job (Organization settings > Pipelines >
Parallel jobs); no YAML change is needed. With the free single Microsoft-hosted job they queue one
after another: a full run took 1 h 50 min although its longest job took about 35 min.

| Option | Cost | Effect |
| --- | --- | --- |
| More Microsoft-hosted parallel jobs | about USD 40/month each, through an Azure subscription linked to the organization (Billing) | One more job at a time per purchase; jobs may also run up to 360 minutes |
| Self-hosted agents | about USD 15/month per extra parallel job, plus the machines (macOS needs a real Mac) | Your own machines with a warm Rust cache, so each job is also faster; you maintain them |
| Keep one job | free | Use the checkboxes: a launcher-only run is 3 jobs, about 35 minutes |

### Library setup (Pipelines > Library)

The pipeline reads its settings from one variable group and one secure file per environment
(`<env>` is `dev` or `prod`), plus the `vietsoft-prod` environment for the approval. Create the prod
ones **before** the first tag run, otherwise Azure refuses to start that run.

1. **Variable group:** Pipelines > Library > **+ Variable group**, name `vietsoft-dev` (and
   `vietsoft-prod`), add:

   | Variable | Dev value | Prod value | Secret | Used by |
   | --- | --- | --- | --- | --- |
   | `STORAGE_ACCOUNT` | `vietsoftstoragedev` | `vietsoftstorageprod` | no | Publish stage |
   | `DOWNLOADS_SAS` | SAS token of the `downloads` container (step 4) | same, for the prod account | **yes** (lock icon) | Publish stage |
   | `LAUNCHER_SERVER_URL` | `https://vietsoft-vm-dev.malaysiawest.cloudapp.azure.com/` | `https://vietsoft-vm-prod.australiaeast.cloudapp.azure.com/` | no | launcher build |
   | `LAUNCHER_CLIENT_ID` | the launcher's Hydra client ID on dev (step 5) | the one on prod (step 5) | no | launcher build |

   Click **Save**. After locking, the secret shows as `********`; never paste it into YAML, a commit or
   a chat.
2. **Pipeline permissions:** in the group, **Pipeline permissions** > **+** > the desktop pipeline (or
   click **View > Permit** when the first run asks). Do not use *Open access*. Optional: **Approvals and
   checks > Branch control** limited to `refs/heads/dev`, `refs/heads/releases`, `refs/tags/v*`.
3. **Secure file:** Library > **Secure files** > **+ Secure file**, upload the TUF `1.root.json` kept
   from the key ceremony, named exactly `vietsoft-dev-1.root.json` (prod: `vietsoft-prod-1.root.json`,
   from the prod ceremony; only the public `1.root.json`, never a key). Give the pipeline permission
   the same way as in step 2.
4. **SAS token** for `DOWNLOADS_SAS` (rights read, add, create, write; only the `downloads` container;
   HTTPS only). Create the container once, then the token; put the output into the variable:

```powershell
az storage container create --account-name vietsoftstoragedev -n downloads --public-access blob --auth-mode login
$end = (Get-Date).ToUniversalTime().AddDays(180).ToString("yyyy-MM-ddTHH:mmZ")
$key = az storage account keys list -g casanos -n vietsoftstoragedev --query "[0].value" -o tsv
az storage container generate-sas --account-name vietsoftstoragedev --account-key $key `
  -n downloads --permissions racw --expiry $end --https-only -o tsv
```

   The current token expires on **2027-05-31**. To renew, run the last three lines again, replace the
   value of `DOWNLOADS_SAS` (keep it locked) and **Save**.
5. **Launcher client ID** for `LAUNCHER_CLIENT_ID`: register the launcher in Hydra on the VM (command
   below) and copy the printed `client_id`; set the same value on the server as
   `FECO_LAUNCHER_CLIENT_ID`. Each environment's Hydra has its own clients, so dev and prod IDs
   differ.
6. **Approval:** Pipelines > **Environments** > **New environment**, name `vietsoft-prod` (resource
   *None*). **Approvals and checks** > **Approvals**: add the release approvers, timeout 24 h. Give
   the pipeline permission as in step 2. Stage **Approve (prod)** waits here before prod is built.

| Error in the pipeline | Fix |
| --- | --- |
| Run waits with "needs permission to access a resource" | **View > Permit** (step 2) |
| `LAUNCHER_SERVER_URL` / `LAUNCHER_CLIENT_ID` "chưa đặt trong vietsoft-<env>" | Variable missing or misspelt in the group (step 1) |
| `Secure file … could not be found` | File not uploaded, or its name differs from `vietsoft-<env>-1.root.json` (step 3) |
| Run does not start: "Variable group vietsoft-prod could not be found" | Prod group missing; create it (step 1) |
| Run stops at **Approve (prod)** | Waiting for an approver; open the run > **Review** > **Approve** |
| `AuthenticationFailed` on upload | SAS token expired or wrong (step 4) |
| `AuthorizationPermissionMismatch` on upload | Token without read; create it with `racw` (step 4) |

```bash
cd /workspace/vietsoft/deploy
docker compose exec vietsoft-server curl -s -X POST http://hydra:4445/admin/clients \
  -H 'content-type: application/json' \
  -d '{"client_name":"VietLauncher","grant_types":["authorization_code","refresh_token"],
       "response_types":["code"],"scope":"openid offline_access profile",
       "redirect_uris":["http://127.0.0.1:47201/callback"],"token_endpoint_auth_method":"none"}'
# then set the same client_id on the server: bash init-env.sh --force ... FECO_LAUNCHER_CLIENT_ID=<client_id>
```

Stage **Publish** runs when every job of the run succeeded on `dev`, `releases` or a `v*` tag, with the variable
group `vietsoft-dev` (Library): `STORAGE_ACCOUNT` and `DOWNLOADS_SAS` (secret). It runs
`scripts/upload-desktop-builds.sh` (section 9).

### VietBuilder: server for "Submit to V-Store" (`F_BUILDER_FECO_SERVER`)

VietBuilder runs on its own and needs no server to start. Only **Submit to V-Store**
(`clients/f-builder/crates/ai/src/rebuild/store.rs`) talks to V-Eco, through the developer portal API
(the same calls as `v-dev publish`).

- **Where the address comes from**, first match wins: the tool's `server` parameter; the
  `FDEV_SERVER` environment variable on the user's PC; the address **built into the release**;
  otherwise `http://127.0.0.1:8080/` (a developer's own server). Only HTTPS is accepted (or this
  computer).
- **Built in by the pipeline:** the three VietBuilder jobs set `F_BUILDER_FECO_SERVER` from
  `LAUNCHER_SERVER_URL` (group `vietsoft-dev`); the compiler reads it with `option_env!`. A variable
  in the Library does not reach the user's PC by itself: only values compiled in do. When the
  variable is not set, the step clears it and VietBuilder keeps the local default.
- **Developer token** (`fdev_…`): created on the website under `/developer` > tokens (shown once).
  VietBuilder takes it from the submit call (then saves it in the system keychain), from the keychain,
  or from `FDEV_TOKEN`; without one it stops before uploading.
- **What a submission does:** a first call writes a draft `app/f-app.toml` (first line
  `# F-BUILDER-DRAFT`) for the person to review; after they remove that line, the next call checks
  it with the `f-app.toml` rules, packs the built program (main file only for now) and uploads it.
  The version then waits for review in `/admin/reviews`; once approved, the server signs it into
  TUF and launchers show it in their store. Projects that used Deep mode are never submitted; only
  Ready projects, from Windows or macOS.
- **Prerequisites on the server:** a developer account, the app created in `/developer` with the
  same `id` as in `f-app.toml`, and a token.

### Building with GitHub Actions

`.github/workflows/desktop.yml` does the same work as the Azure pipeline: it builds VietLauncher, V-Devkit and VietBuilder and uploads them to the `downloads` container. Same tag rules, same Blob folders; a tag goes to dev first, waits for approval, then is rebuilt and uploaded to prod. The workflow does not publish to the TUF repository: still run `deploy/publish-launcher.sh` on the VM (section 11).

**Automatic versions:** when a pull request is merged into `dev`, `auto-tag.yml` takes the tag with the highest version, increases the last number and adds the `.launcher` suffix (`v1.2.3` → `v1.2.4.launcher`), tags the merged commit and runs `desktop.yml` from that tag. The tag builds only VietLauncher (build VietBuilder and VietDev with a tag pushed by hand), and it follows the same path as a tag pushed by hand: dev, approval, prod. Pushing straight to the branch creates no tag, and neither does merging into `releases`: the version was tagged when it reached `dev`, so prod only needs the approval of that run. To raise the middle or first number, push a tag such as `v1.3.0` by hand; the next automatic one continues from there.

Let only **one** of the two pipelines react to tags. If both run for the same tag, the later one overwrites the earlier files with different hashes.

One-time setup, needs repository admin rights (Settings):

| Where | Name | Value |
|---|---|---|
| Secrets and variables > Actions > Variables | `DEV_LAUNCHER_SERVER_URL`, `PROD_LAUNCHER_SERVER_URL` | same as `LAUNCHER_SERVER_URL` in the Library |
| same | `DEV_LAUNCHER_CLIENT_ID`, `PROD_LAUNCHER_CLIENT_ID` | same as `LAUNCHER_CLIENT_ID` |
| same | `DEV_TUF_ROOT_JSON`, `PROD_TUF_ROOT_JSON` | contents of that environment's `1.root.json` |
| Environments > `vietsoft-dev` | variable `STORAGE_ACCOUNT`, secret `DOWNLOADS_SAS` | dev storage account and SAS |
| Environments > `vietsoft-prod` | Required reviewers | the approvers; keep no secrets here |
| Environments > `vietsoft-prod-upload` | variable `STORAGE_ACCOUNT`, secret `DOWNLOADS_SAS` | prod storage account and SAS |

- GitHub creates a missing environment by itself **without** reviewers: create `vietsoft-prod` and set its reviewers before pushing the first tag.
- Limit `vietsoft-dev` to `dev`, `releases` and `v*` tags, and `vietsoft-prod` and `vietsoft-prod-upload` to `v*` tags (Deployment branches and tags). Anyone with write access can create a `v*` tag and run a workflow that reads the prod secret. To prevent that, set Required reviewers on `vietsoft-prod-upload` as well (two approvals per prod release). A ruleset that restricts creating `v*` tags also blocks `auto-tag.yml`, unless it is allowed to bypass it.
- The variables are public values that ship inside the launcher. Only `DOWNLOADS_SAS` is secret, and only the upload job reads it.
- `auto-tag.yml` needs `desktop.yml` on the default branch (`main`); until then the tag is created but the step that starts the build fails.
- Manual run: Actions > desktop > Run workflow (shown only once the file is on the default branch). Branches other than `dev` and `releases` only build, without uploading.

## 9. Downloads in Blob Storage

```text
downloads/vietlauncher/<label>/VietLauncher-<version>-<platform>.zip (+ .sha256), SHA256SUMS.txt
downloads/f-devkit/<label>/…
downloads/f-builder/<label>/…
downloads/<product>/latest.json      version, files, sizes, SHA-256, URLs
downloads/<app>/<version>/<app>-<version>-<platform>.zip   F-Store app packages (written by vietsoft-server)
```

- `<label>`: for tags `vX.Y.Z` the tag's version (`1.23.0`); otherwise `<version in Cargo.toml>-<branch>.<buildId>`.
- Running again for the same version **overwrites** its files (for example to add V-Devkit or VietBuilder to a tag later); `latest.json` is replaced on every run (short cache). A launcher version already signed into TUF is not changed by this: installed launchers keep the signed file, so rebuild under a new tag instead of overwriting a published launcher.
- Address: `https://vietsoftstoragedev.blob.core.windows.net/downloads/...`. The container is
  **private**: reading needs a SAS (the VM creates short-lived ones from the account key, see below).
- **SAS token:** limited to `downloads`, rights add/create/write, **expires 2027-05-31**. Renew it
  before then and replace `DOWNLOADS_SAS` in the variable group (keep it marked secret). If uploads
  fail with `AuthorizationPermissionMismatch`, generate it with rights `racw`.
- The federated service connection (`id-vietsoft-pipeline`) would remove the token but needs an
  admin to assign `Reader` on `casanos` and `Storage Blob Data Contributor` on `downloads`.

### F-Store app packages in Blob

With `FECO_STORAGE=blob`, `vietsoft-server` writes straight to Blob; no cron copies anything:

```text
developer packages     ->  downloads/<app>/<version>/<app>-<version>-<platform>.zip
submitted source code  ->  files/source/<app>/<version>/source.zip
order files, handover  ->  files/orders/<order id>/...
chat attachments       ->  files/chat/<conversation>/...
```

- A package is checked as a temp file (the `incoming` volume), then uploaded, and
  the temp file is deleted. Automatic review reads packages from Blob; release copies the package
  from `downloads` to `tuf` with a server-side Copy Blob.
- `downloads` must be **private**: it also holds packages not reviewed yet. Private files live in
  `files`, never next to the downloads. App ids `vietlauncher`, `f-launcher` and `f-devkit` are refused in the
  developer portal (pipeline folders); an app whose id matches another product (for example
  `f-builder`) shares the version folder with different file names.
- The server only reads short-lived per-container SAS tokens that the `blob-sas` container writes
  to `/run/blob-sas`; the account key is only in `deploy/.env` (mode 600) for `blob-sas` and
  `publish-launcher.sh`. If it leaks, Portal > Access keys > **Rotate key**, then update `.env`.
  One-time setup: install Azure CLI (MIT) for `publish-launcher.sh`, take the connection string
  from Portal > storage account > **Access keys** > key1 > Connection string, and put it in `.env`:

  ```bash
  curl -sL https://aka.ms/InstallAzureCLIDeb | sudo bash && az version
  cd /workspace/vietsoft/deploy
  bash init-env.sh --force dev <domain> <email> 'AZURE_STORAGE_CONNECTION_STRING=<connection string>'
  ```

- Files written before the move to Blob (database rows that still hold disk paths): stop
  `vietsoft-server`, run `veco-catalog storage-migrate files`, start the server again. The command
  never overwrites different content, keeps the disk files, and is safe to run again.
- The old cron script `sync-store-downloads.sh` is gone. On a VM that had it, delete
  `/etc/cron.d/vietsoft-store-downloads`; `/var/log/vietsoft-store-downloads.log` and
  `/var/lib/vietsoft-store-downloads/` can be deleted.

### Screenshots in Blob

Product screenshots live in the **`screenshots`** container (private), keyed by content:
`screenshots/<app>/<sha256>.<png|jpg|webp>`. The database keeps only the key, type, size and caption;
the server reads the image from Blob and serves it at `/upcoming/<app>/shots/<n>?v=<first 8 of sha256>`
(browsers keep it for a year). Screenshots loaded before this change are still in the database and
show as before.

- Create the container once per storage account (dev and prod), **without** public read access:
  `az storage container create --name screenshots --connection-string "$AZURE_STORAGE_CONNECTION_STRING"`.
  `blob-sas` issues a `racwl` SAS (no delete) for it; rename it with
  `FECO_BLOB_SCREENSHOTS_CONTAINER`.
- Loading screenshots (type checked by content, PNG/JPEG/WebP, ≤ 2 MB, ≤ 4096 px, ≤ 8 images,
  caption ≤ 200 characters; one bad image changes nothing):
  - coming-soon apps: the `"screenshots": [{"file": "shots/a.png", "alt": "..."}]` field in the
    `veco-catalog add-upcoming` file;
  - listed apps (or any app): `veco-catalog set-screenshots --app <app> shots.json`, an array of the
    same shape with paths relative to the JSON file. It replaces only the screenshots; `[]` removes them.

  ```bash
  docker compose cp shots/ vietsoft-server:/tmp/shots
  docker compose exec vietsoft-server veco-catalog set-screenshots --app vietmail /tmp/shots/shots.json
  ```

- `add-app` or releasing a new version with `"screenshots": []` **keeps** the current screenshots; use
  `set-screenshots` to change or remove them.

## 10. TUF update repository

Installed F-Launchers only install or update packages listed and signed in this repository. It
lives **only on the VM**.

| Item | Where |
| --- | --- |
| Repository | Volume `tuf` → `/var/lib/vietsoft/tuf` in `vietsoft-server`, `/srv/tuf` (read-only) in Caddy, `https://<domain>/tuf/` |
| Online keys `targets`, `snapshot`, `timestamp` | `deploy/secrets/tuf/*.pk8` on the VM (owner uid 10001), mounted read-only at `/run/secrets/tuf` |
| Root keys (3, two needed to sign) | Off the VM, stored together for dev; needed only for key rotation and root renewal |
| `1.root.json` | Kept with the root keys; must be built into the launcher (task 6.6) |

`.env` turns it on: `FECO_TUF_REPO=/var/lib/vietsoft/tuf` and
`FECO_TUF_SIGN_KEYS=/run/secrets/tuf/targets.pk8,/run/secrets/tuf/snapshot.pk8,/run/secrets/tuf/timestamp.pk8`.
The server re-signs `snapshot` and `timestamp` at start and every 5 minutes (timestamp expires after
1 hour) and signs approved developer apps. Restarts and redeploys keep everything (volume, bind
mount, `.env`). If the server is down for more than an hour, launchers refuse updates until it is
back; it re-signs on start. `docker compose down -v` **deletes** the repository: never use `-v`.

```bash
cd /workspace/vietsoft/deploy
docker compose exec vietsoft-server veco-tuf status --repo /var/lib/vietsoft/tuf
curl -fsS https://vietsoft-vm-dev.malaysiawest.cloudapp.azure.com/tuf/metadata/timestamp.json | head -c 200
```

### Creating the keys and the repository (once per environment)

Simplified dev procedure, run on the VM as `azureuser` in `/workspace/vietsoft/deploy`, with the
server running. Production needs the real ceremony from `docs/security/tuf-keys.md` (offline
machine, three key holders, minutes). Run the commands **one at a time** and check each result.
`veco-tuf` comes from the server image; use `docker run --network none`, not `docker compose run`
(which copies the server's fixed IP and fails with "Address already in use").

```bash
cd /workspace/vietsoft/deploy
mkdir -p ~/tuf-ceremony/keys && chmod 700 ~/tuf-ceremony
IMG="$(docker inspect vietsoft-vietsoft-server-1 --format '{{.Config.Image}}')"
tuf() { docker run --rm --network none --user "$(id -u):$(id -g)" \
          -v "$HOME/tuf-ceremony:/c" --entrypoint veco-tuf "$IMG" "$@"; }

# 1. Six keys: 3 root (2 needed to sign), targets, snapshot, timestamp. Each prints its key ID.
for n in root-1 root-2 root-3 targets snapshot timestamp; do tuf keygen /c/keys/$n.pk8; done
ls -l ~/tuf-ceremony/keys

# 2. Create the repository (root signed by 2 of the 3 root keys)
tuf init --repo /c/repo \
  --root /c/keys/root-1.pk8,/c/keys/root-2.pk8,/c/keys/root-3.pk8 \
  --targets /c/keys/targets.pk8 --snapshot /c/keys/snapshot.pk8 --timestamp /c/keys/timestamp.pk8 \
  --sign /c/keys/root-1.pk8,/c/keys/root-2.pk8,/c/keys/targets.pk8,/c/keys/snapshot.pk8,/c/keys/timestamp.pk8
ls ~/tuf-ceremony/repo/metadata

# 3. Repository into the tuf volume, owned by the server's user (uid 10001)
docker compose cp ~/tuf-ceremony/repo/. vietsoft-server:/var/lib/vietsoft/tuf/
docker compose exec -u 0 vietsoft-server chown -R 10001:10001 /var/lib/vietsoft/tuf

# 4. Online keys for the server
sudo mkdir -p secrets/tuf
sudo cp ~/tuf-ceremony/keys/{targets,snapshot,timestamp}.pk8 secrets/tuf/
sudo chown -R 10001:10001 secrets/tuf && sudo chmod 700 secrets/tuf && sudo chmod 400 secrets/tuf/*.pk8
```

**Step 5. Before deleting anything, copy the keys and `1.root.json` off the VM** (PowerShell on your PC).
Store the 3 root keys together in Key Vault or a password manager, back up the online keys there
too, and keep `1.root.json`: it becomes the secure file `vietsoft-dev-1.root.json` (section 8).
Without 2 of the 3 root keys the repository can never be re-keyed or renewed (root expires after
365 days).

```powershell
mkdir $HOME\vietsoft-tuf-dev
scp "azureuser@vietsoft-vm-dev.malaysiawest.cloudapp.azure.com:~/tuf-ceremony/keys/*.pk8" $HOME\vietsoft-tuf-dev\
scp azureuser@vietsoft-vm-dev.malaysiawest.cloudapp.azure.com:~/tuf-ceremony/repo/metadata/1.root.json $HOME\vietsoft-tuf-dev\
```

**Step 6. Back on the VM, in `deploy/`:** wipe the temporary copy, turn TUF on and check.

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

`status` must report "xác minh OK" (verified OK). About an hour later run it again: `timestamp` must
be past v1, which shows the server re-signs by itself.

To start over (only before anything has been published or any launcher trusts the root): empty the
volume with `docker compose exec -u 0 vietsoft-server sh -c 'rm -rf /var/lib/vietsoft/tuf/* /var/lib/vietsoft/tuf/.feco-tuf.lock'`,
delete `secrets/tuf/*.pk8` with `sudo`, and repeat from step 1.

## 11. Releasing a launcher update

1. Merge to `releases` and push a tag `vX.Y.Z` on that commit, for example `v1.23.0`. The tag is the
   version: `scripts/version-from-tag.sh` writes `X.Y.Z` into `Cargo.toml` and `Cargo.lock` before
   building, so the program, the file names and the Blob folder all carry it. Only `v` + three
   numbers is accepted (`v0.0.1`, `v1.2.3`, `v12.3.567`); anything else (`v1.2`, `v1.2.3-rc.1`) stops
   the run. Launchers only update to a **higher** version, so each tag must be higher than the last.
   To release only the launcher, tag `vX.Y.Z.launcher` (section 8).
2. The desktop pipeline builds and uploads `downloads/vietlauncher/1.23.0/`.
3. On the VM, sign it into TUF:

```bash
cd /workspace/vietsoft/deploy
DRY_RUN=1 bash publish-launcher.sh 1.23.0   # download and check only
bash publish-launcher.sh 1.23.0             # every platform in 1.23.0
```

The script reads `DOWNLOADS_BASE_URL` from `.env`, checks each zip against `SHA256SUMS.txt` and checks
it contains `VietLauncher-<version>-<platform>/vietlauncher(.exe)` (macOS: `VietLauncher.app` in that folder), then adds a request to publish app
`feco-launcher` to the signing queue (`veco-catalog tuf-enqueue publish`). The command prints the
request ID, waits up to 10 minutes and prints `done` or the error; watch the queue at `/admin/tuf-jobs`
(System administrator). Running it again for a published version finishes without signing anything. Installed launchers find the version on
their next hourly sync, download it in the background and show "Restart to update". The launcher is
**not** registered in the web catalog (`veco-catalog add-app`): it reads its own versions from TUF.

The macOS build also has `VietLauncher-<version>-macos-arm64.dmg` for first installs. The script signs it under the
platform `macos-arm64-dmg`: the `/download` page gives Mac users the DMG, while installed launchers keep updating from
the zip. Deploy a server whose download page knows about the DMG before running the script; an older server lists the
DMG as a separate "macOS (arm64-dmg)" entry.

### Publishing apps from the website

The `/manage-apps` page (Reviewer role) adds apps and publishes new versions, with no SSH.

- **Dev**: "Add app" (name, app ID, icon, GitHub link, description…). The app shows as "Coming soon". The 8
  existing VietSoft apps get their GitHub links automatically when the server starts. The server checks GitHub Releases every
  hour (or on "Check now") and copies new packages; click "Publish" on the version you want.
- **Prod**: set `FECO_APP_RELEASES_FROM=https://<dev domain>` in `.env`, then
  `docker compose up -d vietsoft-server`. The page lists only versions already published on dev and publishes
  the same file. Apps not in prod yet are at the top of the page with an "Import from dev" button.
- Set `FECO_GITHUB_TOKEN` on dev: a read-only token, with no permissions needed for public repositories. Without
  it GitHub allows only 60 requests an hour.
- The page is the "Manage apps" tab in the header. Only Reviewers see it, and it needs a passkey sign-in. On dev you
  can set `FECO_ADMIN_PASSKEY_OPTIONAL=true` to allow passwords (this also opens the `/admin` console); a production
  server refuses to start with it on.
- Each file inside a package can be up to 400 MB (the virus scan limit, `clamav/clamd.conf`).
- Fixed passwords or keys in the source code, and libraries with known vulnerabilities, only show a warning with the
  file name: look at that file before publishing. Code that looks malicious is blocked.

Release rule for every app:

- tag `v<version>`, three numbers, higher than the last one (`v1.2.0`); test versions add `-beta.1`;
- file `<app ID>-<version>-<platform>.zip`, lowercase, no `v`: `vietmeet-1.2.0-windows-x64.zip`,
  `vietmeet-1.2.0-macos-arm64.zip`, `vietmeet-1.2.0-linux-x64.zip`;
- the zip holds the built app itself, not an installer, at most 2 GB; the program file keeps its name between
  versions; the macOS zip holds the signed `.app`;
- create the release as a draft, upload every file, then publish it; never replace a published file.

The old names of VietCalendar, VietCell, VietMail, VietNotion, VietPDF, VietSlide and VietWord are still accepted (the
`LEGACY` table in `services/feco-server/src/app_releases.rs`); delete an app's row once its team follows the rule.

### Launching a coming-soon app

A coming-soon app (loaded with `veco-catalog add-upcoming`) goes live in the Store **at the same time**
its first package is signed into TUF, so the web and VietLauncher never disagree and there is no
separate "launch" step to forget.

1. Create the app's OAuth client in Hydra (as for other apps) and note its `client_id`.
2. Write `app.json` following `docs/catalog-app.example.json`, with `id` equal to the coming-soon
   app's id, plus `client_id` and `license`. Fields you fill in win; name, developer, summary,
   description, category and screenshots left empty are taken from what was loaded while the app was
   coming soon. Without `"icon_file"` the app gets its designed logo
   (`assets/logos/upcoming/<id>-128.png`), so usually you only add `price_vnd`.

   Once listed, `veco-catalog add-app` can update part of an app: the file needs only `id` and the
   fields to change, for example `{"id": "vietword", "description": "..."}`. Fields that are missing
   or empty strings keep their current value (a price of `0` means free, not empty).
3. Copy the package and `app.json` into the container and sign each platform with `--launch`:

```bash
docker compose cp vietword/ vietsoft-server:/tmp/vietword
docker compose exec vietsoft-server veco-catalog tuf-enqueue publish \
  --file /tmp/vietword/vietword-1.0.0-windows-x64.zip --name vietword-1.0.0-windows-x64.zip \
  --app vietword --version 1.0.0 --platform windows-x64 --title VietWord --entry vietword.exe \
  --launch /tmp/vietword/app.json
```

The command refuses right away (nothing is queued) when `client_id`/`license` is missing, `id`
differs from `--app`, or the app was removed. Once it prints `done`, the app is at `/store/vietword`,
`/upcoming/vietword` redirects there, and the app leaves the home page and `/v1/upcoming`;
VietLauncher sees it on its next sync. When no coming-soon app is left, the "Coming soon" header link
disappears within a minute. Signing further platforms also uses `--launch` (it only adds the version).
If signing fails, the app stays coming soon.

## 12. Operations and troubleshooting

```bash
cd /workspace/vietsoft/deploy
docker compose ps
docker compose logs -f --tail 50 vietsoft-server caddy
curl -fsS https://vietsoft-vm-dev.malaysiawest.cloudapp.azure.com/healthz
grep -E '^FECO_ADMIN_(EMAIL|PASSWORD)=' .env     # default admin (passkey needed for /admin)
```

| Symptom | Cause and fix |
| --- | --- |
| `error mounting … not a directory` | A mounted config file was missing, Docker created a root-owned directory. `docker compose down`, `sudo rm -rf` the directory, copy the real file, start again. |
| Kratos/Hydra `permission denied` | Config files copied with mode 600; they run as uid 10000. `chmod -R a+rX` the config folders (`deploy.sh` does it). |
| `sed: can't read .env: Permission denied` in Jenkins | `.env` owned by root after running `init-env.sh` with sudo. `sudo chown azureuser:azureuser .env` (the script now fixes ownership itself). |
| Browser sent to `http://kratos:4433/...` | `FECO_KRATOS_PUBLIC_URL` must be the public `https://<domain>/.ory/kratos/` (fixed in compose). |
| Ports 80/443 time out although an NSG rule exists | The rule had a source port set. Source port must be `*`; check with `az network watcher test-ip-flow`. |
| Caddy has no certificate | Port 80 closed or DNS wrong; after fixing, `docker compose restart caddy`. |
| `docker compose run … Address already in use` | `run` copies the service's fixed IP. Use `docker run --rm --network none … <image>` for one-off commands. |
| Desktop pipeline: `Bad CPU type in executable` | Arm64-only macOS build checked on the Intel agent; VietBuilder is built universal. |
| Desktop pipeline: `package ID … did not match` | VietBuilder must build in `clients/f-builder` (its own workspace). |
| Launcher on Windows opens nothing, no message, no `err.txt` output | Native crash before the window. Check the exit code (`$p = Start-Process .\feco-launcher.exe -PassThru -Wait; $p.ExitCode`) and Event Viewer > Application, event 1000: `0xC0000005` in `igvk64.dll` or `ig9icd64.dll` is the Intel Vulkan/OpenGL driver. Builds from 0.0.2 use DX12 only; for older builds set `WGPU_BACKEND=dx12` (`setx WGPU_BACKEND dx12` for the user account). |
| Launcher shows "VietLauncher không khởi động được" | Startup error window: the text names the missing or wrong setting (built-in configuration, `1.root.json`). |
| Turning on 2FA (or changing the password, adding a passkey) shows "Something went wrong / Could not complete the request"; the server log has `Kratos trả mã không mong đợi status=403 … session_refresh_required` | The login is older than 15 minutes (`privileged_session_max_age` in `deploy/kratos/kratos.yml`), so Kratos asks for the password again. Before commit `25e6c2c` the server did not follow Kratos's link and showed this error; since then it leads to a "confirm your password" step and back to settings. On an older server: sign out, sign in, and finish within 15 minutes. |
| 2FA: "The provided authentication code is invalid" | The code is checked and does not match. Each opening of the settings page makes a **new** secret: delete older F-Eco entries in the authenticator app, reload the page, scan the QR code shown now and enter the current 6-digit code (not the secret text under the QR). Phone and server clocks must agree: automatic time on the phone; `timedatectl` on the VM must say "System clock synchronized: yes". |

## 13. Known gaps

- PostgreSQL point-in-time backups (WAL-G or pgBackRest) and VM disk snapshots.
  With `FECO_STORAGE=blob`, F-Store app packages, private files and the TUF repository live in Blob (sections 9, 10).
- No tests run before deploy (the repository is on Azure DevOps, so `.github/workflows` never run).
- Launcher: configuration is now built in (section 8); still unsigned, no installer
  (task 6.6); OAuth client for mobile not registered in Hydra.
- SMTP for verification and password-reset emails not configured on dev.
- No code signing (Authenticode, Apple Developer ID); VietBuilder's installer still names the upstream
  manufacturer.
- ClamAV licence exception not approved (QUESTIONS.md 35); production environment not created.
