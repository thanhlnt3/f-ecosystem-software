# Tích hợp VietCell với V-Eco

VietCell là ứng dụng bảng tính viết thuần Rust, lấy hành vi Microsoft Excel làm mục tiêu tương thích, tiếng Việt là ngôn ngữ hạng nhất; mở và lưu XLSX, ODS, CSV, tính công thức, chạy ngoại tuyến.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| App desktop (`apps/vietcell`) và `apps/vietcell-cli` | https://github.com/Qaci-Vietsoft/VietCell | `preview-2026.12.10-27e0ce0` | `27e0ce06a2a0e3daae66c4079588cfa48dd1ea20` |

Chưa đăng nhập bằng V-Eco (VietCell chạy hoàn toàn ngoại tuyến, chưa có hợp đồng launcher).

## Dựng gói

V-Eco tự dựng gói từ mã nguồn (Rust stable, Git Bash trên Windows):

```bash
integrations/vietcell/build.sh
scripts/dev-apps.sh vietcell
```

`build.sh` lấy repo ở đúng commit trên vào `$FECO_EXT_DIR/vietcell/src` (mặc định `~/.feco-dev-ext`; đặt `VIETCELL_SRC` để dùng bản checkout có sẵn), chạy `cargo build --release --locked -p vietcell -p vietcell-cli`; cần Rust 1.100 (`RUSTUP_TOOLCHAIN=1.100.1`), rồi sắp gói vào `$FECO_EXT_DIR/vietcell/pkg` cùng `licenses/` và `SOURCE.txt`. Hàm dùng chung ở `integrations/lib.sh`. `scripts/dev-apps.sh vietcell` ký gói vào kho TUF dev và ghi danh mục V-Store.

## Lưu ý

- Ghim bản phát hành thử `preview-2026.12.10-27e0ce0`, không ghim `main`: `main` thêm in ấn qua `winprint` kéo theo `aws-lc-sys` và `cmake`.
- **Cần Rust 1.100**: VietCell khai `rust-version = "1.100"`; chủ dự án cho phép tải bộ công cụ Rust 1.100.1 ngày 16/12/2026 (`rustup toolchain install 1.100.1 --profile minimal`), dựng bằng `RUSTUP_TOOLCHAIN=1.100.1 integrations/vietcell/build.sh`. Đã dựng và ký vào kho dev bản `0.1.0-preview.20261210` (QUESTIONS.md 189).
- Repo chưa có tệp LICENSE ở gốc; chỉ có trường `license` trong `Cargo.toml` (QUESTIONS.md).
- Chưa có tệp biểu tượng (biểu tượng cửa sổ vẽ bằng mã); danh mục dùng biểu tượng mặc định.
