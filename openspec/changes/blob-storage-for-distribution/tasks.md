# Tasks

## 1. Chuẩn bị

- [x] 1.1 Kiểm SDK Azure cho Rust (`azure_storage_blob` 1.1, MIT): Put Block/Put Block List, Copy Blob, `If-Match`/`If-None-Match`, metadata blob qua URL kèm SAS; nâng `rust-version` của workspace lên 1.88; chạy thử trên Azurite. (Đã kiểm mã nguồn: không có xác thực bằng khóa tài khoản; chọn SAS do `az` tạo, `QUESTIONS.md` 145, design B6)
  - Đã xác minh: chương trình thử (ngoài repo) dùng `azure_storage_blob` 1.1.0 với URL kèm SAS từ `blob-sas-refresh.sh`, không credential, trên Azurite 3.38.0: blob chưa hiện trước Put Block List; Put Block List với `If-None-Match: *` lần hai trả 409; ETag, độ dài, `Cache-Control`, metadata `sha256` đọc lại đúng; thay với `If-Match` cũ trả 412; Copy Blob `downloads` → `tuf` xong (`Success`); tải 3 MiB theo luồng (35 khúc) đúng nội dung; liệt kê theo tiền tố; 404 rõ ràng; xóa trong `downloads` trả 403. SDK mã hóa `/` trong tên blob thành `%2F`: Azure thật (tài khoản dev) trả 200 cho cả hai cách viết (HEAD chỉ đọc). `rust-version` 1.88 trong `Cargo.toml` và README.
- [x] 1.2 Azurite cho test: lệnh chạy trong `scripts/` (Azurite, tạo ba container, chạy `blob-sas-refresh.sh` một lần vào thư mục tạm) và hướng dẫn `FECO_TEST_AZURITE`; ghi Azurite (MIT) vào `third_party/native.toml`
  - Đã xác minh: `scripts/azurite.sh up` trong WSL (Docker) chạy Azurite 3.38.0, tạo `tuf`, `downloads`, `files`, ghi ba tệp SAS vào `.dev/azurite-sas/` và in `FECO_TEST_AZURITE`, `FECO_TEST_BLOB_BASE_URL`, `FECO_TEST_BLOB_SAS_DIR`; `down` dọn sạch. Script chép tệp vào container bằng `docker cp` vì Docker trong WSL không gắn được `/mnt/c`. Azurite và Azure CLI (MIT, ghim phiên bản) đã ghi vào `third_party/native.toml`.
- [x] 1.3 `deploy/blob-sas.sh` nhận tên container; `deploy/blob-sas-refresh.sh` (vòng 30 phút, hạn 3 giờ, quyền theo container như design B6, ghi đổi nguyên khối, `ONCE=1` để chạy một lần); xác minh trên Azurite (quyền: xóa trong `downloads` bị từ chối) và `ONCE=1` trên máy ảo dev
  - Đã xác minh: trên Azurite, SAS `downloads` ghi và đọc được (201, 200), xóa bị từ chối (403), không ghi được vào `files` (403); SAS `files` ghi và xóa được (201, 202); SAS `tuf` không xóa được (403); đọc ẩn danh trả 403; `check` đạt, và báo lỗi khi đòi còn hạn trên 200 phút. Trên máy ảo dev, `ONCE=1` với `.env` thật tạo ba SAS (`racwl`, `racwl`, `racwdl`, chỉ HTTPS, hạn 3 giờ) vào thư mục tạm, `check` đạt; thư mục tạm và script đã xóa ngay sau đó.

## 2. Hàng đợi ký (kho vẫn trên đĩa)

