# Tích hợp VietMeet với V-Eco

VietMeet là ứng dụng họp trực tuyến cho hệ sinh thái VietSoft/V-Eco (bản PoC): tạo hoặc vào phòng bằng mã, họp 2–4 người có hình, tiếng, chia sẻ màn hình và chat tiếng Việt qua máy chủ LiveKit.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop (`apps/desktop`), máy chủ `apps/api-rs` | https://github.com/Qaci-Vietsoft/VietMeet | `main` | `88c4094c928f16440d3fe0e75c6f66a002411d92` |

Chưa đăng nhập bằng V-Eco: chỉ đọc `FECO_APP_DATA_DIR`. Cần máy chủ riêng (`apps/api-rs` + PostgreSQL + LiveKit SFU); không có máy chủ thì chỉ chạy được chế độ giao diện `VIETMEET_FAKE=1`.

## Dựng gói

V-Eco tự dựng gói từ mã nguồn (Rust stable, Git Bash trên Windows):

```bash
integrations/vietmeet/build.sh
scripts/dev-apps.sh vietmeet
```

`build.sh` lấy repo ở đúng commit trên vào `$FECO_EXT_DIR/vietmeet/src` (mặc định `~/.feco-dev-ext`; đặt `VIETMEET_SRC` để dùng bản checkout có sẵn), chạy `cargo build --release --locked -p desktop --target x86_64-pc-windows-msvc` (VietMeet đặt `+crt-static` cho target này), rồi sắp gói vào `$FECO_EXT_DIR/vietmeet/pkg` cùng `licenses/` và `SOURCE.txt`. Hàm dùng chung ở `integrations/lib.sh`. `scripts/dev-apps.sh vietmeet` ký gói vào kho TUF dev và ghi danh mục V-Store.

## Lưu ý

- **libwebrtc dựng sẵn.** Crate `livekit` tải thư viện libwebrtc dựng sẵn của LiveKit khi dựng; chủ dự án cho phép tải ngày 16/12/2026 (QUESTIONS.md 190). `build.sh` dừng với mã 2 cho tới khi đặt `LK_CUSTOM_WEBRTC` hoặc `VIETMEET_ALLOW_PREBUILT_WEBRTC=1`:

  ```bash
  VIETMEET_ALLOW_PREBUILT_WEBRTC=1 integrations/vietmeet/build.sh
  ```

  `build.sh` chạy cargo trong thư mục mã nguồn để cargo đọc `.cargo/config.toml` của VietMeet (`+crt-static`, cùng runtime tĩnh với libwebrtc); thiếu cấu hình này thì liên kết lỗi `LNK2005` (trùng `libcpmt.lib` và `msvcprt.lib`).
- **FFmpeg LGPL.** libwebrtc dựng sẵn bật H.264 qua FFmpeg của Chromium (`rtc_use_h264 = true`), giấy phép LGPL-2.1+, liên kết tĩnh vào `VietMeet.exe`. Chủ dự án duyệt ngoại lệ ngày 16/12/2026 (`third_party/license-exceptions.toml`, QUESTIONS.md 193); phát hành bằng `VIETMEET_ALLOW_LGPL_FFMPEG=1 scripts/dev-apps.sh vietmeet` (thiếu biến này thì dừng với mã 2, để không phát hành nhầm khi đổi bản libwebrtc).
- Repo chưa có giấy phép và chưa có tag phát hành; ghim commit `main` mới nhất (21/12/2026, gộp PR #49 với các mốc M11–M17; bản trước `47cdc5c`). Kho dev của V-Eco ghi số hiệu 0.1.2. libwebrtc vẫn là bản đã duyệt (`livekit` 0.13.0, `webrtc-sys` 0.4.0).
- **Đăng nhập F-Eco (mốc M16).** Máy chủ VietMeet (`apps/api-rs`, `src/v1/feco.rs`) nay đổi mã khởi chạy hoặc mã ủy quyền lấy danh tính bằng `POST {VIETMEET_FECO_URL}/v1/exchange` với client secret. Máy chủ V-Eco không có đường này (V-Eco dùng OIDC của Hydra), nên bản trong kho dev chưa đăng nhập được bằng V-Eco (QUESTIONS.md 229).
