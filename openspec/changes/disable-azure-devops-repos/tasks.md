# Tasks

## 1. Tắt Azure DevOps

- [x] 1.1 `feco-config`: `FECO_REPO_AZURE_DEVOPS` (`true`/`false`, mặc định `false`)
  - Xác minh: `cargo test -p feco-config repo_link_config`: mặc định tắt; `true`/`1` bật, `false`/rỗng tắt, giá trị khác lỗi cấu hình.
- [x] 1.2 `parse_repo_url` từ chối URL Azure DevOps khi tắt; scenario "Azure DevOps đang tắt"
  - Xác minh: `azure_devops_off_rejects_azure_urls` (lib): URL `dev.azure.com` bị từ chối `invalid_repo_url` cạnh ô URL với lời "Tạm chưa nhận repo Azure DevOps; dùng repo GitHub hoặc GitLab."; GitHub, GitLab vẫn nhận. `cargo test -p feco-server --lib` 218 test xanh.
- [x] 1.3 Liên kết Azure DevOps có sẵn: lần hỏi chuyển "Tạm dừng" và báo một lần, "Tiếp tục theo dõi" bị từ chối; scenario "Liên kết Azure DevOps có sẵn khi tắt"
  - Xác minh: E2E `azure_link_paused_when_disabled`: liên kết tạo khi bật, máy chủ tắt Azure DevOps thì hai lần hỏi cho trạng thái `paused`, một thông báo, không yêu cầu nào tới repo Azure DevOps giả; `repo_link::manage("resume")` trả 409 `repo_provider_disabled`. `e2e_repo_link` 12 test xanh (máy chủ kiểm thử bật Azure DevOps để `private_gitlab_and_azure_sources` vẫn chạy).
- [x] 1.4 Giao diện: bỏ Azure DevOps khỏi lời giới thiệu, gợi ý ô URL, hướng dẫn (dòng bảng chỉ hiện khi bật); i18n vi, en, fr, ja
  - Xác minh: khóa `dev.start_repo_text`, `dev.repo_url_hint`, `dev.docs_repo_intro`, `dev.docs_repo_pattern_note` chỉ ghi GitHub và GitLab ở cả bốn thứ tiếng; dòng Azure DevOps của `developer_docs.html` trong `{% if azure_devops %}`. E2E `developer_docs_explain_repo_links`, `developer_portal_start` xanh.

## 2. Tài liệu

- [x] 2.1 README hai thứ tiếng, hướng dẫn triển khai (biến mới), CHANGELOG
  - Xác minh: README hai thứ tiếng (danh sách tính năng, bước nộp app từ repo, bảng biến `FECO_REPO_AZURE_DEVOPS`), `deploy/.env.example`, `deploy/docker-compose.yml` chuyển biến cho máy chủ, CHANGELOG "Chưa phát hành".
