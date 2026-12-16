# Design

## Bối cảnh

Đã có sẵn và được dùng lại:
- `feco-codescan`: giải nén an toàn (chặn `../`, symlink, bom zip), quét bí mật (che, chỉ giữ 4 ký tự đầu), lỗ hổng qua OSV.dev (chỉ gửi tên và phiên bản thư viện), mã đáng ngờ, nhận dạng giấy phép; `download_github_zip` qua codeload.github.com.
- `source_scan`: lưu zip tải lên vào kho gói sau khi kiểm SHA-256 và cấu trúc zip (`archive::validate`).
- `developer::create_app`: tạo app và OAuth client Hydra cho một tài khoản nhà phát triển.
- Worker nền trong `main.rs` gọi `review::process_due` theo chu kỳ.
- Vai trò quản trị trong `admin_members.roles`; `admin::gate` kiểm vai trò và khóa bảo mật; quản trị hệ thống gốc (`bootstrap`) được cấp mọi vai trò trong `admin::Role::ALL`.

## I1. Dữ liệu

`integration_proposals`:
- người đề xuất: `account_id` (tài khoản nhà phát triển), `submitted_by` (subject), `submitter_email`;
- thông tin app: `app_id` (mã muốn dùng), `name`, `summary`, `description`, `website`, `license` (biểu thức SPDX hoặc `Proprietary`), `server_side`, `redirect_uris`;
- nguồn: `origin` ∈ {`github`, `gitlab`, `upload`}, `repository` (URL chuẩn hóa), `commit` (40 hex), `storage_path`, `size_bytes`, `sha256`;
- quét: `scan_status` ∈ {`pending`, `running`, `scanned`, `failed`}, `scan_error`, `scan_attempts`, `scan_not_before`, `report` (JSONB, báo cáo `feco-codescan`), `checks` (JSONB, kết quả kiểm tra vi phạm), `scanned_at`;
- duyệt: `status` ∈ {`submitted`, `in_review`, `changes_requested`, `approved`, `rejected`, `withdrawn`}, `manual_checks` (JSONB: mục kiểm tra tay đã đánh dấu), `acknowledged` (JSONB: phát hiện `high` đã xác nhận), `decision_note`, `decided_by`, `decided_at`, `created_app_id`;
- `created_at`, `updated_at`.

`integration_proposal_events`: lịch sử (ai, việc gì, ghi chú, lúc nào) hiện cho cả hai phía. Ghi chú nội bộ của người duyệt (`internal = true`) chỉ hiện ở bảng quản trị.

Một tài khoản có tối đa 5 đề xuất đang mở (`submitted`, `in_review`, `changes_requested`). Mã app đang nằm trong một đề xuất mở của tài khoản khác thì không dùng được.

## I2. Nguồn mã

- **GitHub**: `https://github.com/<chủ>/<repo>` (chấp nhận `.git`, `/` cuối), commit 40 hex; tải qua `download_github_zip` (`FECO_SOURCE_FETCH_URL`, mặc định codeload.github.com).
- **GitLab.com**: `https://gitlab.com/<nhóm>[/<nhóm con>…]/<project>`, tối đa 5 phần đường dẫn, mỗi phần chỉ chữ, số, `.`, `-`, `_`, không bắt đầu bằng `.`/`-`, không có phần `-` hay đuôi `.git` thừa; commit 40 hex. Tải `{FECO_GITLAB_URL}/<đường dẫn>/-/archive/<commit>/<project>-<commit>.zip`. Zip của GitLab bọc trong thư mục `<project>-<commit>-<commit>/`, đã được `source_root` nhận ra (phần sau dấu `-` cuối là commit).
- **Tải zip**: tối đa 200 MB, kiểm cấu trúc bằng `archive::validate`; lưu `package_dir/integrations/<id>/source.zip`. Gửi lại mã nguồn mới thì tệp cũ bị xóa.
- Không chấp nhận máy chủ GitLab khác, repo riêng tư hay token truy cập.
- Repo git được tải vào file tạm khi quét, xóa ngay sau khi quét; chỉ lưu báo cáo.

## I3. Quét và kiểm tra vi phạm

Worker nền (`integrations::process_due`, chạy cùng chu kỳ với `review::process_due`) lấy đề xuất `scan_status = pending` (khóa `FOR UPDATE SKIP LOCKED`), tải và quét bằng `feco-codescan` với giấy phép khai của đề xuất. Lỗi mạng hoặc HTTP 429/5xx: thử lại sau 10 phút, tối đa 5 lần, rồi `failed`. HTTP 404/403 (repo riêng tư, commit không có) hoặc zip hỏng: `failed` ngay với lý do cho người đề xuất. Quét xong, đề xuất chuyển `in_review`.

Kiểm tra vi phạm (`integrations::checks`) là hàm thuần trên báo cáo và dữ liệu đề xuất, cho ra danh sách mục `{code, level, message}` với `level` ∈ {`block`, `review`, `ok`}:

