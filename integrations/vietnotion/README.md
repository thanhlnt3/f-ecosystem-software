# Tích hợp VietNotion với V-Eco

VietNotion là không gian làm việc tri thức tiếng Việt (ghi chú theo khối, bảng dữ liệu, tìm kiếm không dấu, trợ lý AI che thông tin định danh); bản máy tính là vỏ Tauri mở bản web VietNotion trong cửa sổ riêng.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop (`desktop/src-tauri`, Tauri 2) | https://github.com/Qaci-Vietsoft/VietNotion | `VietNotion-v1.4` | `7f33833e070c822bed161de817c82f0fcc4842be` |

Chưa đăng nhập bằng V-Eco: cửa sổ mở `https://vietnotion-qaci.pages.dev`, đăng nhập bằng Google hoặc email của VietNotion. Cần mạng và WebView2 Runtime.

## Dựng gói

V-Eco tự dựng gói từ mã nguồn (Rust stable, Git Bash trên Windows):

```bash
integrations/vietnotion/build.sh
scripts/dev-apps.sh vietnotion
```

`build.sh` lấy repo ở đúng commit trên vào `$FECO_EXT_DIR/vietnotion/src` (mặc định `~/.feco-dev-ext`; đặt `VIETNOTION_SRC` để dùng bản checkout có sẵn), chạy `cargo build --release --locked --features tauri/custom-protocol` trong `desktop/src-tauri` (không cần Node: `desktop/dist` có sẵn), rồi sắp gói vào `$FECO_EXT_DIR/vietnotion/pkg` cùng `licenses/` và `SOURCE.txt`. Hàm dùng chung ở `integrations/lib.sh`. `scripts/dev-apps.sh vietnotion` ký gói vào kho TUF dev và ghi danh mục V-Store.

## Lưu ý

- `f-app.toml` của VietNotion (`desktop/f-app.toml`): id `vietnotion`, 1.4.0, MIT, quyền mạng và thư mục Tài liệu, Tải xuống.
- App không chạy ngoại tuyến: nội dung là trang web do VietNotion vận hành.
