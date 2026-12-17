# Tasks

## 0. Chuẩn bị

- [x] 0.1 Ghi năm câu hỏi mở của design vào `QUESTIONS.md`; xác minh bằng số thứ tự mới trong QUESTIONS.md
  - Xác minh: QUESTIONS.md 204–208, mục "Thay đổi repo-linked-submission".

## 1. Nhà cung cấp repo

- [x] 1.1 `veco-codescan`: `download_gitlab_zip`, `download_azure_zip` (giới hạn 200 MB, token qua header, chính sách chuyển hướng bỏ token khi đổi host); xác minh bằng unit test với máy chủ giả, gồm chuyển hướng sang host khác không mang token
  - Xác minh: `cargo test -p feco-codescan --lib fetch` (5 test): chuyển hướng sang máy khác không mang `PRIVATE-TOKEN`/`Authorization`, cùng máy thì giữ; 5xx là lỗi mạng, 404 là lỗi trạng thái, quá giới hạn thì xóa tệp; URL GitLab mã hóa `nhóm%2Frepo`, Azure có `versionDescriptor`, Basic `:pat`; `Debug` không in token.
- [x] 1.2 `repo_link.rs`:
  - nhận diện nhà cung cấp và chuẩn hóa URL;
  - từ chối SSH, `http://`, IP không công cộng (dùng `dns.rs`), resolver cố định IP;

  Xác minh bằng unit test cho scenario "URL nội bộ bị chặn", "URL SSH"
  - Xác minh: `cargo test -p feco-server --lib repo_link`: `rejects_bad_urls` (SSH, `http://`, thiếu repo, token trong URL), `blocks_internal_addresses` (10/8, 172.16/12, 192.168/16, loopback, 169.254.169.254, CGNAT, fd00::/7, fe80::/10, IPv4 ánh xạ, NAT64), `literal_internal_host_is_refused_before_any_request` (báo `repo_not_public`; `fetch::get` tới `https://10.0.0.5` bị chặn trước khi gửi; tên máy trỏ về loopback bị bộ phân giải DNS chặn).
- [x] 1.3 Trait `Provider` với ba cài đặt (đầu nhánh, release/tag, commit thuộc nhánh, đọc `f-app.toml`, archive, tải asset). Base URL đọc từ cấu hình; xác minh bằng test với máy chủ giả cho từng nhà cung cấp, cả repo công khai lẫn repo cần token
  - Xác minh: `cargo test -p feco-server --lib repo_link::tests::providers_public_and_private` với máy chủ giả GitHub/GitLab/Azure (công khai và cần token): đầu nhánh, nhánh không có, `f-app.toml`, release (bỏ nháp, tag không SemVer), commit của tag (cả tag nhẹ Azure), commit thuộc nhánh, archive, asset; thiếu token thì GitHub 404, GitLab/Azure lỗi xác thực. Cài đặt bằng `enum Provider` + `RepoClient` thay cho trait (ba nhánh `match`).

## 2. Dữ liệu

- [x] 2.1 Migration `0031_repo_links.sql`:
  - bảng `repo_links`;
  - `source_submissions.origin` thêm `repo_link`;
  - `app_versions.origin_ref`;

  Xác minh bằng `sqlx migrate run` trên CSDL trống và trên bản sao CSDL dev
  - Xác minh: Postgres 17 (`feco-test-pg`), mỗi tệp chạy trong một giao dịch như sqlx: CSDL trống chạy đủ 0001–0026 (nay là 0001–0031, sau khi gộp main ngày 17/12/2026); bản sao `feco_e2e` và `feco_scan_e2e` (đang ở 0025, có phiên bản released/revoked/pending và source_submissions upload/git) chạy 0026 không lỗi, dữ liệu giữ nguyên, bốn ràng buộc CHECK mới có mặt. CSDL dev `feco` trên máy này trống nên dùng bản sao CSDL E2E thay thế.
