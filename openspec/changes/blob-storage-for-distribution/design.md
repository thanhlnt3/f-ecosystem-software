# Design

## Context

Hiện trạng (đã đọc mã):

- `feco_tuf::Repo` làm việc trên một thư mục: `metadata/N.*.json`, `metadata/timestamp.json`,
  `targets/<sha256>.<tên>`. Đọc qua `tough::RepositoryLoader` với `FilesystemTransport`. Ghi bằng
  `SignedRole::write` của `tough` và `tokio::fs::rename` từ tệp tạm. Khóa bằng tệp `.feco-tuf.lock`.
- Máy chủ gọi `Repo` ở ba chỗ: phát hành và thu hồi (`developer.rs`), gỡ app (`review.rs`), ký lại
  định kỳ mỗi 5 phút (`developer::maintain_tuf`). Trong tiến trình còn có mutex `state.tuf_lock`.
  Phát hành ký ngay trong yêu cầu web: kho bận hay lỗi thì người bấm nhận lỗi.
- `deploy/publish-launcher.sh` chạy `feco-tuf publish` trong container, tự ký song song với máy chủ;
  hai bên chỉ tránh nhau nhờ tệp khóa.
- Máy chủ đã có mẫu hàng đợi: `review_jobs` (kiểm tra tự động), xử lý mỗi 10 giây trong `main.rs`.
- Gói nằm ở `FECO_PACKAGE_DIR/<app>/<phiên bản>/<nền tảng>.zip`. Cùng volume còn có `source.zip`,
  `orders/…`, `chat/…` và thư mục nhận tạm `.incoming/`.
- Caddy phục vụ `/tuf/*` từ volume `tuf` (chỉ đọc). Launcher đọc `<máy chủ>/tuf/metadata/` và
  `<máy chủ>/tuf/targets/`.
- `deploy/sync-store-downloads.sh` (cron) đang chép gói sang `downloads/<app>/<phiên bản>/…`.

## Goals / Non-Goals

**Goals:**
- Blob là nơi lưu chính của kho TUF và gói ở dev và production; đĩa máy ảo chỉ giữ tệp tạm.
- Launcher, `f-dev`, pipeline desktop không đổi.
- Không tự viết mật mã: chữ ký TUF do `tough`, chữ ký yêu cầu Azure do SDK của Azure.
- Giữ cách lưu bằng thư mục cho dev, test và khi không có Azure.

**Non-Goals:**
- Phục vụ bản tải về trực tiếp từ Blob hay qua CDN: mọi byte vẫn đi qua máy ảo (B4).
- Managed identity (để sau; xem Open Questions).
- Sao lưu PostgreSQL (vẫn là việc riêng, mục 13 của sổ tay triển khai).
- Thay đổi bố cục kho TUF hay định dạng metadata.

## Decisions

### B1. Lớp lưu trữ `Store` trong `feco-tuf`

Trait bất đồng bộ, đường dẫn là chuỗi tương đối dùng `/` (đã kiểm bằng `validate_target_name` và
`safe_component` như hiện nay):

| Hàm | Thư mục (`FsStore`) | Blob (`BlobStore`) |
|---|---|---|
| `get(path)` → bytes, `None` nếu không có | `tokio::fs::read` | Get Blob; 404 → `None` |
| `get_stream(path)` | mở tệp | Get Blob dạng luồng |
| `put_new(path, nguồn)`: chỉ ghi khi chưa có | tệp tạm + `rename`, từ chối nếu đã có | Put Block List với `If-None-Match: *` |
| `put_replace(path, bytes, etag)` | tệp tạm + `rename` | Put Blob với `If-Match: <etag>` |
| `copy_from(store, path, dest)` | `tokio::fs::copy` | Copy Blob phía máy chủ (cùng tài khoản), chờ xong |
| `list(prefix)`, `exists(path)` | `read_dir` | List Blobs, Get Blob Properties |

`Store` không có khóa: chỉ bộ xử lý hàng đợi (B3) ghi kho trên máy chủ. Tệp `.feco-tuf.lock` chỉ
còn cho `feco-tuf` dòng lệnh khi làm việc với một thư mục cục bộ (dev, `scripts/dev-launcher.sh`).

