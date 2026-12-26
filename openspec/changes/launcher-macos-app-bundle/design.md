# Design

## D1. DMG để cài lần đầu, zip để tự cập nhật
VietLauncher chỉ giải nén được zip, nên bản tự cập nhật vẫn là zip, nay chứa `VietLauncher.app`. DMG chứa cùng
`.app` đó và lối tắt Applications.

Trang `/download` chỉ lấy tệp từ kho TUF (QUESTIONS 222), nên DMG cũng được ký vào kho, cùng mã app
`feco-launcher` và phiên bản, với nền tảng `macos-arm64-dmg` và không có `entry`. VietLauncher đã cài lọc theo
nền tảng của máy và bỏ target không có `entry`, nên không bản nào nhận nhầm DMG. Phương án khác đã loại: ký DMG
thay zip (hỏng tự cập nhật của mọi bản đã cài); địa chỉ tải riêng trỏ tới Blob (container riêng tư, trái
QUESTIONS 222). Trang tải coi hai target là một loại máy: phiên bản mới nhất, bằng nhau thì lấy DMG.

## D2. App đóng kèm
Đưa gói vào kho TUF cần khóa ký của máy chủ, nên bản thử mang sẵn gói trong `Contents/Resources/apps/`.
- Danh sách gói (phiên bản, độ dài, SHA-256) nhúng vào chương trình lúc dựng (`FECO_LAUNCHER_BUNDLED_FILE`),
  tin cậy ngang `root.json` nhúng sẵn. SHA-256 kiểm lúc cài, cùng chỗ với gói tải về.
- Kho luôn thắng khi có cùng phiên bản hoặc mới hơn; app đóng kèm lấy `client_id` theo kho.
- Vẫn phải đăng nhập và xin giấy phép. Chỉ khi máy chủ trả 404 `not_found` (chưa có app trong danh mục) thì
  gói đóng kèm mới cài được không cần giấy phép; app có giá (402) vẫn phải mua.
- Quyết định "là gói đóng kèm" so theo SHA-256 nhúng trong chương trình, không tin cờ trong `state.json`.

## D3. Tự cập nhật thay cả gói
Thay riêng tệp chạy trong `.app` làm hỏng chữ ký của gói, nên bản cập nhật thay cả `VietLauncher.app`. Gói
trong kho không có `.app` (1.26.5 trở về trước) không được đề nghị khi đang chạy từ `.app`. Bản đang chạy
ngoài `.app` vẫn cập nhật như cũ: chép tệp chạy trong gói, nên vẫn là tệp chạy trần cho tới khi cài từ DMG.

## D4. Quyền camera, micro
App con là tiến trình con nên macOS gán yêu cầu quyền cho VietLauncher: `Info.plist` có mô tả camera, micro và
entitlements có hai quyền này.
