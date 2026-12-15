# Tích hợp VietMail với V-Eco

VietMail là ứng dụng email desktop thuần Rust cho Windows: Gmail, IMAP/SMTP và JMAP, đọc và soạn ngoại tuyến, đồng bộ hai chiều, tìm tiếng Việt không dấu, cảnh báo lừa đảo và tệp đính kèm nguy hiểm.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop (`crates/ui-egui`, tệp `vietmail-desktop`) | https://github.com/Qaci-Vietsoft/VietMail | `v0.1.0` | `89352815af38408c4035a3361f46d89e5dafcd8e` |

Đăng nhập bằng V-Eco: VietMail đọc `FECO_LAUNCH_CODE`, `FECO_CLIENT_ID`, `FECO_ISSUER_URL`, `FECO_SERVER_URL`, `FECO_APP_DATA_DIR` (`crates/host/src/feco.rs`); mở trực tiếp thì dùng PKCE với redirect `http://127.0.0.1:47280/callback`, scope `openid offline_access profile`. `scripts/dev-apps.sh vietmail` tạo client OAuth công khai với redirect và scope đó (thêm `email` tùy chọn như `f-app.toml`).

## Dựng gói

V-Eco tự dựng gói từ mã nguồn (Rust stable, Git Bash trên Windows):

```bash
integrations/vietmail/build.sh
scripts/dev-apps.sh vietmail
```

`build.sh` lấy repo ở đúng commit trên vào `$FECO_EXT_DIR/vietmail/src` (mặc định `~/.feco-dev-ext`; đặt `VIETMAIL_SRC` để dùng bản checkout có sẵn), chạy `cargo build --release --locked -p vietmail-ui-egui --bin vietmail-desktop`, không nhúng khóa Google hay Gemini, rồi sắp gói vào `$FECO_EXT_DIR/vietmail/pkg` cùng `licenses/` và `SOURCE.txt`. Hàm dùng chung ở `integrations/lib.sh`. `scripts/dev-apps.sh vietmail` ký gói vào kho TUF dev và ghi danh mục V-Store.

## Lưu ý

- Giấy phép `Proprietary`: mã của công ty (QUESTIONS.md 157 cho phép đưa vào đề xuất tích hợp). Chưa phát hành ra ngoài kho dev cho tới khi chủ dự án duyệt (QUESTIONS.md).
- Chưa có biểu tượng app được duyệt (README của VietMail); danh mục dùng biểu tượng mặc định.
- VietMail không cần máy chủ riêng; người dùng thêm hộp thư IMAP/SMTP hoặc JMAP của mình.