- [x] 2.2 Mã hóa token và khóa webhook bằng `crypto::DataKey` (AAD `repo-token:<id>`, `repo-hook:<id>`); xác minh bằng unit test: bản mã không chép được sang liên kết khác, `Debug` không in token
  - Xác minh: `cargo test -p feco-server --lib repo_link::tests::secrets_are_bound_to_their_link_and_never_printed`: bản mã token/khóa webhook không giải mã được với id liên kết khác hay AAD loại khác; `Debug` của `Link` và `RepoClient` không chứa token, bản mã token hay bản mã khóa webhook.

## 3. Hộp thoại nộp app

- [x] 3.1 `repo_link::submit_new` và route `POST /developer/submit-app`. Lỗi không để lại app hay client Hydra; xác minh bằng E2E scenario "Nộp lần đầu thành công", "Nhánh không tồn tại", "Thiếu manifest", "Thiếu gói cho một nền tảng"
  - Xác minh: E2E `FECO_E2E=1 cargo test -p feco-server --test e2e_repo_link submit_app_dialog` (GitHub API giả): "Nhánh không tồn tại" (`#err-branch` "Không tìm thấy nhánh release trong repo"), "Thiếu manifest" ("Không tìm thấy f-app.toml ở gốc nhánh empty"), "Thiếu gói cho một nền tảng" (`#err-packages`; manifest chỉ nhận windows/macos nên dùng `macos-arm64` thay `linux-x64`), mỗi lần không có `developer_apps`; gói không hợp lệ (lỗi sau khi đã tạo app) không để lại app hay client Hydra cùng tên; "Nộp lần đầu thành công": 1.0.0 `pending_review`, `origin_ref = upload`, `repo_links.last_commit` = đầu nhánh, `source_submissions` `repo_link` tại commit đó, tên và mô tả Store lưu từ hộp thoại.
- [x] 3.2 `<dialog>` trong `templates/developer.html`:
  - giữ giá trị đã nhập khi lỗi, trừ token và tệp;
  - lỗi cạnh trường sai;
  - i18n vi/en/fr/ja;

  Xác minh bằng E2E mở hộp thoại, gửi sai rồi sửa, và kiểm tra `axe` không có lỗi mức nghiêm trọng
  - Xác minh: cùng E2E: trang `/developer` có nút và `<dialog>` đóng sẵn; gửi URL SSH và URL `https://10.0.0.5/a/b` thì hộp thoại mở lại (`data-reopen`), lỗi ở `#err-repo_url`, `aria-invalid`, giữ URL, nhánh, tên, mô tả, không hiện lại token; sửa rồi gửi thì thành công. `cargo test -p feco-server --lib i18n` (vi/en/fr/ja đủ khóa). `axe`: `FECO_E2E_AXE_DIR` lưu trang, `node scripts/axe-check.mjs` (axe-core 4, Edge headless, WCAG 2.x A/AA): hộp thoại đang báo lỗi 0 vi phạm; trang `/developer` 0 vi phạm critical (1 serious `summary-name` ở nút tài khoản trên thanh đầu trang, có từ trước, ngoài phạm vi).
- [x] 3.3 Repo riêng tư; xác minh bằng E2E scenario "Repo riêng tư" (GitLab giả cần `PRIVATE-TOKEN`): trang app hiện "Token: đã lưu" và HTML, nhật ký không chứa token
  - Xác minh: cùng E2E với GitLab tự cài giả (loopback, cần `PRIVATE-TOKEN`): thiếu token thì lỗi ở `#err-token`, không tạo app; có token thì nộp thành công, trang app hiện `#repo-token` "Token: đã lưu"; HTML trang kết quả và trang app không chứa token, `repo_links.token_enc` không chứa token, `audit_log` của app không chứa token; chạy với `RUST_LOG=debug` (64 nghìn dòng nhật ký) không có dòng nào chứa token GitLab hay token nhập kèm URL SSH; máy repo giả nhận token qua `PRIVATE-TOKEN`.

## 4. Theo dõi nhánh đích