- Tải lên lớn (gói tới 2 GiB) dùng Put Block rồi Put Block List: blob chỉ hiện ra khi danh sách khối
  được ghi, nên tải dở không bao giờ thành một gói. Khối chưa ghi được Azure tự xóa sau 7 ngày.
- Mỗi blob gói và target ghi SHA-256 vào metadata của blob (`x-ms-meta-sha256`) để lệnh chuyển và
  kiểm tra so được mà không tải về.
- `Store` dùng chung cho kho TUF và gói (B5), nên đặt ở crate mới `feco-storage`; `feco-tuf` và
  máy chủ cùng phụ thuộc vào nó.

### B2. Kho TUF trên Blob: đọc và ghi

**Đọc.** `tough` cho thay transport. `StoreTransport` trả nội dung từ `Store` cho các URL
`metadata/…` và `targets/…`; 404 thành `TransportErrorKind::FileNotFound` để `tough` dừng chuỗi
`N.root.json` đúng như với thư mục.

**Ghi.** Mọi thao tác ghi (`init`, `publish`, `revoke`, `remove_app`, `set_icon`, `refresh`,
`resign`, `rotate`) giữ nguyên logic ký, chỉ đổi bước cuối:
1. (Đang trong bộ xử lý hàng đợi, B3.) Đọc ETag hiện tại của `timestamp.json`.
2. Ký như hiện nay, `SignedRole::write` vào thư mục tạm.
3. Tải lên theo thứ tự, dừng ở lỗi đầu tiên:
   1. target mới (`put_new`; gói F-Store thì `copy_from` từ container `downloads`, B5);
   2. `N.root.json` mới (chỉ khi xoay khóa), `N.targets.json`, `N.snapshot.json` (`put_new`: các tệp
      có số phiên bản không bao giờ bị ghi đè);
   3. `timestamp.json` sau cùng (`put_replace` với ETag ở bước 1).
4. Xóa thư mục tạm.

Dừng giữa bước 3 thì Blob còn vài tệp có số phiên bản mới mà chưa `timestamp.json` nào trỏ tới;
launcher không bao giờ đọc chúng (scenario "Phát hành bị ngắt giữa chừng"). Lần ký sau tạo số phiên
bản lớn hơn nên không đụng tệp mồ côi. `If-Match` ở bước 3.3 là lớp bảo vệ cuối: nếu vì lỗi nào đó
có hai bên cùng ghi, bên đến sau thất bại thay vì ghi đè.

`publish` cần độ dài và SHA-256 của target. Với gói F-Store lấy từ CSDL (máy chủ đã tính khi nhận
gói) và dựng `tough::schema::Target` từ đó, thay `Target::from_path`, nên không phải tải gói về.

**Cache.** Blob ghi `Cache-Control`: `timestamp.json` `no-cache`; tệp có số phiên bản và target
`public, max-age=31536000, immutable`.

### B3. Hàng đợi ký `tuf_jobs`

Thay khóa bằng hàng đợi: mọi yêu cầu ghi kho thành một dòng trong CSDL; một bộ xử lý duy nhất ký lần
lượt. Không ai phải chờ khóa hay nhận lỗi "kho đang bận".

**Bảng** (migration mới):

| Cột | Ý nghĩa |
|---|---|
| `id` | khóa, tăng dần (thứ tự xử lý) |
| `kind` | `publish`, `revoke`, `remove_app`, `set_icon`, `maintain` |
| `payload` | JSON: app, phiên bản, nền tảng, tên target, SHA-256, độ dài, nguồn gói (`downloads/…` hay đường dẫn trên đĩa), metadata target, lý do thu hồi… |
| `requested_by` | người hoặc hệ thống yêu cầu (nhật ký kiểm toán) |
| `status` | `queued`, `running`, `done`, `failed` |
| `attempts`, `next_attempt_at`, `last_error` | thử lại |
| `created_at`, `finished_at` | |

**Bộ xử lý** (`tuf_queue::process`, chạy trong `vietsoft-server` mỗi 2 giây và ngay khi có yêu cầu mới
qua một `Notify`):
1. Giữ khóa tư vấn PostgreSQL `pg_try_advisory_lock(<hằng số của kho TUF>)` trên một kết nối riêng.
   Không lấy được (bộ xử lý khác, hay lệnh xoay khóa đang chạy) thì bỏ lượt này. Nhờ vậy vẫn đúng
   khi chạy nhiều bản máy chủ.
