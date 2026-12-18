# Ảnh mô tả sản phẩm lưu trên Blob

## Why

Chủ dự án yêu cầu (18/12/2026) lưu ảnh mô tả sản phẩm trên Azure Blob và trong cơ sở dữ liệu chỉ lưu đường dẫn,
để CSDL không phình theo số ảnh. Đồng thời:
- thông tin đã nhập lúc "sắp ra mắt" phải nối sang khi ra mắt; hiện `--launch app.json` ghi đè mọi trường,
  trường thiếu thành rỗng (chỉ ảnh được giữ);
- app lên kệ thẳng (không qua "sắp ra mắt") chưa có cách nạp ảnh, ngoài `add-app` ghi đè toàn bộ thông tin;
- app của nhà phát triển mất ảnh mỗi lần phát hành phiên bản (`developer.rs` ghi `screenshots` rỗng).

## What Changes

- **Container `screenshots`** (thứ tư, cạnh `downloads`, `tuf`, `files`): máy chủ ghi bằng SAS ngắn hạn như ba
  container kia; tên đổi được bằng `FECO_BLOB_SCREENSHOTS_CONTAINER`. Tên blob theo nội dung:
  `<app>/<sha256>.<png|jpg|webp>`, không bao giờ ghi đè.
- **Nạp ảnh**: `add-upcoming` (phần mềm sắp ra mắt) và lệnh mới `veco-catalog set-screenshots --app <id>
  <shots.json>` (app đã lên kệ) kiểm ảnh như hiện nay (nhận dạng theo nội dung, PNG/JPEG/WebP, 2 MB, 4096 px,
  tối đa 8 ảnh, chú thích ≤ 200 ký tự), tải lên Blob, rồi ghi vào CSDL **khóa blob, loại, kích thước, chú
  thích**, không ghi nội dung ảnh. `set-screenshots` chỉ thay ảnh, không đổi thông tin khác của app.
- **Phục vụ ảnh**: vẫn ở `/upcoming/{id}/shots/{n}`, máy chủ đọc từ Blob và trả về (như `/tuf/*`), đặt
  `Cache-Control: public, max-age=31536000, immutable` vì nội dung theo khóa băm. Container không cần cho đọc
  công khai. Ảnh cũ còn nằm trong CSDL vẫn phục vụ như trước.
- **Ra mắt**: trường để trống trong `app.json` của `--launch` (tên, nhà phát triển, mô tả ngắn, mô tả, ảnh) lấy từ
  phần mềm sắp ra mắt.
- **Phát hành phiên bản** của nhà phát triển giữ nguyên ảnh đang có.
- `FECO_STORAGE=fs` (máy dev không có Blob): ảnh lưu vào thư mục của kho lưu trữ cục bộ như các tệp khác.

## Capabilities

### Modified Capabilities
- `app-catalog`: thêm yêu cầu lưu ảnh trên Blob, nạp ảnh cho app đã lên kệ, nối thông tin khi ra mắt,
  giữ ảnh khi phát hành.

## Impact

- `crates/feco-config` (`BlobConfig`), `services/feco-server` (`storage.rs`, `upcoming.rs`, `catalog.rs`,
  `developer.rs`, `bin/veco-catalog.rs`), migration mới cho `catalog_upcoming_shots` (cột khóa blob, `bytes` cho
  phép rỗng) và bảng ảnh cho app đã lên kệ, `deploy/blob-sas-refresh.sh`, `deploy/docker-compose.yml`,
  `scripts/azurite.sh`, `docs/ops/deployment.md`.
- Vận hành: tạo container `screenshots` (riêng tư) trong tài khoản lưu trữ trước khi triển khai bản này.
- Không thêm thư viện.