| Mã | Kiểm tra | Mức |
| --- | --- | --- |
| `secrets` | phát hiện loại `secret` | `block` nếu có mức `critical`, `review` nếu chỉ `high` |
| `vulnerabilities` | phát hiện loại `vulnerability` | `block` nếu có `critical`, `review` nếu có `high`; `review` khi không tra được OSV |
| `suspicious` | phát hiện loại `suspicious` (đào tiền ảo, reverse shell, mã làm rối…) | `block` nếu có `critical`, `review` nếu có `high` |
| `license` | giấy phép khai và giấy phép tìm thấy trong mã nguồn | `block` nếu dính GPL/LGPL/AGPL/SSPL (không phân phối được qua V-Eco theo chính sách giấy phép của dự án); `review` khi lệch nhau hoặc không tìm thấy giấy phép mà khai giấy phép mở; `ok` khi khớp danh sách cho phép hoặc khai `Proprietary` |
| `app_id` | mã app hợp lệ, chưa có trong `developer_apps`/`catalog_apps`, không nằm trong đề xuất mở khác | `block` |
| `name` | tên app chứa "V-Eco", "VEco", "V-Store", "VietLauncher", "VietBuilder", "V-Coin" (bỏ dấu, không phân biệt hoa thường; một từ hoặc hai ba từ liền nhau ghép lại, như "V Store"); tên trùng tên app trong kho | `block` khi giả mạo thương hiệu, `review` khi trùng tên |

Danh sách giấy phép cho phép giống danh sách của dự án (MIT, BSD-2/3, Apache-2.0, ISC, 0BSD, Zlib, BSL-1.0, Unicode-3.0, OFL-1.1, CC0-1.0, PostgreSQL, MPL-2.0, Unlicense) cộng `Proprietary` cho app thương mại không mở mã.

`app_id` và `name` được kiểm lại lúc duyệt (có thể đã có người lấy trong lúc chờ).

## I4. Danh sách kiểm tra tay

Người duyệt đánh dấu bốn mục trước khi duyệt:
1. `content`: nội dung và chức năng hợp pháp, không cờ bạc, lừa đảo, mã độc, nội dung người lớn;
2. `matches`: mã nguồn đúng với mô tả, không có chức năng ẩn;
3. `privacy`: dữ liệu cá nhân thu thập được nêu rõ, không gửi dữ liệu ra ngoài mà không báo;
4. `branding`: không dùng thương hiệu, tên, logo của người khác.

Mỗi phát hiện mức `high` (theo `rule` + `path` + `line`) phải được xác nhận kèm lý do ngắn.

## I5. Quyết định

- **Yêu cầu sửa** (bắt buộc ghi chú): `changes_requested`; người đề xuất sửa thông tin hoặc gửi nguồn mới (commit/zip mới), đề xuất quay lại `submitted` và được quét lại; xác nhận và danh sách kiểm tra tay bị xóa.
- **Từ chối** (bắt buộc lý do): `rejected`, kết thúc.
- **Duyệt**: điều kiện ở proposal.md. Trong một giao dịch: khóa đề xuất, kiểm lại `app_id`/`name`, tạo OAuth client Hydra và dòng `developer_apps` cho tài khoản người đề xuất (tách phần lõi của `create_app` thành hàm nhận `Account`, không đòi `Membership`), ghi `created_app_id`, `approved`. Nếu Hydra lỗi thì không đổi trạng thái. Client secret (app có máy chủ riêng) không hiện cho người duyệt; người đề xuất tạo secret mới ở trang app (chức năng "đổi secret" đã có).
- **Rút** (người đề xuất): `withdrawn` khi đề xuất còn mở.
- Mọi quyết định ghi `integration_proposal_events`, `audit` (`integration.approve`, `integration.reject`, `integration.request_changes`), thông báo trong trung tâm thông báo và email (Mailer hiện có) cho người gửi đề xuất.

## I6. Quyền

- Gửi, sửa, rút: thành viên `owner`/`admin`/`developer` của tài khoản nhà phát triển đã chấp nhận Thỏa thuận nhà phát triển và không bị tạm khóa; `viewer` chỉ xem.
- Bảng quản trị: vai trò `integration_reviewer` (thêm vào `admin::Role::ALL`, nên quản trị hệ thống gốc tự có). Người duyệt là thành viên của tài khoản đề xuất thì xem được nhưng không quyết định được.
- Mọi biểu mẫu kiểm CSRF; tải zip đặt token CSRF trước tệp như các biểu mẫu tải gói hiện có.

## I7. Không làm trong thay đổi này

- API JSON cho đề xuất (chỉ có trang web); VietLauncher và app di động không có màn hình đề xuất.
- Repo riêng tư, GitLab tự lưu trữ, Bitbucket.
- Chạy thử app trong sandbox.
