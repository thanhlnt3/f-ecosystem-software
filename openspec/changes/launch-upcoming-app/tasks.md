# Tasks

## 1. Máy chủ: danh mục

- [x] 1.1 `catalog::AppInput` thêm `Serialize`; hàm `catalog::launch_in(tx, &AppInput, &VersionInput) -> LaunchOutcome` (`Launched`, `Updated`, `Skipped`): khóa dòng `FOR UPDATE`, `upcoming` thì ghi thông tin, `status = 'listed'` và phiên bản; `listed` thì ghi thông tin và phiên bản; `removed`/không có thì bỏ qua (design D3)
  - Xác minh: `catalog::launch_in` và `LaunchOutcome`; phần ghi của `upsert_app` tách thành `write_app` (chạy trên pool hay giao dịch), `AppInput` thêm `Serialize`. `cargo check -p feco-server` sạch.
- [x] 1.2 Ảnh: ở nhánh `Launched`, `screenshots` rỗng mà có ảnh trong `catalog_upcoming_shots` thì ghi `['/upcoming/{id}/shots/0', ...]`; `upcoming::shot` phục vụ khi `status IN ('upcoming', 'listed')` (design D4)
  - Xác minh: `launch_in` ghi `/upcoming/{id}/shots/{n}` khi `screenshots` rỗng (cả nhánh `Updated`, để ký thêm nền tảng không xóa ảnh); `upcoming::shot` lọc `status IN ('upcoming', 'listed')`.
- [x] 1.3 Test DB (theo `tests/upcoming_db.rs`, `FECO_E2E=1`): `launch_in` với app `upcoming` (Store thấy app, phiên bản và 3 ảnh; `upcoming::list` không còn), `listed` (thêm phiên bản, trạng thái giữ), `removed` và mã không có (không đổi gì)
  - Xác minh: `tests/upcoming_db.rs` (`FECO_DB_TEST=1`, Postgres dev cổng 5433): `launching_an_upcoming_app_lists_it_with_its_screenshots` (Launched: `listed`, `catalog::detail` có tên, license, `windows-x64`, 3 địa chỉ ảnh; rời `upcoming::list`; `/upcoming/{id}/shots/1` trả 200; ký thêm `macos-arm64` → Updated, 2 nền tảng, vẫn 3 ảnh), `launching_a_removed_or_missing_app_changes_nothing` (Skipped, tên và số phiên bản giữ nguyên, mã không có thì không tạo dòng). 4/4 xanh.

## 2. Máy chủ: hàng đợi ký

- [x] 2.1 `tuf_queue::LaunchHook` và `Payload.launch` (tùy chọn, `serde(default)`); `finish_done` gọi `catalog::launch_in` trong cùng giao dịch, xóa bộ nhớ đệm và gọi `announce_updates` sau commit; `Skipped` thì `tracing::warn!` (design D1, D3)
  - Xác minh: `tuf_queue::LaunchHook` (`version_input()`), `Payload.launch` với `serde(default, skip_serializing_if)`; `finish_done` gọi `catalog::launch_in` trong cùng giao dịch trước khi đánh dấu `done`, sau commit xóa bộ nhớ đệm và `announce_updates`; `Skipped` ghi `tracing::warn!`. Các chỗ tạo `Payload` (`developer.rs`, `review.rs`, `veco-catalog`, test) thêm `launch: None`.
- [x] 2.2 Test hàng đợi (theo `tests/tuf_queue.rs`): scenario "Ra mắt cùng lúc ký gói" (sau một vòng xử lý, gói tải được qua `Client` và app `listed`), "Ký lỗi thì không ra mắt" (SHA-256 sai: yêu cầu `failed`, app vẫn `upcoming`, không có phiên bản), "Ký thêm nền tảng sau khi ra mắt"; yêu cầu cũ không có `launch` vẫn đọc và xử lý như trước
  - Xác minh: `tests/tuf_queue.rs` (`FECO_E2E=1`, Postgres dev): `publishing_with_launch_lists_the_app_when_signed` (trước vòng xử lý app vẫn `upcoming`; sau một vòng: yêu cầu `done`, app `listed` với `windows-x64`, `Client` tải đúng gói, `catalog::detail` có `client_id`, rời `upcoming::list`; ký thêm `macos-arm64` → hai nền tảng, vẫn `listed`), `failed_signing_does_not_launch` (SHA-256 khai sai: yêu cầu không `done`, app `upcoming`, không phiên bản, không có trong Store), `old_payloads_without_launch_still_parse`. 11/11 xanh.

