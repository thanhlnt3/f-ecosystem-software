# Design

## Context

Hiện trạng (đã đọc mã):

- `feco_tuf::Repo` làm việc trên một thư mục: `metadata/N.*.json`, `metadata/timestamp.json`,
  `targets/<sha256>.<tên>`. Đọc qua `tough::RepositoryLoader` với `FilesystemTransport`. Ghi bằng
  `SignedRole::write` của `tough` và `tokio::fs::rename` từ tệp tạm. Khóa bằng tệp `.feco-tuf.lock`.
- Máy chủ gọi `Repo` ở ba chỗ: phát hành và thu hồi (`developer.rs`), gỡ app (`review.rs`), ký lại
  định kỳ mỗi 5 phút (`developer::maintain_tuf`). Trong tiến trình còn có mutex `state.tuf_lock`.
  Phát hành ký ngay trong yêu cầu web: kho bận hay lỗi thì người bấm nhận lỗi.
- `deploy/publish-launcher.sh` chạy `veco-tuf publish` trong container, tự ký song song với máy chủ;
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
- Launcher, `v-dev`, pipeline desktop không đổi.
- Không tự viết mật mã: chữ ký TUF do `tough`; SAS cho Azure do Azure CLI (`az`) tạo (B6).
- Giữ cách lưu bằng thư mục cho dev, test và khi không có Azure.

**Non-Goals:**
- Phục vụ bản tải về trực tiếp từ Blob hay qua CDN: mọi byte vẫn đi qua máy ảo (B4).
- Managed identity (để sau; xem Open Questions).
- Sao lưu PostgreSQL (vẫn là việc riêng, mục 13 của sổ tay triển khai).
- Thay đổi bố cục kho TUF hay định dạng metadata.

## Decisions

### B1. Lớp lưu trữ `Store` trong `veco-tuf`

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
còn cho `veco-tuf` dòng lệnh khi làm việc với một thư mục cục bộ (dev, `scripts/dev-launcher.sh`).

- Tải lên lớn (gói tới 2 GiB) dùng Put Block rồi Put Block List: blob chỉ hiện ra khi danh sách khối
  được ghi, nên tải dở không bao giờ thành một gói. Khối chưa ghi được Azure tự xóa sau 7 ngày.
- Mỗi blob gói và target ghi SHA-256 vào metadata của blob (`x-ms-meta-sha256`) để lệnh chuyển và
  kiểm tra so được mà không tải về.
- `Store` dùng chung cho kho TUF và gói (B5), nên đặt ở crate mới `feco-storage`; `veco-tuf` và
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
  `veco-catalog tuf-enqueue publish --source downloads/f-launcher/<v>/<tệp> --sha256 … --app
  feco-launcher …` trong container. Lệnh in mã yêu cầu, chờ tối đa 10 phút và in `done` hoặc lỗi.
  Script không chạy `veco-tuf publish` nữa.
- `veco-tuf` dòng lệnh với kho trên Blob chỉ có lệnh đọc (`status`). Lệnh ghi bị từ chối kèm hướng dẫn
  dùng `veco-catalog tuf-enqueue`.
- Thao tác dùng khóa root ngoại tuyến (`init`, xoay khóa) chạy bằng `veco-catalog tuf-offline …`. Lệnh
  này **chờ** khóa tư vấn ở bước 1 (`pg_advisory_lock`), nên chạy khi bộ xử lý đã ký xong, và bộ xử lý
  bỏ lượt trong lúc lệnh chạy.
- Mutex `state.tuf_lock` bị bỏ.

### B4. Launcher đọc qua máy chủ (`GET /tuf/*`)

`vietsoft-server` tự phục vụ `/tuf/*`; Caddy chỉ chuyển tiếp như mọi đường khác (bỏ khối
`handle_path /tuf/*` và volume `tuf` của Caddy). Máy chủ đọc Blob bằng SAS của chính nó (B6),
nên launcher không cần SAS nào và Caddy không cần biết địa chỉ Blob.

- Route `GET` và `HEAD /tuf/metadata/<tên>` và `/tuf/targets/<sha256>.<tên>`. Tên được kiểm như
  `validate_target_name`; đường dẫn khác, `..`, hay tên lạ trả 404. Không có liệt kê thư mục.
