# VietLauncher tải từ trang web máy dev chạy được ngay

## Why

Chủ dự án báo (19/12/2026): tải VietLauncher từ trang `/download` của máy dev về chạy trên Windows thì báo
"thiếu FECO_LAUNCHER_CLIENT_ID". Gói do `scripts/dev-launcher.sh publish-self` ký là bản dựng không có cấu
hình đóng gói sẵn, chỉ chạy được khi `.dev/run-launcher.ps1` đặt biến môi trường. Bản phát hành từ pipeline
Azure đã đóng gói sẵn máy chủ, client ID và `root.json`, nên không bị. Máy dev còn khác ở chỗ Hydra chạy ở
cổng riêng (`127.0.0.1:4444`), trong khi cấu hình đóng gói sẵn hiện coi Hydra cùng địa chỉ máy chủ.

## What Changes

- Biến lúc dựng mới, tùy chọn: `FECO_LAUNCHER_BUILTIN_HYDRA`, địa chỉ Hydra khi khác máy chủ. Không đặt thì
  như trước (Hydra cùng địa chỉ máy chủ); cũng phải là HTTPS trừ khi trỏ vào máy này.
- `publish-self` tự dựng bản release với cấu hình máy dev đóng gói sẵn: máy chủ `http://127.0.0.1:8080/`,
  Hydra `http://127.0.0.1:4444/`, client ID trong `.dev/launcher-client-id`, `root.json` của kho dev. Biến
  môi trường lúc chạy vẫn được ưu tiên, nên `.dev/run-launcher.ps1` chạy như cũ.
- Không đổi: pipeline Azure, thứ tự ưu tiên cấu hình của launcher.

## Capabilities

### Modified Capabilities
- `launcher`: thêm yêu cầu bản VietLauncher của kho dev chạy được ngay khi tải từ trang web.

## Impact

- `clients/feco-launcher/src/config.rs`, `clients/feco-launcher/build.rs`, `scripts/dev-launcher.sh`, README
  (VI/EN), CHANGELOG. Không đổi API hay cơ sở dữ liệu.
- Kho dev: thu hồi `VietLauncher-1.26.0-windows-x64.zip` (dựng thiếu cấu hình), ký `VietLauncher-1.26.0-1`.
