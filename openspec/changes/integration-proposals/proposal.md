# Proposal

## Why

Chủ dự án yêu cầu (12/12/2026): lập trình viên và công ty phát triển phần mềm gửi được đề xuất tích hợp ứng dụng của họ vào V-Eco (qua link repo GitHub, GitLab hoặc tải tệp zip). Quản trị viên hoặc người có vai trò duyệt đề xuất tích hợp xem đề xuất, quét bảo mật, kiểm tra vi phạm, và duyệt nếu ứng dụng an toàn và phù hợp.

Hiện nay app bên ngoài chỉ vào được V-Eco theo hai đường: nhà phát triển tự tạo app trong Developer Portal (không ai xem trước mã nguồn), hoặc đội V-Eco tích hợp tay (ThesisAI, Mentor, VPdf) bằng `scripts/scan-integration.sh`. Chưa có chỗ để người ngoài đề nghị, và chưa có hàng chờ để người duyệt xem.

Chủ dự án đã chọn:
- duyệt xong thì **tạo app trong Developer Portal** cho người đề xuất; họ nộp gói và phát hành theo quy trình duyệt phiên bản hiện có;
- thêm **vai trò quản trị mới "Duyệt tích hợp"** (`integration_reviewer`); quản trị hệ thống gốc luôn có vai trò này;
- nguồn nhận: **repo công khai trên github.com và gitlab.com** tại một commit cố định, hoặc **tệp zip** (tối đa 200 MB). Không lưu token truy cập repo riêng tư.

## What Changes

- **Developer Portal**: trang "Đề xuất tích hợp" (`/developer/integrations`) để thành viên có quyền sửa của một tài khoản nhà phát triển (cá nhân hoặc công ty) gửi đề xuất: tên app, mã app muốn dùng, mô tả, trang web, giấy phép, loại app (desktop hoặc có máy chủ riêng), địa chỉ chuyển hướng OAuth, và nguồn mã (repo GitHub/GitLab + commit, hoặc zip). Người đề xuất xem trạng thái, báo cáo quét, ghi chú của người duyệt; gửi lại mã nguồn mới khi được yêu cầu sửa; rút đề xuất.
- **Quét tự động**: worker nền tải mã nguồn (chỉ gửi ra ngoài tên repo và commit), quét bằng `feco-codescan` (bí mật, lỗ hổng qua OSV.dev, mã đáng ngờ, giấy phép) và chạy **kiểm tra vi phạm tự động**: bí mật lộ, lỗ hổng, mã đáng ngờ, giấy phép không nằm trong danh sách cho phép hoặc lệch với giấy phép khai, mã app đã có người dùng, tên app giả mạo V-Eco hay trùng app trong kho.
- **Bảng quản trị**: hàng chờ "Đề xuất tích hợp" (`/admin/integrations`) cho vai trò `integration_reviewer`: xem đề xuất, báo cáo quét, kết quả kiểm tra vi phạm, lịch sử; quét lại; đánh dấu danh sách kiểm tra tay (nội dung hợp pháp, chức năng đúng mô tả, quyền riêng tư, thương hiệu); **yêu cầu sửa**, **từ chối** (bắt buộc ghi lý do) hoặc **duyệt**.
- **Duyệt**: chỉ duyệt được khi không còn vi phạm chặn, mọi phát hiện mức `high` đã được người duyệt xác nhận và danh sách kiểm tra tay đủ. Duyệt tạo app (và OAuth client Hydra) thuộc tài khoản của người đề xuất, gắn báo cáo quét vào app, rồi báo cho người đề xuất qua thông báo và email.
- Người duyệt không duyệt được đề xuất của tài khoản nhà phát triển mà chính họ là thành viên.

## Impact

- Migration mới: bảng `integration_proposals`, `integration_proposal_events`; ràng buộc vai trò của `admin_members` thêm `integration_reviewer`.
- `feco-codescan`: thêm hàm tải zip của GitLab tại một commit (`download_gitlab_zip`); cấu hình `FECO_GITLAB_URL` (mặc định `https://gitlab.com`, kiểm thử dùng máy chủ giả).
- `feco-server`: module `integrations` (logic, worker) và `integrations_web` (trang web), template mới, bản dịch vi/en/fr/ja.
- Không thêm thư viện mới.
- Không đổi quy trình duyệt phiên bản hiện có: app tạo từ đề xuất vẫn phải qua duyệt phiên bản như mọi app khác.
