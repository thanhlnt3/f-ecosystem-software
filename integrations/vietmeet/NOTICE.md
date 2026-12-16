# VietMeet trong V-Eco: giấy phép

| Thành phần | Nguồn | Giấy phép | Tệp trong gói |
|---|---|---|---|
| `VietMeet.exe` (gói `desktop`) | https://github.com/Qaci-Vietsoft/VietMeet | chưa có (repo không có LICENSE, không có trường `license`) | — |
| Font Be Vietnam Pro | `apps/desktop/assets/fonts` | OFL-1.1 | `licenses/OFL-be-vietnam-pro.txt` |
| libwebrtc (qua crate `livekit`/`webrtc-sys`) | bản dựng sẵn `webrtc-a6e4448` của LiveKit (https://github.com/livekit/rust-sdks/releases), do `webrtc-sys-build` 0.3.22 tải khi dựng | BSD-3-Clause (WebRTC); kèm abseil, BoringSSL, libaom, libvpx, opus, openh264, dav1d…; **FFmpeg LGPL-2.1+ liên kết tĩnh** (QUESTIONS.md 193) | `licenses/libwebrtc-LICENSE.md` |
| `vcruntime140.dll` (bản Windows) | Microsoft Visual C++ Redistributable (được phép đi kèm app) | — | — |

Bản tích hợp này không sao chép mã nguồn VietMeet vào kho V-Eco; `build.sh` tải mã nguồn tại commit ghim trong `README.md` vào thư mục ngoài kho V-Eco để dựng gói.
