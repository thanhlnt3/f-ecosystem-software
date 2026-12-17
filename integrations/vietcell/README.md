# Tích hợp VietCell với V-Eco

VietCell là ứng dụng bảng tính viết thuần Rust, lấy hành vi Microsoft Excel làm mục tiêu tương thích, tiếng Việt là ngôn ngữ hạng nhất; mở và lưu XLSX, ODS, CSV, tính công thức, chạy ngoại tuyến.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop (`apps/vietcell`) và `apps/vietcell-cli` | https://github.com/Qaci-Vietsoft/VietCell | `handoff-2026.12.17-4cd98e8` | `4cd98e854232af449175a3e1e02156a79c348ab1` |

Chưa đăng nhập bằng V-Eco (VietCell chạy hoàn toàn ngoại tuyến, chưa có hợp đồng launcher).

## Dựng gói

V-Eco tự dựng gói từ mã nguồn (Rust stable, Git Bash trên Windows):

```bash
integrations/vietcell/build.sh
scripts/dev-apps.sh vietcell
```

`build.sh` lấy repo ở đúng commit trên vào `$FECO_EXT_DIR/vietcell/src` (mặc định `~/.feco-dev-ext`; đặt `VIETCELL_SRC` để dùng bản checkout có sẵn), chạy `cargo build --release --locked -p vietcell -p vietcell-cli`; cần Rust 1.100 (`RUSTUP_TOOLCHAIN=1.100.1`), rồi sắp gói vào `$FECO_EXT_DIR/vietcell/pkg` cùng `licenses/` và `SOURCE.txt`. Hàm dùng chung ở `integrations/lib.sh`. `scripts/dev-apps.sh vietcell` ký gói vào kho TUF dev và ghi danh mục V-Store.

## Lưu ý

- Ghim tag `handoff-2026.12.17-4cd98e8` (bằng `main` ngày 17/12/2026, gộp PR #67). ZIP đi kèm tag do thành viên dựng trên máy (`…-worktree.zip`), không phải CI, nên V-Eco không dùng ZIP đó mà tự dựng từ mã nguồn. Bản trước ghim `preview-2026.12.10-27e0ce0`.
- Từ bản này VietCell có trợ lý công thức AI (crate `assist`, chỉ crate này dùng mạng, khóa do người dùng nhập) và thư viện git `craft-print`, `craft-cfb` của storytold/craft-libs (ghim rev).
- **Cần Rust 1.100**: VietCell khai `rust-version = "1.100"`; chủ dự án cho phép tải bộ công cụ Rust 1.100.1 ngày 16/12/2026 (`rustup toolchain install 1.100.1 --profile minimal`), dựng bằng `RUSTUP_TOOLCHAIN=1.100.1 integrations/vietcell/build.sh`. Đã dựng và ký vào kho dev bản `0.1.0-preview.20261210` (QUESTIONS.md 189).
- Repo chưa có tệp LICENSE ở gốc; chỉ có trường `license` trong `Cargo.toml` (QUESTIONS.md).
- Chưa có tệp biểu tượng (biểu tượng cửa sổ vẽ bằng mã); danh mục dùng biểu tượng mặc định.
