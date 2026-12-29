# Tích hợp VietCalendar với V-Eco

VietCalendar là ứng dụng lịch làm việc và lịch âm Việt Nam (Rust, egui) cho hệ sinh thái V-Eco, dùng được ngay không cần đăng nhập. Các tính năng chính:
- xem Ngày, Tuần, Tháng, Năm, Lịch biểu;
- lịch âm Việt Nam (1900–2099), ngày lễ, ngày làm việc bù, lặp lại theo âm lịch và dương lịch;
- lịch, danh bạ, sinh nhật và giờ làm việc lưu trên máy;
- liên kết Google, Microsoft, Apple (CalDAV), link `.ics`; mời khách và trả lời lời mời qua chính tài khoản Google hoặc Outlook đó;
- nhắc lịch bằng thông báo hệ điều hành (lịch Google có thêm nhắc qua email), nhập/xuất `.ics`.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop (`apps/desktop`) | https://github.com/Qaci-Vietsoft/VietCalendar | `v0.1.4` | `866fffdc43335c78fe658d1a1027766153e56b31` |

- Trong V-Eco, VietCalendar là **app desktop** không cần máy chủ: VietLauncher cài, mở, cập nhật và gỡ nó như mọi app con, và truyền `FECO_APP_DATA_DIR` làm nơi lưu dữ liệu.
- Bản 0.1.4 **không đăng nhập V-Eco**, nên V-Eco không tạo client OAuth và không cấp mã khởi chạy cho app. Lịch trên máy chủ VietCalendar, chia sẻ lịch, đặt phòng họp không có trong bản này.
- Mã máy chủ (`apps/api-rs`) vẫn còn trong repo VietCalendar cho người tự vận hành (đặt `VIETCALENDAR_SERVER_URL`); V-Eco không tích hợp phần đó.
- Hướng dẫn chạy thử trên Linux: [`THU-NGHIEM.md`](THU-NGHIEM.md).

## Dựng gói

V-Eco tự dựng gói từ mã nguồn. Cần Rust (1.85+) và Git (trên Windows dùng Git Bash).

```bash
integrations/vietcalendar/build.sh
scripts/dev-apps.sh vietcalendar
```

`build.sh` làm các bước sau:
1. lấy repo `Qaci-Vietsoft/VietCalendar` ở đúng commit trên vào `$FECO_EXT_DIR/vietcalendar/src` (mặc định `~/.feco-dev-ext/vietcalendar/src`; đặt `VIETCALENDAR_SRC` để dùng bản checkout có sẵn ở đúng commit);
2. chạy `cargo build --release --locked -p vietcalendar-desktop`;
3. chạy `v-dev validate` trên `apps/desktop/f-app.toml`;
4. sắp gói vào `~/.feco-dev-ext/vietcalendar/pkg` (hoặc thư mục truyền vào tham số 1) gồm tệp chạy theo nền tảng (`vietcalendar-desktop`, `vietcalendar-desktop.exe` hoặc `VietCalendar.app`), `assets/`, `licenses/` (`LICENSE`, `V-ECO-NOTICE.md`) và `SOURCE.txt`; trên Windows/macOS chạy thêm `v-dev pack`.

`scripts/dev-apps.sh vietcalendar` ký gói vào kho TUF dev và ghi danh mục V-Store.

**Liên kết Google, Microsoft:** bản dựng từ mã nguồn không có client ID của hai nhà cung cấp, nên chưa liên kết được. Đặt `VIETCAL_GOOGLE_CLIENT_ID`, `VIETCAL_GOOGLE_CLIENT_SECRET`, `VIETCAL_MS_CLIENT_ID` (lúc dựng, hoặc trong môi trường của VietLauncher) bằng client của bạn; không commit các giá trị này. Các ZIP `VietCalendar-*-feco.zip` trong [bản phát hành v0.1.4](https://github.com/Qaci-Vietsoft/VietCalendar/releases/tag/v0.1.4) do pipeline của tác giả dựng, pipeline đó đưa client ID vào lúc dựng.

Lưu ý trên Windows: nếu tên thư mục người dùng có ký tự đặc biệt hoặc dấu cách, đặt `FECO_EXT_DIR=D:/veco-dev-ext` để tránh lỗi đường dẫn giữa Git Bash và Python.

## Quét bảo mật và giấy phép

- Kết quả quét commit `866fffd`: critical 0, high 0, medium 18 (`SCAN.md`, ngoại lệ trong `scan-allow.toml`).
- Giấy phép và nguồn: `NOTICE.md`.
