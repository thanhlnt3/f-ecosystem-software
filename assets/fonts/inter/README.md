# Inter

Phông chữ chính của giao diện web VietSoft (thay Be Vietnam Pro từ 15/12/2026, theo lựa chọn của
chủ dự án). Inter của Rasmus Andersson (https://github.com/rsms/inter), có đủ dấu tiếng Việt.

- Giấy phép: SIL Open Font License 1.1 (`OFL.txt`), nằm trong danh sách được phép của
  `specs/dependency-licensing`.
- Nguồn tệp: gói npm `@fontsource/inter` 5.3.2 (bản dựng từ Google Fonts), các tập con
  `vietnamese`, `latin`, `latin-ext`, độ đậm 400, 500, 700, 800.
- veco-server nhúng các tệp này lúc dựng và phục vụ ở `/fonts/{tên-tệp}` (`ui_prefs::font`), nên
  trình duyệt không gọi dịch vụ phông bên ngoài.
- VietLauncher (egui chỉ đọc `ttf`/`otf`) nhúng các tệp `inter-*-400-normal.ttf` và
  `inter-*-700-normal.ttf`: chuyển nguyên định dạng từ các tệp `woff2` cùng tên bằng fontTools
  (`TTFont(...).flavor = None`), không sửa glyph hay tên phông. Phông hệ thống chỉ làm dự phòng
  cho ký tự Inter không có (chữ Nhật, mũi tên).
