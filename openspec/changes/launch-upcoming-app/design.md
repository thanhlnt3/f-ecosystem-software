# Design

## Context

- `catalog_apps.status` nhận `upcoming`, `listed`, `removed` (migration `0023_upcoming_apps.sql`). `upcoming::upsert` tạo dòng `upcoming` với `client_id = ''`, `license = ''`; nạp lại chỉ ghi khi dòng vẫn là `upcoming`.
- `catalog::upsert_app` (`add-app`) ghi thông tin, không đổi `status`. `catalog::release_version_in` ghi `catalog_versions` trong một giao dịch có sẵn, không kiểm `status` của app. Store trên web (`catalog::VISIBLE`) cần `status = 'listed'` và một phiên bản `released`.
- Hàng đợi ký (`tuf_queue`): `veco-catalog tuf-enqueue publish` xếp `Payload { changes: [Change::Publish], release: None }`; bộ xử lý ký kho rồi gọi `finish_done`, hàm này trong một giao dịch làm phần CSDL đi kèm (hiện chỉ `ReleaseHook` của cổng nhà phát triển) và đánh dấu `done`. Yêu cầu từ CLI hiện không ghi `catalog_versions`.
- Launcher dựng danh mục cài đặt từ metadata TUF đã ký (`install::catalog_latest`); Store của launcher nối thêm danh sách từ `/v1/upcoming` (`main.rs`, `StoreItem::upcoming`) mà không loại trùng mã.
- Ảnh phần mềm sắp ra mắt nằm trong `catalog_upcoming_shots`, phục vụ ở `/upcoming/{id}/shots/{n}` chỉ khi `status = 'upcoming'`; ảnh app trong Store là `catalog_apps.screenshots TEXT[]` (địa chỉ).

## Goals / Non-Goals

**Goals:**
- Web và TUF đổi trạng thái cùng lúc: không có lúc nào gói đã ký mà web còn "Sắp ra mắt", và không thể quên bước ra mắt.
- Không ra mắt app chưa dùng được (thiếu OAuth client, giấy phép).
- Giữ mã, logo, ảnh, liên kết đã chia sẻ. Không thay đổi schema DB.

**Non-Goals:**
- Giao diện quản trị trên web; chuyển ngược về `upcoming`; luồng cổng nhà phát triển.
- Ra mắt mà không ký gói (app không có phiên bản thì không nên hiện trong Store).

## Decisions

### D1. Ra mắt là một phần của yêu cầu ký, không phải lệnh riêng
`tuf-enqueue publish ... --launch <app.json>` thêm `LaunchHook` vào `Payload`:

```rust
pub struct LaunchHook {
    pub app: catalog::AppInput,      // từ app.json, đã đọc icon_file
    pub version: String,             // --version
    pub platform: String,            // --platform
    pub size_bytes: u64,             // độ dài tệp --file
    pub tuf_target: String,          // --name
    pub changelog: String,           // --release-notes nếu có
}
```

`Payload.launch: Option<LaunchHook>` với `#[serde(default, skip_serializing_if = "Option::is_none")]`, nên yêu cầu cũ trong `tuf_jobs` vẫn đọc được.

Phương án đã bỏ: lệnh `veco-catalog launch` chạy sau khi ký (bản trước của change này). Bỏ vì để lại khoảng lệch launcher/web và cho phép quên bước ra mắt.

### D2. Kiểm điều kiện lúc xếp yêu cầu
Trước khi xếp, lệnh kiểm và từ chối (không xếp gì, mã thoát khác 0) khi:
- `app.json` có `id` khác `--app`;
- `client_id` hoặc `license` rỗng sau khi bỏ khoảng trắng;
- app `--app` không có trong `catalog_apps`, hoặc đang `removed`.

Kiểm ở đây để lỗi hiện ngay cho người chạy lệnh, không đợi bộ xử lý. Bộ xử lý vẫn kiểm lại trạng thái (D3) vì trạng thái có thể đổi giữa lúc xếp và lúc ký.

