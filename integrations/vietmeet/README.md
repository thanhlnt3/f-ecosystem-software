# Tích hợp VietMeet với V-Eco

VietMeet là ứng dụng họp trực tuyến cho hệ sinh thái VietSoft/V-Eco (bản PoC): tạo hoặc vào phòng bằng mã, họp 2–4 người có hình, tiếng, chia sẻ màn hình và chat tiếng Việt qua máy chủ LiveKit.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop (`apps/desktop`), máy chủ `apps/api-rs` | https://github.com/Qaci-Vietsoft/VietMeet | `main` | `208717c84a373f4c13f581bb2c6d79c737f46cd2` |

Chưa đăng nhập bằng V-Eco: chỉ đọc `FECO_APP_DATA_DIR`. Cần máy chủ riêng (`apps/api-rs` + PostgreSQL + LiveKit SFU); không có máy chủ thì chỉ chạy được chế độ giao diện `VIETMEET_FAKE=1`.

## Dựng gói

V-Eco tự dựng gói từ mã nguồn (Rust stable, Git Bash trên Windows):

```bash
integrations/vietmeet/build.sh
scripts/dev-apps.sh vietmeet
```

`build.sh` lấy repo ở đúng commit trên vào `$FECO_EXT_DIR/vietmeet/src` (mặc định `~/.feco-dev-ext`; đặt `VIETMEET_SRC` để dùng bản checkout có sẵn), chạy `cargo build --release --locked -p desktop --target x86_64-pc-windows-msvc` (VietMeet đặt `+crt-static` cho target này), rồi sắp gói vào `$FECO_EXT_DIR/vietmeet/pkg` cùng `licenses/` và `SOURCE.txt`. Hàm dùng chung ở `integrations/lib.sh`. `scripts/dev-apps.sh vietmeet` ký gói vào kho TUF dev và ghi danh mục V-Store.

## Lưu ý

- **Chưa dựng.** Crate `livekit` tải thư viện libwebrtc dựng sẵn từ Internet khi dựng; theo quy tắc của dự án, việc này cần chủ dự án cho phép riêng (QUESTIONS.md). `build.sh` dừng với mã 2 cho tới khi đặt `LK_CUSTOM_WEBRTC` hoặc `VIETMEET_ALLOW_PREBUILT_WEBRTC=1`.
- Repo chưa có giấy phép và chưa có tag phát hành; ghim commit `main` mới nhất.
