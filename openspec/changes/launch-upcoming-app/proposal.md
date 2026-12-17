# Proposal

## Why

Phần mềm sắp ra mắt (VietWord, VietCell, ...) nằm trong `catalog_apps` với `status = 'upcoming'`, nạp bằng `veco-catalog add-upcoming`. Khi một phần mềm sẵn sàng phát hành, hiện không có cách nào đưa nó lên Store (QUESTIONS 201: "Chưa có lệnh chuyển 'sắp ra mắt' sang 'đã phát hành'"):

- `veco-catalog add-app` với cùng mã chỉ cập nhật thông tin; câu `ON CONFLICT` trong `catalog::upsert_app` không đổi `status`.
- Không có chỗ nào trong mã chuyển `upcoming` sang `listed`; Store trên web (`catalog::VISIBLE`) cần `status = 'listed'`.
- Launcher và web đọc hai nguồn khác nhau: launcher thấy app ngay khi gói được ký vào TUF, web thấy app theo `catalog_apps`. Một lệnh "ra mắt" chạy riêng sau khi ký gói để lại khoảng lệch: launcher đã cài được, web vẫn ghi "Sắp ra mắt", và Store của launcher hiện hai thẻ cùng mã (một cài được, một "Sắp ra mắt") vì không loại trùng danh sách từ `/v1/upcoming`.

## What Changes

- `veco-catalog tuf-enqueue publish` nhận thêm `--launch <app.json>` (cùng định dạng `add-app`). Khi xếp yêu cầu, lệnh kiểm phần mềm `--app` đang sắp ra mắt hoặc đã phát hành, `app.json` cùng mã, có `client_id` và `license`; sai thì từ chối, không xếp gì.
- Khi bộ xử lý hàng đợi ký xong yêu cầu đó, trong cùng giao dịch đánh dấu `done`: ghi thông tin app, ghi phiên bản vào `catalog_versions`, và chuyển `status` từ `upcoming` sang `listed`. Ký lỗi thì không đổi gì trong danh mục. Web chuyển sang "đã phát hành" đúng lúc gói có trong TUF; launcher thấy app ở lần đồng bộ sau.
- Phần mềm đã phát hành (ví dụ ra mắt xong bản Windows, giờ ký thêm bản macOS) với `--launch` chỉ ghi thông tin và phiên bản mới, không đổi trạng thái.
- Giữ mã app, logo, ảnh chụp màn hình đã nạp lúc sắp ra mắt; `/upcoming/{id}` của phần mềm đã ra mắt chuyển hướng `308` sang `/store/{id}`.
- VietLauncher bỏ thẻ "Sắp ra mắt" nếu danh mục TUF đã có app cùng mã (danh sách sắp ra mắt lưu từ trước, đọc khi ngoại tuyến).

Ngoài phạm vi: giao diện quản trị trên web; chuyển ngược về "sắp ra mắt"; luồng cổng nhà phát triển (phần mềm sắp ra mắt hiện chỉ là app của VietSoft); lệnh ra mắt không kèm ký gói.

## Capabilities

### New Capabilities

(không có)

### Modified Capabilities
- `app-catalog`: thêm yêu cầu "Ra mắt phần mềm sắp ra mắt" (ra mắt cùng lần ký TUF, điều kiện, giữ ảnh, chuyển hướng `/upcoming/{id}`).
- `launcher`: thêm yêu cầu không hiện thẻ "Sắp ra mắt" trùng mã với app trong danh mục.

## Impact

- `services/feco-server/src/tuf_queue.rs`: `Payload.launch` (hook mới), xử lý trong `finish_done`.
- `services/feco-server/src/catalog.rs`: hàm ghi thông tin và chuyển trạng thái trong một giao dịch có sẵn; `AppInput` thêm `Serialize`.
- `services/feco-server/src/bin/veco-catalog.rs`: cờ `--launch` của `tuf-enqueue publish`, kiểm tra lúc xếp, dòng `USAGE`; tách bước đọc `icon_file`/kiểm `web_url` dùng chung với `add-app`.
- `services/feco-server/src/upcoming.rs`: chuyển hướng `/upcoming/{id}`; ảnh phục vụ cả khi app đã `listed`.
- `clients/feco-launcher/src/main.rs`: lọc danh sách sắp ra mắt theo mã trong danh mục.
- Không có migration DB.
- `docs/ops/deployment.md` (và bản tiếng Anh): quy trình ra mắt.
- `QUESTIONS.md`: trả lời phần "chưa có lệnh" của QUESTIONS 201.
