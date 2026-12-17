# Proposal

## Why

Liên kết repo đã được kiểm thử đầu-cuối với GitHub và GitLab thật (09/12/2026), chưa với Azure DevOps thật. Azure DevOps cũng không có release kèm tệp, nên nhà phát triển phải tải gói lên tay cho mỗi tag. Chủ dự án quyết định tạm tắt Azure DevOps (09/12/2026) cho tới khi kiểm thử được với tổ chức Azure DevOps thật.

## What Changes

- Biến cấu hình mới `FECO_REPO_AZURE_DEVOPS` (`true`/`false`, mặc định `false`). Mã Azure DevOps giữ nguyên; bật lại chỉ cần đặt biến này.
- Khi tắt:
  - Hộp thoại "Nộp app" từ chối URL `https://dev.azure.com/...` với lỗi "Tạm chưa nhận repo Azure DevOps; dùng repo GitHub hoặc GitLab."
  - Liên kết Azure DevOps đã có chuyển "Tạm dừng" ở lần hỏi kế tiếp (kể cả do webhook hay nút "Kiểm tra repo ngay"); nhà phát triển nhận một thông báo. Nút "Tiếp tục theo dõi" bị từ chối với cùng lý do.
  - Hướng dẫn cho nhà phát triển không có dòng Azure DevOps trong bảng token và webhook.
- Lời giới thiệu trên trang `/developer`, gợi ý ô URL repo và hướng dẫn chỉ ghi GitHub và GitLab (vi, en, fr, ja).

## Capabilities

### Modified Capabilities
- `repo-linked-submission`: nhà cung cấp repo được nhận.

## Impact

- `crates/feco-config` (biến mới), `services/feco-server/src/repo_link.rs`, `src/dev_web.rs`, `templates/developer_docs.html`, i18n, kiểm thử.
- Kiểm thử E2E bật `FECO_REPO_AZURE_DEVOPS=true` để các kiểm thử Azure DevOps hiện có vẫn chạy.