## 3. Lệnh quản trị

- [x] 3.1 Tách bước đọc `app.json` (`icon_file` → base64, kiểm `web_url`) của `add-app` thành hàm dùng chung
  - Xác minh: `catalog::read_app_json` (đọc `icon_file` thành base64, kiểm `web_url`); `add-app` gọi hàm này thay cho đoạn mã riêng.
- [x] 3.2 `tuf-enqueue publish --launch <app.json>`: kiểm `id` trùng `--app`, `client_id`/`license` khác rỗng, app có trong danh mục và chưa `removed`; dựng `LaunchHook` (`size_bytes` = độ dài tệp, `tuf_target` = `--name`, `changelog` = `--release-notes`); thêm dòng vào `USAGE` (design D2)
  - Xác minh: `tuf-enqueue publish --launch app.json`: `catalog::read_app_json` + `catalog::check_launch` (mã trùng `--app`, `client_id`/`license` khác rỗng, app có và chưa `removed`) trước khi xếp; `LaunchHook` lấy `size_bytes` từ độ dài tệp, `tuf_target` từ `--name`, `changelog` từ `--release-notes`; thêm dòng `USAGE`.
- [x] 3.3 Test: scenario "Thiếu OAuth client hoặc giấy phép" (thiếu `client_id`, thiếu `license`, mã khác `--app`), "App đã bị gỡ": lệnh trả lỗi và `tuf_jobs` không có dòng mới
  - Xác minh: `tests/tuf_queue.rs::launch_command_rejects_bad_requests_without_queueing` chạy chính bin `veco-catalog` (`CARGO_BIN_EXE_veco-catalog`): thiếu `client_id`, `license` chỉ có khoảng trắng, mã khác `--app`, app đã gỡ, app không có → mã thoát lỗi, thông báo nêu rõ điều kiện; `tuf_jobs` vẫn 0 dòng, app vẫn `upcoming`.

## 4. Máy chủ: trang web

- [x] 4.1 `upcoming::show`: mã đúng dạng, không còn sắp ra mắt mà `catalog::detail` trả `Some` thì `308` tới `/store/{id}`, không thì `404` (design D5)
  - Xác minh: `upcoming::show`: mã không còn trong danh sách sắp ra mắt thì `launched()` (mã qua `feco_manifest::valid_app_id`, không `..`, rồi `catalog::detail`) trả `/store/{id}` → `Redirect::permanent` (308); không thì 404 như cũ.
- [x] 4.2 Test: scenario "Liên kết cũ tới trang giới thiệu" (`Location: /store/vietword`; `/upcoming/khong-co` 404; mã sai dạng 404)
  - Xác minh: Trong `tests/upcoming_db.rs::launching_an_upcoming_app_lists_it_with_its_screenshots`: `/upcoming/{id}` sau khi ra mắt trả 308, `Location: /store/{id}`; `/upcoming/khong-co-app-nay` và `/upcoming/Sai..Dang` trả 404. 4/4 xanh.

## 5. VietLauncher

- [x] 5.1 Store và tìm kiếm: bỏ mục sắp ra mắt có `slug` trùng `app` trong `catalog_latest()` (tách thành hàm thuần trong `library.rs` để test) (design D6)
  - Xác minh: `library::not_yet_released(upcoming, catalog)`; `snapshot()` trong `main.rs` lọc `view.upcoming` theo `catalog_latest()` một lần, nên Store, tìm kiếm và trang giới thiệu trong launcher đều dùng danh sách đã lọc.
