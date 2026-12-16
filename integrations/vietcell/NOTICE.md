# VietCell trong V-Eco: giấy phép

| Thành phần | Nguồn | Giấy phép | Tệp trong gói |
|---|---|---|---|
| `vietcell.exe`, `vietcell-cli.exe` | https://github.com/Qaci-Vietsoft/VietCell | MIT OR Apache-2.0 (`Cargo.toml`; repo chưa có tệp LICENSE) | `licenses/ATTRIBUTION.md`, `licenses/licences.toml` |
| craft-libs, gridcraft, KaTeX (ratex) | `third_party/` | MIT | `licenses/third-party/` |
| Font Be Vietnam Pro | `assets/fonts` | OFL-1.1 | `licenses/OFL-be-vietnam-pro.txt` |
| `vcruntime140.dll` (bản Windows) | Microsoft Visual C++ Redistributable (được phép đi kèm app) | — | — |

Bản tích hợp này không sao chép mã nguồn VietCell vào kho V-Eco; `build.sh` tải mã nguồn tại commit ghim trong `README.md` vào thư mục ngoài kho V-Eco để dựng gói.
