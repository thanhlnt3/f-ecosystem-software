# Tích hợp VietSlide với V-Eco

VietSlide là ứng dụng soạn thảo và trình chiếu bài thuyết trình (.pptx, .deckcraft) viết bằng Rust, tối ưu cho tiếng Việt, xuất PDF, ODP và ảnh, có trợ lý AI (người dùng tự nhập khóa) và kết nối MCP/CLI cho AI agent.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop (`deckcraft-base/apps/deckcraft`) | https://github.com/Qaci-Vietsoft/VietSlide | `main` | `08292760eabf7a1b78dd32748dc2df37781182ad` |

Chưa đăng nhập bằng V-Eco (không dùng `fsdk`); VietLauncher cài, mở, cập nhật và gỡ như mọi app.

## Dựng gói

V-Eco tự dựng gói từ mã nguồn (Rust stable, Git Bash trên Windows):

```bash
integrations/vietslide/build.sh
scripts/dev-apps.sh vietslide
```

`build.sh` lấy repo ở đúng commit trên vào `$FECO_EXT_DIR/vietslide/src` (mặc định `~/.feco-dev-ext`; đặt `VIETSLIDE_SRC` để dùng bản checkout có sẵn), chạy `cargo build --release --locked -p deckcraft` trong `deckcraft-base/` (như `build-vietslide.ps1` của VietSlide), đổi tên thành `VietSlide.exe`, kèm giấy phép và `dictionaries/`, rồi sắp gói vào `$FECO_EXT_DIR/vietslide/pkg` cùng `licenses/` và `SOURCE.txt`. Hàm dùng chung ở `integrations/lib.sh`. `scripts/dev-apps.sh vietslide` ký gói vào kho TUF dev và ghi danh mục V-Store.

## Lưu ý

- Bản dựng dùng Rust stable (`RUSTUP_TOOLCHAIN=stable`) thay cho 1.100.1 trong `rust-toolchain.toml`; `rust-version` của gói là 1.95.
- Cây phụ thuộc có `aws-lc-sys` (qua rustls, sigstore). Giấy phép của nó gồm điều khoản OpenSSL, chưa có trong danh sách cho phép (QUESTIONS.md).
- Tính năng AI của VietSlide dùng khóa Gemini, OpenAI hoặc Ollama do người dùng nhập, chưa dùng AI của V-Eco (`fsdk::ai`).
- Ghim `main` tại `0829276` (21/12/2026): 19 commit sửa lỗi ngày 18–20/12/2026 sau tag `v0.2-beta` (`ced7a75`). VietSlide chưa gắn tag mới nên kho dev của V-Eco ghi số hiệu 0.2.1-beta.
