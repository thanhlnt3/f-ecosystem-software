# NOTICE

VietCalendar (https://github.com/XyzHuy/vietcalendar) — ứng dụng desktop (`apps/desktop`) được phát hành theo giấy phép **MIT** (`apps/desktop/LICENSE` trong gói).

## Thành phần đi kèm

| Thành phần | Nguồn | Giấy phép |
|---|---|---|
| `vietcalendar-desktop` | https://github.com/XyzHuy/vietcalendar (`apps/desktop`) | MIT |
| `fsdk` (vendored trong `apps/desktop/vendor/fsdk`) | https://github.com/thanhlnt3/f-ecosystem-software (`sdk/rust` @ `988a0937fd8ec8ae2fcef94b67600a0c5a15c6ff`) | MIT OR Apache-2.0 |

Bản tích hợp này không sao chép mã nguồn VietCalendar vào kho F-Eco; `build.sh` tải mã nguồn tại commit ghim trong `VIETCALENDAR_COMMIT` vào thư mục ngoài kho F-Eco để dựng gói.
