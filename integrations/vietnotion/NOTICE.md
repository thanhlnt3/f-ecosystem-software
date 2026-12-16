# VietNotion trong V-Eco: giấy phép

| Thành phần | Nguồn | Giấy phép | Tệp trong gói |
|---|---|---|---|
| `vietnotion-desktop.exe` | https://github.com/Qaci-Vietsoft/VietNotion (`desktop/`) | MIT | `licenses/LICENSE` |
| Tauri 2, wry và các crate Rust | crates.io | MIT OR Apache-2.0 | theo crate |
| `vcruntime140.dll` (bản Windows) | Microsoft Visual C++ Redistributable (được phép đi kèm app) | — | — |

Bản tích hợp này không sao chép mã nguồn VietNotion vào kho V-Eco; `build.sh` tải mã nguồn tại commit ghim trong `README.md` vào thư mục ngoài kho V-Eco để dựng gói.