- [x] 5.2 Unit test: scenario "Danh sách sắp ra mắt cũ sau khi ra mắt"
  - Xác minh: `library::tests::upcoming_apps_already_in_the_catalog_are_dropped`. `cargo test -p feco-launcher` xanh (71, 19, 8, 3).

## 7. Header: ẩn "Sắp ra mắt" khi trống

- [x] 7.1 `upcoming::any()` (cờ trong bộ nhớ, mặc định hiện) và `upcoming::refresh_any(db)` (`EXISTS ... status = 'upcoming'`); làm mới khi khởi động, mỗi 60 giây trong `main.rs`, sau `upcoming::upsert` và sau khi ra mắt trong `finish_done`
  - Xác minh: `upcoming::any()`, `set_any()`, `refresh_any(db)` (`SELECT EXISTS ... status = 'upcoming'`, lỗi CSDL thì giữ giá trị cũ; mặc định `true`). Làm mới trong vòng 60 giây của `spawn_background_jobs` (`interval` chạy lần đầu ngay khi khởi động), cuối `upcoming::upsert`, và sau commit của `finish_done` khi có ra mắt.
- [x] 7.2 `base.html`: hai liên kết `/upcoming` (menu chính, menu thu gọn) chỉ hiện khi `crate::upcoming::any()`
  - Xác minh: `base.html`: hai liên kết `/upcoming` bọc `{% if crate::upcoming::any() %}`.
- [x] 7.3 Test: scenario "Không còn phần mềm sắp ra mắt", "Còn phần mềm sắp ra mắt" (dựng một trang với cờ tắt/bật); test DB: `refresh_any` theo trạng thái thật
  - Xác minh: `download_web::tests::header_hides_upcoming_when_there_is_none` (cờ tắt: không có `href="/upcoming"`, vẫn có `/store`; cờ bật: đúng 2 liên kết); `tests/upcoming_db.rs::header_flag_follows_the_catalog` (còn phần mềm sắp ra mắt thì `refresh_any` bật lại cờ). Nhánh trống của `refresh_any` chưa có test DB vì CSDL dev luôn còn phần mềm sắp ra mắt. `cargo test -p feco-server --lib` 276 xanh, `upcoming_db` 5/5.

## 6. Tài liệu và kiểm tra

- [x] 6.1 `docs/ops/deployment.md` và `docs/en/ops/deployment.md`: quy trình ra mắt (tạo OAuth client trong Hydra, chuẩn bị `app.json`, `tuf-enqueue publish ... --launch app.json` cho từng nền tảng)
  - Xác minh: Mục "Ra mắt phần mềm sắp ra mắt" (vi) và "Launching a coming-soon app" (en) cuối mục 11: OAuth client, `app.json`, lệnh `tuf-enqueue publish ... --launch`, các lỗi bị từ chối, kết quả sau `done`, header. `python -X utf8 scripts/check-docs-i18n.py`: đủ 9 cặp.
- [x] 6.2 `QUESTIONS.md`: ghi câu trả lời cho phần "Chưa có lệnh chuyển" của QUESTIONS 201 (ra mắt cùng lần ký TUF)
  - Xác minh: QUESTIONS 201 ghi câu trả lời (ra mắt cùng lần ký TUF bằng `--launch`).
- [x] 6.3 `cargo test -p feco-server --lib`, test DB/hàng đợi với `FECO_E2E=1`, `cargo test -p feco-launcher`, `cargo clippy -p feco-server -p feco-launcher --all-targets`
  - Xác minh: `cargo test -p feco-server --lib` 276 xanh; `FECO_E2E=1 --test tuf_queue` 12 xanh; `FECO_DB_TEST=1 --test upcoming_db` 5 xanh; `--test tuf_route` 7 xanh; `cargo test -p feco-launcher` xanh; `cargo clippy -p feco-server -p feco-launcher --all-targets` không cảnh báo ở tệp đã sửa (chạy với `CARGO_TARGET_DIR=target/claude-alt` vì `veco-server.exe` đang chạy).
