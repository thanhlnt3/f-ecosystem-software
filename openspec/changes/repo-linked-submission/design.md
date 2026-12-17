# Design

## Context

Luồng hiện có (`services/feco-server`):

- `developer::create_app` → `save_manifest` → `store_package` (mỗi nền tảng) → `source_scan::set_git` hoặc `store_upload` → `developer::submit`.
- `submit` đặt `pending_review/checks` và xếp job `submit`.
- `review::run_submit` quét gói, rồi `source_scan::review`, rồi:
  - tự duyệt (`approved/done`), hoặc
  - chuyển `review_stage = 'manual'`.
- `developer::release` (Chủ sở hữu, Quản trị của tài khoản nhà phát triển) phát hành phiên bản `approved`.
- Mã nguồn git hiện chỉ là GitHub công khai: `feco_codescan::download_github_zip` qua `state.source_fetch_url`.
- `review::admin_alert` ghi `admin_alerts` và gửi email tới `state.admin_emails`. Trang `/admin/reviews` hiện các cảnh báo này.

Trạng thái `approved` đã đúng nghĩa "đã duyệt, chưa phát hành", nên không cần trạng thái mới.

## Goals / Non-Goals

**Goals**
- Nộp app một lần qua hộp thoại; các bản sau tự đến từ release của repo.
- Dùng lại nguyên luồng `run_submit` cho phiên bản tạo từ repo.
- Quản trị nền tảng phát hành, tới mọi người dùng; bỏ kênh, phần trăm và tạm dừng.
- Quản trị quay app về một phiên bản đã phát hành trước; launcher tự theo.

**Non-Goals**
- Dựng app từ mã nguồn trên máy chủ.
- Bitbucket, Gitea, URL SSH, OAuth với nhà cung cấp repo.
- Đổi luồng quét gói hay luật của `veco-codescan`.

## Decisions

### L1. Không chạy `git`; dùng API HTTP của nhà cung cấp

Yêu cầu nói "clone", nhưng máy chủ chỉ cần ba thứ: đầu nhánh, danh sách tag/release, và archive zip tại một commit. Cả ba nhà cung cấp đều có API HTTP:

| Việc | GitHub | GitLab (`/api/v4`) | Azure DevOps (`_apis/git`, `api-version=7.1`) |
|---|---|---|---|
| Đầu nhánh | `GET /repos/{o}/{r}/branches/{b}` | `GET /projects/{id}/repository/branches/{b}` | `GET .../refs?filter=heads/{b}` |
| Release/tag | `GET /repos/{o}/{r}/releases` | `GET /projects/{id}/releases` | `GET .../refs?filter=tags/` |
| Commit thuộc nhánh | `GET /repos/{o}/{r}/compare/{sha}...{b}` (`status` ∈ `behind`, `identical`) | `GET /projects/{id}/repository/merge_base?refs[]=` | `GET .../commits?searchCriteria.itemVersion…` |
| Đọc `f-app.toml` | `GET /repos/{o}/{r}/contents/f-app.toml?ref=` | `GET /projects/{id}/repository/files/f-app.toml/raw?ref=` | `GET .../items?path=/f-app.toml&versionDescriptor…` |
| Archive | `GET /repos/{o}/{r}/zipball/{sha}` (đã có) | `GET /projects/{id}/repository/archive.zip?sha=` | `GET .../items?path=/&$format=zip&versionDescriptor…` |
| Tệp release | `browser_download_url` của asset | `assets.links[].url` | không có (xem L5) |

Token gửi bằng header:
- GitHub: `Authorization: Bearer`;
- GitLab: `PRIVATE-TOKEN`;
- Azure DevOps: Basic với mật khẩu là PAT.

Không thêm thư viện: dùng `reqwest`, cùng giới hạn 200 MB và tệp tạm như `download_github_zip`.

`veco-codescan` có thêm `download_gitlab_zip` và `download_azure_zip`. Phần còn lại nằm trong module mới `repo_link.rs` với trait nội bộ `Provider`, có ba cài đặt. Base URL của mỗi nhà cung cấp đọc được từ cấu hình để test dùng máy chủ giả (giống `source_fetch_url`).

Phương án bị loại:
- chạy `git clone` (cần binary `git` trong image, khó giới hạn dung lượng, token lộ qua tham số tiến trình);
- `gix` (thêm nhiều crate, không cần lịch sử đầy đủ).