- [x] 4.1 `repo_link::poll_due`:
  - vòng lặp 60 giây trong `main.rs`;
  - `FOR UPDATE SKIP LOCKED`, `next_check_at` 15 phút;

  Xác minh bằng E2E scenario "Hỏi định kỳ phát hiện commit mới", và test chạy song song hai `poll_due` chỉ xử lý commit một lần
  - Xác minh: E2E `e2e_repo_link watch_target_branch` (GitHub API giả): liên kết đã xử lý a1…, nhánh `releases` chuyển sang b2…; hai `poll_due` chạy song song (hai `AppState`, hai pool) thì b2 được quét sớm đúng một lần (một yêu cầu `zipball/b2`), `last_commit = b2`, `next_check_at` sau 15 phút; hỏi lại không quét lại; chưa tới hạn thì không gọi repo; hai `check_now` song song không lỗi (khóa tư vấn). Vòng lặp trong `main.rs` chạy 30 giây một lần (thay vì 60) để webhook được xử lý trong 1 phút.
- [x] 4.2 Xử lý 401/403/404 (`token_invalid`, `paused`), báo nhà phát triển một lần; xác minh bằng E2E scenario "Token hết hạn"
  - Xác minh: cùng E2E, GitLab giả riêng tư: token bị thu hồi thì lần hỏi nhận 401, liên kết chuyển `token_invalid`, trang app hiện "Cần cập nhật token", nhà phát triển nhận đúng một thông báo `developer` "…: cần cập nhật token repo"; hỏi lại (`poll_due`, `check_now`) không gửi yêu cầu nào tới repo và không báo lần hai; thay token ở trang app thì liên kết `active`, lần hỏi kế tiếp thành công; HTML và `audit_log` không chứa token cũ hay mới.
- [x] 4.3 Webhook `POST /v1/repo-hooks/{link}` (GitHub HMAC, GitLab token, Azure Basic), giới hạn 30 giây; xác minh bằng E2E scenario "Webhook kích hoạt ngay", "Webhook giả", "Tạm dừng theo dõi"
  - Xác minh: cùng E2E: "Webhook giả" (chữ ký sai hoặc thiếu) trả 401, liên kết không tới hạn, `poll_due` không gọi repo; mã liên kết lạ trả 404; "Webhook kích hoạt ngay" (`X-Hub-Signature-256` đúng) trả 202, liên kết tới hạn ngay và `poll_due` hỏi lại repo; webhook thứ hai trong 30 giây không kích hoạt thêm; GitLab `X-Gitlab-Token` sai 401, đúng 202 (Azure Basic có ở unit test `webhook_signatures`); "Tạm dừng theo dõi" bấm trên trang app: `poll_due`, `check_now` và webhook đúng chữ ký (202) đều không gọi repo; Tiếp tục thì `active` lại.

## 5. Bản mới từ release

- [x] 5.1 Release → phiên bản (L5):
  - kiểm tag, commit thuộc nhánh, phiên bản tăng;
  - tải asset theo mẫu, `store_package`;
  - `source_submissions` `repo_link`, `submit`;

  Xác minh bằng E2E scenario "Release mới qua kiểm tra", "Phiên bản không tăng", "Thiếu tệp release"
  - Xác minh: E2E `e2e_repo_link releases_become_versions` (GitHub giả): "Release mới qua kiểm tra" (v1.3.0 trên đầu `releases`, có `<app>-1.3.0-windows-x64.zip`): phiên bản 1.3.0 `pending_review`, `origin_ref = v1.3.0`, gói windows-x64 lưu, `source_submissions` `repo_link` tại commit của tag; hỏi lại không tạo lần hai. "Phiên bản không tăng" (v1.2.9 sau 1.3.0): không tạo phiên bản, đúng một thông báo "phiên bản phải lớn hơn 1.3.0". "Thiếu tệp release" (v1.4.0 chỉ có `SoundLab-Setup.zip`): không tạo phiên bản, thông báo nêu tên tệp thiếu, hỏi lại không báo thêm. Sửa trong lúc làm: thay so sánh với tag lớn nhất bằng `repo_links.processed_tags` (migration 0026), vì release phiên bản nhỏ hơn tạo sau trước đây bị bỏ qua không báo.
