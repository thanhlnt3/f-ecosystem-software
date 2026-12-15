# VietSlide trong V-Eco: giấy phép

| Thành phần | Nguồn | Giấy phép | Tệp trong gói |
|---|---|---|---|
| `VietSlide.exe` (gói `deckcraft`, bản fork DeckCraft) | https://github.com/Qaci-Vietsoft/VietSlide (`deckcraft-base`) | MIT OR Apache-2.0 | `licenses/LICENSE-MIT`, `licenses/LICENSE-APACHE`, `licenses/NOTICE`, `licenses/ATTRIBUTION.md` |
| Thư viện, font, từ điển bên thứ ba | theo `deckcraft-base/licenses/`, `THIRD_PARTY_NOTICES.md` | MIT, OFL-1.1, … | `licenses/`, `licenses/fonts/` |
| `vcruntime140.dll` (bản Windows) | Microsoft Visual C++ Redistributable (được phép đi kèm app) | — | — |

Bản tích hợp này không sao chép mã nguồn VietSlide vào kho V-Eco; `build.sh` tải mã nguồn tại commit ghim trong `README.md` vào thư mục ngoài kho V-Eco để dựng gói.
