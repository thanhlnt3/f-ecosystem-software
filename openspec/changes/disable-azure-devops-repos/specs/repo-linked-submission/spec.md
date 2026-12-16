## MODIFIED Requirements

### Requirement: Nhà cung cấp repo
Nền tảng SHALL nhận URL repo HTTPS của:
- GitHub (`https://github.com/<chủ>/<repo>`);
- GitLab, gồm `gitlab.com` và máy chủ GitLab tự cài (`https://<máy>/<nhóm>/.../<repo>`);
- Azure DevOps (`https://dev.azure.com/<tổ chức>/<dự án>/_git/<repo>`), chỉ khi bật `FECO_REPO_AZURE_DEVOPS` (mặc định tắt).

URL khác, URL SSH và URL `http://` MUST bị từ chối. Máy chủ GitLab tự cài MUST phân giải tới địa chỉ IP công cộng; địa chỉ nội bộ, loopback và link-local MUST bị từ chối khi nộp và mỗi lần truy cập.

Khi Azure DevOps bị tắt, URL Azure DevOps MUST bị từ chối khi nộp; liên kết Azure DevOps đã có MUST không được hỏi nữa: lần hỏi kế tiếp SHALL chuyển liên kết sang "Tạm dừng" và báo nhà phát triển một lần, và việc tiếp tục theo dõi MUST bị từ chối.

#### Scenario: URL nội bộ bị chặn
- **WHEN** nhà phát triển nhập `https://gitlab.internal.local/a/b` phân giải tới `10.0.0.5`
- **THEN** hộp thoại báo URL repo phải trỏ tới máy chủ công cộng

#### Scenario: URL SSH
- **WHEN** nhà phát triển nhập `git@github.com:acme/app.git`
- **THEN** hộp thoại báo chỉ nhận URL HTTPS

#### Scenario: Azure DevOps đang tắt
- **GIVEN** `FECO_REPO_AZURE_DEVOPS` không được bật
- **WHEN** nhà phát triển nhập `https://dev.azure.com/acme/Proj/_git/app`
- **THEN** hộp thoại báo "Tạm chưa nhận repo Azure DevOps; dùng repo GitHub hoặc GitLab." và không có app nào được tạo

#### Scenario: Liên kết Azure DevOps có sẵn khi tắt
- **GIVEN** app SoundLab liên kết repo Azure DevOps trước khi Azure DevOps bị tắt
- **WHEN** tới lần hỏi kế tiếp
- **THEN** liên kết chuyển "Tạm dừng" với lý do Azure DevOps tạm ngừng hỗ trợ, nhà phát triển nhận một thông báo, không có yêu cầu nào gửi tới Azure DevOps, và bấm "Tiếp tục theo dõi" bị từ chối