2. **Khôi phục sau sự cố**: đặt mọi yêu cầu còn `running` về `queued` (giữ `attempts`). Chỉ người giữ
   khóa tư vấn mới chạy yêu cầu, nên dòng `running` lúc này chắc chắn là của một lượt trước đã chết
   (máy chủ tắt, tiến trình bị kill) giữa chừng.
3. Lấy mọi yêu cầu `queued` đã tới `next_attempt_at`, theo `id`, và đặt chúng `running`.
4. **Gộp**: các yêu cầu liền nhau loại `publish`, `revoke`, `remove_app`, `set_icon` được áp vào
   cùng một `RepositoryEditor` và ký **một lần** (một `N.targets.json`). Yêu cầu `maintain` đứng sau
   một lần ký như vậy thì đánh dấu xong luôn (lần ký đã làm mới snapshot và timestamp).
5. Ghi theo B2. Thành công: mọi yêu cầu trong nhóm `done`, cập nhật trạng thái phiên bản
   (`releasing` → `released`, B3.1), ghi nhật ký kiểm toán, trong cùng một giao dịch CSDL. Lỗi: xem
   "Thử lại".
6. Nhả khóa tư vấn.

Một yêu cầu không hợp lệ (ví dụ target đã tồn tại với nội dung khác) không được kéo cả nhóm lỗi theo:
nhóm được ký lại không có yêu cầu đó, yêu cầu đó thành `failed` ngay (không thử lại) kèm lỗi.

**Chạy lại không gây hại**: máy chủ có thể chết sau khi đã ghi `timestamp.json` nhưng trước khi đánh
dấu `done`; bước 2 sẽ chạy lại các yêu cầu đó. Vì vậy áp mỗi loại yêu cầu phải cho cùng kết quả khi
kho đã có thay đổi đó:

- `publish`: target cùng tên và cùng SHA-256, độ dài, metadata đã có trong `targets.json` đã ký thì
  coi là xong, không ký lại vì nó. Chỉ khác nội dung mới là yêu cầu không hợp lệ.
- `revoke`, `remove_app`: target hay app đã không còn thì coi là xong.
- `set_icon`: logo hiện tại đã đúng SHA-256 thì coi là xong.
- `maintain`: `Repo::maintain` vốn không làm gì khi metadata còn đủ hạn.
- Nếu mọi yêu cầu trong nhóm đều đã xong theo các quy tắc trên thì không ký phiên bản metadata mới.

**Thêm yêu cầu** cùng giao dịch với thay đổi trạng thái đi kèm (ví dụ đặt `releasing`), để không có
phiên bản `releasing` mà thiếu yêu cầu, hay yêu cầu mà phiên bản không đổi trạng thái. Sau khi giao
dịch xong mới gọi `Notify`.

**Thử lại**: lỗi tạm thời (Blob, mạng, CSDL) thì `attempts += 1`, `next_attempt_at` lùi dần 10 giây,
30 giây, 1 phút, 5 phút, rồi mỗi 5 phút; không bao giờ bỏ. Lần lỗi thứ 3 liên tiếp gửi
`review::admin_alert` (kind `tuf_queue_failing`) một lần cho đợt lỗi đó. Quản trị viên hủy được một
yêu cầu đang chờ ở bảng quản trị (chỉ vai trò Quản trị hệ thống; ghi nhật ký kiểm toán).

**Ký lại định kỳ**: vòng 5 phút hiện có trong `main.rs` không ký nữa mà chỉ thêm một yêu cầu
`maintain` nếu chưa có yêu cầu `maintain` nào đang `queued`. Bộ xử lý gọi `Repo::maintain` như hiện
nay (không làm gì nếu metadata còn đủ hạn).

#### B3.1. Trạng thái phiên bản

- Bấm Phát hành: máy chủ kiểm như hiện nay (đã duyệt, kênh, phần trăm), cập nhật OAuth client và danh
  mục, đặt phiên bản `releasing` và thêm yêu cầu `publish`, rồi trả lời ngay.
