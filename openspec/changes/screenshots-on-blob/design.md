# Design

## Context

- Ảnh phần mềm sắp ra mắt nằm trong `catalog_upcoming_shots.bytes`, phục vụ ở `/upcoming/{id}/shots/{n}`
  (cả khi app đã `listed`, thay đổi launch-upcoming-app D4). App đã lên kệ có `catalog_apps.screenshots TEXT[]`
  (đường dẫn).
- Máy chủ đã có ba container Blob qua `feco_storage::BlobStore` và SAS ngắn hạn do container `blob-sas` tạo
  (thay đổi blob-storage-for-distribution, B6); `/tuf/*` đọc luồng từ Blob và trả về (B4).

## Decisions

### D1. Container riêng `screenshots`, riêng tư, máy chủ phục vụ
Không dùng `files` (dữ liệu riêng của người dùng, xóa được), `tuf` (chỉ nội dung đã ký) hay `downloads` (gói
phát hành, dùng chung pipeline). Không bật đọc công khai cho tài khoản lưu trữ: máy chủ đọc và trả ảnh như
`/tuf/*`, nên đường dẫn trong trang vẫn là của nền tảng và yêu cầu "phục vụ từ chính nền tảng" giữ nguyên.
Đánh đổi: byte ảnh đi qua máy ảo; giảm bằng cache dài (D3).

Phương án khác (chưa chọn): container đọc công khai, trang nhúng thẳng URL Blob. Đỡ băng thông máy ảo nhưng phải
bật "Allow Blob anonymous access" cho tài khoản lưu trữ và đổi yêu cầu spec.

### D2. Khóa blob theo nội dung
`<app>/<sha256 hex>.<đuôi theo loại>`. Nạp lại cùng ảnh không tạo blob mới (`put_new` gặp "đã có" thì coi là
xong). Không xóa blob khi thay ảnh: ảnh nhỏ, và trang cũ trong cache còn trỏ tới.

### D3. Cache
Vị trí `{n}` của một app đổi được khi thay ảnh, nên đường dẫn trang gắn `?v=<8 ký tự đầu sha256>`; phản hồi đặt
`Cache-Control: public, max-age=31536000, immutable` khi có `v` đúng, `max-age=300` khi không có.

### D4. Lưu trữ trong CSDL
- `catalog_upcoming_shots`: thêm `blob_key TEXT`, `sha256 TEXT`; `bytes` cho phép NULL. Dòng có `blob_key` thì
  đọc từ Blob, không thì đọc `bytes` (ảnh cũ).
- App lên kệ thẳng dùng cùng bảng (đổi tên hiển thị thành "ảnh của app", giữ tên bảng để không phải chép dữ
  liệu); `set-screenshots` ghi bảng này và đặt `catalog_apps.screenshots` thành các đường dẫn
  `/upcoming/{id}/shots/{n}?v=…`.

### D5. Nối thông tin khi ra mắt
Trong `catalog::launch_in`, trước khi ghi: `name`, `developer`, `summary`, `description` rỗng thì lấy giá trị
hiện có của dòng sắp ra mắt; `screenshots` rỗng thì dùng ảnh trong bảng (như D4 cũ).

### D6. Giữ ảnh khi phát hành phiên bản
`developer::release` và mọi đường ghi app không do người nạp ảnh chủ động không đổi `screenshots`: câu ghi
`write_app` chỉ đặt `screenshots` khi đầu vào không rỗng. `add-app` với `"screenshots": []` vì vậy giữ ảnh cũ;
muốn xóa ảnh dùng `set-screenshots` với danh sách rỗng.

## Risks

- Blob lỗi: `/…/shots/{n}` trả 503, trang vẫn hiện (ảnh hỏng). Nạp ảnh lỗi giữa chừng: CSDL chỉ ghi sau khi mọi
  ảnh đã lên Blob, nên ảnh cũ vẫn giữ.
- Đổi D6 làm `add-app` không còn xóa được ảnh bằng `[]`; ghi trong sổ tay vận hành.
