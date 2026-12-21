# Tích hợp VietWord với V-Eco

VietWord là trình soạn thảo văn bản của bộ VietSoft viết bằng Rust: mở và lưu .docx tương thích Microsoft Word, kiểm tra chính tả, tìm không dấu, sắp xếp theo chữ cái tiếng Việt, mẫu văn bản theo Nghị định 30.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop (`crates/vw-app`, tệp `vietword`) | https://github.com/Qaci-Vietsoft/VietWord | `v0.1.0` | `c7f8230f4385ca9962723fc194d90a4ca7e91dcb` |

Chưa đăng nhập bằng V-Eco (ADR-0006 của VietWord mới là kế hoạch).

## Dựng gói

V-Eco tự dựng gói từ mã nguồn (Rust stable, Git Bash trên Windows):

```bash
integrations/vietword/build.sh
scripts/dev-apps.sh vietword
```

`build.sh` lấy repo ở đúng commit trên vào `$FECO_EXT_DIR/vietword/src` (mặc định `~/.feco-dev-ext`; đặt `VIETWORD_SRC` để dùng bản checkout có sẵn), chạy `cargo build --release --locked -p vw-app` (chỉ phụ thuộc crates.io), rồi sắp gói vào `$FECO_EXT_DIR/vietword/pkg` cùng `licenses/` và `SOURCE.txt`. Hàm dùng chung ở `integrations/lib.sh`. `scripts/dev-apps.sh vietword` ký gói vào kho TUF dev và ghi danh mục V-Store.

## Lưu ý

- Repo chưa có giấy phép. Ghim tag `v0.1.0`, bản phát hành đầu tiên của VietWord (21/12/2026, gộp PR #12, #13; bản trước `main` tại `fa5a0d3`). Kho dev của V-Eco ghi số hiệu 0.1.2, vì 0.1.0 và 0.1.1 đã dùng cho hai bản `main` trước (`32fe3d7`, `fa5a0d3`) và VietLauncher chỉ cập nhật lên số hiệu cao hơn. V-Eco không dùng ZIP đính kèm bản phát hành mà tự dựng từ mã nguồn.
- Từ v0.1.0 trợ lý AI nằm trong khung bên cạnh như VietSlide và dùng thêm gói ChatGPT, mô hình trên máy (Ollama, LM Studio); cổng MCP cho app AI khác tắt sẵn. Gói V-Eco chưa có `vietsoft-mcp.exe` và `vietword-cli.exe` đi kèm bản phát hành của VietWord.
- Từ bản này VietWord có trợ lý AI dùng khóa riêng hoặc tài khoản tổ chức, công cụ dòng lệnh `vietword-cli` (chưa đưa vào gói) và nút "Thêm vào Claude Desktop", "Thêm vào Cursor" ghi cấu hình MCP vào hai app đó khi người dùng bấm (QUESTIONS.md 214). Chỉ đưa vào kho dev cho tới khi chủ dự án quyết định giấy phép (QUESTIONS.md).
- Chưa có tệp biểu tượng; danh mục dùng biểu tượng mặc định.
