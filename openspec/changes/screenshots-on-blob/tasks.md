# Tasks

## 1. Lưu trữ
- [x] 1.1 `BlobConfig` thêm container `screenshots` (`FECO_BLOB_SCREENSHOTS_CONTAINER`); `BlobStores` và kiểm SAS gồm container này; `FsStore` cho dev
  - Xác minh (18/12/2026): `cargo test -p feco-config` 34 test (danh sách 4 container, tên đổi được); chạy thật với Azurite (4 container, SAS từng container).
- [x] 1.2 `deploy/blob-sas-refresh.sh` cấp SAS `racwl` cho `screenshots`; `scripts/azurite.sh` tạo container; compose
  - Xác minh (18/12/2026): `bash -n` hai script; container `screenshots` riêng tư đã có ở `vietsoftstoragedev` và `vietsoftstorageprod` (`az storage container list`, chỉ đọc).
- [x] 1.3 Migration: `catalog_upcoming_shots` thêm `blob_key`, `sha256`; `bytes` cho phép NULL
  - Xác minh (18/12/2026): migration `0032` chạy trên CSDL nháp; ràng buộc mỗi dòng có đúng một trong `bytes`, `blob_key`.

## 2. Nạp và phục vụ ảnh
- [x] 2.1 `add-upcoming` tải ảnh lên Blob (khóa theo SHA-256), chỉ ghi khóa và thông tin vào CSDL; test scenario "Ảnh nằm trên Blob", "Ảnh không hợp lệ"
  - Xác minh (18/12/2026): `upcoming_db::screenshots_live_in_the_store_not_the_database`, `screenshots_are_stored_replaced_and_validated`; `veco-catalog add-upcoming` thật với Azurite: 24 ảnh của 8 sản phẩm lên container, CSDL không có nội dung ảnh.
- [x] 2.2 `/upcoming/{id}/shots/{n}` đọc từ Blob (dòng cũ đọc `bytes`); `?v=` và cache dài; test
  - Xác minh (18/12/2026): cùng test trên (ảnh cũ, `?v=` đúng và sai, 404); máy chủ thật với Azurite trả ảnh khớp từng byte, `Cache-Control` một năm.
- [x] 2.3 `veco-catalog set-screenshots`; test scenario "Thay ảnh VietMail đã lên kệ", "Ảnh lỗi thì không đổi gì"
  - Xác minh (18/12/2026): `upcoming_db::set_screenshots_only_replaces_the_images_of_a_listed_app`.

## 3. Danh mục
- [x] 3.1 `launch_in` nối thông tin sắp ra mắt; test scenario "app.json chỉ có thông tin còn thiếu"
  - Xác minh (18/12/2026): `upcoming_db::launch_carries_upcoming_info_and_releases_keep_screenshots`; `tuf_queue` 12 test (FECO_E2E=1).
- [x] 3.2 `write_app` giữ ảnh khi đầu vào rỗng; test scenario "Nhà phát triển phát hành bản mới"
  - Xác minh (18/12/2026): cùng test trên, ghi app với `screenshots` rỗng như `developer::release`. Chưa chạy E2E phát hành qua Cổng nhà phát triển.

## 4. Tài liệu
- [x] 4.1 `docs/ops/deployment.md` (tạo container, lệnh nạp ảnh), CHANGELOG, README hai thứ tiếng
  - Xác minh (18/12/2026): `scripts/check-docs-i18n.py` đủ 9 cặp.
- [x] 4.2 `openspec validate screenshots-on-blob --strict`