- Đọc từ `Store` (B1) và **truyền luồng** về client: không giữ cả gói trong bộ nhớ, không ghi ra đĩa.
- Trả `Content-Length`, `ETag` và `Cache-Control` của blob (B2); `If-None-Match` khớp thì 304.
  Blob trả 404 thì trả 404 (launcher dùng 404 của `N+1.root.json` để biết không có root mới).
- Lỗi Blob (không kết nối được, hết thời gian) trả 503, ghi nhật ký; không để lộ SAS.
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

### B6. Xác thực: SAS ngắn hạn do `az` tạo

SDK Azure cho Rust (`azure_storage_blob` 1.1, MIT) chỉ xác thực bằng Entra ID hoặc URL đã kèm SAS;
nó không ký bằng khóa tài khoản, và crate SAS của nó chỉ tạo SAS ủy quyền người dùng (cũng cần
Entra ID). Dự án không tự ký (Goals), nên SAS do Azure CLI tạo, như `deploy/blob-sas.sh` đã làm:

- Container `blob-sas` trong compose (ảnh `mcr.microsoft.com/azure-cli`, ghim phiên bản) chạy
  `deploy/blob-sas-refresh.sh`: mỗi 30 phút gọi `az storage container generate-sas` cho từng
  container, hạn 3 giờ, bắt đầu từ 5 phút trước, chỉ HTTPS (trừ Azurite). Ghi ra
  `/run/blob-sas/<container>.sas` bằng tệp tạm rồi `mv` (đổi nguyên khối).
- Quyền theo container:

  | Container | Quyền | Lý do |
  |---|---|---|
  | `tuf` | `racwl` | ghi target và metadata, thay `timestamp.json`; không xóa |
  | `downloads` | `racwl` | ghi gói; không xóa (dùng chung với pipeline desktop) |
  | `files` | `racwdl` | mã nguồn, tệp đơn, đính kèm chat; xóa khi người dùng xóa |

- `deploy/blob-sas.sh` nhận thêm tên container (`blob_sas <quyền> <phút> [container]`; mặc định vẫn
  là container của `DOWNLOADS_BASE_URL`), để script cũ và container mới dùng chung một hàm.
- Chỉ container `blob-sas` nhận `AZURE_STORAGE_CONNECTION_STRING` (Docker secret). `vietsoft-server`
  không có khóa tài khoản; nó chỉ đọc volume `blob-sas` (chỉ đọc).
- Máy chủ (`BlobStore`):
  - đọc tệp SAS của container khi tạo client và đọc lại khi tệp đổi (so thời điểm sửa); SDK dùng
    URL kèm SAS, không credential;
  - đọc hạn `se=` của SAS. Còn dưới 1 giờ (bộ làm mới đã dừng hơn 1,5 giờ) thì gửi
    `review::admin_alert` (kind `blob_sas_expiring`) một lần cho mỗi đợt;
  - thiếu tệp, tệp hỏng hay SAS đã hết hạn: thao tác Blob lỗi với thông báo "SAS của container
    `<tên>` thiếu hoặc hết hạn"; hàng đợi ký thử lại như mọi lỗi tạm thời, `/tuf/*` trả 503;
  - không bao giờ ghi SAS (phần `sig=`) vào nhật ký hay thông báo lỗi.
- Compose: `vietsoft-server` `depends_on` `blob-sas` với healthcheck "đủ ba tệp và còn hạn trên 1 giờ".

Thu hồi khẩn cấp: xoay khóa tài khoản (key1/key2) làm mọi SAS cũ mất hiệu lực; cập nhật
`AZURE_STORAGE_CONNECTION_STRING` rồi khởi động lại `blob-sas`, máy chủ nhận SAS mới trong lượt đọc tệp
kế tiếp.

### B7. Cấu hình

Dùng lại hai biến đã có trong `deploy/.env` của máy ảo (đang dùng cho `deploy/blob-sas.sh`,
`publish-launcher.sh`, `sync-store-downloads.sh`); không thêm biến trùng nghĩa.

**Người vận hành đặt trong `deploy/.env`:**