- Cổng nhà phát triển hiện "Đang phát hành" (kèm "đang thử lại" nếu `attempts > 0`) và tự tải lại
  trạng thái. Xong thì `released`; bị hủy hoặc `failed` thì quay về `approved` kèm lỗi.
- Đổi phần trăm phát hành dần không ghi kho (chỉ CSDL), nên không qua hàng đợi.
- Thu hồi và gỡ khẩn cấp cũng đi qua hàng đợi, nhưng chặn trong CSDL (catalog, `revocations`) có
  hiệu lực ngay như hiện nay; hàng đợi chỉ đưa việc thu hồi vào metadata đã ký.

#### B3.2. Các đường ghi khác

- `deploy/publish-launcher.sh`: vẫn kiểm `SHA256SUMS.txt` và tệp chạy trong zip, rồi gọi
  `feco-catalog tuf-enqueue publish --source downloads/f-launcher/<v>/<tệp> --sha256 … --app
  feco-launcher …` trong container. Lệnh in mã yêu cầu, chờ tối đa 10 phút và in `done` hoặc lỗi.
  Script không chạy `feco-tuf publish` nữa.
- `feco-tuf` dòng lệnh với kho trên Blob chỉ có lệnh đọc (`status`). Lệnh ghi bị từ chối kèm hướng dẫn
  dùng `feco-catalog tuf-enqueue`.
- Thao tác dùng khóa root ngoại tuyến (`init`, xoay khóa) chạy bằng `feco-catalog tuf-offline …`. Lệnh
  này **chờ** khóa tư vấn ở bước 1 (`pg_advisory_lock`), nên chạy khi bộ xử lý đã ký xong, và bộ xử lý
  bỏ lượt trong lúc lệnh chạy.
- Mutex `state.tuf_lock` bị bỏ.

### B4. Launcher đọc qua máy chủ (`GET /tuf/*`)

`vietsoft-server` tự phục vụ `/tuf/*`; Caddy chỉ chuyển tiếp như mọi đường khác (bỏ khối
`handle_path /tuf/*` và volume `tuf` của Caddy). Máy chủ đọc Blob bằng chính chuỗi kết nối của nó
(B6), nên **không cần SAS nào cho việc đọc kho**, không có gì phải gia hạn hay thu hồi.

- Route `GET` và `HEAD /tuf/metadata/<tên>` và `/tuf/targets/<sha256>.<tên>`. Tên được kiểm như
  `validate_target_name`; đường dẫn khác, `..`, hay tên lạ trả 404. Không có liệt kê thư mục.
- Đọc từ `Store` (B1) và **truyền luồng** về client: không giữ cả gói trong bộ nhớ, không ghi ra đĩa.
- Trả `Content-Length`, `ETag` và `Cache-Control` của blob (B2); `If-None-Match` khớp thì 304.
  Blob trả 404 thì trả 404 (launcher dùng 404 của `N+1.root.json` để biết không có root mới).
- Lỗi Blob (không kết nối được, hết thời gian) trả 503, ghi nhật ký; không để lộ chuỗi kết nối.
- Không cần đăng nhập, như hiện nay. Route này không bị giới hạn thời gian của các API khác (một gói
  2 GiB có thể tải lâu) nhưng vẫn qua giới hạn tần suất theo IP.
- Chạy được cả với `FsStore`: máy dev và test phục vụ `/tuf/*` cùng một đường với production.

Đánh đổi: byte tải về đi qua tiến trình Rust thay vì Caddy. Băng thông qua máy ảo không đổi (trước
đây cũng qua Caddy trên máy ảo); tải CPU của việc chép luồng nhỏ so với TLS mà Caddy vẫn làm.

### B5. Gói F-Store trên Blob

| Tệp | Trước | Sau |
|---|---|---|
| Gói | `packages/<app>/<v>/<nền tảng>.zip` | `downloads/<app>/<v>/<app>-<v>-<nền tảng>.zip` |
| Mã nguồn nộp kèm | `packages/<app>/<v>/source.zip` | `files/source/<app>/<v>/source.zip` |
| Tệp đơn xây app | `packages/orders/<đơn>/…` | `files/orders/<đơn>/…` |
| Đính kèm chat | `packages/chat/<hội thoại>/…` | `files/chat/<hội thoại>/…` |

