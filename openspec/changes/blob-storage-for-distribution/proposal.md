# Proposal

## Why

Trên máy ảo, kho TUF (volume `tuf`) và gói F-Store (volume `packages`) chỉ nằm trên đĩa của máy ảo:

- Mất đĩa hay máy ảo là mất mọi gói đã nộp và kho phân phối. Kho TUF dựng lại được từ khóa root
  ngoại tuyến, nhưng phải phát hành lại từng app.
- Đĩa phải tăng theo số app và số phiên bản. Mỗi bản đã phát hành chiếm chỗ hai lần: trong
  `packages` và trong `tuf/targets`.
- Hiện có một script cron (`deploy/sync-store-downloads.sh`) chép gói sang container `downloads`,
  nhưng đó chỉ là bản sao 15 phút một lần. Kho TUF chưa có bản sao nào.

Chủ dự án muốn Blob Storage là nơi lưu chính cho cả hai, không chỉ là bản sao.

## What Changes

- **Lớp lưu trữ** cho kho TUF và gói, với hai cách lưu chọn bằng cấu hình:
  - **thư mục trên đĩa**: như hiện nay; mặc định cho dev, test và công cụ dòng lệnh;
  - **Azure Blob Storage**: cho máy chủ dev và production.
- **Kho TUF trên Blob** (giai đoạn 1), container riêng tư `tuf`:
  - máy chủ ký trong bộ nhớ hoặc thư mục tạm rồi tải lên theo thứ tự cố định: target, rồi
    `N.targets.json`, rồi `N.snapshot.json`, cuối cùng `timestamp.json`. Launcher đọc giữa chừng
    vẫn thấy bộ metadata cũ, nhất quán;
  - mọi lần ghi kho (phát hành, thu hồi, gỡ app, đặt logo, ký lại định kỳ, phát hành VietLauncher) đi
    qua một **hàng đợi ký** trong CSDL, do một bộ xử lý duy nhất của máy chủ ký lần lượt. Không yêu
    cầu nào bị từ chối vì kho đang bận; lỗi thì tự thử lại, quản trị viên được cảnh báo sau 3 lần lỗi;
    nhiều lần phát hành gần nhau được ký chung một lần. Phát hành thành bất đồng bộ: phiên bản hiện
    "Đang phát hành" vài giây rồi "Đã phát hành";
  - `deploy/publish-launcher.sh` đưa yêu cầu vào hàng đợi thay vì tự ký; tạo kho và xoay khóa (khóa
    root ngoại tuyến) vẫn là lệnh của đội vận hành, chờ bộ xử lý ký xong rồi mới chạy;
  - khóa ký (`secrets/tuf`) vẫn chỉ ở máy ảo; Blob chỉ nhận kết quả đã ký;
  - launcher không đổi: vẫn đọc `https://<máy chủ>/tuf/`. `vietsoft-server` đọc container `tuf`
    bằng SAS ngắn hạn của nó và truyền luồng về; launcher và Caddy không cần SAS;
  - `veco-tuf` (dòng lệnh) đọc được kho trên Blob (`status`); ghi chỉ qua hàng đợi.
- **Gói F-Store trên Blob** (giai đoạn 2):
  - gói nộp lên được ghi thẳng vào container `downloads`, đúng bố cục đang dùng
    `<app>/<phiên bản>/<app>-<phiên bản>-<nền tảng>.zip`, cạnh `f-launcher/`, `f-builder/` của
    pipeline;
  - mã nguồn nộp kèm, tệp của đơn xây app và tệp đính kèm chat vào container riêng tư `files`;
  - kiểm tra tự động (chữ ký mẫu, ClamAV) đọc gói từ Blob theo luồng. Kiểm chữ ký mã (Authenticode,
    Developer ID) cần đọc ngẫu nhiên trong zip nên tải về tệp tạm rồi xóa;
  - phát hành chép gói sang `tuf/targets/` bằng thao tác chép phía Blob, không tải qua máy chủ;
  - `deploy/sync-store-downloads.sh` và cron của nó được gỡ.
- **Chuyển dữ liệu**: lệnh chép nội dung hai volume hiện có lên Blob, kiểm từng tệp, rồi đổi cấu
  hình. Volume cũ giữ lại tới khi xác nhận xong.
- **Xác thực với Azure** bằng SAS ngắn hạn (3 giờ, theo từng container): SDK Azure cho Rust không
  ký được bằng khóa tài khoản, nên một container `blob-sas` dùng Azure CLI và chuỗi kết nối sẵn có
  trong `deploy/.env` để tạo SAS mỗi 30 phút. Máy chủ không giữ khóa tài khoản. Managed identity
  của máy ảo để sau.

## Capabilities

### New Capabilities

Không có.

### Modified Capabilities

- `platform-support`: nơi lưu kho phân phối và gói F-Store ngoài máy chủ; hàng đợi ký kho phân phối;
  chuyển dữ liệu.

## Impact

- Crate mới `feco-storage`: lớp lưu trữ (`Store`) cho thư mục và Blob.
- `crates/feco-tuf`: transport cho `tough` đọc qua `Store`, thứ tự ghi, nhận độ dài và SHA-256 có
  sẵn; `veco-tuf` dòng lệnh đọc kho trên Blob.
- Máy chủ: module hàng đợi `tuf_queue.rs`, migration bảng `tuf_jobs` và trạng thái phiên bản
  `releasing`; vòng ký lại 5 phút trong `main.rs` chỉ thêm yêu cầu; trang cổng nhà phát triển hiện
  "Đang phát hành"; bảng quản trị hủy được yêu cầu đang chờ; `veco-catalog tuf-enqueue`,
  `tuf-offline`, `storage-migrate`.
- `crates/feco-config`: cấu hình nơi lưu (`FECO_STORAGE`, `FECO_BLOB_SAS_DIR`, tên container).
- Máy chủ (tiếp): `developer.rs` (nhận gói, phát hành, `maintain_tuf`), `dev_web.rs` (tải lên), `review.rs`
  và `scan.rs` (đọc gói), `source_scan.rs`, `orders.rs`, `orders_web.rs`, `chat.rs`.
- Phụ thuộc mới: SDK Azure Blob cho Rust (MIT); Azurite (MIT) để test; ảnh Azure CLI (MIT) cho
  container `blob-sas` (công cụ vận hành, không đi kèm sản phẩm).
- Triển khai: `deploy/blob-sas-refresh.sh` và `deploy/blob-sas.sh` (nhận tên container);
  `deploy/docker-compose.yml` (container `blob-sas`, biến môi trường, bỏ volume `tuf`/`packages` sau khi chuyển),
  `deploy/caddy/Caddyfile` (bỏ khối `/tuf/*`; máy chủ có route `/tuf/*`), `deploy/.env.example`, `deploy/init-env.sh`,
  sổ tay triển khai hai thứ tiếng; gỡ `deploy/sync-store-downloads.sh`.
- Launcher, `v-dev` và pipeline desktop: không đổi.
