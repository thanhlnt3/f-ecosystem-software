# VietCalendar trong V-Eco: giấy phép

| Thành phần | Nguồn | Giấy phép | Tệp trong gói |
|---|---|---|---|
| `vietcalendar-desktop` | https://github.com/Qaci-Vietsoft/VietCalendar (`apps/desktop`) | MIT | `licenses/LICENSE` |
| `fsdk` (vendored trong `apps/desktop/vendor/fsdk`) | https://github.com/thanhlnt3/f-ecosystem-software (`sdk/rust`) | MIT OR Apache-2.0 | `licenses/V-ECO-NOTICE.md` |
| `vcruntime140.dll` (chỉ bản Windows, nếu có) | Microsoft Visual C++ Redistributable (được phép đi kèm app) | — | — |

Bản tích hợp này không sao chép mã nguồn VietCalendar vào kho V-Eco; `build.sh` tải mã nguồn tại commit ghim trong `README.md` vào thư mục ngoài kho V-Eco để dựng gói.