- **Nhận gói**: như hiện nay, nhận vào tệp tạm (`.incoming/`), kiểm kích thước, SHA-256 và chữ ký mã
  (`inspect_package` cần đọc ngẫu nhiên trong zip). Qua kiểm tra thì `put_new` lên Blob, rồi xóa tệp
  tạm. Đĩa cần chỗ trống cho các lần tải lên đồng thời, như hiện nay.
- **Kiểm tra tự động và kiểm tra lại 7 ngày**: `scan.rs` đọc gói qua `get_stream`. Chữ ký mẫu băm
  luồng; ClamAV nhận luồng qua INSTREAM như hiện nay.
- **Phát hành**: `copy_from` từ `downloads` sang `tuf/targets/<sha256>.<tên>` (B2).
- `downloads` dùng chung với pipeline desktop. Tên app trùng sản phẩm (`f-builder`) dùng chung thư
  mục phiên bản nhưng khác tên tệp, như script cron hiện nay. App id `f-launcher`, `f-devkit` bị cấm
  ở cổng nhà phát triển để không lẫn với bản dựng của pipeline.
- Gỡ `deploy/sync-store-downloads.sh` và cron sau khi giai đoạn 2 chạy ổn trên dev.

### B6. Xác thực và SDK

- SDK: các crate Blob và core của Azure SDK for Rust (MIT). SDK ký yêu cầu; dự án không tự ký.
- Thông tin xác thực: `AZURE_STORAGE_CONNECTION_STRING` đã có trong `deploy/.env` (B7), đưa vào
  container `vietsoft-server` dưới dạng Docker secret (`FECO_AZURE_STORAGE_FILE`), như
  `FECO_ADMIN_PASSWORD_FILE` hiện nay. Chuỗi kết nối không bao giờ được ghi vào nhật ký hay thông
  báo lỗi.
- Nếu SDK không hỗ trợ đủ khóa tài khoản, Copy Blob và điều kiện `If-Match`/`If-None-Match`:
  dừng và ghi `QUESTIONS.md` (Open Questions 1), không tự ký yêu cầu.

### B7. Cấu hình

Dùng lại hai biến đã có trong `deploy/.env` của máy ảo (đang dùng cho `deploy/blob-sas.sh`,
`publish-launcher.sh`, `sync-store-downloads.sh`); không thêm biến trùng nghĩa.

**Người vận hành đặt trong `deploy/.env`:**

| Biến | Ví dụ (dev) | Ý nghĩa |
|---|---|---|
| `AZURE_STORAGE_CONNECTION_STRING` | `DefaultEndpointsProtocol=https;AccountName=vietsoftstoragedev;AccountKey=…;EndpointSuffix=core.windows.net` | đã có. Tài khoản lưu trữ và khóa. Compose đưa vào `vietsoft-server` dưới dạng Docker secret, không thành biến môi trường |
| `DOWNLOADS_BASE_URL` | `https://vietsoftstoragedev.blob.core.windows.net/downloads` | đã có. Phần cuối là container của gói F-Store |
| `FECO_STORAGE` | `blob` | mới. `fs` (mặc định) hoặc `blob` |

**Compose tự đặt (người vận hành không đặt):**

| Biến | Lấy từ | Dùng ở |
|---|---|---|
| `FECO_AZURE_STORAGE_FILE=/run/secrets/azure_storage` | secret `azure_storage` ← `AZURE_STORAGE_CONNECTION_STRING` | `vietsoft-server` |
| `FECO_DOWNLOADS_BASE_URL` | `DOWNLOADS_BASE_URL` | `vietsoft-server` |

**Máy chủ suy ra:**
- Tài khoản và địa chỉ Blob từ chuỗi kết nối (`AccountName`, `EndpointSuffix`, hoặc `BlobEndpoint`
  khi chạy với Azurite).
- Container gói: phần cuối của `FECO_DOWNLOADS_BASE_URL` (`downloads`). Máy của URL phải trùng tài
  khoản trong chuỗi kết nối; khác thì không khởi động.
- Container `tuf` và `files`: tên cố định; đổi được bằng `FECO_BLOB_TUF_CONTAINER`,
  `FECO_BLOB_FILES_CONTAINER` (tùy chọn, ví dụ khi production dùng chung tài khoản với dev).
