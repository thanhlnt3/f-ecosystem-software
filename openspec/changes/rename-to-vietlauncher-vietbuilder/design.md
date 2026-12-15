# Design

## D1. Đổi bằng script, phân biệt chữ hoa

Một lượt thay thế phân biệt chữ hoa trên mọi tệp văn bản git theo dõi: `V-Launcher` → `VietLauncher`, `V-Builder` → `VietBuilder`, `v-launcher` → `vietlauncher`, `v-builder` → `vietbuilder`, chỉ khi trước tên không phải chữ hay số (để `scripts/dev-launcher.sh` giữ nguyên). Neo trong mục lục README đổi theo tiêu đề. Bỏ qua: `CHANGELOG.md` (lịch sử phát hành; mục chưa phát hành viết tay), `openspec/changes/rename-to-v-eco/` (lịch sử đổi tên lần trước), migration SQL (sqlx so checksum), các tệp `LICENSE*` (giữ nguyên bản gốc của Craft Anything), tệp nhị phân. `NOTICE` của VietBuilder đổi tên sản phẩm ở phần của V-Eco; phần NOTICE gốc giữ nguyên.

## D2. Định danh lưu trữ giữ tên cũ

Không định danh lưu trữ nào mang tên V-Launcher, V-Builder: kho khóa "F-Eco Launcher", `F-Eco\Launcher`, `Documents\F-Builder`, `~/.cache/f-builder` giữ nguyên từ lần trước. Tiêu đề kho khóa dự phòng của VietBuilder chỉ được ghi, không dùng để nhận tệp; tiêu đề `X-VietBuilder-Stand-In` chỉ có trong câu trả lời lúc chạy.

## D3. Tên file chạy qua `[[bin]]`, ánh xạ sang tên gói

Mỗi gói đổi `[[bin]] name`. Script đóng gói VietBuilder suy ra tên gói Cargo từ tên file chạy: `packaging/env.sh` bỏ tiền tố `viet` (`f-${bin#viet}`), `windows/package.ps1` bỏ 4 ký tự đầu (`'f-' + $b.Substring(4)`).

## D4. Tương thích với bản cũ

- Tự cập nhật của VietLauncher chép tệp `entry` của gói mới (`vietlauncher.exe`) vào đường dẫn tệp đang chạy, nên máy cập nhật từ bản cũ giữ tên tệp cũ; mã app `feco-launcher` không đổi.
- `is_owned_entry` nhận `vietbuilder-cli`, `v-builder-cli`, `f-builder-cli` là CLI của VietBuilder.
- `is_draft` nhận `# VIETBUILDER-DRAFT` và hai dấu cũ.
