# Tích hợp VietWord với V-Eco

VietWord là trình soạn thảo văn bản của bộ VietSoft viết bằng Rust: mở và lưu .docx tương thích Microsoft Word, kiểm tra chính tả, tìm không dấu, sắp xếp theo chữ cái tiếng Việt, mẫu văn bản theo Nghị định 30.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop (`crates/vw-app`, tệp `vietword`) | https://github.com/Qaci-Vietsoft/VietWord | `main` | `fa5a0d378938baa485fd52e613850d1fadc0bb19` |

Chưa đăng nhập bằng V-Eco (ADR-0006 của VietWord mới là kế hoạch).

## Dựng gói

V-Eco tự dựng gói từ mã nguồn (Rust stable, Git Bash trên Windows):

```bash
integrations/vietword/build.sh
scripts/dev-apps.sh vietword
```

`build.sh` lấy repo ở đúng commit trên vào `$FECO_EXT_DIR/vietword/src` (mặc định `~/.feco-dev-ext`; đặt `VIETWORD_SRC` để dùng bản checkout có sẵn), chạy `cargo build --release --locked -p vw-app` (chỉ phụ thuộc crates.io), rồi sắp gói vào `$FECO_EXT_DIR/vietword/pkg` cùng `licenses/` và `SOURCE.txt`. Hàm dùng chung ở `integrations/lib.sh`. `scripts/dev-apps.sh vietword` ký gói vào kho TUF dev và ghi danh mục V-Store.

## Lưu ý

- Repo chưa có giấy phép và chưa có tag; ghim commit `main` mới nhất (gộp PR #7 ngày 16/12/2026; bản trước `32fe3d7`, gộp PR #3).
- Từ bản này VietWord có trợ lý AI dùng khóa riêng hoặc tài khoản tổ chức, công cụ dòng lệnh `vietword-cli` (chưa đưa vào gói) và nút "Thêm vào Claude Desktop", "Thêm vào Cursor" ghi cấu hình MCP vào hai app đó khi người dùng bấm (QUESTIONS.md 214). Chỉ đưa vào kho dev cho tới khi chủ dự án quyết định giấy phép (QUESTIONS.md).
- Chưa có tệp biểu tượng; danh mục dùng biểu tượng mặc định.