- `FECO_TUF_REPO`, `FECO_PACKAGE_DIR` như hiện nay, chỉ dùng khi `fs`.

`FECO_ENV=production` với `FECO_STORAGE=blob` mà thiếu chuỗi kết nối, thiếu `DOWNLOADS_BASE_URL` hay
hai giá trị không cùng tài khoản thì không khởi động, và thông báo nêu biến cần sửa (không in chuỗi
kết nối).

`feco-tuf` dòng lệnh: `--repo <thư mục>` như hiện nay (đọc và ghi), hoặc
`--repo https://<tài khoản>.blob.core.windows.net/tuf` kèm `AZURE_STORAGE_CONNECTION_STRING` trong
môi trường (chỉ đọc, B3.2). `feco-catalog tuf-enqueue` và `tuf-offline` chạy trong container
`vietsoft-server` nên dùng được CSDL và secret ở trên.

Hàng đợi `tuf_jobs` dùng cho cả `fs` và `blob`: máy dev cũng ký qua hàng đợi, nên test chạy cùng
một đường với production.

### B8. Chuyển dữ liệu

Lệnh `feco-catalog storage-migrate` (chạy trong container `vietsoft-server`):
1. Gói: mỗi `<app>/<v>/<nền tảng>.zip` → `downloads/…` (bỏ qua nếu blob đã có và
   `x-ms-meta-sha256` khớp; script cron đã chép nhiều gói nhưng chưa ghi SHA-256 vào metadata, nên
   lần đầu so bằng cách băm luồng blob). Tương tự cho `source.zip`, `orders/`, `chat/` → `files/…`.
2. Kho TUF: `targets/` trước, rồi mọi `metadata/N.*.json`, rồi `timestamp.json` sau cùng.
3. Mở kho trên Blob bằng `feco-tuf status` và so danh sách target với kho trên đĩa.

Trình tự cắt chuyển trên mỗi môi trường:
1. Dừng `vietsoft-server` (không ai ký trong lúc chép). Yêu cầu còn `queued` trong `tuf_jobs` được
   xử lý sau khi máy chủ chạy lại với Blob.
2. Chạy lệnh chuyển.
3. Đặt `FECO_STORAGE=blob`, đổi Caddyfile (bỏ khối `/tuf/*`), `deploy.sh`.
4. Kiểm: `feco-tuf status --repo https://…/tuf`, launcher đồng bộ và cài F-Builder.
5. Giữ volume `tuf` và `packages` ít nhất 14 ngày rồi mới xóa. Quay lại: đặt `FECO_STORAGE=fs`, đổi
   Caddyfile cũ (kho trên đĩa cũ hơn; ký lại ngay bằng `maintain_tuf`).

### B9. Kiểm thử

- Một bộ test cho hợp đồng `Store`, chạy với `FsStore` luôn, và với `BlobStore` trên Azurite khi có
  biến `FECO_TEST_AZURITE` (CI và máy dev chạy Azurite bằng Docker).
- Các test hiện có của `feco-tuf` (phát hành, thu hồi, xoay khóa, ký lại, client launcher) chạy trên
  cả hai cách lưu.
- `FaultyStore` bọc `Store` để làm lỗi sau N lần ghi: kiểm scenario "Phát hành bị ngắt giữa chừng"
  và "Tải lên bị ngắt".
- Hàng đợi (PostgreSQL thật như các test máy chủ hiện có):
  - phát hành trong lúc có yêu cầu `maintain` đang chờ, và hai bộ xử lý chạy cùng lúc: scenario
    "Nhiều yêu cầu ký cùng lúc" (một nhóm ký, khóa tư vấn chặn bộ thứ hai);
  - trạng thái `releasing` → `released`: scenario "Phát hành chờ ký";
  - `FaultyStore` lỗi 3 lần rồi trả lời: scenario "Không kết nối được Blob" (thử lại, cảnh báo đúng
    một lần, phát hành xong không cần bấm lại);
  - một yêu cầu không hợp lệ trong nhóm: các yêu cầu khác vẫn được ký;
  - `tuf-enqueue` chờ kết quả: scenario "Phát hành bản F-Launcher qua hàng đợi";
  - `tuf-offline` chờ khi bộ xử lý đang giữ khóa tư vấn: scenario "Xoay khóa khi hàng đợi đang chạy".