- [x] 2.1 Migration `tuf_jobs` và trạng thái phiên bản `releasing`; module `tuf_queue` (thêm yêu cầu, bộ xử lý với khóa tư vấn PostgreSQL, gộp nhóm, tách yêu cầu không hợp lệ, đặt lại dòng `running` khi giữ khóa, áp yêu cầu đã có trong kho thành xong; thêm yêu cầu cùng giao dịch với trạng thái phiên bản); xác minh bằng test scenario "Nhiều yêu cầu ký cùng lúc" (gồm hai bộ xử lý chạy cùng lúc), test chết giữa chừng (dừng sau khi ghi `timestamp.json`, trước khi đánh dấu `done`: lượt sau đặt lại, không ký phiên bản metadata mới, phiên bản thành `released`), và test chạy lại từng loại yêu cầu
  - Đã xác minh: `cargo test -p feco-server --test tuf_queue` (WSL, PostgreSQL 17): `concurrent_requests_are_signed_once` (một maintain và hai phát hành, hai bộ xử lý chạy cùng lúc, ký một lần, khóa tư vấn bị giữ thì lượt bỏ qua), `crash_after_signing_is_harmless` (dừng sau khi ghi `timestamp.json`: lượt sau đặt lại, không ký metadata mới, phiên bản thành `released`), `invalid_request_does_not_block_the_batch`; `cargo test -p feco-tuf` gồm `batch_signs_once_and_rerun_is_harmless` (chạy lại từng loại yêu cầu).
- [x] 2.2 Phát hành, thu hồi, gỡ app, đặt logo đi qua hàng đợi; chặn trong CSDL khi thu hồi vẫn có hiệu lực ngay; vòng 5 phút chỉ thêm yêu cầu `maintain`; bỏ `state.tuf_lock`; xác minh bằng test hiện có của phát hành, thu hồi, gỡ app, và test scenario "Phát hành chờ ký"
  - Đã xác minh: e2e `developer_portal_end_to_end` (phát hành đầu chờ ký rồi thành `released` sau một lượt hàng đợi; phát hành 10%, hai app khác; thu hồi TUF qua hàng đợi, chặn CSDL có hiệu lực ngay), `app_review_end_to_end`, `child_app_integration_end_to_end`; ký lại định kỳ chỉ thêm `maintain` (`(done, signed)` = `(1, false)` rồi `(1, true)`); `state.tuf_lock` đã bỏ. Gỡ app và đặt logo từ dòng lệnh đi qua `tuf-enqueue` (2.5).
- [x] 2.3 Thử lại có lùi dần, cảnh báo quản trị ở lần lỗi thứ 3 liên tiếp (một lần cho mỗi đợt lỗi), hủy yêu cầu ở bảng quản trị (Quản trị hệ thống, nhật ký kiểm toán); xác minh bằng test scenario "Không kết nối được Blob" (lỗi giả ở lớp ghi, thử lại, cảnh báo đúng một lần, xong mà không bấm lại)
  - Đã xác minh: `transient_errors_are_retried_and_alerted_once` (lỗi giả ở lớp ghi, lùi dần, cảnh báo `tuf_queue_failing` đúng một lần, tự xong khi hết lỗi, hủy yêu cầu đang chờ); e2e `admin_cancels_signing_request` (`/admin/tuf-jobs` chỉ cho Quản trị hệ thống, Tài chính bị 403 và không thấy mục menu; hủy ghi `admin.tuf_job_cancel`; hủy lần hai trả 409).
- [x] 2.4 Cổng nhà phát triển hiện "Đang phát hành" (kèm "đang thử lại") và lỗi khi yêu cầu bị hủy hay thất bại; chuỗi giao diện đủ các ngôn ngữ đang có; xác minh bằng test trang
  - Đã xác minh: e2e `developer_portal_end_to_end` thấy "Đang phát hành" kèm tự tải lại mỗi 5 giây, sau lượt ký thấy "Đã phát hành" và không còn tự tải lại; chuỗi mới có đủ vi, en, fr, ja (unit test `i18n` đạt, 187 test của thư viện).
