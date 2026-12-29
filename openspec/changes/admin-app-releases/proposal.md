# Proposal

## Why

Phát hành một phiên bản app con hiện phải làm bằng tay: tải zip từ GitHub của nhóm app, chép vào máy chủ, viết `app.json`, chạy `veco-catalog tuf-enqueue publish` cho từng nền tảng, rồi lặp lại trên prod. Không ai được báo khi nhóm app ra bản mới, nên bản mới (và gói macOS, Linux) dễ bị bỏ sót.

Chủ dự án muốn (29/12/2026):
- quản trị thêm app vào Cửa hàng bằng một hộp thoại (tên, mô tả, logo, liên kết GitHub);
- máy chủ tự kiểm GitHub Releases mỗi giờ, chép bản mới về Blob và liệt kê các phiên bản;
- quản trị chọn phiên bản để phát hành, cho dev rồi cho prod;
- thiếu gói cho một hệ điều hành thì giao diện cảnh báo.

Chủ dự án đã chọn:
- app mới hiện "Sắp ra mắt" cho tới khi có phiên bản đầu;
- dev và prod có trang riêng: dev lấy phiên bản từ GitHub; prod chỉ thấy phiên bản đã phát hành ở dev và phát hành đúng tệp đó, có nút "Nhập từ dev";
- chỉ chép phiên bản mới hơn bản đang phát hành, không chép cả lịch sử;
- một quy tắc đặt tên release cho mọi app; tên cũ của các app hiện có vẫn được nhận tới khi nhóm app chuyển.

## What Changes

- Trang `/manage-apps` (vai trò Người duyệt): danh sách app, hộp thoại "Thêm app", trang từng app với các phiên bản, hộp thoại phát hành.
- Worker kiểm nguồn của từng app mỗi giờ, tải, kiểm và lưu gói vào nơi lưu gói.
- `FECO_APP_RELEASES_FROM`: máy chủ lấy phiên bản từ Cửa hàng dev thay cho GitHub.
- Phần mềm sắp ra mắt hiện được logo PNG trong danh mục.

## Impact

- Mã: `services/feco-server` (`app_releases.rs`, `app_releases_web.rs`, migration `0033`), `crates/feco-config`, `deploy/docker-compose.yml`.
- Lệnh `veco-catalog tuf-enqueue publish --launch` và liên kết repo ở cổng nhà phát triển (`repo-linked-submission`) giữ nguyên.
