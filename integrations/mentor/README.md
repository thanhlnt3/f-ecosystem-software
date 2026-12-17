# Tích hợp Mentor với V-Eco

Mentor là ứng dụng học tập cho học sinh từ lớp 1 tới đại học và cho giáo viên: khóa học, luyện tập, hỏi đáp, kế hoạch học. Mã nguồn: https://github.com/katD2707/agent-mentor-maximum-experience (commit trong `MENTOR_COMMIT`).

Mentor có hai phần:
- **app** (`apps/app`): React 19 + Vite. Chạy trên trình duyệt (cổng 5173), hoặc đóng gói thành app desktop bằng Tauri 2;
- **gateway** (`services/gateway`): FastAPI, giữ tài khoản, khóa học và gọi AI.

Trong V-Eco, Mentor có cả **app web** và **app desktop**, ở hai phiên bản khác nhau:

| Dạng | Phiên bản | Nguồn | Đăng nhập |
|---|---|---|---|
| App web | 0.2.2 (`MENTOR_COMMIT`) | Mentor gốc áp bản vá của repo Mentor-VEco (`E:\F-Eco\Mentor-VEco`) | Tài khoản V-Eco (OIDC), giữ cả mật khẩu Mentor |
| App desktop Windows | 0.2.4 (`DESKTOP_PACKAGE`) | Gói tự chứa do tác giả dựng, V-Eco ghim mã băm | Tài khoản Mentor tạo ngay trên máy; **chưa** đăng nhập bằng V-Eco |

- V-Store có trang Mentor với nút "Mở ứng dụng web".
- VietLauncher trên Windows cài và mở app desktop `Mentor.exe`. Trên máy khác, và trên VietLauncher di động, Mentor là app web.

Thư mục này chỉ có commit ghim, cấu hình quét, script lấy gói và ghi chép; không có mã hay bản vá Mentor (NOTICE.md). Bản vá đăng nhập V-Eco (`mentor-gateway.patch`, `mentor-app.patch`), `tauri.feco.conf.json` và `build-desktop.sh` nằm ở repo riêng **Mentor-VEco** (`E:\F-Eco\Mentor-VEco`, tách ngày 16/12/2026, thay đổi OpenSpec `subapp-code-independence`); README của repo đó có cách áp bản vá, luồng đăng nhập, vai trò giáo viên và kiểm thử.

> **Đang tạm ẩn khỏi Cửa hàng** (17/12/2026, thay đổi hide-mentor): `FECO_HIDDEN_APPS` mặc định là
> `binhai-office,mentor`. Gói trong kho không bị thu hồi; đặt `FECO_HIDDEN_APPS=binhai-office` để hiện lại.

## Tệp

| Tệp | Nội dung |
|---|---|
| `MENTOR_COMMIT` | Commit của Mentor mà bản vá Mentor-VEco áp vào (bản web). Từ 17/12/2026 `scripts/scan-integrations-all.sh` không quét Mentor: repo `katD2707/agent-mentor-maximum-experience` trả 404 (QUESTIONS.md 220) |
| `DESKTOP_PACKAGE` | Gói desktop đã ghim: phiên bản, tag, commit, địa chỉ tải, SHA-256 |
| `fetch-desktop.sh` | Quét mã nguồn ở commit của tag, tải gói desktop, kiểm SHA-256 và cấu trúc gói |
| `scan-allow.toml`, `SCAN.md` | Phát hiện quét đã xem xét và kết quả quét |

## Chạy cùng V-Eco dev

1. Chạy V-Eco dev (README của V-Eco, các bước 1–7).
2. Đưa Mentor vào kho TUF và danh mục dev:

   ```bash
   scripts/dev-apps.sh mentor
   ```

   Lệnh này:
   - tạo client OAuth phía máy chủ (scope `openid profile`, chuyển hướng `http://localhost:8100/api/auth/feco/callback`). Client ID và secret lưu trong `.dev/mentor-client-id` và `.dev/mentor-client-secret` (không commit);
   - ký target `web` của Mentor, `web_url` là `http://localhost:8100/api/auth/feco/login?return=http://localhost:5173`;
   - có `MENTOR_DESKTOP_ZIP` (gói `mentor-<phiên bản>-windows-x64.zip`, lấy bằng `fetch-desktop.sh`) thì ký thêm target `windows-x64`, với phiên bản `MENTOR_DESKTOP_VERSION` (mặc định bằng bản web). `MENTOR_SKIP_WEB=1` chỉ đăng bản desktop;
   - ghi mục V-Store kèm logo;
   - in các biến cần đặt cho gateway Mentor.
3. Chạy gateway và app web Mentor (Mentor gốc đã áp bản vá Mentor-VEco) với các biến script in ra, theo README của Mentor-VEco, mục "Chạy cùng V-Eco dev".
4. Trong VietLauncher: Cửa hàng → Mentor → Thêm → Mở. Hoặc mở http://localhost:5173 rồi bấm "Đăng nhập bằng V-Eco".

## App desktop

Từ V-Eco 1.21.0, app desktop là **gói tự chứa Mentor 0.2.4** do tác giả dựng bằng `integrations/feco/build.ps1` trong repo Mentor (tag `v0.2.4`, commit `c7ac6f2`):

- `Mentor.exe` (Tauri) tự bật `gateway\mentor-gateway.exe` (gateway đóng gói bằng PyInstaller) trên một cổng localhost trống. Không cần chạy gateway hay máy chủ Mentor riêng.
- Dữ liệu (tài khoản, tiến độ, nhật ký) nằm trong `FECO_APP_DATA_DIR` do VietLauncher đặt, giữ nguyên khi cập nhật.
- Lần đầu mở, người dùng tạo tài khoản Mentor ngay trên máy (học sinh hoặc giáo viên). Gói **chưa có** đăng nhập bằng V-Eco: hai bản vá của Mentor-VEco không áp được vào 0.2.4, vì tác giả đã viết lại giao diện (Làng gà) và gateway.
- Kết nối mạng: khóa học tải từ danh mục công khai của chủ dự án Mentor trên Google Drive (kiểm mã băm, giữ lại để học khi mất mạng); tính năng AI gọi nhà cung cấp AI bằng khóa do người dùng nhập.
- `Mentor.exe` và gateway **chưa ký Authenticode**. Kho dev nhận gói này; kiểm duyệt thật của V-Eco sẽ từ chối cho tới khi tác giả ký.

`fetch-desktop.sh` quét mã nguồn ở commit của tag, tải gói từ bản phát hành của Mentor, so SHA-256 với `DESKTOP_PACKAGE` và kiểm cấu trúc gói. Gói chỉ đến người dùng qua Cửa hàng (kho TUF); từ thay đổi `subapp-code-independence`, bản phát hành V-Eco không còn đính kèm gói Mentor. Kết quả quét và kiểm tra: `SCAN.md`, mục "Mentor 0.2.4".

Đưa bản desktop vào kho dev:

```bash
integrations/mentor/fetch-desktop.sh ~/.feco-dev-ext/mentor-desktop
MENTOR_DESKTOP_ZIP=~/.feco-dev-ext/mentor-desktop/mentor-0.2.4-windows-x64.zip MENTOR_DESKTOP_VERSION=0.2.4 MENTOR_SKIP_WEB=1 scripts/dev-apps.sh mentor
```