- [ ] 2.5 `feco-catalog tuf-enqueue` (chờ kết quả, in mã yêu cầu và `done` hay lỗi) và `tuf-offline` (init, xoay khóa; chờ khóa tư vấn); `deploy/publish-launcher.sh` dùng `tuf-enqueue`; xác minh bằng test scenario "Phát hành bản F-Launcher qua hàng đợi", "Xoay khóa khi hàng đợi đang chạy", và chạy `DRY_RUN=1` trên máy ảo dev
- [x] 2.6 Triển khai hàng đợi lên dev với kho trên đĩa; phát hành thử một app và ký lại định kỳ chạy qua hàng đợi; xác minh trên máy ảo dev
  - Đã xác minh (04/12/2026): dev chạy ảnh `1.22.0-dev-24-b6bdd33` (Jenkins, nhánh `dev`), migration 25 đã chạy; lúc khởi động yêu cầu `maintain` của hệ thống đi qua hàng đợi và ký lại snapshot, timestamp (v94). `feco-catalog tuf-enqueue publish` với gói đã phát hành `f-builder` 0.6.0 và `tuf-enqueue maintain` đều in mã yêu cầu rồi `done`, không ký metadata mới; `feco-tuf status` xác minh OK. Chưa có phiên bản app nào đang chờ phát hành trên dev nên chưa phát hành được bản mới từ cổng nhà phát triển; đường đó đã có e2e `developer_portal_end_to_end`.

## 3. Lớp lưu trữ (`feco-storage`)

- [x] 3.1 Crate `feco-storage`: trait `Store`, `FsStore`, kiểm đường dẫn an toàn; bộ test hợp đồng chạy với `FsStore`; xác minh bằng test
  - Đã xác minh: `cargo test -p feco-storage` (WSL): unit test `paths` (từ chối `..`, đường dẫn tuyệt đối, phần rỗng, tệp ẩn, ký tự lạ, quá 1024 ký tự) và `fs_store_contract` (put_new một lần, SHA-256 sai không ghi, put_replace theo ETag, tệp 9 MiB đọc theo luồng, ghi từ tệp, chép, liệt kê theo tiền tố, xóa, đường dẫn lạ bị từ chối ở mọi thao tác, tệp tạm không bị liệt kê). `FsStore::put_new` dùng liên kết cứng nên không bao giờ ghi đè.
- [x] 3.2 `BlobStore`: get/stream, `put_new` (khối + `If-None-Match`), `put_replace` (`If-Match`), `copy_from`, list, metadata `sha256`, `Cache-Control`; bộ test hợp đồng trên Azurite; xác minh bằng test scenario "Tải lên bị ngắt" (blob không hiện khi chưa ghi danh sách khối)
  - Đã xác minh: `blob_store_contract_on_azurite` (Azurite 3.38.0, SAS từ `blob-sas-refresh.sh` qua `scripts/azurite.sh up`) chạy cùng bộ hợp đồng; scenario "Tải lên bị ngắt": luồng lỗi sau 5 MiB (đã ghi khối) thì blob không hiện, ghi lại được; metadata `sha256` và `Cache-Control` đọc lại đúng; Copy Blob `downloads` → `tuf` kèm `Cache-Control` immutable và SHA-256, chép lần hai bị từ chối, SHA-256 khác bị từ chối; xóa trong `downloads`/`tuf` trả 403 (không phải lỗi tạm thời); SAS đọc lại khi tệp đổi (SAS hết hạn → lỗi rõ ràng, trả lại → dùng tiếp); lỗi không chứa `sig=`. Phụ thuộc mới (`azure_*`, `typespec*`, `async-stream`, `compression-*`) đều MIT hoặc MIT/Apache-2.0; clippy sạch.
- [x] 3.3 `FaultyStore` cho test (lỗi sau N lần ghi, hoặc N lần đầu)
  - Đã xác minh: `FaultyStore` (`Fault::AfterWrites`, `Fault::FirstWrites`, lỗi 503 tạm thời, đọc không lỗi, đếm số lần làm lỗi) được kiểm trong cả hai test hợp đồng.

## 4. Kho TUF trên Blob (giai đoạn 1)