| Biến | Ví dụ (dev) | Ý nghĩa |
|---|---|---|
| `AZURE_STORAGE_CONNECTION_STRING` | `DefaultEndpointsProtocol=https;AccountName=vietsoftstoragedev;AccountKey=…;EndpointSuffix=core.windows.net` | đã có. Compose đưa vào container `blob-sas` dưới dạng Docker secret; `vietsoft-server` không nhận |
| `DOWNLOADS_BASE_URL` | `https://vietsoftstoragedev.blob.core.windows.net/downloads` | đã có. Địa chỉ tài khoản và container của gói F-Store |
| `FECO_STORAGE` | `blob` | mới. `fs` (mặc định) hoặc `blob` |

**Compose tự đặt (người vận hành không đặt):**

| Biến | Lấy từ | Dùng ở |
|---|---|---|
| `FECO_DOWNLOADS_BASE_URL` | `DOWNLOADS_BASE_URL` | `vietsoft-server` |
| `FECO_BLOB_SAS_DIR=/run/blob-sas` | volume `blob-sas` | `vietsoft-server` (chỉ đọc), `blob-sas` (ghi) |

**Máy chủ suy ra:**
- Địa chỉ tài khoản từ `FECO_DOWNLOADS_BASE_URL`: phần `https://<tài khoản>.blob.core.windows.net`,
  hoặc `http://<máy>:10000/<tài khoản>` với Azurite (địa chỉ kiểu đường dẫn).
- Container gói: phần cuối của URL (`downloads`).
- Container `tuf` và `files`: tên cố định; đổi được bằng `FECO_BLOB_TUF_CONTAINER`,
  `FECO_BLOB_FILES_CONTAINER` (tùy chọn, ví dụ khi production dùng chung tài khoản với dev).
  `blob-sas` đọc cùng hai biến để tạo SAS cho đúng container.
- `FECO_TUF_REPO`, `FECO_PACKAGE_DIR` như hiện nay, chỉ dùng khi `fs`.

`FECO_ENV=production` với `FECO_STORAGE=blob` mà thiếu `DOWNLOADS_BASE_URL`, thiếu
`FECO_BLOB_SAS_DIR`, hay sau 60 giây chờ vẫn chưa có SAS còn hạn cho cả ba container thì không khởi
động, và thông báo nêu biến hay tệp cần sửa (không in SAS).

`veco-tuf` dòng lệnh: `--repo <thư mục>` như hiện nay (đọc và ghi), hoặc
`--repo https://<tài khoản>.blob.core.windows.net/tuf` kèm `--sas-file <tệp>` (chỉ đọc, B3.2). Ngoài
máy ảo, tạo SAS chỉ đọc bằng `deploy/blob-sas.sh`. `veco-catalog tuf-enqueue`, `tuf-offline` và
`storage-migrate` chạy trong container `vietsoft-server` nên dùng được CSDL và volume SAS ở trên.

Hàng đợi `tuf_jobs` dùng cho cả `fs` và `blob`: máy dev cũng ký qua hàng đợi, nên test chạy cùng
một đường với production.

### B8. Chuyển dữ liệu

Lệnh `veco-catalog storage-migrate` (chạy trong container `vietsoft-server`):
1. Gói: mỗi `<app>/<v>/<nền tảng>.zip` → `downloads/…` (bỏ qua nếu blob đã có và
   `x-ms-meta-sha256` khớp; script cron đã chép nhiều gói nhưng chưa ghi SHA-256 vào metadata, nên
   lần đầu so bằng cách băm luồng blob). Tương tự cho `source.zip`, `orders/`, `chat/` → `files/…`.
2. Kho TUF: `targets/` trước, rồi mọi `metadata/N.*.json`, rồi `timestamp.json` sau cùng.
3. Mở kho trên Blob bằng `veco-tuf status` và so danh sách target với kho trên đĩa.

Trình tự cắt chuyển trên mỗi môi trường:
1. Dừng `vietsoft-server` (không ai ký trong lúc chép). Yêu cầu còn `queued` trong `tuf_jobs` được
   xử lý sau khi máy chủ chạy lại với Blob.