- [x] 5.2 `source_scan::scan_submission` đọc `origin = 'repo_link'` (nhà cung cấp, token); xác minh bằng E2E scenario "Repo GitLab riêng tư", "Azure DevOps"; các E2E `source_scan_end_to_end` cũ vẫn qua
  - Xác minh: E2E `releases_become_versions` (GitHub: duyệt tự động tải `zipball/<commit của tag>` đúng một lần, `source_submissions.status = scanned`) và `private_gitlab_and_azure_sources`: "Repo GitLab riêng tư" (tải `archive.zip` đúng một lần, kèm `PRIVATE-TOKEN` của liên kết; `report` và `checks` không chứa token), "Azure DevOps" (tải `items?$format=zip` tại đúng commit bằng PAT, `scanned`, báo cáo không chứa PAT). `FECO_E2E=1 cargo test -p feco-server --test e2e_source_scan` vẫn qua.
- [x] 5.3 Azure DevOps: tag tạo phiên bản nháp và báo tải tệp; xác minh bằng E2E với Azure giả: nháp được tạo, gửi duyệt được sau khi tải gói
  - Xác minh: E2E `private_gitlab_and_azure_sources` với Azure DevOps giả (PAT, trả 203 khi sai): tag v1.0.0 có sẵn lúc nộp không tạo phiên bản; tag v1.1.0 trên đầu nhánh tạo 1.1.0 `draft` (`origin_ref = v1.1.0`) và đúng một thông báo "tải tệp app cho 1.1.0"; gửi duyệt khi chưa có gói thì vẫn `draft`; tải gói qua trang app rồi gửi duyệt thì `pending_review`, quét mã nguồn tại commit của tag.
- [x] 5.4 Quét sớm commit (L6); xác minh bằng E2E scenario "Bí mật lộ trong commit": không có `app_versions` mới, không có `admin_alerts`
  - Xác minh: E2E `releases_become_versions`: commit `c3d4e5f…` mới trên `releases` có khóa AWS, không có release: không có `app_versions` mới, không có `admin_alerts` nào nhắc tới app, đúng một thông báo "Commit c3d4e5f trên releases có phát hiện nghiêm trọng" nêu `secret.aws_access_key` và không chép khóa; `commit_scan` ghi commit và 1 critical, mục Repo trên trang app hiện kết quả.
- [x] 5.5 Báo kết quả; xác minh bằng E2E scenario "Bản mới bị từ chối"
  - Xác minh: E2E `releases_become_versions` (FECO_E2E=1): release 1.5.0 có token GitHub bị từ chối `source_scan`, email nêu luật và tệp, không chép token, và không có cảnh báo `ready_to_release` (lúc này 6.1 đã gửi cảnh báo cho bản qua kiểm tra, nên phép kiểm có ý nghĩa). Cả bộ `e2e_repo_link` 5/5 xanh.

## 6. Phát hành bởi quản trị

- [x] 6.1 `review::run_submit` gọi `admin_alert` `ready_to_release` và `manual_review`; `approve` không báo thêm; xác minh bằng E2E scenario "Bản mới qua kiểm tra", "Bản mới cần duyệt tay"
  - Xác minh: E2E `reviewers_release_from_the_queue`: bản qua kiểm tra (release v1.3.0) có đúng một cảnh báo `ready_to_release` "{tên} 1.3.0 chờ phát hành", nguồn "release v1.3.0 (commit …)" và link `/admin/reviews`; bản nộp tay đầu tiên và bản 1.4.0 thêm scope `phone` có một `manual_review` "… cần duyệt tay"; sau `approve` không có `ready_to_release` cho chúng.
