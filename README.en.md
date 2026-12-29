# V-EcoSystem-Software (V-Eco)

An open platform for third-party developers to publish **sub-apps** through a shared launcher, with shared user accounts, a self-service app-building tool (**VietBuilder**), and a paid **build-to-order app** service. The idea is inspired by the launcher + app suite model of ArtCraft, but open to third parties.

> **Version 1.27.1** (Tiếng Việt: [README.md](README.md)) ([changelog](CHANGELOG.md)). Integrating a sub-app into V-Eco: [developer guide](docs/en/integration-guide.md); bringing an open-source app from GitHub into V-Eco: [docs/en/github-apps.md](docs/en/github-apps.md); configuring the payment gateways, e-invoicing and email: [docs/en/payments-setup.md](docs/en/payments-setup.md). The release package (binaries, V-SDK, documentation, `THIRD_PARTY_NOTICES`, SBOM) is built with `scripts/package-release.sh`, or automatically when a `v*` tag is pushed (`.github/workflows/release.yml`, which creates a draft release).
>
> Working today (open items are listed at the end of the changelog and in `QUESTIONS.md`):
> - **The Store shows apps not yet available for this computer (unreleased)**: apps packaged only for another operating system are still listed, with a label such as "Not on macOS yet" instead of the Install button.
> - **Large packages no longer stop after 30 seconds (1.27.1)**: VietLauncher allows up to 30 minutes per package, so heavy apps such as VietPDF (241 MB) install over slow connections; if the connection drops, it says the download was interrupted so you can try again. The server supports resuming (`Range`). The Store pins VietCalendar 0.1.4 (works without a server or sign-in, invites through Google or Outlook).
> - **New VietPDF, VietMail, VietNotion versions and a security fix (1.27.0)**: the Store has VietPDF 0.2.5 (Vietnamese interface by default, QA fixes), VietMail 0.2.1 (remote images hidden, warnings when a stranger uses a known sender's name, files open in the installed Viet apps) and VietNotion 1.8.0 (Light / Dark switch, file import); all three were security-scanned again (critical 0, high 0). VietLauncher on Linux fixes the `zbus` vulnerability (RUSTSEC-2026-0724).
> - **New VietWord, VietSlide, VietMeet versions (1.26.2)**: the Store has VietWord 0.1.2 (first release `v0.1.0`: mail merge, AI assistant), VietSlide 0.2.1-beta (19 fixes after `v0.2-beta`) and VietMeet 0.1.2 (meeting recording, 1:1 calls, file sharing in rooms); all three were security-scanned again (critical 0, high 0) and licence-checked.
> - **VietLauncher download files, wasmtime patch (1.26.1)**: the VietLauncher package users download is now named `VietLauncher-<version>-<platform>.zip` (no longer `f-launcher-…`), and the `/download` page picks the newest version; a download from a dev machine's website has the dev machine's settings built in, so it runs straight away; VietBuilder uses wasmtime 51.0.2 (RUSTSEC-2026-0691, 0692, 0693).
> - **VietSoft look, product images on Blob, new sub-app versions (1.26.0)**: the web home page uses a chapter layout with a "Featured apps" carousel (hidden apps left out), plus a "Coming soon" page and a VietLauncher download page that takes installers from the TUF repository; app detail pages get the same image gallery as coming-soon pages, with screenshots stored on Blob (`screenshots` container); links to the Developer Portal and the Appearance page are hidden for now; the Azure DevOps dev branch is merged (migrations 0028–0032, migration renumbering script `deploy/fix-migration-numbers.sql`). The Store has VietNotion 1.6.0, VietMail 0.2.0 and VietPDF 0.2.3.
> - **New names VietLauncher, VietBuilder (1.25.3)**: V-Launcher is now VietLauncher (desktop, web, mobile) and V-Builder is now VietBuilder; the programs are `vietlauncher`, `vietbuilder`, `vietbuilder-cli`. Sign-ins, installed apps, projects and MCP configurations are kept.
> - **VietPDF replaces VPdf, V-Coin fully hidden (1.25.2)**: the store has VietPDF (QACI Institute; view, edit and sign Vietnamese PDFs on Windows, offline), security-scanned before the merge; VPdf leaves the store. While V-Coin is hidden, the admin console no longer has the V-Coin wallet section either.
> - **Safer payments (1.25.1)**: a fully refunded app purchase takes the app and its licences back; refunds can no longer be split to avoid the second approver; cancelling an order while a payment is being recorded no longer loses the deposit; payments left half-recorded (for example by MoMo) are finished automatically; an app order at an old price can no longer be paid after the price changes.
> - **Integration proposals (1.25.0)**: developers and companies propose an app integration from a public GitHub/GitLab.com repo or a zip file; the server scans it (leaked secrets, vulnerable libraries, suspicious code) and checks the licence, app ID and name; admins with the **Integration reviewer** role approve it at `/admin/integrations` and the app is created in the Developer Portal.
> - **New name V-Eco (1.24.1)**: the ecosystem is renamed from F-Eco to V-Eco; F-Launcher, F-Builder, F-Store, F-Coin, F-SDK become VietLauncher, VietBuilder, V-Store, V-Coin, V-SDK, with a new V logo. The programs are renamed: `veco-server`, `veco-catalog`, `veco-tuf`, `vietlauncher`, `v-dev`, `vietbuilder`, `vietbuilder-cli`. The `FECO_*` environment variables, the Cargo package names (`cargo run -p feco-server`), saved sign-ins, installed apps and VietBuilder projects are kept.
> - **App prices in Vietnamese dong, installs bound to a computer**: paid apps are priced in VND and paid with ZaloPay, VNPAY or MoMo right on the app page (app order `MUA-000001`, listed in Payment history). Downloading and installing apps in VietLauncher needs sign-in; each install has a license signed by the server (Ed25519) and bound to the computer's ID, so a copy on another computer won't open or update and the server issues no sign-in code for it. There is no limit on computers; the My apps page lists the computers with installs and can remove each one.
> - **V-Coin is temporarily hidden** on the web, VietLauncher, mobile and the admin console (`FECO_FCOIN=false`, the default): no wallet or project escrow; paid apps can still be bought in VND through a payment gateway. Wallet data and purchased apps are kept; set `FECO_FCOIN=true` to turn it back on.
> - **Local AI, BinhAI Office and Mentor are temporarily hidden** on the web, VietLauncher and mobile (`FECO_LOCAL_AI=false` and `FECO_HIDDEN_APPS=binhai-office,mentor`, the defaults): the Store, "Featured apps" on the home page, Library and My apps have no BinhAI Office, Mentor (web and desktop), Local AI package or Local AI models; there is no "AI for apps" section (`/account/ai` returns 404); every sub-app uses cloud AI. Saved AI choices, installed apps and repository packages are kept; set `FECO_LOCAL_AI=true` and `FECO_HIDDEN_APPS=none` to turn them back on.
> - Accounts: sign-up, email verification, sign-in, password-guessing protection, two-factor authentication (TOTP, recovery codes), signed-in devices, password recovery, account deletion after a 30-day waiting period.
> - Single sign-on for sub-apps via OAuth 2.0/OIDC, a scope-based consent screen, the `/v1/me` API, a connected-apps page, permission revocation, webhooks, personal data export.
> - Web UI in Vietnamese, English, French and Japanese; the Appearance (Giao diện) page (`/preferences`) lets you choose language, theme, accent color, the same 10 styles as VietLauncher, density and font size. A profile page for signed-in users (role, stat cards, security, privacy). Documentation has English versions in `docs/en/`.
> - Public status page (`/status`, `/status.json`), backup and restore drill (`scripts/backup-drill.sh`), `/v1/me` load test ([report](docs/reports/2026-11-15-performance.md)).
> - Security: HSTS and protective headers, encryption of sensitive data at rest (AES-256-GCM), rate limiting, an append-only audit log, alerts for sign-ins from new devices. Incident response procedure: [`docs/en/security/incident-response.md`](docs/en/security/incident-response.md).
> - Chain of trust for installation packages based on TUF (using `tough`): signing approved versions, revocation reaching the launcher within 1 hour, blocking tampered packages or metadata, rollback, freeze; rotation of the targets and root keys (2-of-3 threshold). The `veco-tuf` tool and the key custody procedure: [`docs/en/security/tuf-keys.md`](docs/en/security/tuf-keys.md).
> - VietLauncher (Rust + egui):
>   - browser-based sign-in, staying signed in across restarts;
>   - install, update, roll back and uninstall sub-apps with TUF verification; works offline; blocks revoked versions;
>   - opens sub-apps with a one-time launch code; opens apps that run in a terminal in a separate window;
>   - Library and Store views as a grid (uniform tiles) or a list, with diacritic-insensitive search, category filter and sorting;
>   - icon-style toolbar buttons with tooltips; Settings and the app detail page open in a separate window;
>   - appearance settings page: language (Vietnamese, English, French, Japanese), style (Plain, Elegant,
>     Parchment, Fresco, Starry night, Lotus pond, Cubist, Lily, Old quarter, Lacquer),
>     theme, accent color, font size, layout;
>   - shows the platform role, with role-based shortcuts to the Developer Portal and the Admin Console;
>   - app detail page (introduction, features, what's new, version info, platform, the
>     install, open and uninstall buttons), switching to the previous or next app with a button or the arrow keys.
> - Store (`/store`): catalog of approved apps, search that ignores Vietnamese diacritics, filter by category, operating system, price, verified developer; the detail page shows data scopes with their purpose, license, privacy policy, change history; reviews only from people who installed the app, developer replies, abuse reports.
>
> - Developer Portal (`/developer`): individual or organization registration (requires a verified email and TOTP), Developer Agreement, domain verification via DNS TXT, teams and roles, client ID and redirect URIs, the `f-app.toml` manifest, package submission via the web or the `v-dev` CLI, code-signature checks, app submission from a GitHub or GitLab repository (each release becomes a version), aggregate metrics. V-Eco reviewers release versions to every user and roll an app back to an earlier version when needed.
> - Moderation: automated check queue (malware scanning with the V-Eco signature engine and ClamAV, code signature, architecture, packer), manual or automatic review rules, content policy (`/policy/content`), rejections that cite the clause and how to fix it, appeals, emergency takedown, 7-day rescan (both packages and library vulnerabilities in the submitted source; new vulnerabilities are reported to the developer and listed under "Review alerts" on the review queue page).
> - V-SDK for Rust, C (stable ABI), Python and TypeScript/Node.js: sign-in with the launcher's launch code or through the browser (PKCE), automatic token refresh, `/v1/me`, entitlement checks (`/v1/entitlements`), runtime error reporting, webhook signature verification. Apps that use a standard OIDC library do not need V-SDK. Unified error codes, listed at `/developer/docs`.
>
> - Build-to-order app requests (`/orders`): submit a request with files (up to 200 MB) and accept the app-building Terms of Service (draft), milestone-based quotes (deposit ≤ 30%, 7-day validity, counter-offers), each milestone delivered as a private app in VietLauncher, acceptance, free revisions, automatic acceptance after 14 days, messages with attachments, order cancellation, disputes, final delivery download once paid in full.
>
> - Payments through ZaloPay (sandbox): choose VietQR, ATM card, ZaloPay wallet or international card on the gateway's own page (V-Eco never receives card numbers), signed callbacks, active status queries after 15 minutes, no double charging, refunds (partial; from 10 million VND they need two approvers), invoices (draft, awaiting an e-invoicing provider), payment history, daily reconciliation.
>
> - Payments also through VNPAY (QR, ATM card, international card) and MoMo (wallet); e-invoicing through MISA meInvoice when configured (no test account yet).
> - Admin Console (`/admin`) with 5 roles, requiring a passkey or security key; notifications by email and through the notification center on the web and in VietLauncher, optional categories can be turned off, unsubscribing without signing in.
>
> - V-Coin wallet (top-up, withdrawal, buying apps, statistics), user roles with approval, software projects (work profiles, contracts, escrow), messaging between customers and developers (web, VietLauncher, phone).
> - Admin Console: a default administrator account is always present; every admin list has search, status and date-range filters, and sorting by time or sender, shared by the web, VietLauncher and the phone app.
> - App update notifications on the web, in VietLauncher and on the phone; VietLauncher updates itself through TUF.
> - Source scanning of sub-apps on submission and every 7 days (leaked secrets, suspicious code, library vulnerabilities via OSV.dev); outside apps are scanned explicitly before integration and rescanned weekly.
> - Apps integrated into the dev repository: BinhAI Office (web app), Mentor (web and desktop), VietPDF (Windows desktop).
> - VietLauncher for mobile (Flutter, Android and iOS) as a companion to the desktop version.
> - Desktop VietLauncher runs on Windows, macOS and Linux; on Linux, the sign-in is stored in Secret Service (GNOME Keyring, KWallet, KeePassXC) since 1.21.0.
> - Verification and notification emails can go to real inboxes over SMTP (for example Gmail) on a dev machine.
> - New look (1.20.0): a landing page on the web for visitors who are not signed in; VietLauncher defaults to the Elegant style, light theme and large grid tiles, with a "Your workspace" header showing installed apps and available updates; a shared teal palette across web, desktop and phone.
> - VietBuilder matches VietLauncher (1.22.0): light theme by default, the same palette, Elegant corners and V-Eco-coloured main buttons. VietBuilder uses the system font as VietLauncher does (Segoe UI on Windows), so Vietnamese letters with diacritics show in full, in one face; set `F_BUILDER_UI_FONT=<path to a .ttf>` to pick another font.
> - Sturdier payments and V-Coin (1.23.0): the payment history lists V-Coin top-ups; Finance records the outcome of refunds whose result is unknown; top-ups unpaid after 30 minutes are cancelled; buying an app takes the V-Coin and grants the licence in one transaction, and a short wallet reports how much is missing with a top-up link.
>
> Not yet available: a virtual machine for trial runs of apps, a sandbox environment, an email domain (SPF, DKIM, DMARC), test accounts for VNPAY, MoMo and MISA. Not yet usable by end users.

## Table of contents

- [Installing from a release](#installing-from-a-release)
  - [Windows](#windows) · [macOS](#macos) · [Linux](#linux) · [Phone](#phone)
  - [Running the V-Eco server from the package](#running-the-v-eco-server-from-the-package)
- [Running the system](#running-the-system)
  - [1. Prerequisites](#1-prerequisites)
  - [2. Start the infrastructure](#2-start-the-infrastructure)
  - [3. Run veco-server](#3-run-feco-server)
  - [4. Try the account features](#4-try-the-account-features)
  - [5. Try single sign-on with the sample app](#5-try-single-sign-on-with-the-sample-app)
  - [6. Try VietLauncher](#6-try-vietlauncher)
  - [7. Try the Developer Portal](#7-try-the-developer-portal)
  - [8. Write a sub-app with V-SDK](#8-write-a-sub-app-with-v-sdk)
  - [9. Try build-to-order requests](#9-try-build-to-order-requests)
  - [10. Try ZaloPay payments](#10-try-zalopay-payments)
  - [11. Try the Admin Console and notifications](#11-try-the-admin-console-and-notifications)
  - [12. Try the V-Coin wallet, roles and projects](#12-try-the-v-coin-wallet-roles-and-projects)
  - [13. Stop and wipe data](#13-stop-and-wipe-data)
- [Service addresses](#service-addresses)
- [Configuration](#configuration)
- [Testing](#testing)
- [Troubleshooting](#troubleshooting)
- [Requirements and design](#requirements-and-design)
- [Directory structure](#directory-structure)
- [License](#license)

## Installing from a release

Every release on [GitHub Releases](https://github.com/thanhlnt3/f-ecosystem-software/releases/latest) ships prebuilt packages for each operating system. You do not need Rust or the source code.

| File | Operating system | Contents |
|---|---|---|
| `feco-<version>-x86_64-pc-windows-msvc.zip` | Windows 10/11, x64 | VietLauncher, the server and tools (`bin/*.exe`), V-SDK, sample infrastructure configuration, documentation |
| `feco-<version>-aarch64-apple-darwin.zip` | macOS on Apple silicon (M1 or later) | Same as above, macOS build. There is no build for Intel Macs yet |
| `feco-<version>-x86_64-unknown-linux-gnu.zip` | Linux x64 (glibc) | Same as above, Linux build. VietLauncher needs Secret Service to store your sign-in (see [Linux](#linux)) |
| `feco-mobile-<version>.apk` | Android 10+ | VietLauncher for mobile, test build (see [Phone](#phone)) |
| `feco-mobile-<version>-ios-simulator.zip` | iOS Simulator on macOS | VietLauncher for mobile, for the iOS simulator |
| `mentor-<version>-windows-x64.zip` | Windows x64 | The Mentor desktop app, installed through VietLauncher |
| `SHA256SUMS.txt` | | SHA-256 checksums of every file |

Inside each desktop package:

| Folder | Contents |
|---|---|
| `bin/` | `feco-launcher` (VietLauncher), `veco-server` (the server), `veco-catalog` (catalog administration), `v-dev` (developer CLI), `veco-tuf` (TUF repository) |
| `sdk/` | V-SDK: C (header and prebuilt library), Python, TypeScript, Rust source |
| `infra/` | `docker-compose.yml` and the Kratos and Hydra configuration for running the infrastructure |
| `docs/`, `notices/`, `sbom/` | Integration guide, third-party licenses, SBOM (CycloneDX) |

The programs are not yet signed with an Authenticode certificate or an Apple Developer ID, so Windows and macOS warn on first launch, as described below. Verify the checksums before running anything, to make sure the package has not been tampered with.

### Download and verify

Download the files you need together with `SHA256SUMS.txt` into one folder, then check them. On Linux:

```bash
sha256sum --ignore-missing -c SHA256SUMS.txt
```

On macOS:

```bash
shasum -a 256 --ignore-missing -c SHA256SUMS.txt
```

On Windows (PowerShell), compare the printed hash with the matching line in `SHA256SUMS.txt`:

```powershell
Get-FileHash .\feco-1.20.0-x86_64-pc-windows-msvc.zip -Algorithm SHA256
```

Every file must report `OK` (Linux, macOS) or a matching hash (Windows). If it does not match, do not run that package.

### Connecting VietLauncher to an V-Eco server

VietLauncher needs to know which V-Eco server to connect to. The server administrator provides these values:

| Variable | Meaning |
|---|---|
| `FECO_LAUNCHER_SERVER` | Address of `veco-server`, for example `https://f-eco.example.com/` |
| `FECO_LAUNCHER_HYDRA` | Sign-in address (Hydra) |
| `FECO_LAUNCHER_CLIENT_ID` | VietLauncher's client ID |
| `FECO_LAUNCHER_TUF` | Address of the TUF repository holding the app packages |
| `FECO_LAUNCHER_TRUSTED_ROOT` | The trusted `root.json` of the TUF repository |

Every address must use HTTPS unless the server runs on this machine (`127.0.0.1`, `localhost`). For a dev server run from source on the same machine ([Running the system](#running-the-system)), `scripts/dev-launcher.sh env` prints the values. Also set `FECO_LAUNCHER_DEV=1` to use the default addresses `http://127.0.0.1:8080/` and `http://127.0.0.1:4444/`.

### Windows

1. Extract the package, for example to `C:\V-Eco`.
2. Open PowerShell, set the variables from the section above, then run VietLauncher:

   ```powershell
   cd C:\V-Eco\feco-1.20.0-x86_64-pc-windows-msvc
   $env:FECO_LAUNCHER_SERVER = "https://<veco-server>/"
   $env:FECO_LAUNCHER_HYDRA = "https://<feco-hydra>/"
   $env:FECO_LAUNCHER_CLIENT_ID = "<client-id>"
   $env:FECO_LAUNCHER_TUF = "https://<veco-tuf>/"
   $env:FECO_LAUNCHER_TRUSTED_ROOT = "C:\V-Eco\root.json"
   .\bin\vietlauncher.exe
   ```

3. If Windows shows "Windows protected your PC" (SmartScreen), click **More info**, then **Run anyway**. Only do this after the checksum matched.
4. Click **Sign in**: the browser opens the V-Eco sign-in page. Your sign-in is stored in Windows Credential Manager. Apps install into `%LOCALAPPDATA%\F-Eco\Launcher`, with no administrator rights needed.

### macOS

The package is for Macs with Apple silicon and runs from Terminal (there is no `.app` bundle yet).

```bash
cd ~/Downloads
unzip feco-1.20.0-aarch64-apple-darwin.zip
cd feco-1.20.0-aarch64-apple-darwin
xattr -dr com.apple.quarantine .
chmod +x bin/*
export FECO_LAUNCHER_SERVER=https://<veco-server>/
export FECO_LAUNCHER_HYDRA=https://<feco-hydra>/
export FECO_LAUNCHER_CLIENT_ID=<client-id>
export FECO_LAUNCHER_TUF=https://<veco-tuf>/
export FECO_LAUNCHER_TRUSTED_ROOT=$HOME/V-Eco/root.json
./bin/vietlauncher
```

- The `xattr` command removes the "downloaded from the Internet" mark. Without it, macOS refuses to open the program because the developer cannot be verified (the programs have no Apple Developer ID yet).
- On first sign-in, macOS may ask whether VietLauncher may use the Keychain: choose **Allow** or **Always Allow**. Apps install into `~/Library/Application Support/F-Eco/Launcher`.

### Linux

The Linux package is built on Ubuntu 26.04 (x64), so it needs a similarly recent glibc. On older distributions the programs may report a missing `GLIBC_2.xx`; in that case build from source ([Running the system](#running-the-system)).

```bash
unzip feco-1.20.0-x86_64-unknown-linux-gnu.zip
cd feco-1.20.0-x86_64-unknown-linux-gnu
chmod +x bin/*
```

On Linux, the package covers the following:
- **Server and tools** (`veco-server`, `veco-catalog`, `veco-tuf`, `v-dev`) work fully. See [Running the V-Eco server from the package](#running-the-v-eco-server-from-the-package).
- **V-SDK** works for sub-apps on Linux (`sdk/c/lib/libfsdk_c.so`, Python, TypeScript).
- **The V-Eco website and V-Store** work in a browser.
- **VietLauncher** (from 1.21.0) stores your sign-in in **Secret Service**, the common Linux secure store. GNOME Keyring (preinstalled on Ubuntu, Fedora…), KWallet (KDE Plasma 5.97 or later) and KeePassXC (with Secret Service enabled) all provide it. The store must be running and unlocked (it usually unlocks when you log in).
  - Machines without Secret Service (headless servers, minimal window managers): VietLauncher says to install one of the apps above, and never writes your sign-in to a plain file. Once installed, click **Sign in** again; no need to restart VietLauncher.
  - Missing fonts with Vietnamese diacritics: install DejaVu or Noto (`fonts-dejavu-core`, `fonts-noto-core`), or set `FECO_LAUNCHER_FONT` to a `.ttf` file.

  ```bash
  export FECO_LAUNCHER_SERVER=https://<veco-server>/
  export FECO_LAUNCHER_HYDRA=https://<feco-hydra>/
  export FECO_LAUNCHER_CLIENT_ID=<client-id>
  export FECO_LAUNCHER_TUF=https://<veco-tuf>/
  export FECO_LAUNCHER_TRUSTED_ROOT=$HOME/V-Eco/root.json
  ./bin/vietlauncher
  ```

  Sub-apps install into `~/.local/share/F-Eco/Launcher`. Desktop apps in the store mostly ship Windows builds today; web apps (Mentor, BinhAI Office) open in the browser.

### Running the V-Eco server from the package

The quickest way to try it on one machine (Windows, macOS or Linux) is to start the infrastructure with the bundled Docker setup, then run `veco-server` in `dev` mode:

```bash
docker compose -f infra/docker-compose.yml up -d --wait
FECO_ENV=dev ./bin/veco-server
```

On Windows (PowerShell):

```powershell
docker compose -f infra/docker-compose.yml up -d --wait
$env:FECO_ENV = "dev"; .\bin\veco-server.exe
```

- When you see `veco-server đang chạy`, open http://127.0.0.1:8080. Emails from the dev system land in Mailpit at http://127.0.0.1:8025.
- The password of the default administrator account (`admin@f-eco.local`) is generated into `.dev/admin-password`, under the folder you ran the command from.
- `dev` mode is for trying things out only. For a real deployment, set `FECO_ENV=production` and the required variables in [Configuration](#configuration).
- Stop and delete the trial data: `docker compose -f infra/docker-compose.yml down`.

For administration, use `veco-catalog` from `bin/` instead of `cargo run -p feco-server --bin veco-catalog --` in the sections below. Developers use `bin/f-dev` instead of `cargo run -p f-dev --`.

### Phone

The two mobile packages in a release are **test builds**, meant for a dev server running on your computer:

- **Android** (`feco-mobile-<version>.apk`): signed with a debug key, connects to `http://10.0.2.2:8080`, which is the computer running the Android emulator. Install it into the emulator with `adb install feco-mobile-1.20.0.apk`. On a real phone the app cannot reach a server yet; rebuild it with your server's `FECO_SERVER` and `FECO_ISSUER` (see [clients/feco-mobile/README.md](clients/feco-mobile/README.md)).
- **iOS** (`feco-mobile-<version>-ios-simulator.zip`): runs only in Xcode's iOS Simulator. Extract it, then run `xcrun simctl install booted Runner.app`. There is no package for a real iPhone yet (it needs signing with an Apple Developer account).

## Running the system

The system consists of `veco-server` (Rust, port 8080) and four infrastructure services: PostgreSQL (V-Eco data), Ory Kratos (accounts, passwords, sign-in sessions), Ory Hydra (OAuth 2.0/OIDC for sub-apps) and Mailpit (a fake mailbox for viewing email during development).

```text
 Browser ──► veco-server :8080 ──► Kratos :4433/:4434 ──► Mailpit :1025/:8025
     │                │
     │                ├──► Hydra :4445 (admin)
     │                └──► PostgreSQL :5432
     └──► Hydra :4444 (OAuth for sub-apps) ──► sub-app (e.g. feco-demo-app :9999)
```

### 1. Prerequisites

You need:

| Tool | Version | Notes |
|---|---|---|
| [Rust](https://rustup.rs) | 1.88 or later | Run `rustc --version` to check |
| Git | any | On Windows, use Git Bash for the bash commands below |
| **Option A:** [Docker](https://docs.docker.com/get-docker/) | Docker Compose v2 | Simplest: one command starts the whole infrastructure |
| **Option B:** native programs | PostgreSQL 17, [Ory Kratos v1.3.1](https://github.com/ory/kratos/releases/tag/v1.3.1), [Ory Hydra v2.3.0](https://github.com/ory/hydra/releases/tag/v2.3.0), [Mailpit](https://github.com/axllent/mailpit/releases), Python 3 | When Docker is not available. On Windows, download the `windows_sqlite_64bit` build of Kratos and Hydra |

Get the source code:

```bash
git clone https://github.com/thanhlnt3/f-ecosystem-software.git
cd f-ecosystem-software
```

### 2. Start the infrastructure

**Option A: Docker**

```bash
docker compose -f infra/docker-compose.yml up -d --wait
```

The command waits until PostgreSQL, Valkey, Mailpit, Kratos and Hydra are all ready. To check:

```bash
curl http://127.0.0.1:4433/health/ready   # Kratos: {"status":"ok"}
curl http://127.0.0.1:4444/health/ready   # Hydra:  {"status":"ok"}
```

**Option B: run natively, no Docker needed**

Open four terminal windows (Git Bash on Windows) in the project directory, each running one service. If the programs are not on your `PATH`, point to them through environment variables as in the example:

```bash
PG_BIN=/path/to/pgsql/bin scripts/dev-local.sh postgres     # creates the feco database on first run
MAILPIT_BIN=/path/to/mailpit scripts/dev-local.sh mailpit
KRATOS_BIN=/path/to/kratos scripts/dev-local.sh kratos
HYDRA_BIN=/path/to/hydra scripts/dev-local.sh hydra
```

`scripts/dev-local.sh` uses exactly the configuration in `infra/`, so behavior is identical to option A. Data lives in `infra/.data` (not committed): PostgreSQL in `infra/.data/pg`, Kratos and Hydra in `kratos.sqlite` and `hydra.sqlite`, so accounts and OAuth clients survive restarts. To run Kratos and Hydra in memory as before (every start is clean), set `FECO_DEV_MEMORY=1`.

### 3. Run veco-server

```bash
FECO_ENV=dev cargo run -p feco-server
```

On PowerShell:

```powershell
$env:FECO_ENV = "dev"; cargo run -p feco-server
```

The first build takes a few minutes. When you see the line `veco-server đang chạy` (veco-server is running), check:

```bash
curl http://127.0.0.1:8080/healthz
# {"status":"ok","environment":"dev","version":"1.27.1"}
```

In the `dev` environment, every address has a default value pointing to the infrastructure from step 2, and the database schema is created automatically at startup. See also the [Configuration](#configuration) section.

### 4. Try the account features

Open http://127.0.0.1:8080 in a browser. When you are not signed in, the home page is a landing page introducing Store, the Developer Portal and privacy, with **Sign up** and **Sign in** buttons. The UI follows the browser language; change it with the **VI · EN · FR · 日本語** button in the top-right corner. The **Appearance** (Giao diện) button next to it opens the customization page: style (Plain, Elegant, Parchment, Fresco, Starry night, Lotus pond, Cubist, Lily, Old quarter, Lacquer), light/dark theme, accent color, density, font size. Customizations are stored in the browser (cookie `feco_ui`).

1. **Sign up** at http://127.0.0.1:8080/registration. The password must be at least 10 characters long and must not appear in known data breaches, so for example `Password123!` will be rejected.
   - Choose a **Role**: General user (default), Individual customer, Business customer, Individual developer or Software company.
   - Business customers and Software companies must enter a legal name and a tax code (10 digits, for example `0312345678`).
   - Roles other than General user wait for a System administrator to approve or reject them at http://127.0.0.1:8080/admin/members. The request shows "Chosen at sign-up" and whether the email is verified. The result arrives by email; until then, the account is a General user.
2. **Verify your email**: open Mailpit at http://127.0.0.1:8025. By default all emails from the dev system are kept here and never sent out. Open the email "Xác minh email tài khoản V-Eco" (Verify your V-Eco account email) and click the link. To deliver emails to a real inbox (for example Gmail), see [Sending email to real inboxes](#sending-email-to-real-inboxes).
3. **Sign in** at http://127.0.0.1:8080/login. The home page is the **profile page**: name, email and verification status, role, join date; stat cards (connected apps, devices, orders, unread notifications); shortcuts to security (including two-factor status), privacy, shopping, and role-based tools.
4. **Settings** at http://127.0.0.1:8080/settings:
   - edit your profile (name, photo, phone number, invoicing details), change your password;
   - enable an **authenticator app (TOTP)**: scan the QR code with Google Authenticator, Microsoft Authenticator or a similar app, then enter the 6-digit code;
   - generate **recovery codes** and save them. From your next sign-in on, you must enter a TOTP code or a recovery code.
5. **Signed-in devices** at http://127.0.0.1:8080/sessions: sign in with a second browser to see two devices, then try "Sign out this device".
6. **Forgot password** at http://127.0.0.1:8080/recovery: a 6-digit recovery code is sent to Mailpit.
7. **New-device alert**: sign in with a different browser (a different browser or operating system) to receive the email "Đăng nhập từ thiết bị mới" (New sign-in to your V-Eco account) in Mailpit. The "This wasn't me" link in the email signs out all devices.
8. **Password-guessing protection**: enter a wrong password 5 times in a row. Each failure is slowed down progressively, and from the 5th failure an "I am not a robot" box appears (a test challenge, available only in dev). The account owner receives a warning email in Mailpit.
9. **Data export** at http://127.0.0.1:8080/account/export: a link to download a ZIP file is sent to Mailpit.
10. **Delete account** at http://127.0.0.1:8080/account/delete: the account waits 30 days before deletion; sign in again during that time to cancel.
11. **Sign in with Google or GitHub**: the buttons appear on the sign-in and sign-up pages once the providers are configured (Configuration section).
    - A new account gets the email verified by the provider. An email the provider has not verified is not used.
    - If the email matches an existing account, V-Eco asks you to sign in with the old password once to link them.
    - **Gmail everywhere**: VietLauncher (desktop) and the mobile app sign in through this same web page (in the system browser), so the "Sign in with Google" button appears on the web, desktop and mobile at once. To turn it on for the dev machine:
      1. In Google Cloud Console (APIs & Services > Credentials), create an OAuth client of type **Web application** and add the authorized redirect URI `http://127.0.0.1:4433/self-service/methods/oidc/callback/google` (production: `https://<Kratos public address>/self-service/methods/oidc/callback/google`).
      2. Save the client ID in `.dev/google-oidc-client-id` and the secret in `.dev/google-oidc-client-secret` (never committed), or set `FECO_GOOGLE_CLIENT_ID` and `FECO_GOOGLE_CLIENT_SECRET`.
      3. Restart Kratos (`scripts/dev-local.sh kratos`): the script writes `infra/.data/kratos.google.local.yml` (`scripts/kratos-google-config.py`) and prints "Đăng nhập bằng Google: đã bật".
12. **Refresh token reuse alert**: when an old refresh token of VietLauncher or a child app is used again, that session is signed out and you get the email "Your … session may have been copied" with the device and IP.

### 5. Try single sign-on with the sample app

`tools/feco-demo-app` is a sample sub-app. It registers itself with Hydra (declaring the `profile` scope as required; `email`, `locale`, `phone` as optional), starts an OAuth 2.0 flow with PKCE, receives the result at `http://127.0.0.1:9999/cb`, then calls `GET /v1/me`.

```bash
cargo run -p feco-demo-app
```

1. The app prints a `client_id` and an address starting with `http://127.0.0.1:4444/oauth2/auth?...`. Open that address in a browser.
2. If you are not yet signed in to V-Eco, you are taken to the sign-in page, then automatically returned to the flow.
3. The **consent screen** shows the app name, the developer, and each type of data with its purpose. "Display name and avatar" is required; email is optional and unchecked by default. Choose as you like, then click **Allow** (or **Deny**).
4. Back in the terminal: the app prints the granted scopes and the `/v1/me` result, for example:

   ```json
   {
     "email": "ban@example.com",
     "email_verified": true,
     "name": "Lan",
     "picture": null,
     "sub": "PYUOrskLAhLL-pdLQKJqyUHw8B719Zbi7--ZuwdfaSw"
   }
   ```

   `sub` is an identifier specific to this app: each app receives a different value for the same person. If you did not allow email, the result has no `email`.
5. Open http://127.0.0.1:8080/apps to see "Demo App" under **Connected apps**, with the data granted and the most recent access. Click **Revoke access**: the app's tokens become invalid immediately, and the app has to ask again next time.

Run again with the same app (this time the already granted scopes are not asked again):

```bash
cargo run -p feco-demo-app -- --client-id <client_id printed last time>
cargo run -p feco-demo-app -- --client-id <client_id> --scope "openid profile phone"   # request an additional scope
```

### 6. Try VietLauncher

VietLauncher (`clients/feco-launcher`) is a desktop application. The dev build reads its catalog from a local
TUF repository that the script below sets up. Apps are added to the repository with `scripts/dev-apps.sh`: Mentor,
BinhAI Office, VietPDF (steps 16–18) or open-source apps from GitHub (step 9). Demo App is no longer in the
app repository; it is used only to try single sign-on in step 5.

1. Preparation (Hydra must be running). The script creates the keys and the TUF repository in `.dev/` (not committed), registers
   the OAuth clients of the launcher, of Demo App and of the V-SDK sample app in Hydra, then prints the environment
   variables you need. A dev environment from version 1.x that still has Demo App in the repository can remove it with
   `scripts/dev-launcher.sh remove-demo`.

   ```bash
   scripts/dev-launcher.sh setup
   ```

Installing apps needs sign-in. Before downloading a package, the launcher asks the server for an install license for this computer (paid apps must be bought first). The license is kept in `state.json` and bound to the computer ID from the operating system (Windows `MachineGuid`, Linux `/etc/machine-id`, macOS `IOPlatformUUID`, hashed), so an install folder copied to another computer shows "This install doesn't belong to this computer" with a **Reinstall** button. Existing installs are activated automatically at the first sign-in.

2. Run `veco-server` again (step 3) with the `FECO_LAUNCHER_CLIENT_ID` that the script printed. This variable enables launch
   codes and lets the launcher sign in without a consent screen (the launcher is a platform app).
3. Run the launcher with the two variables the script printed:

   ```bash
   export FECO_LAUNCHER_CLIENT_ID=<launcher client_id>
   export FECO_LAUNCHER_TUF=<path to .dev/tuf/repo>
   cargo run -p feco-launcher
   ```

4. Click **Sign in**: the default browser opens the V-Eco sign-in page, after which the launcher shows your name.
   The refresh token is stored in Windows Credential Manager (macOS: Keychain), so you stay signed in
   after closing and reopening the launcher or restarting the machine.
5. Add apps to the repository (for example VietPDF, step 18), click **Sync** (Đồng bộ), then go to the **Store** page
   (left sidebar) → **Install** VietPDF. The confirmation dialog contains the line "This app runs with the same
   permissions as any other application on your machine". The package is checked for signature and SHA-256 through TUF and then installed to
   `%LOCALAPPDATA%\F-Eco\Launcher\apps` (macOS: `~/Library/Application Support/F-Eco/Launcher`).
6. On the **Library** page → **Open** VietPDF. For apps that use V-SDK, the launcher requests a one-time launch code (valid
   for 60 seconds) and then runs the app; the app exchanges the code for a token and needs no password. The first time,
   if you have not yet allowed the app to read your profile, V-SDK opens the browser to ask.
7. Try update and rollback. TUF metadata expires after 1 hour:

   ```bash
   scripts/dev-launcher.sh refresh   # the TUF timestamp expires after 1 hour: run again when the launcher reports expired metadata
   ```

   Try VietLauncher self-update: raise the version above the running one, then sign the new version into the dev repository. The older VietLauncher downloads it after the next sync, shows a **Restart to update** button, and installs the new version on restart.

   ```bash
   scripts/dev-launcher.sh publish-self   # builds the release, package VietLauncher-<version>-<platform>.zip, app id feco-launcher
   ```

   `publish-self` builds the release itself with the dev machine's settings built in (server `127.0.0.1:8080`, Hydra `127.0.0.1:4444`, the client ID in `.dev/launcher-client-id`, the dev repository's `root.json`), so the file downloaded from the dev machine's `/download` page runs as soon as it is unzipped, without environment variables. A signed version cannot be signed again under the same name: sign a fix as a new version, for example `publish-self 1.26.0-1`.

   Click **Sync** to make the launcher sync right away (normally it syncs every hour). **Roll back** (Quay lại) restores the previous version
   without downloading it again. **Uninstall** asks whether to delete local data (kept by default) and reminds you that data permissions
   can only be revoked on the Connected apps page.
8. Disconnect the network (or stop serving the repository directory) and reopen the launcher: the Library can still open installed apps, and the
   sidebar shows "Offline".
9. Add open-source apps from GitHub with `scripts/dev-apps.sh github` (it builds the exact tag or commit, packages it
   with the original license and signs it into the dev repository). Step-by-step instructions are in
   [docs/en/github-apps.md](docs/en/github-apps.md). Terminal apps open in their own console window.
10. The launcher UI (hover over an icon to see its tooltip):
    - the **Grid** / **List** icons at the right of the toolbar; in grid mode all tiles have the same size;
    - the search box (diacritic-insensitive, for example "doc pdf"), the category filter and the sort order (name, recently
      opened, recently installed, category, size);
    - **Settings** (the gear icon in the sidebar) opens in its own window: light, dark or system theme; accent color; font size 80–150%; default
      layout; grid tile size; start page; short descriptions; compact mode; restore defaults.
    - defaults (since 1.20.0): Elegant style, light theme, large grid tiles, a 1280 × 800 window.
      The Library page opens with a "Your workspace" header showing a greeting, installed apps and available updates.

    All choices are saved in `%LOCALAPPDATA%\F-Eco\Launcher\settings.json` and take effect immediately.
11. Click an app to open its detail page in its own window (one window per app, up to 6; clicking again brings that window to the front): introduction, features, what's new, an info table, the buttons
    Install, Open, Uninstall, Source code, Website. The **‹ Previous** / **Next ›** buttons (or the left and right arrow keys)
    switch to the neighboring app in the order currently displayed; **Esc** returns to the list.
12. **Language and style**: Settings → Appearance. Choose "English", "Français" or "日本語" to
    change the language immediately. Click a preview tile to change the style: Plain (Chân phương), Elegant, Parchment, Fresco,
    Starry night, Lotus pond, Cubist, Lily, Old quarter, Lacquer. The last eight styles use their own color palettes, so the
    theme and accent color controls are disabled.
13. **Role**: below the user name in the sidebar is the platform role (App user, Developer or
    Administrator). Developers get a **Developer portal** button; Administrators additionally get
    **Admin console**. Change the role at `/admin/members` (System administrator) or with
    `veco-catalog role-set <email> developer "<reason>"`.
14. **Collapsed sidebar**: click the button next to the logo (or press Ctrl+B) to show only icons
    in the sidebar. Hover an icon to see its name; unread notifications and available updates show
    as badges. The launcher remembers your choice; windows narrower than 840 px collapse the
    sidebar automatically.
15. **Mobile VietLauncher** (`clients/feco-mobile`, Flutter): a companion app for Android 10+ and iOS 18+.
    - Five tabs: My apps, Store (open web apps, browse desktop apps), Wallet (buy apps), Notifications, Account.
    - Sign in with your V-Eco account through the system browser.
    - `scripts/dev-launcher.sh setup` creates the mobile OAuth client. Run `veco-server` with the `FECO_MOBILE_CLIENT_ID` the script prints, then run the app on an Android emulator:

    ```bash
    cd clients/feco-mobile && flutter run --dart-define=FECO_CLIENT_ID=$(cat ../../.dev/mobile-client-id)
    ```

    Add `--dart-define=FECO_DEMO=true` to try it with sample data and no server. Details in [clients/feco-mobile/README.md](clients/feco-mobile/README.md).
16. **Mentor**: a learning app for students and teachers. The web app (0.2.2) signs in with your V-Eco account; the Windows desktop app (0.2.4, since V-Eco 1.21.0) is the author's self-contained package and uses a Mentor account created on the machine.

    ```bash
    scripts/dev-apps.sh mentor
    ```

    - The command creates a server-side OAuth client, signs Mentor's web target and writes the catalog.
    - To add the 0.2.4 desktop app, fetch the pinned package (scans the source, downloads, checks SHA-256), then sign it into the dev repository. The package starts its own bundled gateway, so no separate gateway is needed:

      ```bash
      integrations/mentor/fetch-desktop.sh ~/.feco-dev-ext/mentor-desktop
      MENTOR_DESKTOP_ZIP=~/.feco-dev-ext/mentor-desktop/mentor-0.2.4-windows-x64.zip MENTOR_DESKTOP_VERSION=0.2.4 MENTOR_SKIP_WEB=1 scripts/dev-apps.sh mentor
      ```

      This package is not Authenticode-signed yet and does not sign in with V-Eco; see [integrations/mentor/README.md](integrations/mentor/README.md) and [SCAN.md](integrations/mentor/SCAN.md).
    - Run the Mentor gateway (port 8100) and web app (port 5173) with the patches from the Mentor-VEco repo (`E:\F-Eco\Mentor-VEco`, see its README), with the `FECO_*` variables the command prints.
    - In the launcher: **Sync**, Store → Mentor → **Add** → **Open**. Or open `http://localhost:5173` and click "Sign in with V-Eco".
    - Web app: on first V-Eco sign-in Mentor creates a student account; a Mentor admin promotes teachers. Desktop app: on first launch, click "Create account" and pick student or teacher.
    - Before integrating an outside app, scan its repository at the exact commit you will use. Reports go to `.dev/scans/`; reviewed findings are recorded in `integrations/<app>/scan-allow.toml` and summarized in `integrations/<app>/SCAN.md`:

      ```bash
      scripts/scan-integration.sh katD2707/agent-mentor-maximum-experience "$(cat integrations/mentor/MENTOR_COMMIT)" integrations/mentor/scan-allow.toml
      ```
17. **BinhAI Office web app** (temporarily hidden; run `veco-server` with `FECO_HIDDEN_APPS=none` to see it in the Store): a prototype "AI office" with 18 agents and a 3D office, running entirely in the browser with no sign-in. V-Eco builds the app from the scanned source, then compares it with the author's prebuilt copy:

    ```bash
    integrations/binhai-office/build.sh ~/.feco-dev-ext/binhai-office/site --verify-dist
    python -m http.server 5180 --bind 127.0.0.1 --directory ~/.feco-dev-ext/binhai-office/site
    scripts/dev-apps.sh binhai
    ```

    Click **Sync**, then in the Store choose BinhAI Office → **Add** → **Open**. The security scan results are in [integrations/binhai-office/SCAN.md](integrations/binhai-office/SCAN.md).
18. **VietPDF desktop app** (Windows x64, QACI Institute): views, edits and signs Vietnamese PDFs offline; Vietnamese search that ignores diacritics. V-Eco builds the package from the scanned source (Qaci-Vietsoft/VietPDF, built from pdfcraft), with craft-fonts at a pinned commit. VietPDF replaces VPdf (change `replace-vpdf-with-vietpdf`):

    ```bash
    integrations/vietpdf/build.sh ~/.feco-dev-ext/vietpdf/pkg
    scripts/dev-apps.sh vietpdf
    ```

    Click **Sync**, then in the Store choose VietPDF → **Install** → **Open**. Security scan and licenses: [integrations/vietpdf/SCAN.md](integrations/vietpdf/SCAN.md), [integrations/vietpdf/NOTICE.md](integrations/vietpdf/NOTICE.md). On Windows, if the user folder name contains `'` or a space, set `FECO_EXT_DIR=D:/...` (see [integrations/vietpdf/README.md](integrations/vietpdf/README.md)).
19. **Messages**: the sidebar has a "Messages" item with the unread count (refreshed every 60 seconds). The Messages page lists conversations and shows the thread; type and click **Send** or press Ctrl+Enter. While a conversation is open, the launcher checks for new messages every 5 seconds. Attachments are sent on the web only; scanned, clean files open in the browser. The mobile VietLauncher has a "Messages" tab (six tabs).
20. **Other VietSoft apps** (Windows x64, QACI Institute): V-Eco builds them from source at the commit pinned in `integrations/<app>/README.md`; shared helpers live in `integrations/lib.sh`. VietMail is the exception: it uses the author's release ZIP unchanged, with its SHA-256 pinned in `integrations/vietmail/DESKTOP_PACKAGE` (PR #5), and has macOS and Linux packages too; V-Eco does not build VietMail:

    | App | What it does | License | V-Eco sign-in |
    |---|---|---|---|
    | VietCalendar | Work calendar, Vietnamese lunar calendar, meeting invitations | MIT | not yet |
    | VietSlide | Write and present .pptx slide decks | MIT OR Apache-2.0 | not yet |
    | VietMail | Desktop email: Gmail, IMAP/SMTP, JMAP | Proprietary | yes |
    | VietMeet | Online meetings (PoC, needs a LiveKit server) | none yet | not yet |
    | VietNotion | Notes and knowledge workspace (opens the web app, needs WebView2) | MIT | not yet |
    | VietCell | Spreadsheet compatible with Excel | MIT OR Apache-2.0 | not yet |
    | VietWord | .docx word processor | none yet | not yet |

    ```bash
    integrations/vietslide/build.sh && scripts/dev-apps.sh vietslide    # likewise: vietnotion, vietword, vietcalendar
    scripts/dev-apps.sh vietmail    # scan the source, download the Windows, macOS and Linux ZIPs, check SHA-256, sign them as is
    RUSTUP_TOOLCHAIN=1.100.1 integrations/vietcell/build.sh && scripts/dev-apps.sh vietcell
    ```

    VietCell needs Rust 1.100 (`rustup toolchain install 1.100.1 --profile minimal`). VietMeet builds with LiveKit's prebuilt libwebrtc (`VIETMEET_ALLOW_PREBUILT_WEBRTC=1`), which statically links LGPL FFmpeg under an approved exception; publish with `VIETMEET_ALLOW_LGPL_FFMPEG=1 scripts/dev-apps.sh vietmeet` (QUESTIONS.md 193). VietMeet needs its own server (api-rs, PostgreSQL, LiveKit) for real meetings. VietBrowser is not integrated: it has only a test installer, no portable package VietLauncher can run (QUESTIONS.md 185).

Launcher variables: `FECO_LAUNCHER_SERVER` (default `http://127.0.0.1:8080/` in debug builds only; required in release builds unless `FECO_LAUNCHER_DEV=1`), `FECO_LAUNCHER_HYDRA`
(`http://127.0.0.1:4444/`, same rule), `FECO_LAUNCHER_DATA_DIR` (data directory), `FECO_LAUNCHER_TRUSTED_ROOT`
(the trusted root.json; by default `metadata/1.root.json` of the local repository), `FECO_LAUNCHER_FONT` (a `.ttf`
font if the machine has no Segoe UI/Arial). Outside dev, the addresses must be HTTPS.

Store: `scripts/dev-apps.sh` also puts the apps into the catalog; see them at
http://127.0.0.1:8080/store. After installing an app with the launcher (signed in), you can write a
review on its detail page. Until the Developer Portal and Admin Console exist (groups 8 and 14), manage the
catalog with the command-line tool (it reads the same configuration as `veco-server`):

```bash
cargo run -p feco-server --bin veco-catalog -- add-app docs/catalog-app.example.json
cargo run -p feco-server --bin veco-catalog -- release <app> <version> windows-x64 <size in bytes> <TUF target name> "<changes>"
cargo run -p feco-server --bin veco-catalog -- set-screenshots --app <app> shots.json  # replace only the screenshots
cargo run -p feco-server --bin veco-catalog -- remove <app> "<reason>"           # remove from the catalog
cargo run -p feco-server --bin veco-catalog -- reports                          # abuse report queue
cargo run -p feco-server --bin veco-catalog -- resolve <id> upheld "<note>"  # resolve, and email the reporter
```

### 7. Try the Developer Portal

1. Sign in at http://127.0.0.1:8080, verify your email (the link is in Mailpit), then go to **Account
   settings** to enable an authenticator app (TOTP). The portal requires both before it lets you register.
2. Open http://127.0.0.1:8080/developer, register as an **Individual** or an **Organization** and tick to accept the Developer
   Agreement. An organization is issued a DNS TXT record to verify its domain; the dev build has
   no real DNS, so this step is skipped (apps can still be released, they just lack the "Verified" badge).
3. **Create the app**: with no apps yet, `/developer` offers **From a Git repo** (the **Link a repo** button, see
   step 6) or **Upload yourself** (the **Create app** button). The create dialog only needs the ID and name; the type
   (desktop: a public client using PKCE; with its own server: has a client secret, shown once and rotatable) and
   redirect URIs are under "Sign-in settings (optional)". A desktop app with no redirect URI gets
   `http://127.0.0.1/callback`. The app page shows the client ID.
4. **Create a token** for `v-dev` under "Command-line tool (v-dev)" (shown once), write `f-app.toml` (a template is at
   http://127.0.0.1:8080/developer/docs), then submit a version:

   ```bash
   cargo run -p f-dev -- validate --manifest f-app.toml
   FDEV_TOKEN=fdev_... cargo run -p f-dev -- publish --manifest f-app.toml --package dist/
   ```

   The command prints "Pending review" and the version ID. A Windows package with an executable that is not Authenticode-signed is rejected;
   a macOS package must be signed with a Developer ID and have the notarization ticket attached. A Linux package (`linux-x64`, `linux-arm64`)
   needs no signature, but the executable must be an ELF file for the declared architecture. You can also submit through the app page (paste the
   manifest, upload a `.zip` file for each platform, click **Submit for review**).
5. Moderation. `veco-server` runs the automated check queue every 10 seconds (it can also be run manually with
   `scan`). An app's first version, or a version that, compared with the last approved version, adds scopes or
   system permissions, changes `terminal` or changes an entry file, goes into the manual review queue; other
   versions that pass the checks are approved automatically. Reviewers work in the Admin Console
   (`/admin/reviews`), or use `veco-catalog`:

   ```bash
   cargo run -p feco-server --bin veco-catalog -- scan                     # run the queue, schedule a 7-day rescan
   cargo run -p feco-server --bin veco-catalog -- queue                    # manual review queue
   cargo run -p feco-server --bin veco-catalog -- approve <app> <version> "Passed"
   cargo run -p feco-server --bin veco-catalog -- reject <app> <version> brand_impersonation "<note>"
   cargo run -p feco-server --bin veco-catalog -- appeals                  # open appeals
   cargo run -p feco-server --bin veco-catalog -- appeal <app> <version> overturn "<note>"
   cargo run -p feco-server --bin veco-catalog -- emergency <app> all "<reason>"   # emergency takedown
   cargo run -p feco-server --bin veco-catalog -- alerts                   # malware alerts, late detections
   ```

   For the clause used on rejection, see http://127.0.0.1:8080/policy/content. The developer receives an
   email (Mailpit) stating the clause and how to fix it, and clicks **Appeal** on the app page (once per
   rejection). Without ClamAV only the V-Eco signature engine runs (enough to try with an EICAR sample).

   **Source code scan.** A version that comes with source code is scanned after its packages pass:
   - `critical` findings get the version rejected: secrets in the code, such as a private key or a token
     (only `medium` inside test folders), and malicious code such as crypto mining, keyboard hooks, turning
     off Defender, or reading browser passwords and sending them out;
   - source that can't be scanned (private repository, missing commit, over 200 MB, broken zip) is also rejected;
   - `high` findings send it to manual review: libraries with a HIGH or CRITICAL vulnerability on OSV.dev,
     suspicious code such as download-and-run, a license that differs from `f-app.toml`; OSV.dev not
     answering also sends it to manual review;
   - the report shows on the app page and the review page.

   Attach the source in one of three ways: upload `source.zip` or enter a GitHub repository and commit on the app page; declare `[source]` in `f-app.toml`; or use `--source`:

   ```bash
   FDEV_TOKEN=fdev_... cargo run -p f-dev -- publish --manifest f-app.toml --package dist/ --source .
   ```

   `v-dev` leaves out `.git`, `target`, `node_modules` and real `.env` files when it packs the source.

6. Developers don't release versions themselves. A version that passes review goes to the
   **Ready to release** queue on `/admin/reviews`, and a reviewer (App reviewer role, not a member
   of the app's developer account) clicks **Release**. The version reaches every user: V-Store shows
   it, every launcher with the app installed gets the update, and the developer gets an email. The
   scopes and purposes on the consent screen come from the manifest. If a version is broken, the
   reviewer opens the app page `/admin/apps/<app>` and clicks **Roll back to the previous version**
   (or picks a version), with a reason: newer versions become "Withdrawn", and launchers move users
   to the target version at their next update check.

   **Submit an app from a repository.** On `/developer`, click **Link a repo**, paste a GitHub or
   GitLab repository URL, the target branch, the release file name pattern (for
   example `{app}-{version}-{platform}.zip`), a read-only token if the repository is private, and
   the packages for the first version. After that, each release named after a version (for example
   `v1.3.0`) becomes a new version and goes through the same review. How to create the token and set
   up the webhook: see http://127.0.0.1:8080/developer/docs#repo.
7. For the launcher to be able to install the version you just released, run `veco-server` with the dev TUF repository so that the server signs the package
   on release (the path is created by `scripts/dev-launcher.sh setup`):

   ```bash
   export FECO_TUF_REPO=.dev/tuf/repo
   export FECO_TUF_SIGN_KEYS=.dev/tuf/keys/targets.pk8,.dev/tuf/keys/snapshot.pk8,.dev/tuf/keys/timestamp.pk8
   ```

8. **Integration proposals** (change `integration-proposals`, version 1.25.0): a company or developer
   without an app on V-Eco submits a proposal at `/developer/integrations` (the "Integration proposals"
   link on `/developer`; needs the Developer role or higher in a developer account). The source is a
   public repo on `github.com` or `gitlab.com` with a full 40-character commit, or a zip file of up to
   200 MB. The server scans it (leaked secrets, vulnerable libraries via OSV.dev, suspicious code),
   compares the declared licence with the `LICENSE` file (GPL, AGPL and SSPL are blocked), and checks
   the app ID and name (names that impersonate the V-Eco brand are blocked). Admins with the
   **Integration reviewer** role see the queue at `/admin/integrations`, rescan, add internal notes,
   request changes or reject with a reason; approval needs no remaining blocking violation, a reason
   for every high finding and all four manual checks. On approval the app is created in the proposing
   account's Developer Portal. A reviewer who is a member of the proposing account cannot decide.

### 8. Write a sub-app with V-SDK

V-SDK (`sdk/`, licensed MIT OR Apache-2.0) wraps sign-in and the API for sub-apps. When VietLauncher opens an
app, it passes `FECO_LAUNCH_CODE`, `FECO_CLIENT_ID`, `FECO_ISSUER_URL` and `FECO_SERVER_URL`; V-SDK
exchanges the launch code for a token. When the user opens the app directly, V-SDK opens the browser to sign in with
PKCE and receives the result at a loopback address (by default `http://127.0.0.1:47280/callback`, changed with
`FSDK_REDIRECT_URI`; this address must be in the app's redirect list). The default scope is
`openid offline_access profile`; add `purchases` to read entitlements (`FSDK_SCOPES`).

```rust
let config = fsdk::Config::from_env()?;           // or fsdk::Config::new(client_id, issuer, server)
let session = fsdk::session(&config).await?;      // launcher if there is a launch code, otherwise the browser
let me = session.me().await?;                     // only the fields in the consented scopes
let owner = session.entitlements().await?.iter().any(|e| e.kind == "owner");
```

| Language | Directory | Sample |
|---|---|---|
| Rust | `sdk/rust` (crate `fsdk`) | `fsdk::session_from_launcher()`, `fsdk::login_with_browser()` |
| C | `sdk/c` (library `fsdk_c`, header `sdk/c/include/fsdk.h`) | `sdk/c/examples/login.c` |
| Python ≥ 3.9 | `sdk/python` (package `fsdk`, calls the C library through `ctypes`) | `sdk/python/examples/login.py` |
| TypeScript, Node.js ≥ 22.6 | `sdk/typescript` (package `@f-eco/sdk`, written purely on top of OIDC) | `sdk/typescript/examples/login.ts` |

Run the samples. `scripts/dev-launcher.sh setup` (step 6) has already created the app "QuanLyKho (app mẫu
V-SDK)" (the V-SDK sample app) in Hydra; `scripts/dev-launcher.sh env` prints the variables to set:

```bash
cargo build -p fsdk-c
eval "$(scripts/dev-launcher.sh env | sed -n '/App mẫu V-SDK/,$p')"     # sets FECO_CLIENT_ID, FECO_ISSUER_URL, ...
FSDK_LIBRARY=target/debug/libfsdk_c.so python sdk/python/examples/login.py   # Windows: fsdk_c.dll, macOS: libfsdk_c.dylib
node sdk/typescript/examples/login.ts
```

The first time, the app opens the browser for you to sign in and consent to "QuanLyKho" seeing your name and entitlements;
the terminal prints `/v1/me` (with the app's own `sub`, no email) and `"entitlements": []`. Grant the
`owner` entitlement and run again to see it:

```bash
cargo run -p feco-server --bin veco-catalog -- grant "$FECO_CLIENT_ID" <your email> owner custom-build:DEMO-1
```

To integrate without V-SDK: use any standard OIDC library pointed at
`http://127.0.0.1:4444/.well-known/openid-configuration` (for example Authlib:
`examples/standard-oidc/authlib_login.py`). To receive the events `user.revoked`, `user.deleted`,
`app.version.revoked`, `entitlement.changed`: enter the webhook address on the app page in the developer
portal, store the signing key (shown once) and verify the signature with `fsdk::verify_webhook` (or `verify_webhook`
in the Python version, `verifyWebhook` in the TypeScript version). The list of error codes and the API versioning policy:
http://127.0.0.1:8080/developer/docs.

Delivering a milestone of a build-to-order request (step 9) automatically grants the `license` entitlement to the customer. Until payments exist (group 13), other entitlements are granted by hand:

```bash
cargo run -p feco-server --bin veco-catalog -- grant <app or client ID> <email> owner custom-build:<order ID>
cargo run -p feco-server --bin veco-catalog -- ungrant <app or client ID> <email> owner
```

#### AI for sub-apps

> Local AI is temporarily hidden (`FECO_LOCAL_AI=false`, the default): every account uses cloud AI and
> there is no "On this computer" choice. To try what follows, run `veco-server` with `FECO_LOCAL_AI=true`.

Every sub-app asks the same open-weight AI model (Qwen3.5 9B) through V-SDK (`fsdk::ai`, `fsdk.ai`,
`ai`, `fsdk_ai_new`), using the OpenAI `chat/completions` protocol; questions never go to an outside
AI service (integration guide, section 6.1). Users choose where the model runs; the choice is saved
in their account and applies on the web, in VietLauncher and in the mobile app:

- **Cloud (default once signed in)**: V-Eco's `POST /v1/ai/chat/completions` (scope `ai`), forwarded
  to the inference server at `FECO_AI_UPSTREAM`. System admins turn it on or off and see usage per app
  at `/admin/ai`.
- **On this computer**: install "Local AI" from the Store (package `veco-local-ai`: llama.cpp's
  `llama-server` built from source plus the model, needs 12 GB of RAM). VietLauncher runs the model
  when an app needs it, stops it after 10 idle minutes, and gives each app launch its own
  `FECO_AI_URL` and `FECO_AI_KEY`. Questions never leave the computer; the server does not answer
  instead (`409 ai_local_only`), so apps on the web and on phones cannot use AI with this choice.
- **Choosing a model**: the "Local AI" package includes Qwen3.5 9B (Apache-2.0). Other open-weight
  models are separate Store packages, downloaded only when needed: Qwen3.5 4B (Apache-2.0, needs 8 GB
  of RAM) and Ministral 3 8B (Apache-2.0, needs 12 GB of RAM). In **Settings → AI for apps**, set
  **Model** to "Automatic (by hardware)" (the largest model the computer can run) or pick an
  installed model; models the computer lacks the RAM or GPU for cannot be picked. A new model is
  used from the next question.

Choose at `/account/ai` on the web, in VietLauncher under Settings > AI for apps, or on the Account tab
of the mobile app. VietLauncher tells desktop apps the choice through `FECO_AI_MODE` (`cloud` or
`local`).

The runtime, the model and the build scripts live in a separate **VietAI** repository at
`E:\F-Eco\VietAI` (like VietShield), so the 5.3 GB model is not on the system drive. Build, package and
sign into the dev store:

```bash
cd /e/F-Eco/VietAI && scripts/build.sh && scripts/package.sh     # runtime/ and dist/0.1.0/
cd - && scripts/dev-apps.sh local-ai                               # reads E:/F-Eco/VietAI/dist/0.1.0 (VIETAI_DIR)
FSDK_LIBRARY=target/debug/fsdk_c.dll python sdk/python/examples/ask_ai.py "What is the capital of Vietnam?"
```

Cloud AI uses the same runtime and the same model: run `scripts/serve-cloud.sh` in VietAI (port 8181,
key in `.secrets/upstream-key`), then set `FECO_AI_UPSTREAM=http://127.0.0.1:8181/v1/`,
`FECO_AI_UPSTREAM_KEY` to the key file's content and `FECO_AI_MODEL=qwen3.5-9b` for `veco-server`.

### 9. Try build-to-order requests

1. Sign in with an account whose email is verified, and open http://127.0.0.1:8080/orders (or the "App build orders" link on the home page). Fill in the request, attach the spec (up to 200 MB in total), read and accept the app-building Terms of Service (http://127.0.0.1:8080/policy/custom-build), and click **Submit request**. Mailpit receives a confirmation email with the order ID (`DH-000001`), and the recipients in `FECO_ADMIN_EMAILS` receive the quoting task.
2. Play the V-Eco team with `veco-catalog` (the assignee's name comes from `FECO_REVIEWER`):

   ```bash
   cargo run -p feco-server --bin veco-catalog -- orders submitted                 # orders awaiting a quote
   cargo run -p feco-server --bin veco-catalog -- order-quote DH-000001 docs/order-quote.example.json
   ```

3. On the order page, review the quote (scope, exclusions, source code ownership, milestones), and click **Accept quote** or **Request changes**. Accepting creates a payment request for the deposit; pay through ZaloPay as in step 10, or (when no ZaloPay keys are set) mark it as paid by hand:

   ```bash
   cargo run -p feco-server --bin veco-catalog -- order DH-000001                  # view the payment request ID
   cargo run -p feco-server --bin veco-catalog -- order-paid <payment-request-id>
   ```

4. Deliver a milestone: the build is an app in the catalog, set to private for the customer **before** release (steps 6 and 7), then delivered together with the check results. The app appears only in that customer's VietLauncher.

   ```bash
   cargo run -p feco-server --bin veco-catalog -- private <app> <customer email>
   cargo run -p feco-server --bin veco-catalog -- order-deliver DH-000001 1 <app> <version> ket-qua-kiem-tra.txt "Change notes"
   cargo run -p feco-server --bin veco-catalog -- order-message DH-000001 "Do you receive stock by batch or item by item?"
   ```

5. The customer clicks **Accept this milestone**, **Request a fix** (which uses up a free revision) or **Open a dispute** on the order page. After 7 days without a response the platform sends a reminder, and after 14 days it accepts automatically (the server runs this every hour; `veco-catalog order-due` runs it immediately). A dispute is resolved with `order-resolve DH-000001 continue|full|partial <amount>`.
6. When the order is Completed and paid in full, set the final handover package for the customer to download: `veco-catalog order-handover DH-000001 ban-giao.zip`.

### 10. Try ZaloPay payments

1. Get the ZaloPay sandbox keys (`app_id`, `key1`, `key2`) from the documentation at https://docs.zalopay.vn (the sample set with `app_id` 2554 worked on 11 Nov 2026) or from your own sandbox account. Set them before running `veco-server`; do not write keys into files in the repo:

   ```bash
   export FECO_ZALOPAY_APP_ID=<app_id> FECO_ZALOPAY_KEY1=<key1> FECO_ZALOPAY_KEY2=<key2>
   export FECO_ZALOPAY_ENDPOINT=https://sb-openapi.zalopay.vn
   ```

   Outside production only the sandbox endpoint is accepted; if you point to `openapi.zalopay.vn` the server refuses to start.
2. On the order page (step 9), after accepting the quote, click **Pay** on the deposit line: the page shows the amount, the milestone description and four payment methods. Choose a method to go to ZaloPay's page (pay with the ZaloPay sandbox app or a test card from the ZaloPay documentation). The link expires after 15 minutes.
3. On a dev machine, ZaloPay cannot call back to `127.0.0.1`: the status is updated when you return to the redirect page (the server queries the gateway), or within a minute thanks to the active status query. The order changes to "In progress", and an email with the invoice goes to Mailpit.
4. **Payment history** (http://127.0.0.1:8080/payments): transactions, refunds, re-downloading invoices, and the invoicing details (individual or business with a tax code).
5. Play the administrator:

   ```bash
   cargo run -p feco-server --bin veco-catalog -- payments DH-000001                       # the order's transactions
   FECO_REVIEWER=lan cargo run -p feco-server --bin veco-catalog -- refund <transaction-id> 4000000 "Milestone 2 dispute"
   FECO_REVIEWER=minh cargo run -p feco-server --bin veco-catalog -- refund-approve <refund-id>   # from 10 million a second person is needed
   cargo run -p feco-server --bin veco-catalog -- reconcile                                # reconcile yesterday
   ```

**Buying a paid app.** Developers set a VND price in the developer portal ("Price (VND, 0 = free)" field). On the app page in V-Store, a signed-in user clicks **Buy · 49.000 ₫**: the server creates an app order (`MUA-000001`) and goes to the same payment-method page as above. When the gateway confirms the payment, the buyer owns the app (with a notification and an email) and opens VietLauncher to install it. With no gateway configured, paid apps show "Not on sale yet". Paying twice for the same app (two orders) refunds the later payment automatically.

Without ZaloPay keys the payment page reports that the gateway is not configured; in dev you can record a payment by hand with `veco-catalog order-paid <payment-request-id>` (works for both build orders and app orders). To test signatures against the real sandbox on their own: set `FECO_ZALOPAY_SANDBOX_APP_ID`, `_KEY1`, `_KEY2`, then run `cargo test -p feco-server --test zalopay_sandbox`.

### 11. Try the Admin Console and notifications

1. **The default administrator account** is always there: the server creates or restores it at every start and every 10 minutes, with all five roles; it cannot be demoted or deleted.
   - In dev, the email is `admin@f-eco.local`; a random password is generated into `.dev/admin-password` (not committed) on the first run.
   - In staging and production, set `FECO_ADMIN_EMAIL` and `FECO_ADMIN_PASSWORD_FILE` (a secret file, password of at least 12 characters); without them the server does not start.
   - Like every administrator, add a passkey before entering the admin console (step 2).

   To give admin roles to your own account (the email must be verified):

   ```bash
   cargo run -p feco-server --bin veco-catalog -- admin-set <email> project_manager,finance,sysadmin
   ```

2. The Admin Console needs a passkey or security key: go to Settings (http://127.0.0.1:8080/settings), click **Add passkey**, then sign out and sign in again (password, then passkey). Open http://127.0.0.1:8080/admin: the **Overview** page has stat cards by role (Developer role requests, users, versions awaiting review, orders due soon, refunds awaiting approval, 30-day revenue and a 14-day chart); the sidebar shows only the sections for the roles you have (review queue, build-to-order requests, refunds, user support which requires entering a reason, role assignment).

   Every admin list (review queue, build-to-order requests, refunds, role assignment, projects, chat reports, V-Coin withdrawal and grant queues) has a toolbar:
   - search that ignores case and Vietnamese diacritics;
   - status and date-range filters;
   - sorting by newest, oldest, sender A–Z or Z–A;
   - "Clear filters" and a "Showing N of M" line.

   The filters live in the page address, for example http://127.0.0.1:8080/admin/orders?q=an&status=all&sort=sender. The order list shows open orders by default; choose "All" to include completed or cancelled orders.

   In VietLauncher, the **Admin console** button opens a menu of the sections you can enter. On the phone, the **Account** tab has an **Admin console** card. Both open the matching web page.

   Browsers usually do not allow creating a passkey on the `127.0.0.1` address. On a dev machine, set `FECO_ADMIN_PASSKEY_OPTIONAL=true` (together with `FECO_ENV=dev`) to enter the Admin Console with a password only; every admin page then shows a warning. This variable makes staging and production refuse to start.
3. Notification center: http://127.0.0.1:8080/notifications (and the **Notifications** tab in VietLauncher). Turn app update notifications, app suggestions and the newsletter on or off; newsletter emails have an unsubscribe link that works without signing in.
4. Add the VNPAY and MoMo gateways and MISA e-invoicing through environment variables (your own sandbox keys, never written into the repo): `FECO_VNPAY_TMN_CODE`, `FECO_VNPAY_HASH_SECRET`, `FECO_VNPAY_PAYMENT_URL`; `FECO_MOMO_PARTNER_CODE`, `FECO_MOMO_ACCESS_KEY`, `FECO_MOMO_SECRET_KEY`, `FECO_MOMO_ENDPOINT`; `FECO_MISA_CLIENT_ID`, `FECO_MISA_CLIENT_SECRET`, `FECO_MISA_TAX_CODE`, `FECO_MISA_USERNAME`, `FECO_MISA_PASSWORD`, `FECO_MISA_INV_SERIES`, `FECO_MISA_VAT_RATE`. The gateways call back to `FECO_PAYMENT_CALLBACK_BASE` (a public address, for example a tunnel).
5. Check the email-sending domain: `cargo run -p feco-server --bin veco-catalog -- mail-dns <domain> <DKIM selector>`. Production accepts only an `FECO_SMTP_URL` of the form `smtps://` or `smtp://...?tls=starttls`.

### 12. Try the V-Coin wallet, roles and projects

V-Coin is a payment unit used only inside V-Eco. The initial rate is 1 V-Coin = 1,000 VND; a Finance administrator can change it.

> V-Coin is temporarily hidden. To try the wallet, buying apps with V-Coin and project escrow in this section, run `veco-server` with `FECO_FCOIN=true`. While hidden, `/wallet` returns 404, paid apps are only sold in VND through a payment gateway (step 10) and project pages say "Escrow is paused"; the admin console has no V-Coin wallet section and `/admin/wallet` returns 404. Pending withdrawals and V-Coin grant requests are kept; set `FECO_FCOIN=true` to handle them.

1. **Wallet**: open http://127.0.0.1:8080/wallet.
   - Top up: enter an amount of V-Coin (10–50,000) and choose a payment gateway (configure the ZaloPay, VNPAY or MoMo sandbox from steps 10 and 11). The V-Coin is added when the gateway confirms the payment.
   - On a dev machine without a gateway: record the payment with `veco-catalog` or the manual payment page.
   - Withdraw: refund to an earlier top-up (through the gateway) or bank transfer. The V-Coin is held at once and waits for Finance to approve. `FECO_WALLET_WITHDRAWALS=false` stops new withdrawal requests.
   - A top-up still unpaid after 30 minutes becomes "Cancelled"; top-ups and withdrawal refunds also show at http://127.0.0.1:8080/payments.
   - See the transaction history (filter by type) and monthly income and spending at http://127.0.0.1:8080/wallet/stats. V-Coin received from an administrator counts under "Transfers".
2. **Buy apps**: paid apps on V-Store and in VietLauncher show **Buy · N V-Coin**. Developers set the price on the app page of the Developer Portal.
   - Not enough V-Coin: the app page says "You need N V-Coin" with a **Top up V-Coin** link; the `POST /v1/wallet/purchases` API returns `402` with `shortfall` and `topup_url`.
3. **Roles**: http://127.0.0.1:8080/account/role to request Individual customer, Business customer, Individual developer or Software company. A System administrator approves at `/admin/members`, or assigns directly:

   ```bash
   cargo run -p feco-server --bin veco-catalog -- role-set <email> customer "Try projects"
   ```

4. **Projects**: http://127.0.0.1:8080/projects.
   - Developers and companies turn on a provider profile.
   - Customers find a provider, send a request and negotiate the price.
   - A business or company draws up a contract, and both sides sign.
   - The customer funds escrow in V-Coin, receives the delivery, and accepting it pays the provider.
   - A Project manager resolves disputes at `/admin/projects`.
5. **Wallet admin**: http://127.0.0.1:8080/admin/wallet (Finance, System administrator) shows V-Coin totals, rate (each change limited to 20%), fees, withdrawal approvals, wallet freezing and transaction lookup.
   - **Transfer V-Coin** (Finance): enter the recipient's (verified) email, the amount and a reason, and choose **My wallet** or **Platform fund**. Platform-fund grants of 1,000,000 VND or more wait for another Finance administrator under "V-Coin grant requests awaiting approval".
   - Administrators cannot approve or mark as paid their own withdrawals. A withdrawal needs two approvals when the user's withdrawals in 24 hours total 10,000,000 VND or more.
   - **Refunds with an unknown result** (the gateway did not answer when the refund was sent): at `/admin/refunds`, Finance checks the gateway's site and picks **Gateway refunded** (with the gateway's refund reference) or **Gateway did not refund** (with a reason; the withdrawal fails and the V-Coin goes back to the wallet). Command line: `veco-catalog refund-resolve <id> refunded|not_refunded <note>`.

   Check the ledger:

   ```bash
   cargo run -p feco-server --bin veco-catalog -- wallet-check
   ```

6. **My apps**: http://127.0.0.1:8080/library lists apps installed through VietLauncher and apps you bought, with an "Update available" label. VietLauncher suggests updates after every sync.
   - "Update available" only counts released versions. Paused versions (from before staged rollout was removed) and withdrawn versions do not count.
   - VietLauncher tells the server after updating, rolling back or uninstalling an app. The web and the phone then stop showing "Update available" once you have updated on the computer.
   - The "update available" notification goes out once per version, when it reaches everyone, and only to people on an older version. Versions released with `veco-catalog release` are announced within 10 minutes.
   - On the phone, the "My apps" tab shows a badge with the number of apps that have an update, plus a line "Open VietLauncher on your computer to update". The app reloads the list when you come back to it.

7. **Messages**: http://127.0.0.1:8080/messages.
   - A customer clicks **Message the developer** on an Store app page or on the developer list in Projects.
   - Each project has one conversation between the customer and the provider; old project messages are moved into it.
   - Messages arrive without reloading the page (Server-Sent Events). Each message can carry one file of up to 20 MB, scanned for malware before it can be downloaded.
   - Developers can block a direct conversation; anyone can report one. Support admins review reports at `/admin/chat-reports`.
   - Notifications and emails only say "New message from …", never the content, at most once every 15 minutes per conversation. Turn the emails off in the notification settings, group "Messages".

### 13. Stop and wipe data

- Stop `veco-server` and the sample app with `Ctrl+C`.
- Option A: `docker compose -f infra/docker-compose.yml down`. This stops everything and deletes all dev data, because the compose file uses no volumes.
- Option B: `Ctrl+C` each window. To delete the PostgreSQL data, delete the `infra/.data/pg` directory.

## Service addresses

| Service | Address | Used for |
|---|---|---|
| veco-server | http://127.0.0.1:8080 | Account pages, the consent screen, V-Store (`/store`), the `/v1/...` API |
| Mailpit | http://127.0.0.1:8025 (SMTP 1025) | Viewing the dev system's email |
| Kratos public / admin | http://127.0.0.1:4433 / :4434 | Accounts (called by veco-server; do not open directly) |
| Hydra public / admin | http://127.0.0.1:4444 / :4445 | OAuth 2.0/OIDC for sub-apps; `/.well-known/openid-configuration` |
| PostgreSQL | 127.0.0.1:5432, user `feco`, database `feco` | Consents, access log, webhooks, data export, audit log |
| Valkey | 127.0.0.1:6379 | Not used yet (reserved for shared counters when running multiple instances) |

The main `veco-server` APIs:

| Path | Description |
|---|---|
| `GET /healthz` | Health check |
| `/registration`, `/login`, `/verification`, `/recovery`, `/settings`, `/logout` | Account pages (via Kratos) |
| `/sessions`, `/apps`, `/account/export`, `/account/delete`, `/lang/{vi\|en}` | Pages handled by veco-server |
| `/security/not-me/{token}` | The "This wasn't me" button in the new-device alert email |
| `/oauth/login`, `/oauth/consent`, `/oauth/logout` | Hydra's login & consent provider |
| `POST /oauth2/token` | Token endpoint: forwards to Hydra and records refresh token hashes to detect reuse. Hydra's discovery document points `token_endpoint` here |
| `GET /auth/after-login?next=` | Destination after sign-in and sign-up: records the audit log and new-device check for Google/GitHub sign-ins, then redirects to `next` (inside V-Eco only) |
| `POST /v1/launch-codes` | VietLauncher tokens only: `{"client_id"}` → a one-time launch code, valid for 60 seconds |
| `/store`, `/store/{id}` | Store: catalog, search (`?q=&category=&os=windows\|macos&price=free\|paid&verified=1`), detail page; `POST /store/{id}/reviews`, `/store/{id}/reviews/{rid}/reply`, `/store/{id}/report` |
| `GET /v1/catalog`, `GET /v1/catalog/{id}` | The catalog as JSON (same search parameters); the detail includes scopes, purposes, versions, reviews |
| `POST /v1/catalog/installs` | VietLauncher tokens only: `{"app_id", "version"}` records an install, update or rollback (a prerequisite for reviewing) |
| `DELETE /v1/catalog/installs/{app}` | VietLauncher tokens only: the app was uninstalled; it leaves "My apps" (unless bought) and no longer gets update notifications |
| `GET /v1/catalog/{id}/update?platform=&device=&installed=` | The version a launcher should use; includes `rollback: true` when the `installed` version was withdrawn by an admin |
| `/developer`, `/developer/apps/{id}`, `/developer/docs` | The Developer Portal and its documentation |
| `POST /v1/dev/apps/{app}/versions`, `PUT /v1/dev/versions/{id}/packages/{platform}`, `POST /v1/dev/versions/{id}/submit` | API for the `v-dev` CLI (token `fdev_...`): submit `f-app.toml`, upload a package (header `X-Feco-Sha256`, up to 2 GB), submit for review |
| `/policy/content` | Content policy (the clauses cited when rejecting a version) |
| `POST /v1/apps/crashes` | An app reports a runtime crash (`{"version"}`, the app's access token); used only for aggregate metrics |
| `POST /v1/launch-codes/exchange` | Sub-app: `{"code", "client_id", "redirect_uri", "code_challenge", "scope"}` → an `authorization_code` to exchange for a token at Hydra with PKCE. Only re-issues scopes the user has already consented to; if not yet consented it returns `consent_required` |
| `/wallet`, `/wallet/stats`, `POST /wallet/topup`, `POST /wallet/withdraw` | V-Coin wallet: balance, top-up, withdrawal, history, statistics |
| `GET /v1/library` | VietLauncher token only (desktop or mobile): "My apps" as JSON |
| `GET /v1/chat/unread` | VietLauncher token: total unread messages |
| `GET`, `POST /v1/chat/conversations` | VietLauncher token: list conversations; start one with `{"developer"}` or `{"app_id"}` |
| `GET`, `POST /v1/chat/conversations/{id}/messages` | VietLauncher token: messages after `?after=<id>`; send `{"body"}` |
| `POST /v1/chat/conversations/{id}/read` | VietLauncher token: `{"up_to"}`, mark as read |
| `PUT /v1/dev/versions/{id}/source` | `fdev_` token: source code as a zip (header `X-Feco-Sha256`) |
| `GET /v1/wallet`, `POST /v1/wallet/purchases` | VietLauncher token only: balance, owned apps, prices; buy an app `{"app_id", "expected_price"}` |
| `/account/role`, `/projects`, `/projects/{id}`, `/library` | Role requests, software projects, my apps |
| `/admin/wallet`, `/admin/projects` | V-Coin wallet admin (Finance) and projects (Project manager) |
| `GET /store/{id}/icon.png`, `GET /favicon.svg` | App logos and the VietLauncher logo |
| `GET /v1/me` | User data according to the access token's scopes (`Authorization: Bearer …`); `?fields=email,phone_number` selects fields. Errors return JSON `{error, message, message_vi, request_id}` |

## Configuration

`veco-server` reads its configuration from environment variables and **refuses to start** (exit code 78) if the configuration is wrong. In `dev` and `staging`, the variables below have defaults pointing to the infrastructure from step 2; in `production`, the variables marked "required" must be set.

| Variable | Default (dev) | Notes |
|---|---|---|
| `FECO_ENV` | (required) | `dev`, `staging` or `production` |
| `FECO_HTTP_ADDR` | `127.0.0.1:8080` | |
| `FECO_PUBLIC_URL` | `http://127.0.0.1:8080/` | Required in production, must be `https` |
| `FECO_DATABASE_URL` | `postgres://feco:feco-dev-only@127.0.0.1:5432/feco` | Required in production |
| `FECO_KRATOS_PUBLIC_URL` / `FECO_KRATOS_ADMIN_URL` | `http://127.0.0.1:4433/` / `:4434/` | Required in production |
| `FECO_HYDRA_PUBLIC_URL` / `FECO_HYDRA_ADMIN_URL` | `http://127.0.0.1:4444/` / `:4445/` | Required in production |
| `FECO_PAIRWISE_SECRET` | fixed dev key | Required in production, at least 32 characters; changing the key changes every app's `sub` |
| `FECO_SMTP_URL` | `smtp://127.0.0.1:1025` | Required in production |
| `FECO_SMTP_URL_FILE` | not set | A secret file holding the SMTP URL (with its password), instead of `FECO_SMTP_URL`. `FECO_SMTP_URL` wins if both are set |
| `FECO_EMAIL_FROM` | `V-Eco <no-reply@f-eco.example>` | |
| `FECO_CHALLENGE_PROVIDER` | `test` | `test` (dev/staging only) or `turnstile` (Cloudflare Turnstile). Production forbids `test` |
| `FECO_TURNSTILE_SITE_KEY` / `FECO_TURNSTILE_SECRET_KEY` | | Required when `FECO_CHALLENGE_PROVIDER=turnstile` |
| `FECO_TRUSTED_PROXIES` | empty | Comma-separated IPs of the reverse proxy in front. `X-Forwarded-For` is trusted only on connections from these IPs |
| `FECO_DATA_KEY` | fixed dev key | AES-256 key (32 bytes, base64) that encrypts webhook keys and data export files at rest. Required in production. Generate with: `openssl rand -base64 32` |
| `FECO_RATE_IP_PER_MIN` | `1200` | Requests per minute from one IP; beyond that it returns 429 with `Retry-After` |
| `FECO_RATE_APP_PER_MIN` / `FECO_RATE_USER_PER_MIN` | `1200` / `120` | `/v1/me` calls per minute per app / per user |
| `FECO_DNS_SERVERS` | `1.1.1.1:53,8.8.8.8:53` | DNS servers used to look up TXT records when verifying a developer's domain |
| `FECO_PACKAGE_DIR` | `infra/.data/packages` | Directory that stores packages uploaded by developers. Required in production |
| `FECO_CLAMD_ADDR` | not set | ClamAV (`clamd`, for example `127.0.0.1:3310`), the second scanning engine in moderation. Required in production |
| `FECO_ADMIN_EMAILS` | not set | Emails that receive moderation alerts (malware, late detections), comma-separated. Required in production |
| `FECO_TUF_REPO` / `FECO_TUF_SIGN_KEYS` | not set | The TUF repository and the targets, snapshot and timestamp key files used to sign packages on release. When set, the server also re-signs metadata before it expires (at startup and every 5 minutes). If not set, the signing step is skipped |
| `FECO_ADMIN_PASSKEY_OPTIONAL` | `false` | `true`: the Admin Console does not require a passkey. Can be set only when `FECO_ENV=dev`; other environments refuse to start |
| `FECO_LAUNCHER_CLIENT_ID` | not set | The VietLauncher client ID in Hydra. If set, it enables sub-app launch codes (`/v1/launch-codes`) and the launcher does not have to go through the consent screen |
| `FECO_VNPAY_*`, `FECO_MOMO_*` | not set | Dev/staging may only point to the payment gateway's sandbox |
| `FECO_MOBILE_CLIENT_ID` | | OAuth client of the mobile VietLauncher (first party: no consent screen, may call launcher APIs) |
| `FECO_OSV_URL` | `https://api.osv.dev` | Service used to look up library vulnerabilities when scanning source code. Only the ecosystem, name and version of each library are sent |
| `FECO_REPO_AZURE_DEVOPS` | off | `true` accepts Azure DevOps repositories when submitting an app from a repository. Off because it has not been tested against a real Azure DevOps organization; existing Azure DevOps links are paused |
| `FECO_OSV` | on | `off` skips the library vulnerability lookup; the report shows OSV as "skipped", which does not by itself send the version to manual review |
| `FECO_SOURCE_FETCH_URL` | `https://codeload.github.com` | Where source code declared as a GitHub repository and commit is downloaded from |
| `FECO_GITLAB_URL` | `https://gitlab.com` | Where source code of integration proposals declared as a GitLab repository and commit is downloaded |
| `FECO_ADMIN_EMAIL` | dev: `admin@f-eco.local` | Email of the default administrator account; required outside dev |
| `FECO_ADMIN_PASSWORD_FILE` | dev: `.dev/admin-password` (generated) | Secret file with the initial password (≥ 12 characters), used only when the account is created; required outside dev |
| `FECO_FCOIN` | `false` | `true`: show V-Coin (wallet, app prices, Buy buttons, project escrow, the V-Coin wallet admin page) on the web, VietLauncher and mobile. `false`: temporarily hidden, data is kept |
| `FECO_WALLET_WITHDRAWALS` | `true` | `false`: stop accepting new V-Coin withdrawals (pending ones are still processed) |
| `FECO_AI_UPSTREAM` | (empty: the AI API returns `ai_busy`) | OpenAI-compatible inference server for `/v1/ai`: `https`, or `http` only for loopback and private networks |
| `FECO_AI_UPSTREAM_KEY` | (empty) | Key sent to the inference server (the app's token is never forwarded) |
| `FECO_AI_MODEL` | `muse-glimmer-30b` | Model name returned to apps |
| `FECO_AI_USER_RPM` / `FECO_AI_MAX_CONCURRENT` / `FECO_AI_MAX_TOKENS` | `20` / `2` / `4096` | Per-user limits: requests per minute, concurrent requests, answer tokens |
| `RUST_LOG` | `info` | Log level, for example `debug` |

**Kratos and Hydra in deployment** (not `veco-server` variables):

- `SELFSERVICE_METHODS_OIDC_CONFIG_PROVIDERS` (Kratos): a JSON array of the Google and GitHub providers with `client_id`, `client_secret` and `mapper_url: file:///etc/config/kratos/oidc/mapper.jsonnet`. Example in `openspec/changes/oidc-login-and-token-reuse/design.md` (O2). Without it there are no external sign-in buttons.
- `WEBFINGER_OIDC_DISCOVERY_TOKEN_URL` (Hydra): `https://<V-Eco server>/oauth2/token`, so apps using standard OIDC libraries exchange tokens through V-Eco.

All secrets (database password, keys) are printed to the log as `***`. Do not commit real secrets to the repository; CI has a secret-scanning step.

## Testing

```bash
cargo test --workspace                          # unit tests (no infrastructure needed)
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check                                # licenses, vulnerabilities, crate sources
cargo run -p feco-license-check                 # service and container image licenses
npx -y @fission-ai/openspec@1.16.1 validate add-f-ecosystem-platform --strict
```

**End-to-end tests** run against real Kratos, Hydra, PostgreSQL and Mailpit, following each scenario in the spec (sign-up, verification, password-guessing protection, TOTP, devices, account deletion, recovery, scope-based consent, pairwise, revocation, webhooks, data export, catalog, Developer Portal, moderation, V-SDK, build-to-order requests with simulated time, payments with a fake ZaloPay gateway speaking the same protocol). The infrastructure from step 2 must be running, and port 8080 must be free (stop `veco-server` first):

```bash
FECO_E2E=1 cargo test -p feco-server --test e2e_auth
```

Each E2E suite uses its own database, created automatically: `e2e_auth` uses `feco_e2e` (set `FECO_E2E_DATABASE_URL` to change it), chat uses `feco_chat_e2e`, source scanning uses `feco_scan_e2e`. No suite writes to the dev database `feco`.

The E2E suites read email from Mailpit. If Kratos is sending real email (`.dev/smtp-url` exists), restart Kratos with Mailpit before running E2E so the tests do not send mail out:

```bash
FECO_SMTP_URL="smtp://127.0.0.1:1025/?disable_starttls=true" scripts/dev-local.sh kratos
```


```bash
FECO_E2E=1 cargo test -p feco-server --test e2e_chat --test e2e_source_scan
```

Google/GitHub sign-in runs against a fake OIDC provider inside the test (`127.0.0.1:4499`). Kratos needs `infra/kratos/kratos.e2e-oidc.yml` as well; without it the test is skipped, unless `FECO_E2E_OIDC=1` is set (CI):

```bash
FECO_KRATOS_E2E_OIDC=1 scripts/dev-local.sh kratos                                # Kratos run directly on the machine
docker compose -f infra/docker-compose.yml -f infra/docker-compose.e2e.yml up -d  # or with docker
FECO_E2E=1 FECO_E2E_OIDC=1 cargo test -p feco-server --test e2e_auth -- external_login refresh_token_reuse
```

The V-SDK E2E (`sdk_end_to_end`) also runs the Python sample app (needs `python` and the `fsdk_c` library; the test builds it if missing) and the TypeScript one (needs `node` ≥ 22.6); it is skipped on machines without them, unless `FECO_E2E_SDKS=1` is set. `standard_oidc_library_integration` (a Python app using Authlib, not V-SDK) runs once you have done `pip install authlib requests`. Each binding's own tests:

```bash
cargo build -p fsdk-c
FSDK_LIBRARY=target/debug/libfsdk_c.so python -m unittest discover -s sdk/python/tests
(cd sdk/typescript && node --test test/fsdk.test.ts)
```

**TUF chain of trust**: `cargo test -p feco-tuf` runs the attack scenarios (tampered package, tampered metadata, unknown key, rollback, freeze) together with revocation and key rotation. Drill the whole procedure with the command-line tool, printing a Markdown report:

```bash
scripts/tuf-drill.sh > /tmp/tuf-drill.md
cargo run -p feco-tuf -- help                   # commands: keygen, init, publish, revoke, refresh, resign, rotate, status
```

**Performance, backup, status** (task group 15):

```bash
# /v1/me load test: 1,000 requests/second for 30 seconds, passes when p95 < 300 ms and no errors
FECO_E2E=1 cargo test --release -p feco-server --test e2e_auth -- --ignored load_v1_me --nocapture
# VietLauncher startup time (under 3 seconds), Windows
powershell -File scripts\measure-launcher-startup.ps1 -Exe target\release\vietlauncher.exe
# Continuous backup and restore drill (a temporary Postgres cluster, does not touch live data)
PG_BIN=/path/to/pgsql/bin scripts/backup-drill.sh docs/ops/drills/<date>-backup-drill.md
# Every document has a complete English version
python3 scripts/check-docs-i18n.py
```

Status page: http://127.0.0.1:8080/status. How to operate backups and monitoring: [docs/en/ops/status-and-backup.md](docs/en/ops/status-and-backup.md).

CI (GitHub Actions) runs all of the steps above (except the load test, the startup measurement and the backup drill, which are run by hand every quarter), including the end-to-end tests with Docker infrastructure and the TUF drill, on every push.

## Sending email to real inboxes

By default, Kratos (verification and password-recovery emails) and veco-server (notifications, alerts) send email to Mailpit. To deliver to real inboxes, both use the same SMTP server:

1. **Gmail (for a dev machine)**:
   - turn on 2-Step Verification for the Google account;
   - go to https://myaccount.google.com/apppasswords and create an "app password" (16 characters).
2. Write the SMTP URL yourself into the secret file `.dev/smtp-url` (the `.dev` folder is never committed). Do not share this password with anyone, including in a chat:

   ```text
   smtps://<account-name>%40gmail.com:<app-password-without-spaces>@smtp.gmail.com:465
   ```

   Write the sender address (the same Gmail account) into `.dev/smtp-from`:

   ```text
   <account-name>@gmail.com
   ```

3. Restart Kratos (`scripts/dev-local.sh kratos`) and veco-server.
   - Kratos reads `FECO_SMTP_URL` or `.dev/smtp-url`, and `FECO_EMAIL_FROM` or `.dev/smtp-from`.
   - veco-server reads `FECO_SMTP_URL_FILE=.dev/smtp-url` and `FECO_EMAIL_FROM`.
   - With `.dev/smtp-url` present, Kratos prints "Kratos gửi email qua SMTP đã cấu hình" at startup.
4. Sign up with a real email address: the verification email reaches that inbox, not Mailpit.

Limits:
- Gmail allows about 500 emails a day.
- Verification links point to Kratos's public address (`http://127.0.0.1:4433` on a dev machine), so they only open on that same machine.
- For a real deployment, use your own sending domain with SPF, DKIM and DMARC (check with `veco-catalog mail-dns`). Set `COURIER_SMTP_CONNECTION_URI` and `COURIER_SMTP_FROM_ADDRESS` for Kratos and `FECO_SMTP_URL_FILE` for veco-server.

## Troubleshooting

| Symptom | Fix |
|---|---|
| Windows reports `LINK : fatal error LNK1104: cannot open file ...` when building | The project directory path is too long (260-character limit). Set a shorter build directory: `export CARGO_TARGET_DIR=C:/t/feco` (PowerShell: `$env:CARGO_TARGET_DIR="C:\t\feco"`), or clone into a shallow directory such as `C:\src` |
| `veco-server` exits immediately with "Cấu hình không hợp lệ" (Invalid configuration) | Read the message: it points to exactly the missing or wrong variable. In dev you only need `FECO_ENV=dev` |
| "Không cập nhật được lược đồ cơ sở dữ liệu" (Could not update the database schema) | PostgreSQL is not running or `FECO_DATABASE_URL` is wrong |
| The page says "Dịch vụ tài khoản đang tạm gián đoạn" (The account service is temporarily unavailable) | Kratos is not running; check `curl http://127.0.0.1:4433/health/ready` |
| No email arrives | By default every dev email goes to Mailpit at http://127.0.0.1:8025. To deliver to real inboxes, see [Sending email to real inboxes](#sending-email-to-real-inboxes) |
| VietLauncher says "The server's distribution data has expired" | The TUF `timestamp` metadata is only valid for 1 hour. Run the server with `FECO_TUF_REPO` and `FECO_TUF_SIGN_KEYS` so it re-signs metadata itself (at startup and every 5 minutes). Without the server, run `cargo run -p feco-tuf -- refresh --repo .dev/tuf/repo --sign .dev/tuf/keys/snapshot.pk8,.dev/tuf/keys/timestamp.pk8`. If your computer's clock is wrong, correct it |
| The sample app reports "cổng 9999 đang bận" (port 9999 is busy) | Another run of the sample app is still waiting; stop it with `Ctrl+C` |
| The end-to-end tests report "cổng 8080 phải trống" (port 8080 must be free) | Stop the running `veco-server` before running the tests |
| Kratos reports `database table is locked` | Dev Kratos uses in-memory SQLite, which cannot handle many concurrent writes; the tests already run sequentially. Staging and production must use PostgreSQL for Kratos |
| The launcher reports "Metadata phân phối không hợp lệ ... ExpiredMetadata" (Invalid distribution metadata ... ExpiredMetadata) | The dev TUF repository's timestamp expires after 1 hour: `scripts/dev-launcher.sh refresh`, then click **Sync** |
| The launcher reports "cổng 47201 đang bận" (port 47201 is busy) when signing in | Another sign-in is still waiting for the browser; close the other launcher or wait 10 minutes for it to expire |
| The launcher exits immediately with "không tìm thấy phông chữ hệ thống" (system font not found) | Set `FECO_LAUNCHER_FONT` to a `.ttf` file that has Vietnamese diacritics |
| Opening Demo App reports `consent_required` | The user has never consented for the app; run the app through the browser once (step 6.6) |
| A valid password is still rejected as "too similar to the email" | Kratos blocks passwords similar to the identifier; choose a password completely different from the email |

## Requirements and design

All requirements are written in [OpenSpec](https://github.com/Fission-AI/OpenSpec) under
[`openspec/changes/add-f-ecosystem-platform/`](openspec/changes/add-f-ecosystem-platform/):

- `proposal.md`: rationale, scope
- `specs/*/spec.md`: 15 capabilities (accounts, data consent, launcher, catalog, Developer Portal, moderation, SDK, VietBuilder, build-to-order requests, payments, administration…)
- `design.md`: technical decisions (all Rust, Ory Kratos/Hydra, TUF, VNPAY/MoMo…)
- `tasks.md`: the plan by group, with progress marked and how each item was verified

Questions awaiting a decision are in [`QUESTIONS.md`](QUESTIONS.md).

## Directory structure

| Directory | Contents |
|---|---|
| `crates/feco-core` | Shared types: VND money, data scopes, environments |
| `crates/feco-config` | Reads and validates configuration at startup |
| `crates/feco-manifest` | The schema and validator for `f-app.toml` (shared by the portal, the CLI and moderation) |
| `crates/feco-tuf` | The TUF repository (build, sign, revoke, rotate keys) and the verifying client for the launcher; the `veco-tuf` tool |
| `crates/feco-codescan` | Source code scanning (leaked secrets, suspicious code, library vulnerabilities via OSV.dev, licenses); the `veco-codescan` command |
| `services/feco-server` | The HTTP service (axum): account pages, OAuth login/consent, `/v1/me`, webhooks, data export, V-Store, build-to-order requests (`/orders`); the `veco-catalog` tool; `migrations/` is the PostgreSQL schema; `templates/` is the UI |
| `clients/f-builder` | VietBuilder: a tool for building apps yourself with a coding agent, developed from Craft Anything 0.6.0 (its own Cargo workspace; see `clients/f-builder/README.md` and `NOTICE`) |
| `clients/feco-mobile` | Mobile VietLauncher (Flutter, Android 10+, iOS 18+) |
| `clients/feco-launcher` | VietLauncher: the library (sign-in, install/update/uninstall through TUF, launch codes, local API) and the egui UI |
| `tools/feco-demo-app` | Sample sub-app: single sign-on and calling `/v1/me`; when opened by the launcher it signs in with a launch code |
| `sdk/` | V-SDK: `rust` (crate `fsdk`), `c` (C ABI `fsdk_c` and header), `python` (`ctypes` binding), `typescript` (package `@f-eco/sdk`) |
| `examples/standard-oidc` | An app integrated with a standard OIDC library (Authlib), not using V-SDK |
| `tools/f-dev` | CLI for developers: `v-dev validate`, `v-dev pack`, `v-dev publish` |
| `tools/feco-license-check` | Checks service and container image licenses |
| `infra/` | Dev infrastructure: `docker-compose.yml`, the Kratos configuration (schema, email templates) and Hydra |
| `scripts/` | `dev-local.sh`: runs the infrastructure without Docker; `tuf-drill.sh`: drills the TUF chain of trust; `dev-launcher.sh`: the TUF repository and OAuth clients for trying the launcher; `dev-apps.sh`: puts open-source apps from GitHub, Mentor, BinhAI Office and VietPDF into the dev repository; `scan-integration.sh`: scans an outside repository before integrating it; `scan-integrations-all.sh`: rescans every integrated app (except Mentor: its source repository is gone) |
| `integrations/` | Integrations of the Store's sub-apps: each app has a pinned commit or package, a build-from-source or fetch script, scan results and settings, README, NOTICE. No sub-app source or patches (`scripts/check-integrations.sh`); Mentor's "Sign in with V-Eco" patches live in the separate repo `E:\F-Eco\Mentor-VEco` |
| `docs/security/` | Incident response procedure, TUF key management, drill reports |
| `third_party/` | License declarations and approved exceptions |
| `openspec/` | Requirements, design, plan |

## License

Released under your choice of one of two licenses: MIT ([LICENSE-MIT](LICENSE-MIT)) or Apache License 2.0 ([LICENSE-APACHE](LICENSE-APACHE)).
Unless you explicitly state otherwise, any contribution you submit to the project is licensed under both licenses above, without any additional terms.
