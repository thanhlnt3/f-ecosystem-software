# Spec Delta

## Purpose

Quét mã nguồn lấy được từ GitHub, GitLab và Azure DevOps, kể cả repo riêng tư.

## MODIFIED Requirements

### Requirement: Quét mã nguồn khi duyệt app
Nhà phát triển SHALL kèm được mã nguồn khi nộp phiên bản theo một trong ba cách:
- tải tệp zip;
- khai repo GitHub và commit;
- dùng liên kết repo của app (`repo-linked-submission`). Mã nguồn khi đó lấy tại commit của phiên bản từ GitHub, GitLab hoặc Azure DevOps, kèm token nếu repo riêng tư.

Duyệt tự động SHALL quét mã nguồn sau khi gói sạch:
- có phát hiện `critical` thì phiên bản MUST bị từ chối với `reject_code` `source_scan`;
- có phát hiện `high`, hoặc không tra được OSV, thì phiên bản SHALL chuyển duyệt tay;
- báo cáo SHALL hiện ở trang phiên bản cho nhà phát triển và trang duyệt cho người duyệt.

Mã nguồn tải về MUST có giới hạn 200 MB và được xóa khỏi máy chủ khi quét xong.

#### Scenario: Bí mật lộ bị từ chối
- **GIVEN** nhà phát triển nộp phiên bản có gói sạch và mã nguồn chứa token GitHub thật
- **WHEN** duyệt tự động chạy
- **THEN** phiên bản bị từ chối với `reject_code` `source_scan`, và email cho nhà phát triển ghi luật và tệp mà không chép token

#### Scenario: Lỗ hổng cần người duyệt
- **GIVEN** bản cập nhật vốn được tự duyệt, mã nguồn có thư viện lỗ hổng mức HIGH
- **WHEN** duyệt tự động chạy
- **THEN** phiên bản chuyển duyệt tay với lý do "Quét mã nguồn: 1 phát hiện cần xem"

#### Scenario: Không kèm mã nguồn
- **WHEN** nhà phát triển nộp phiên bản không kèm mã nguồn
- **THEN** báo cáo kiểm tra ghi "Không có mã nguồn", và cách duyệt không đổi

#### Scenario: Repo GitLab riêng tư
- **GIVEN** phiên bản tạo từ liên kết repo GitLab riêng tư có token hợp lệ
- **WHEN** duyệt tự động chạy
- **THEN** mã nguồn được tải tại đúng commit bằng token, được quét, và báo cáo không chứa token

#### Scenario: Azure DevOps
- **GIVEN** phiên bản tạo từ liên kết repo Azure DevOps
- **WHEN** duyệt tự động chạy
- **THEN** mã nguồn được tải tại đúng commit và được quét như repo GitHub
