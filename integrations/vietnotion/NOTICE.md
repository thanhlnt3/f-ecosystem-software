# VietNotion trong V-Eco: giấy phép

| Thành phần | Nguồn | Giấy phép | Tệp trong gói |
|---|---|---|---|
| `vietnotion-desktop` (vỏ Tauri, thư mục `desktop`) | https://github.com/Qaci-Vietsoft/VietNotion | MIT | `licenses/LICENSE` |
| Tauri, WRY, TAO và các thư viện Rust liên kết vào tệp chạy | crates.io | MIT OR Apache-2.0 (theo từng thư viện, xem `Cargo.lock` của VietNotion) | — |
| `vcruntime140.dll` (chỉ bản Windows, nếu có) | Microsoft Visual C++ Redistributable (được phép đi kèm app) | — | — |

Bản tích hợp này không sao chép mã nguồn VietNotion vào kho V-Eco; `build.sh` tải mã nguồn tại commit ghim trong `README.md` vào thư mục ngoài kho V-Eco để dựng gói.

Gói chỉ chứa vỏ ứng dụng máy tính. Giao diện và máy chủ VietNotion chạy trên mạng (xem `README.md`), không nằm trong gói.