2. Chạy lệnh chuyển.
3. Đặt `FECO_STORAGE=blob`, đổi Caddyfile (bỏ khối `/tuf/*`), `deploy.sh`.
4. Kiểm: `veco-tuf status --repo https://…/tuf`, launcher đồng bộ và cài VietBuilder.
5. Giữ volume `tuf` và `packages` ít nhất 14 ngày rồi mới xóa. Quay lại: đặt `FECO_STORAGE=fs`, đổi
   Caddyfile cũ (kho trên đĩa cũ hơn; ký lại ngay bằng `maintain_tuf`).

### B9. Kiểm thử

- Một bộ test cho hợp đồng `Store`, chạy với `FsStore` luôn, và với `BlobStore` trên Azurite khi có
  biến `FECO_TEST_AZURITE` (CI và máy dev chạy Azurite bằng Docker). SAS cho Azurite do chính
  `deploy/blob-sas-refresh.sh` tạo (chạy một lần, ảnh `azure-cli`, chuỗi kết nối công khai của
  Azurite), nên test cũng kiểm script và quyền theo container.
- SAS (B6): đọc lại khi tệp đổi; cảnh báo đúng một lần khi còn dưới 1 giờ; lỗi rõ ràng khi thiếu hay
  hết hạn; thao tác vượt quyền (xóa trong `downloads`) bị Azurite từ chối; nhật ký không chứa `sig=`.
- Các test hiện có của `veco-tuf` (phát hành, thu hồi, xoay khóa, ký lại, client launcher) chạy trên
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
  - `tuf-enqueue` chờ kết quả: scenario "Phát hành bản VietLauncher qua hàng đợi";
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
- [Khóa tài khoản lưu trữ có toàn quyền tài khoản] → chỉ ở `deploy/.env` (600) và secret của
  container `blob-sas`; máy chủ chỉ có SAS 3 giờ theo từng container. Managed identity để sau.
- [Tệp SAS trên volume: ai đọc được thì có quyền tới 3 giờ] → volume chỉ gắn vào `blob-sas` và
  `vietsoft-server` (chỉ đọc); xoay khóa tài khoản thu hồi mọi SAS (B6).
- [Bộ làm mới SAS dừng] → SAS còn 3 giờ; cảnh báo quản trị khi còn dưới 1 giờ; `restart:
  unless-stopped`; hàng đợi ký giữ yêu cầu tới khi có SAS mới.
- [Thêm ảnh `azure-cli` (khoảng 150 MB)] → chỉ là công cụ vận hành, không đi kèm sản phẩm; ghim phiên
  bản, cập nhật cùng các ảnh khác.
- [`downloads` dùng chung với pipeline] → cấm app id trùng sản phẩm pipeline; tên tệp khác nhau.
- [SDK Azure cho Rust còn mới] → chỉ dùng thao tác có trong bản ổn định 1.1; thiếu thì dừng và hỏi,
  không tự ký.
- [Băng thông vẫn qua máy ảo] → ngoài phạm vi; CDN là thay đổi khác.

## Migration Plan

Hai giai đoạn, mỗi giai đoạn qua dev trước production:
1. **Kho TUF** (B1–B4, B7, B8 phần TUF): gói vẫn trên đĩa; phát hành tải target từ đĩa lên `tuf`.
   Hàng đợi (B3) làm trước và chạy với kho trên đĩa, rồi mới đổi sang Blob.
2. **Gói và tệp riêng** (B5, B8 phần gói); gỡ script cron.

Quay lại: xem B8 bước 5.

## Open Questions

1. ~~SDK Azure cho Rust có xác thực bằng khóa tài khoản không?~~ Đã trả lời ở task 1.1: không (chỉ
   Entra ID hoặc SAS). Chủ dự án chọn SAS ngắn hạn do `az` tạo (B6), giữ chuỗi kết nối là thông tin
   xác thực duy nhất. Managed identity vẫn là hướng để sau (bỏ được khóa tài khoản).
2. Tệp đơn xây app và đính kèm chat có dữ liệu cá nhân. Chúng chuyển từ đĩa máy ảo sang Blob cùng
   vùng (Malaysia West), không thêm nước nào, nhưng câu hỏi lưu trữ dữ liệu tại Việt Nam
   (`platform-support`, "Lưu trữ dữ liệu") vẫn mở cho cả máy ảo lẫn Blob.
3. Production dùng tài khoản lưu trữ riêng hay chung với dev (container khác)? Đề xuất: tài khoản
   riêng.
