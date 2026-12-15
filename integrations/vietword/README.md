# Tích hợp VietWord với V-Eco

VietWord là trình soạn thảo văn bản của bộ VietSoft viết bằng Rust: mở và lưu .docx tương thích Microsoft Word, kiểm tra chính tả, tìm không dấu, sắp xếp theo chữ cái tiếng Việt, mẫu văn bản theo Nghị định 30.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop (`crates/vw-app`, tệp `vietword`) | https://github.com/Qaci-Vietsoft/VietWord | `main` | `32fe3d7fd21317d5019d5c7aa108e93c610beb7c` |

Chưa đăng nhập bằng V-Eco (ADR-0006 của VietWord mới là kế hoạch).

## Dựng gói

V-Eco tự dựng gói từ mã nguồn (Rust stable, Git Bash trên Windows):

```bash
integrations/vietword/build.sh
scripts/dev-apps.sh vietword
```

`build.sh` lấy repo ở đúng commit trên vào `$FECO_EXT_DIR/vietword/src` (mặc định `~/.feco-dev-ext`; đặt `VIETWORD_SRC` để dùng bản checkout có sẵn), chạy `cargo build --release --locked -p vw-app` (chỉ phụ thuộc crates.io), rồi sắp gói vào `$FECO_EXT_DIR/vietword/pkg` cùng `licenses/` và `SOURCE.txt`. Hàm dùng chung ở `integrations/lib.sh`. `scripts/dev-apps.sh vietword` ký gói vào kho TUF dev và ghi danh mục V-Store.

## Lưu ý

- Repo chưa có giấy phép và chưa có tag; ghim commit `main` mới nhất (gộp PR #3, khung ứng dụng). Chỉ đưa vào kho dev cho tới khi chủ dự án quyết định giấy phép (QUESTIONS.md).
- Chưa có tệp biểu tượng; danh mục dùng biểu tượng mặc định.