- [x] 6.2 `developer::release` nhận người duyệt, luôn `stable` 100%; route `/admin/reviews/{version}/release`; hàng "Chờ phát hành" trong `templates/admin.html`; xác minh bằng E2E scenario "Phát hành từ hàng chờ" (mọi thiết bị thử nhận bản mới qua `/v1/catalog/{id}/update`), "Tự phát hành app của mình", "Vai trò Hỗ trợ"
  - Xác minh: Cùng E2E: hàng `#ready-queue` hiện app, phiên bản, nhà phát triển, nguồn, số gói đã kiểm tra và báo cáo quét; người duyệt bấm Phát hành → hết nút khi đang ký, sau khi ký thì 1.3.0 rời hàng chờ, `released`, audit `release` của người duyệt, email "… đã được phát hành", 20/20 thiết bị thử nhận 1.3.0 qua `/v1/catalog/{id}/update`, Store hiện 1.3.0. Người duyệt là thành viên tài khoản nhà phát triển → 403 "người duyệt khác"; vai trò Hỗ trợ → 403. axe trên trang hàng chờ: không còn lỗi critical mới (đã gắn nhãn cho ô chọn điều khoản), còn 1 lỗi serious có sẵn `summary-name` ở header.
- [x] 6.3 Gỡ nút Phát hành, Tạm dừng và ô chọn kênh, phần trăm ở `developer_app.html`; route phát hành và tạm dừng cũ trả 403 `release_by_admin`. Xác minh bằng E2E scenario "Nhà phát triển gọi API phát hành"
  - Xác minh: Cùng E2E: trang app của nhà phát triển không còn ô `channel`/`percent`, hiện "Đã duyệt, chờ V-Eco phát hành"; Chủ sở hữu POST `/developer/versions/{id}/release` và `/pause` → 403, nội dung báo phát hành do quản trị V-Eco làm; phiên bản vẫn `approved`. Mã lỗi `release_by_admin` có trong `errors::CODES` (test `every_error_code_is_documented` xanh).
- [x] 6.4 Migration nâng bản đang phát hành dần lên 100% `stable`; xác minh bằng test migration: bản 10% thành 100%, bản `paused` giữ nguyên
  - Xác minh: Test `tests/rollout_migration.rs` (FECO_DB_TEST=1, Postgres thật): tạo CSDL tạm, chạy migration 1–25, ghi 1.2.0 phát hành 10% stable, 1.1.0 kênh beta, 1.3.0 `paused` 30%, rồi chạy 0026 → 1.2.0 và 1.1.0 thành stable 100% ở cả `app_versions` và `catalog_versions`, 1.3.0 vẫn `paused` 30%. Xanh.
- [x] 6.5 Sửa các E2E và test hiện có đang để nhà phát triển phát hành (dùng người duyệt); xác minh bằng toàn bộ `cargo test -p feco-server` và E2E xanh
  - Xác minh: Sửa `e2e_auth.rs` (bỏ kịch bản phát hành 10%/tạm dừng của nhà phát triển; người duyệt phát hành qua `developer::release`; nhà phát triển, kể cả Quản trị, nhận 403 `release_by_admin`) và `blob_packages.rs`. Chạy toàn bộ `cargo test -p feco-server` với FECO_E2E=1, FECO_DB_TEST=1: lib 216, blob_packages 3, e2e_auth 45 (1 ignored có sẵn), e2e_chat 5, e2e_source_scan 1, rollout_migration 1, startup 3, tuf_queue 8, tuf_route 6, upcoming_db 2 đều xanh. `e2e_repo_link` có 1 lỗi do test chạy song song (`sign_queue` thoát khi hàng đợi đang bận vì test khác); sửa cho `sign_queue` đợi, khóa vòng `poll_due` và đăng ký Kratos giữa các test, rồi chạy lại hai lần liền: 8/8 xanh. `cargo test -p feco-launcher` và `veco-tuf` cũng xanh.

## 7. Quay lại phiên bản trước

- [x] 7.1 Kiểm `veco-tuf`: phát hành bản mới không gỡ target của bản cũ; xác minh bằng unit test: phát hành 1.2.0 rồi 1.3.0, launcher thử vẫn tải và xác minh được 1.2.0
  - Xác minh: Unit test `older_version_stays_available_after_a_new_release` trong `crates/feco-tuf/tests/chain_of_trust.rs`: phát hành 1.2.0, 1.3.0 bằng `publish` và 1.4.0 bằng `apply` (đường hàng đợi ký của máy chủ dùng) → launcher thử đồng bộ thấy cả ba target, tải và xác minh được 1.2.0 và 1.3.0, không có thu hồi. Chạy xanh với kho thư mục; bản Azurite tự bỏ qua vì máy này không chạy Azurite.