- Test máy chủ (`developer.rs`, `review.rs`, `scan.rs`) chạy với `FsStore`; một test tích hợp nộp →
  kiểm tra → phát hành → launcher cài chạy trên Azurite.
- Route `/tuf/*` (B4) với `FsStore` và Azurite: nội dung đúng, 404 cho tệp không có và đường dẫn lạ,
  304 với `If-None-Match`, 503 khi `Store` lỗi; client launcher đồng bộ và cài qua route này
  (scenario "Launcher đồng bộ qua máy chủ").
- Trên máy ảo dev: scenario "Launcher đồng bộ qua máy chủ" với launcher thật, và "Đọc ẩn danh
  trực tiếp bị từ chối" bằng `curl` không SAS vào địa chỉ Blob.

## Risks / Trade-offs

- [Blob không truy cập được thì không nộp gói hay ký được; sau 1 giờ timestamp hết hạn và launcher
  báo "đã hết hạn"] → yêu cầu ký nằm lại hàng đợi và tự chạy khi Blob trả lời; cảnh báo quản trị sau
  3 lần lỗi; thời hạn timestamp giữ 1 giờ (rủi ro tương đương mất đĩa hiện nay, nhưng Blob bền hơn
  đĩa đơn).
- [Phát hành không còn xong ngay khi bấm] → thường vài giây; trạng thái "Đang phát hành" hiện rõ, và
  việc chặn khi thu hồi vẫn có hiệu lực ngay (B3.1).
- [Bộ xử lý dừng (máy chủ tắt) thì yêu cầu chờ] → yêu cầu nằm trong CSDL, không mất; chạy tiếp khi
  máy chủ lên.
- [Mỗi lần ký lại 5 phút thêm vài yêu cầu Blob] → tệp nhỏ; chi phí và độ trễ không đáng kể.
- [Máy chủ Rust phục vụ cả bản tải về `/tuf/*`] → truyền luồng, không giữ trong bộ nhớ; máy chủ
  tắt thì launcher không đồng bộ được, như khi Caddy tắt hiện nay (cả hai cùng máy ảo).
- [Khóa tài khoản lưu trữ có toàn quyền tài khoản] → chỉ ở `deploy/.env` (600) và Docker secret;
  chuyển sang managed identity khi có thể.
- [`downloads` dùng chung với pipeline] → cấm app id trùng sản phẩm pipeline; tên tệp khác nhau.
- [SDK Azure cho Rust còn mới] → B6: thiếu tính năng thì dừng và hỏi, không tự ký.
- [Băng thông vẫn qua máy ảo] → ngoài phạm vi; CDN là thay đổi khác.

## Migration Plan

Hai giai đoạn, mỗi giai đoạn qua dev trước production:
1. **Kho TUF** (B1–B4, B7, B8 phần TUF): gói vẫn trên đĩa; phát hành tải target từ đĩa lên `tuf`.
   Hàng đợi (B3) làm trước và chạy với kho trên đĩa, rồi mới đổi sang Blob.
2. **Gói và tệp riêng** (B5, B8 phần gói); gỡ script cron.

Quay lại: xem B8 bước 5.

## Open Questions

1. SDK Azure cho Rust hiện có hỗ trợ xác thực bằng khóa tài khoản (Shared Key), Copy Blob và
   điều kiện ETag không? Nếu chỉ hỗ trợ Entra ID, dùng managed identity của máy ảo ngay từ đầu (gán
   `Storage Blob Data Contributor` cho ba container) thay cho chuỗi kết nối. Trả lời ở task 1.1.
2. Tệp đơn xây app và đính kèm chat có dữ liệu cá nhân. Chúng chuyển từ đĩa máy ảo sang Blob cùng
   vùng (Malaysia West), không thêm nước nào, nhưng câu hỏi lưu trữ dữ liệu tại Việt Nam
   (`platform-support`, "Lưu trữ dữ liệu") vẫn mở cho cả máy ảo lẫn Blob.
3. Production dùng tài khoản lưu trữ riêng hay chung với dev (container khác)? Đề xuất: tài khoản
   riêng.