### L2. Bảng `repo_links` (migration `0031_repo_links.sql`)

```sql
CREATE TABLE repo_links (
  id              UUID PRIMARY KEY,
  app_id          TEXT NOT NULL UNIQUE REFERENCES developer_apps (app_id) ON DELETE CASCADE,
  provider        TEXT NOT NULL CHECK (provider IN ('github','gitlab','azure')),
  repository      TEXT NOT NULL,          -- URL chuẩn hóa
  api_base        TEXT NOT NULL,          -- https://api.github.com, https://<máy>/api/v4, https://dev.azure.com/<org>
  project_ref     TEXT NOT NULL,          -- owner/repo, id dự án GitLab, <dự án>/<repo> của Azure
  branch          TEXT NOT NULL,
  asset_pattern   TEXT,                   -- NULL với Azure
  token_enc       TEXT,                   -- crypto::DataKey, AAD "repo-token:<id>"
  webhook_secret_enc TEXT NOT NULL,       -- AAD "repo-hook:<id>"
  state           TEXT NOT NULL DEFAULT 'active' CHECK (state IN ('active','paused','token_invalid')),
  last_commit     TEXT,
  last_release    TEXT,                   -- tên tag lớn nhất đã xử lý
  last_checked_at TIMESTAMPTZ,
  next_check_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
  last_error      TEXT,
  commit_scan     JSONB,                  -- tóm tắt lần quét sớm gần nhất (L6)
  created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
ALTER TABLE source_submissions DROP CONSTRAINT ...;  -- thêm origin 'repo_link'
```

`source_submissions` thêm `origin = 'repo_link'` với `repository` = URL chuẩn hóa và `commit`. Khi quét, `scan_submission` tra `repo_links` theo app để lấy nhà cung cấp và token. `app_versions` thêm cột `origin_ref TEXT` (tag hoặc `upload`) để hiện nguồn trên trang quản trị.

### L3. Hộp thoại "Nộp app"

- Phần tử `<dialog>` trong `templates/developer.html`, form multipart `POST /developer/submit-app`. Không cần JavaScript để gửi; JavaScript chỉ để mở và đóng hộp thoại, theo hệ thống giao diện hiện có.
- Khi lỗi, trang được trả lại với hộp thoại mở sẵn, giá trị đã nhập (trừ token và tệp), và lỗi cạnh trường sai.
- Xử lý trong một hàm `repo_link::submit_new`:
  1. Chuẩn hóa URL. Nhận diện nhà cung cấp theo host: `github.com`, `dev.azure.com`; host khác được coi là GitLab và thử `GET /api/v4/version`.
  2. Kiểm SSRF cho host lạ: dùng `dns.rs` phân giải, từ chối IP không công cộng. Client `reqwest` của liên kết dùng resolver cố định IP đã kiểm, để tránh DNS rebinding.
  3. Gọi provider:
     - đọc đầu nhánh;
     - đọc `f-app.toml`, kiểm bằng `feco_manifest` như `save_manifest`;
     - so tên trong manifest với tên trong hộp thoại.
  4. Một transaction:
     - `create_app` (gồm client Hydra; client được xóa nếu transaction lỗi);
     - chèn `repo_links`;
     - tạo phiên bản với `origin_ref = 'upload'`.
  5. Lưu gói bằng `store_package` cho từng nền tảng, `source_submissions` với `origin = 'repo_link'` và commit đầu nhánh, rồi `submit`.
  6. Đặt `last_commit` = đầu nhánh. Đặt `last_release` = tag lớn nhất hiện có, để release cũ không tạo phiên bản.

  Có lỗi sau bước 4 thì xóa app vừa tạo (`delete_app`), để không còn app dở dang.
- Mô tả trong hộp thoại ghi vào listing (`catalog`) như form tạo app hiện có.

### L4. Theo dõi (`repo_link::poll_due`)