- [x] 7.2 Trạng thái `withdrawn` (migration `0031`), `review::rollback`, route `/admin/apps/{app}/rollback`, nút và hộp xác nhận ở trang app quản trị; xác minh bằng E2E scenario "Quay lại bản trước", "Quay lại một phiên bản cụ thể", "Không chọn được bản đã thu hồi"
  - Xác minh: E2E `reviewers_roll_back_versions` (FECO_E2E=1). "Quay lại một phiên bản cụ thể": trang `/admin/apps/{app}` liệt kê 1.2.0, 1.1.0, 1.0.0. Chọn 1.1.0 thì hộp xác nhận nêu bản bị rút "1.3.0, 1.2.0"; sau khi xác nhận cả hai `withdrawn`, `/update` và `/v1/catalog/{app}` trả 1.1.0, Store không còn 1.3.0. "Quay lại bản trước" từ 1.4.0 về 1.1.0 (bỏ qua bản đã rút): email nêu lý do, audit `rollback` của người duyệt ghi from/to/lý do. "Không chọn được bản đã thu hồi": thu hồi 1.0.0 thì danh sách chọn mất, gửi thẳng nhận 422. Vai trò Hỗ trợ và thành viên nhà phát triển bị 403 ("người duyệt khác"); thiếu lý do bị 422. Unit test `rollback_confirmation_lists_withdrawn_versions_and_missing_platforms`. axe trên trang app và hộp xác nhận: chỉ còn lỗi có sẵn `summary-name` ở header.
- [x] 7.3 Repo theo dõi tính cả bản `withdrawn` khi so phiên bản; xác minh bằng E2E scenario "Bản mới sau khi quay lại"
  - Xác minh: Cùng E2E: sau khi 1.3.0 bị rút, release 1.3.0 tạo lại không tạo phiên bản, nhà phát triển nhận "phiên bản phải lớn hơn 1.3.0". `developer::release` từ chối bản đã rút; kiểm tra phiên bản khi nộp tay tính cả `withdrawn`. Cách test dùng tag tên khác (`1.3.0`), vì tag `v1.3.0` tạo lại bị `processed_tags` bỏ qua: đã ghi QUESTIONS.md mục 209.
- [x] 7.4 `/v1/catalog/{id}/update` nhận `installed`, trả `rollback`; xác minh bằng test API: bản `withdrawn` thì có `rollback: true`, bản thường thì không có
  - Xác minh: Cùng E2E gọi `/v1/catalog/{app}/update?installed=`: `installed=1.3.0` (bản đã rút) trả 1.1.0 kèm `rollback: true`; `installed=1.1.0` (bản hiện hành) và `1.0.0` (bản thường nhỏ hơn) không có trường `rollback`.
- [x] 7.5 Launcher hạ phiên bản khi `rollback`:
  - dùng lại bản trên máy hoặc tải qua TUF;
  - đợi app đóng;
  - báo một lần;

  Xác minh bằng test của launcher cho scenario "Có sẵn bản trước trên máy", "Cài mới ở bản đã rút", "App đang chạy", và test không hạ phiên bản khi không có `rollback`
  - Xác minh: `cargo test -p feco-launcher` xanh (23 test tích hợp, không cảnh báo). Test mới trong `tests/launcher.rs`: `admin_rollback_reuses_the_previous_version_on_disk` (dùng lại 1.2.0 khi kho không tới được, báo một lần, dữ liệu cục bộ còn), `admin_rollback_downloads_the_target_when_not_on_disk` (tải qua TUF; gói không tới được thì giữ 1.3.0 và lần sau chuyển được), `admin_rollback_waits_for_the_app_to_close` (app trong danh sách đang chạy thì không chuyển, đóng rồi mới chuyển), `no_downgrade_without_rollback`. `main.rs` gửi `installed`, ghi app đang chạy, chạy `apply_downgrades` ở mỗi lần đồng bộ (kể cả khi tắt tự cập nhật) và ngay khi một app đóng.