- [ ] 4.1 `StoreTransport` cho `tough`; `Repo` mở trên một `Store`; mọi test hiện có của `feco-tuf` chạy trên `FsStore` và Azurite; xác minh bằng test
- [ ] 4.2 Ghi theo thứ tự (thư mục tạm → target → `N.*.json` → `timestamp.json` với `If-Match`) cho mọi thao tác ghi; xác minh bằng test scenario "Phát hành bị ngắt giữa chừng" (`FaultyStore`, client launcher vẫn đồng bộ bộ cũ)
- [ ] 4.3 `publish` nhận độ dài và SHA-256 có sẵn (không đọc tệp); xác minh bằng test
- [ ] 4.4 `feco-tuf` dòng lệnh: `status` trên `--repo https://…/tuf`, lệnh ghi bị từ chối kèm hướng dẫn; xác minh bằng test trên Azurite và scenario "Khóa ký không rời máy chủ" (liệt kê blob sau khi phát hành và ký lại)
- [ ] 4.5 Cấu hình theo design B7 trong `feco-config`: `FECO_STORAGE`, `FECO_BLOB_SAS_DIR`, tài khoản và container gói suy từ `DOWNLOADS_BASE_URL` (cả Azurite kiểu đường dẫn); `BlobStore` đọc SAS từ tệp, đọc lại khi đổi, cảnh báo khi còn dưới 1 giờ, không ghi `sig=` vào nhật ký; bộ xử lý hàng đợi dùng `BlobStore` cho kho TUF; xác minh bằng test scenario "Máy dev không cấu hình Blob", "Production thiếu thông tin kết nối" (thông báo không lộ SAS), "SAS không được làm mới"
- [ ] 4.6 Route `GET`/`HEAD /tuf/*` trong `vietsoft-server` (truyền luồng từ `Store`, 404, 304, 503, không giới hạn thời gian nhưng có giới hạn tần suất); bỏ khối `/tuf/*` và volume `tuf` khỏi Caddy; xác minh bằng test với `FsStore` và Azurite, rồi trên máy ảo dev bằng scenario "Launcher đồng bộ qua máy chủ" và "Đọc ẩn danh trực tiếp bị từ chối"
- [ ] 4.7 `feco-catalog storage-migrate` phần TUF; xác minh bằng test (chạy hai lần) và cắt chuyển trên dev theo design B8, scenario "Chuyển kho đang dùng", "Chạy lại lệnh chuyển"

## 5. Gói và tệp riêng trên Blob (giai đoạn 2)

- [ ] 5.1 Nhận gói: kiểm trên tệp tạm rồi `put_new` vào `downloads/<app>/<v>/<app>-<v>-<nền tảng>.zip`, xóa tệp tạm; xác minh bằng test scenario "Nộp bằng CLI"
- [ ] 5.2 Kiểm tra tự động và kiểm tra lại 7 ngày đọc từ `Store`; xác minh bằng test scenario "Kiểm tra tự động đọc từ Blob" (EICAR)
- [ ] 5.3 Yêu cầu `publish` của hàng đợi dùng `copy_from` sang `tuf/targets/`; xác minh bằng test scenario "Phát hành không tải gói qua máy chủ"
- [ ] 5.4 Mã nguồn, tệp đơn, đính kèm chat vào container `files`; xác minh bằng test scenario "Tệp riêng tư không nằm cạnh bản tải về"
- [ ] 5.5 Cấm app id `f-launcher`, `f-devkit` ở cổng nhà phát triển; xác minh bằng test scenario "App id trùng thư mục của nền tảng"
- [ ] 5.6 `storage-migrate` phần gói và tệp riêng; cắt chuyển trên dev; xác minh như 4.7
- [ ] 5.7 Gỡ `deploy/sync-store-downloads.sh` và cron trên máy ảo dev

## 6. Triển khai và tài liệu

- [ ] 6.1 `deploy/docker-compose.yml` (container `blob-sas` với secret chuỗi kết nối và healthcheck, volume `blob-sas` chỉ đọc cho `vietsoft-server`, biến, Caddy), `deploy/.env.example`, `deploy/init-env.sh`; bỏ volume `tuf`/`packages` khỏi compose sau 14 ngày ổn định
- [ ] 6.2 Sổ tay triển khai hai thứ tiếng (mục 4, 9, 10, 11, 12, 13): hàng đợi ký (xem, hủy, cảnh báo), nơi lưu, container `blob-sas` (kiểm tra, cảnh báo SAS, thu hồi bằng xoay khóa), `/tuf/*` do máy chủ phục vụ, cắt chuyển, quay lại; `scripts/check-docs-i18n.py`
- [ ] 6.3 Cắt chuyển production theo design B8 (sau khi dev chạy ổn cả hai giai đoạn)