- Vòng lặp nền mới trong `main.rs`, mỗi 60 giây.
- Lấy tối đa 20 liên kết `state = 'active' AND next_check_at <= now()` bằng `FOR UPDATE SKIP LOCKED`, nên nhiều bản máy chủ chạy được.
- Đặt `next_check_at = now() + 15 phút` trước khi gọi mạng.
- Với mỗi liên kết:
  1. Đọc danh sách release/tag. Lấy các tag có SemVer lớn hơn `last_release`, xử lý theo thứ tự tăng dần (L5).
  2. Đọc đầu nhánh. Nếu khác `last_commit` và không phải commit của một release vừa xử lý: quét sớm (L6).
  3. Cập nhật `last_commit`, `last_release`, `last_checked_at`.
- Lỗi:
  - 401/403: `state = token_invalid`, báo nhà phát triển một lần;
  - lỗi mạng hoặc 5xx: ghi `last_error`, để lần sau thử lại;
  - 404 repo hoặc nhánh: `state = paused`, báo nhà phát triển.
- Mỗi `(link, tag)` chỉ được xử lý một lần nhờ ràng buộc `UNIQUE (app_id, version)` sẵn có của `app_versions`. Commit đã quét sớm được ghi trong `commit_scan.commit`.

### L5. Release thành phiên bản

1. Kiểm tag: tên `v?<semver>`, commit của tag thuộc nhánh đích (API "commit thuộc nhánh" ở L1).
2. Đọc `f-app.toml` tại commit, kiểm hợp lệ. Phiên bản trong manifest phải bằng tag và lớn hơn mọi phiên bản của app; nếu không, báo nhà phát triển và bỏ qua tag.
3. Tạo phiên bản nháp bằng đường của `save_manifest` (cùng kiểm tra), `origin_ref` = tên tag.
4. Với mỗi nền tảng:
   - thay `{app}`, `{version}`, `{platform}` trong mẫu tên tệp;
   - tìm asset trùng tên đúng;
   - tải về tệp tạm (giới hạn 2 GB như gói nộp tay);
   - gọi `store_package`, vốn đã kiểm gói (`inspect_package`).
5. Ghi `source_submissions` (`repo_link`, commit của tag), gọi `submit`. Từ đây luồng như nộp tay.

Tải asset GitHub riêng tư dùng `GET /repos/{o}/{r}/releases/assets/{id}` với `Accept: application/octet-stream`. Chuyển hướng tới máy chủ lưu tệp phải **bỏ header token**: `reqwest` bỏ `Authorization` khi đổi host, nhưng không bỏ `PRIVATE-TOKEN`, nên chính sách chuyển hướng được viết tay.

Azure DevOps không có release: phiên bản nháp được tạo ở bước 3, nhà phát triển nhận thông báo "Tải tệp app cho {version}". Nhà phát triển tải lên ở trang app hiện có rồi bấm Gửi duyệt.

### L6. Quét sớm commit

- Tải archive tại commit, chạy `feco_codescan::scan` với `manifest_license` từ `f-app.toml` (nếu đọc được).
- Ghi tóm tắt vào `repo_links.commit_scan`.
- Có `critical` thì `notify_developer` với `source_scan::rejection_note` (đã che bí mật).
- Không tạo `app_versions`, không ghi `admin_alerts`.
- Giới hạn: tối đa một lần quét sớm mỗi liên kết mỗi 15 phút. Nhiều commit dồn lại thì chỉ quét đầu nhánh.

### L7. Webhook

`POST /v1/repo-hooks/{link_id}`, không cần đăng nhập, có giới hạn tần suất theo IP như các API công khai khác. Xác thực theo nhà cung cấp:

- **GitHub**: `X-Hub-Signature-256` = HMAC-SHA256 của thân yêu cầu với khóa, so sánh thời gian hằng (`hmac::Mac::verify_slice`).
- **GitLab**: `X-Gitlab-Token` bằng khóa, so sánh thời gian hằng.
- **Azure DevOps** (service hook "Web Hooks"): Basic auth với tên `veco` và mật khẩu là khóa.

Hợp lệ thì đặt `next_check_at = now()` và trả 202. Thân yêu cầu không được đọc ngoài việc tính chữ ký. Tối đa 1 lần kích hoạt mỗi 30 giây cho mỗi liên kết. Khóa webhook có 32 byte ngẫu nhiên, chỉ hiện một lần khi tạo hoặc tạo lại.

### L8. Phát hành chuyển cho quản trị

