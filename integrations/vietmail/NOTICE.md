# VietMail trong V-Eco: giấy phép

| Thành phần | Nguồn | Giấy phép | Tệp trong gói |
|---|---|---|---|
| `vietmail-desktop.exe` | https://github.com/Qaci-Vietsoft/VietMail | Proprietary (`f-app.toml`; repo không có tệp LICENSE) | `licenses/f-app.toml` |
| Font Be Vietnam Pro | `crates/ui-egui/assets/fonts` | OFL-1.1 | `licenses/OFL-be-vietnam-pro.txt` |
| `vcruntime140.dll` (bản Windows) | Microsoft Visual C++ Redistributable (được phép đi kèm app) | — | — |

Bản tích hợp này không sao chép mã nguồn VietMail vào kho V-Eco; `build.sh` tải mã nguồn tại commit ghim trong `README.md` vào thư mục ngoài kho V-Eco để dựng gói.