### D3. Ghi danh mục trong giao dịch `finish_done`
Khi yêu cầu có `launch` ký xong, `finish_done` trong cùng giao dịch đánh dấu `done`:
1. `SELECT status FROM catalog_apps WHERE id = $1 FOR UPDATE`.
2. `upcoming`: ghi thông tin như `upsert_app`, `status = 'listed'`, rồi `release_version_in` cho phiên bản của yêu cầu.
3. `listed`: ghi thông tin và `release_version_in` (ký thêm nền tảng hay chạy lại yêu cầu đã xong), không đổi trạng thái.
4. `removed` hoặc không có dòng: không đụng danh mục, ghi `tracing::warn!` và vẫn đánh dấu `done` (gói đã ở trong TUF; quản trị viên xử lý bằng `tuf-enqueue remove` nếu cần).
5. Sau commit: `state.catalog.clear()` và `announce_updates` như nhánh `release` hiện có.

Hàm mới `catalog::launch_in(tx, &AppInput) -> Result<LaunchOutcome>` (trả `Launched`, `Updated`, `Skipped`) làm bước 1–4, để test được riêng. Ký lỗi thì `finish_done` không chạy, danh mục giữ nguyên.

Ra mắt nhiều nền tảng: mỗi nền tảng một yêu cầu, đều có `--launch`. Yêu cầu ký xong đầu tiên chuyển app sang `listed`; các yêu cầu sau rơi vào bước 3.

### D4. Giữ ảnh đã nạp lúc sắp ra mắt
Ở bước 2, nếu `app.screenshots` rỗng và app có ảnh trong `catalog_upcoming_shots`, ghi `screenshots = ['/upcoming/{id}/shots/0', ...]` theo `position`. Route `upcoming::shot` đổi điều kiện thành `a.status IN ('upcoming', 'listed')`.

### D5. `/upcoming/{id}` chuyển hướng 308 sang `/store/{id}`
`upcoming::show`: mã không có trong danh sách sắp ra mắt, đúng dạng `feco_manifest::valid_app_id`, và `catalog::detail` trả `Some` thì `308` tới `/store/{id}`; ngược lại `404` như hiện nay.

### D6. Launcher loại thẻ "Sắp ra mắt" trùng mã
Khi dựng danh sách Store, launcher bỏ mục sắp ra mắt có `slug` trùng `app` của một mục trong `catalog_latest()`. Cần vì launcher lưu danh sách sắp ra mắt trong trạng thái cục bộ (xem khi ngoại tuyến): sau khi ra mắt, danh mục TUF có thể đã mới mà danh sách sắp ra mắt còn cũ, hoặc ngược lại. Mã sắp ra mắt và mã app TUF cùng là `catalog_apps.id`.

## Risks / Trade-offs

- [Launcher thấy app muộn hơn web, tới lần đồng bộ kế tiếp (tối đa 1 giờ)] → chấp nhận: web hiện app và nút "Mở trong VietLauncher"; người dùng bấm "Đồng bộ" là thấy.
- [`client_id` không có trong Hydra] → app hiện nhưng đăng nhập lỗi; giảm bằng hướng dẫn tạo client trước, giống `add-app` hiện nay.
- [Yêu cầu nằm lâu trong hàng đợi, trong lúc đó quản trị viên `add-upcoming` lại cùng mã] → `add-upcoming` chỉ ghi khi còn `upcoming`, an toàn; thông tin cuối cùng là của `app.json` lúc ký xong.
- [Ảnh dùng địa chỉ `/upcoming/...` trên trang Store] → ghi chú ở cả route và hàm ghi, để không bỏ route khi còn app dùng.

## Migration Plan

Không có migration DB. `Payload.launch` tùy chọn nên yêu cầu cũ và bản máy chủ cũ đọc được yêu cầu không có `launch`. Không nên quay lại bản cũ khi còn yêu cầu có `launch` chưa xong: bản cũ bỏ qua trường lạ và ký gói mà không ra mắt (quay lại trạng thái hiện nay).

## Open Questions

(không có)
