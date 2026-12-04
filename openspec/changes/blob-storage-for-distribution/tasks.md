# Tasks

## 1. Chuẩn bị

- [ ] 1.1 Kiểm SDK Azure cho Rust (crate Blob và core, license MIT, thêm vào danh sách license nếu cần): xác thực bằng khóa tài khoản, Put Block/Put Block List, Copy Blob, `If-Match`/`If-None-Match`, metadata blob; chạy thử trên Azurite. Thiếu thứ gì thì ghi `QUESTIONS.md` và chọn managed identity theo design Open Questions 1 trước khi làm tiếp
- [ ] 1.2 Azurite cho test: lệnh chạy trong `scripts/` và hướng dẫn `FECO_TEST_AZURITE`; ghi Azurite (MIT) vào `third_party/native.toml`

## 2. Hàng đợi ký (kho vẫn trên đĩa)

- [ ] 2.1 Migration `tuf_jobs` và trạng thái phiên bản `releasing`; module `tuf_queue` (thêm yêu cầu, bộ xử lý với khóa tư vấn PostgreSQL, gộp nhóm, tách yêu cầu không hợp lệ, đặt lại dòng `running` khi giữ khóa, áp yêu cầu đã có trong kho thành xong; thêm yêu cầu cùng giao dịch với trạng thái phiên bản); xác minh bằng test scenario "Nhiều yêu cầu ký cùng lúc" (gồm hai bộ xử lý chạy cùng lúc), test chết giữa chừng (dừng sau khi ghi `timestamp.json`, trước khi đánh dấu `done`: lượt sau đặt lại, không ký phiên bản metadata mới, phiên bản thành `released`), và test chạy lại từng loại yêu cầu
- [ ] 2.2 Phát hành, thu hồi, gỡ app, đặt logo đi qua hàng đợi; chặn trong CSDL khi thu hồi vẫn có hiệu lực ngay; vòng 5 phút chỉ thêm yêu cầu `maintain`; bỏ `state.tuf_lock`; xác minh bằng test hiện có của phát hành, thu hồi, gỡ app, và test scenario "Phát hành chờ ký"
- [ ] 2.3 Thử lại có lùi dần, cảnh báo quản trị ở lần lỗi thứ 3 liên tiếp (một lần cho mỗi đợt lỗi), hủy yêu cầu ở bảng quản trị (Quản trị hệ thống, nhật ký kiểm toán); xác minh bằng test scenario "Không kết nối được Blob" (lỗi giả ở lớp ghi, thử lại, cảnh báo đúng một lần, xong mà không bấm lại)
- [ ] 2.4 Cổng nhà phát triển hiện "Đang phát hành" (kèm "đang thử lại") và lỗi khi yêu cầu bị hủy hay thất bại; chuỗi giao diện đủ các ngôn ngữ đang có; xác minh bằng test trang
- [ ] 2.5 `feco-catalog tuf-enqueue` (chờ kết quả, in mã yêu cầu và `done` hay lỗi) và `tuf-offline` (init, xoay khóa; chờ khóa tư vấn); `deploy/publish-launcher.sh` dùng `tuf-enqueue`; xác minh bằng test scenario "Phát hành bản F-Launcher qua hàng đợi", "Xoay khóa khi hàng đợi đang chạy", và chạy `DRY_RUN=1` trên máy ảo dev
- [ ] 2.6 Triển khai hàng đợi lên dev với kho trên đĩa; phát hành thử một app và ký lại định kỳ chạy qua hàng đợi; xác minh trên máy ảo dev

## 3. Lớp lưu trữ (`feco-storage`)

- [ ] 3.1 Crate `feco-storage`: trait `Store`, `FsStore`, kiểm đường dẫn an toàn; bộ test hợp đồng chạy với `FsStore`; xác minh bằng test
- [ ] 3.2 `BlobStore`: get/stream, `put_new` (khối + `If-None-Match`), `put_replace` (`If-Match`), `copy_from`, list, metadata `sha256`, `Cache-Control`; bộ test hợp đồng trên Azurite; xác minh bằng test scenario "Tải lên bị ngắt" (blob không hiện khi chưa ghi danh sách khối)
- [ ] 3.3 `FaultyStore` cho test (lỗi sau N lần ghi, hoặc N lần đầu)

## 4. Kho TUF trên Blob (giai đoạn 1)

- [ ] 4.1 `StoreTransport` cho `tough`; `Repo` mở trên một `Store`; mọi test hiện có của `feco-tuf` chạy trên `FsStore` và Azurite; xác minh bằng test
- [ ] 4.2 Ghi theo thứ tự (thư mục tạm → target → `N.*.json` → `timestamp.json` với `If-Match`) cho mọi thao tác ghi; xác minh bằng test scenario "Phát hành bị ngắt giữa chừng" (`FaultyStore`, client launcher vẫn đồng bộ bộ cũ)
- [ ] 4.3 `publish` nhận độ dài và SHA-256 có sẵn (không đọc tệp); xác minh bằng test
- [ ] 4.4 `feco-tuf` dòng lệnh: `status` trên `--repo https://…/tuf`, lệnh ghi bị từ chối kèm hướng dẫn; xác minh bằng test trên Azurite và scenario "Khóa ký không rời máy chủ" (liệt kê blob sau khi phát hành và ký lại)
- [ ] 4.5 Cấu hình theo design B7 trong `feco-config`: `FECO_STORAGE`, chuỗi kết nối từ Docker secret `FECO_AZURE_STORAGE_FILE` (lấy từ `AZURE_STORAGE_CONNECTION_STRING` có sẵn), container gói suy từ `DOWNLOADS_BASE_URL` (kiểm cùng tài khoản); bộ xử lý hàng đợi dùng `BlobStore` cho kho TUF; xác minh bằng test scenario "Máy dev không cấu hình Blob", "Production thiếu thông tin kết nối" (gồm URL khác tài khoản, thông báo không lộ chuỗi kết nối)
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

- [ ] 6.1 `deploy/docker-compose.yml` (secret, biến, Caddy), `deploy/.env.example`, `deploy/init-env.sh`; bỏ volume `tuf`/`packages` khỏi compose sau 14 ngày ổn định
- [ ] 6.2 Sổ tay triển khai hai thứ tiếng (mục 4, 9, 10, 11, 12, 13): hàng đợi ký (xem, hủy, cảnh báo), nơi lưu, `/tuf/*` do máy chủ phục vụ, cắt chuyển, quay lại; `scripts/check-docs-i18n.py`
- [ ] 6.3 Cắt chuyển production theo design B8 (sau khi dev chạy ổn cả hai giai đoạn)
