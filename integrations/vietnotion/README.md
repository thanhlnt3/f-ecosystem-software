# Tích hợp VietNotion với V-Eco

VietNotion là không gian làm việc tri thức tiếng Việt (ghi chú theo khối, bảng dữ liệu, tìm kiếm không dấu, trợ lý AI che thông tin định danh); bản máy tính là vỏ Tauri mở bản web VietNotion trong cửa sổ riêng.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop (`desktop/src-tauri`, Tauri 2) | https://github.com/Qaci-Vietsoft/VietNotion | `VietNotion-v1.8` | `dafa52b8c53306eb0e394b4720133dc85999c58f` |

Chưa đăng nhập bằng V-Eco: cửa sổ mở `https://vietnotion-qaci.pages.dev`, đăng nhập bằng Google hoặc email của VietNotion. Cần mạng và WebView2 Runtime.

## Dựng gói

V-Eco tự dựng gói từ mã nguồn (Rust stable, Git Bash trên Windows):

```bash
integrations/vietnotion/build.sh
scripts/dev-apps.sh vietnotion
```

`build.sh` lấy repo ở đúng commit trên vào `$FECO_EXT_DIR/vietnotion/src` (mặc định `~/.feco-dev-ext`; đặt `VIETNOTION_SRC` để dùng bản checkout có sẵn), chạy `cargo build --release --locked --features tauri/custom-protocol` trong `desktop/src-tauri` (không cần Node: `desktop/dist` có sẵn), rồi sắp gói vào `$FECO_EXT_DIR/vietnotion/pkg` cùng `licenses/` và `SOURCE.txt`. Hàm dùng chung ở `integrations/lib.sh`. `scripts/dev-apps.sh vietnotion` ký gói vào kho TUF dev và ghi danh mục V-Store.

## Lưu ý

- `f-app.toml` của VietNotion (`desktop/f-app.toml`): id `vietnotion`, 1.8.0, MIT, quyền mạng và thư mục Tài liệu, Tải xuống.
- App không chạy ngoại tuyến: nội dung là trang web do VietNotion vận hành.
- Từ 1.7, lần đầu mở app có tour hướng dẫn ngắn ngay trên giao diện (Trang chủ và trang soạn thảo), xem lại bằng nút Hướng dẫn ở chân thanh bên. Tour chạy hoàn toàn trong trang web VietNotion, không cần quyền mới.
- Từ 1.8: logo VietNotion chính thức, nút đổi Sáng / Tối / Theo máy, nút Nhập tệp, đường dẫn trang; sửa kéo thả khối trong app desktop (tắt `dragDropEnabled` của Tauri để kéo thả HTML trong trang chạy được), Telex lặp ký tự với phím tắt Markdown, mất gạch chân và màu chữ, chữ bị nhân đôi khi mạng chậm. Không cần quyền mới.
- Trợ lý AI mặc định dùng mô hình do máy chủ VietNotion cấu hình. Từ 1.6, người dùng có thể nhập khoá API Claude, OpenAI hoặc Gemini của riêng mình trong hộp "Trợ lý AI": khoá chỉ giữ trong phiên của cửa sổ, đi kèm từng yêu cầu tới máy chủ VietNotion; máy chủ che thông tin định danh rồi mới gọi dịch vụ và không lưu khoá. App không dùng `fsdk::ai` của V-Eco.