## 8. Quản lý liên kết

- [x] 8.1 Mục "Repo" trên trang app:
  - trạng thái, commit và release gần nhất, kết quả quét sớm;
  - sửa nhánh, mẫu, token; tạm dừng, tiếp tục; tạo lại khóa webhook (hiện một lần);

  Xác minh bằng E2E: Phát triển viên không sửa được, Chủ sở hữu sửa được, khóa không hiện lần hai
  - Xác minh: E2E `repo_section_owner_edits_developer_reads`: trang hiện nhánh, mẫu, trạng thái, link repo và webhook. Thành viên vai trò Phát triển không thấy biểu mẫu sửa, và POST settings/token/pause/webhook-secret đều 403. Chủ sở hữu sửa được nhánh và mẫu (mẫu sai bị 422), lưu rồi xóa token (token không hiện lại), tạm dừng rồi tiếp tục. Tạo lại khóa webhook: khóa mới hiện đúng một lần, tải lại trang không còn, chữ ký bằng khóa cũ bị 401, khóa mới 202. Không có ô đổi URL repo. axe: chỉ còn lỗi có sẵn ở header.

## 9. Tài liệu

- [x] 9.1 `/developer/docs`: cách tạo token chỉ đọc cho từng nhà cung cấp, cách cài webhook, mẫu tên tệp, việc quản trị có thể quay app về bản trước (giữ định dạng dữ liệu tương thích ngược)
  - Xác minh: Mục `#repo` mới ở `/developer/docs` (vi/en/fr/ja): token chỉ đọc và cài webhook cho GitHub, GitLab, Azure DevOps (Basic, tên `veco`, khớp `verify_hook`), mẫu tên tệp release, phát hành do người duyệt và quay lại phiên bản, giữ dữ liệu tương thích ngược. Bảng API ghi `installed=`. E2E `developer_docs_explain_repo_links` kiểm nội dung tiếng Việt và tiếng Anh; test i18n đủ khóa fr/ja. axe trên trang tài liệu: 0 vi phạm (đã cho các khối mã và bảng cuộn nhận tiêu điểm bàn phím, gồm 5 chỗ có từ trước).
- [x] 9.2 README hai thứ tiếng, CHANGELOG (ghi rõ nhà phát triển không còn tự phát hành); xác minh bằng `scripts/check-docs-i18n.py`
  - Xác minh: README.md và README.en.md (mô tả cổng, bước 6 phát hành và quay lại, nộp app từ repo, "Có bản mới", bảng API), docs/integration-guide.md và bản en, CHANGELOG mục "Chưa phát hành" ghi rõ nhà phát triển không còn tự phát hành. `scripts/check-docs-i18n.py`: các tài liệu đã sửa đều khớp bản dịch; script vẫn báo một lỗi có từ trước, `docs/design/template/design-system/vietsoft/MASTER.md` (commit d32fe11) chưa có bản tiếng Anh.

## 10. Bổ sung

- [x] 10.1 Nút "Kiểm tra repo ngay" ở trang app quản trị (`/admin/apps/{app}/repo-check`, chỉ người duyệt app; chủ dự án yêu cầu 08/12/2026); xác minh bằng E2E scenario "Kiểm tra repo ngay", "Bấm liên tiếp", "Không phải người duyệt"
  - Xác minh: E2E `admin_checks_repo_now`: trang `/admin/apps/{app}` hiện liên kết repo. Người duyệt bấm "Kiểm tra repo ngay" thì 1.4.0 được tạo ngay, dù lượt hỏi còn 15 phút; trang hiện release `v1.4.0` và có audit `repo.check`. Bấm lần hai trong 30 giây trả 429 và repo không bị hỏi thêm. Nhà phát triển và vai trò Hỗ trợ bị 403. Liên kết tạm dừng thì không có nút, gửi thẳng bị 409. Lib tests 216 xanh. Cả bộ `e2e_repo_link` 9/9 xanh hai lần liền, sau khi cho các test trong tệp chạy lần lượt (chúng dùng chung hàng đợi toàn cục). axe: chỉ còn lỗi header có từ trước.