- `developer::release` đổi tham số từ `&Membership` sang người duyệt (`Actor::Admin`).
  - Kiểm vai trò Người duyệt app và `reviewer_is_member`, như `review::approve`.
  - Bỏ tham số `channel` và `percent`: luôn ghi `channel = 'stable'`, `rollout_percent = 100` vào `app_versions` và `catalog_versions`. Phần TUF giữ nguyên.
  - Giữ hai cột trong CSDL để không phải đổi launcher và `update_for`. Với 100%, `rollout_bucket` luôn cho mọi máy nhận bản mới.
- Route `/developer/versions/{id}/release` và `/developer/versions/{id}/pause` trả 403 với `code = release_by_admin`.
- Route mới `/admin/reviews/{version}/release` (không có tham số form).
- Gỡ `developer::pause` và trạng thái chọn kênh, phần trăm trên giao diện. Trạng thái `paused` vẫn còn trong CSDL cho các bản đang tạm dừng sẵn có; quản trị phát hành lại được từ hàng chờ.
- Dừng một bản có vấn đề: dùng `review::revoke` ("Gỡ khẩn cấp") sẵn có.
- `v-dev` không có lệnh phát hành; kiểm lại và gỡ nếu có.

### L9. Báo quản trị

Trong `review::run_submit`:
- nhánh tự duyệt gọi `admin_alert("ready_to_release", "{app} {version} chờ phát hành", {app, version, origin_ref, commit})`;
- nhánh chuyển duyệt tay gọi `admin_alert("manual_review", ...)`;
- `review::approve` không gửi cảnh báo nữa, vì spec chỉ cho mỗi việc một thông báo.

Trang `/admin/reviews` có bảng "Chờ phát hành": `status = 'approved'`, sắp theo `reviewed_at`.

### L10. Quay lại phiên bản trước

**Trạng thái mới `withdrawn`** cho `app_versions.status` và `catalog_versions.status` (migration `0031` sửa hai ràng buộc CHECK). Nghĩa là: đã phát hành, bị quản trị rút, không thu hồi trong TUF.

**`review::rollback(state, app_id, target_version, reviewer, reason)`**:
1. Kiểm vai trò Người duyệt app, `reviewer_is_member`, và lý do không rỗng.
2. Phiên bản đích phải đang `released` và nhỏ hơn bản hiện hành. Bản `revoked` và `withdrawn` không chọn được, vì spec cấm phát hành lại bản đã rút.
3. Trong một transaction, mọi phiên bản `released` lớn hơn đích thành `withdrawn`, ở cả `app_versions` và `catalog_versions`.
4. `state.catalog.clear()`; `audit::record(... "review.rollback" ...)`; `notify_developer` kèm lý do; `admin_alert("rollback", ...)` để quản trị khác thấy.

**Không đụng TUF.** Target của mọi bản đã phát hành vẫn nằm trong `targets.json`: `publish` không xóa target cũ, chỉ `revoke` và `remove_app` mới gỡ. Bản đích tải và xác minh được như thường. Task 7.1 kiểm lại điều này trong `veco-tuf`.

**Danh sách chọn** ở trang app quản trị: các bản `released` nhỏ hơn bản hiện hành, mới trước. Hộp xác nhận liệt kê các bản sẽ thành `withdrawn` và các nền tảng mà bản đích không có gói. Người dùng trên những nền tảng đó giữ bản đã rút, vì không có bản nào để chuyển về.

**Máy chủ báo launcher.** `GET /v1/catalog/{id}/update` nhận thêm tham số `installed=<phiên bản>`. `update_for` bỏ qua bản `withdrawn` khi chọn bản lớn nhất (đã đúng vì chỉ lấy `released`). Phản hồi thêm `"rollback": true` khi `installed` là một bản `withdrawn` của app này và bản trả về nhỏ hơn `installed`. Launcher cũ bỏ qua trường lạ, không hạ phiên bản: chúng giữ bản đã rút, vẫn chạy được.

**Launcher** (`clients/feco-launcher`):
- `rollout_version` gửi `installed` và đọc `rollback`.
- Khi `rollback` là `true`, kiểm cập nhật đưa app vào danh sách cần cài dù phiên bản nhỏ hơn, kể cả khi tự động cập nhật đang tắt.
- Cài: nếu `previous.version` trùng đích và tệp còn, dùng lại như `Launcher::rollback`; nếu không thì tải qua TUF như cài mới (đã nguyên tử).
- App đang chạy thì đợi tiến trình thoát, như cập nhật thường.
- Một thông báo trong launcher mỗi lần hạ phiên bản; khóa theo `(app, đích)` để không báo lại.
- Không đổi `compare_versions`: hạ phiên bản chỉ xảy ra khi máy chủ nói `rollback`.

