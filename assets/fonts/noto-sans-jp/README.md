# Noto Sans JP

Phông chữ tiếng Nhật của VietLauncher (thử nghiệm từ 16/12/2026, theo yêu cầu của chủ dự án), thay
cho phông Yu Gothic/Meiryo của hệ điều hành để chữ Nhật giống nhau trên mọi máy.

- Giấy phép: SIL Open Font License 1.1 (`OFL.txt`), nằm trong danh sách được phép của
  `specs/dependency-licensing`. Reserved Font Name là "Source"; các tệp ở đây giữ tên "Noto Sans JP".
- Nguồn: `ofl/notosansjp/NotoSansJP[wght].ttf` trong kho github.com/google/fonts (bản trên Google
  Fonts).
- `NotoSansJP-Regular.ttf` (wght 400) và `NotoSansJP-Bold.ttf` (wght 700): tách bản tĩnh từ phông
  biến thiên bằng fontTools (`varLib.instancer`), không sửa glyph. VietLauncher nhúng hai tệp này
  (khoảng 11,5 MB) vào chương trình.
