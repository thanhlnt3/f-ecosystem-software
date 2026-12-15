# VietWord trong V-Eco: giấy phép

| Thành phần | Nguồn | Giấy phép | Tệp trong gói |
|---|---|---|---|
| `VietWord.exe` (gói `vw-app`) | https://github.com/Qaci-Vietsoft/VietWord | chưa quyết định (`Cargo.toml`: câu hỏi Q4, ADR-0013) | — |
| Font Be Vietnam Pro | `crates/vw-app/assets/fonts` | OFL-1.1 | `licenses/OFL-be-vietnam-pro.txt` |
| `vcruntime140.dll` (bản Windows) | Microsoft Visual C++ Redistributable (được phép đi kèm app) | — | — |

Bản tích hợp này không sao chép mã nguồn VietWord vào kho V-Eco; `build.sh` tải mã nguồn tại commit ghim trong `README.md` vào thư mục ngoài kho V-Eco để dựng gói.