**Repo theo dõi:** điều kiện "lớn hơn mọi phiên bản đã có" (L5) tính cả bản `withdrawn`, nên release lại cùng số phiên bản bị bỏ qua.

**Rủi ro dữ liệu:** bản cũ có thể không đọc được dữ liệu mà bản mới đã chuyển đổi. Nền tảng không xử lý được việc này; tài liệu nhà phát triển (task 9.1) khuyên giữ định dạng dữ liệu tương thích ngược ít nhất một phiên bản.

## Risks / Trade-offs

- **Giới hạn tần suất API nhà cung cấp.** Repo công khai không có token: GitHub cho 60 yêu cầu/giờ mỗi IP. Mỗi lần hỏi tốn 2–3 yêu cầu, nên khoảng 8 liên kết công khai đã chạm trần.
  → Cấu hình `FECO_GITHUB_TOKEN` tùy chọn (token của nền tảng, không quyền gì) dùng cho repo công khai; dùng `ETag`/`If-None-Match` (304 không tính hạn mức). Ghi vào QUESTIONS.md.
- **Token của nhà phát triển là bí mật mạnh.** → Mã hóa với AAD theo liên kết; không ghi vào `tracing`; chỉ gửi tới `api_base` của liên kết; hướng dẫn dùng token chỉ đọc, phạm vi một repo (fine-grained PAT, GitLab project access token `read_repository` + `read_api`, Azure PAT `Code (Read)`).
- **SSRF qua GitLab tự cài.** → Kiểm IP khi nộp và mỗi lần gọi, chặn chuyển hướng sang host khác, chỉ HTTPS.
- **Nhà phát triển mất quyền phát hành.** Đây là thay đổi hành vi cho người đang dùng. → Ghi CHANGELOG, email thông báo cho các tài khoản có app; phiên bản `approved` hiện có tự xuất hiện ở hàng chờ quản trị.
- **Release tag trỏ ngoài nhánh đích** có thể chứa mã chưa qua nhánh `releases`. → Kiểm "commit thuộc nhánh" (L5.1).
- **Tải asset lớn chiếm đĩa.** → Tệp tạm xóa khi bỏ giá trị (`TempFile`). Xử lý một liên kết mỗi lúc trên một máy chủ.

## Migration Plan

1. Migration `0031` thêm bảng và cột. Nó cũng nâng bản đang phát hành dần lên 100% `stable` (`app_versions` và `catalog_versions` có `status = 'released' AND rollout_percent < 100`), rồi xếp lại job TUF cho các app đó.
2. Triển khai máy chủ. Route phát hành cũ trả 403 ngay; hàng "Chờ phát hành" hiện các bản `approved` sẵn có.
3. Rollback: bản máy chủ cũ bỏ qua `repo_links` và giá trị `origin = 'repo_link'`. Trước khi rollback phải chạy `UPDATE source_submissions SET origin='git' WHERE origin='repo_link' AND repository LIKE 'https://github.com/%'`, và xóa các dòng `repo_link` khác (vi phạm CHECK cũ).

## Open Questions

Ghi vào `QUESTIONS.md` khi bắt đầu làm:

1. `FECO_GITHUB_TOKEN` cho repo công khai: chủ dự án có tạo token máy chủ không? Nếu không, hỏi mỗi 15 phút chỉ đủ cho khoảng 8 liên kết công khai trên một IP.
2. Azure DevOps: chấp nhận "tag + nhà phát triển tải tệp" (L5), hay lấy tệp từ Azure Artifacts (Universal Packages) hoặc artifact của Azure Pipelines?
3. App nộp tay (không liên kết repo) có còn được tạo mới không, hay hộp thoại là đường duy nhất cho app desktop?
4. Quản trị có cần xem trước tệp app (tải về) trước khi phát hành không?
5. Đường dẫn `f-app.toml` cố định ở gốc repo. Có cần cho chọn thư mục (monorepo) không?
