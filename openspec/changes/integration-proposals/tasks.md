# Tasks

## 1. Dữ liệu và cấu hình
- [x] 1.1 Migration `0024_integration_proposals.sql`: bảng `integration_proposals`, `integration_proposal_events`; vai trò `integration_reviewer` trong ràng buộc của `admin_members` (chạy qua `store::MIGRATOR` trong E2E)
- [x] 1.2 `feco-config`: `FECO_GITLAB_URL` (mặc định `https://gitlab.com`) (test `source_scan_urls`)
- [x] 1.3 `admin::Role::IntegrationReviewer`, mục bảng quản trị, bản dịch (E2E: người có vai trò này thấy hàng chờ, vai trò Tài chính bị 403 và ghi `admin.forbidden`)

## 2. Nguồn mã
- [x] 2.1 `feco-codescan`: `gitlab_project` (kiểm đường dẫn) và `download_gitlab_zip`, test với máy chủ giả (unit `gitlab_projects`, `tests/scan.rs::gitlab_archive_is_downloaded_and_scanned`: bỏ thư mục bọc, 503, 404, quá cỡ)
- [x] 2.2 Chuẩn hóa nguồn GitHub/GitLab, lưu zip tải lên vào `package_dir/integrations/<id>/source.zip` (unit `git_sources`; E2E: repo Bitbucket bị từ chối, `.git` được bỏ, zip tải lên được quét)

## 3. Logic đề xuất (`integrations.rs`)
- [x] 3.1 Gửi, sửa, gửi lại nguồn, rút; giới hạn 5 đề xuất mở; quyền theo vai trò thành viên (sửa thông tin đi cùng gửi lại; E2E: đề xuất thứ sáu bị từ chối, rút, Viewer bị 403, tài khoản khác bị 404)
- [x] 3.2 Worker quét: thử lại khi lỗi mạng, thất bại khi lỗi của người đề xuất, xóa file tạm (E2E: GitLab 503 thử lại sau ~10 phút rồi quét được; repo riêng tư báo lỗi kèm email; mã tải về bị xóa trong `fetch_and_scan`, E2E không kiểm)
- [x] 3.3 Kiểm tra vi phạm (hàm thuần) và unit test cho từng mục (`findings_by_severity`, `licenses`, `brand_names`, `app_id_problem_blocks`; E2E: token lộ, GPL trong `COPYING`, tên giả thương hiệu bị chặn)
- [x] 3.4 Quyết định: yêu cầu sửa, từ chối, duyệt (tạo app + OAuth client), kiểm điều kiện duyệt, xung đột lợi ích (E2E: còn vi phạm chặn, thiếu xác nhận `high`, thiếu mục kiểm tra tay đều bị từ chối; duyệt tạo app trong tài khoản đề xuất; người duyệt là thành viên bị 403)
- [x] 3.5 Lịch sử, audit, thông báo và email (E2E: email quét lỗi, cần sửa, đã duyệt, bị từ chối qua Mailpit; `integration.approve` trong `audit_log`; ghi chú nội bộ không hiện cho người đề xuất)

## 4. Giao diện web
- [x] 4.1 Developer Portal: danh sách, biểu mẫu, trang chi tiết đề xuất (E2E qua `/developer/integrations`; email người duyệt không hiện cho người đề xuất)
- [x] 4.2 Bảng quản trị: hàng chờ, trang chi tiết, quét lại, danh sách kiểm tra tay, xác nhận phát hiện `high`, quyết định (E2E qua `/admin/integrations`; đề xuất đã đóng ẩn mặc định, hiện với `?status=all`; quét lại đưa đề xuất về chờ quét rồi vào hàng duyệt)
- [x] 4.3 Bản dịch vi/en/fr/ja (test `labels_are_translated`, `every_key_has_both_languages` có 5 template mới)

## 5. Kiểm thử và tài liệu
- [x] 5.1 E2E: gửi bằng GitHub/GitLab/zip, quét (máy chủ giả), vi phạm chặn, yêu cầu sửa, duyệt tạo app, quyền (`tests/e2e_integrations.rs::integration_proposals_end_to_end` đạt, 12/12/2026)
- [x] 5.2 README VI/EN, CHANGELOG, QUESTIONS (`scripts/check-docs-i18n.py`: đủ 8 cặp; QUESTIONS 157–160)
