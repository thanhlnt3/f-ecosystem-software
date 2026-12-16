# Proposal

## Why

Nộp app hiện nay gồm nhiều bước rời trên trang `/developer/apps/{id}`:

1. tạo app;
2. dán `f-app.toml` để tạo phiên bản;
3. tải gói cho từng nền tảng;
4. (tùy chọn) tải zip mã nguồn, hoặc khai repo GitHub công khai kèm commit 40 ký tự;
5. bấm "Gửi duyệt".

Mỗi bản cập nhật phải lặp lại từ bước 2. Hệ thống không biết repo của app có commit mới. Mã nguồn chỉ nhận repo GitHub công khai, nên repo GitLab, Azure DevOps hay repo riêng tư không quét được.

Khi phiên bản qua kiểm tra tự động, nó được tự duyệt hoặc vào hàng chờ duyệt tay. Sau đó nhà phát triển tự bấm "Phát hành". Quản trị nền tảng không được báo khi có phiên bản mới đã qua kiểm tra.

Chủ dự án muốn:
- nhà phát triển nộp app **một lần** qua một hộp thoại, rồi nền tảng **tự theo dõi** repo;
- nền tảng tự quét mỗi bản mới;
- **quản trị nền tảng** là người bấm Phát hành.

Chủ dự án đã chọn (07/12/2026):
- **Quản trị nền tảng phát hành.** Mọi phiên bản qua kiểm tra vào hàng "Chờ phát hành" ở `/admin`; quản trị được báo và bấm Phát hành. Nhà phát triển không tự phát hành được nữa.
- **Tệp app của bản mới lấy từ release của repo** (GitHub Releases, GitLab Releases), theo mẫu tên tệp nhà phát triển khai trong hộp thoại.
- **Hỗ trợ cả repo công khai và riêng tư.** Repo riêng tư cần token chỉ đọc; token được mã hóa khi lưu và không bao giờ hiện lại.
- **Phát hiện thay đổi bằng hỏi định kỳ 15 phút, cộng webhook tùy chọn** để báo ngay.

## What Changes

- **Hộp thoại "Nộp app"** ở `/developer`:
  - các trường: URL repo (GitHub, GitLab kể cả tự cài, Azure DevOps), token chỉ đọc (tùy chọn), nhánh đích (ví dụ `releases`), mẫu tên tệp release, tệp app, tên app, mô tả;
  - nền tảng đọc `f-app.toml` ở commit mới nhất của nhánh đích, tạo app và phiên bản đầu, lưu tệp app rồi gửi duyệt;
  - toàn bộ trong một lần bấm.
- **Liên kết repo** (`repo_links`), mỗi app một liên kết. Liên kết lưu:
  - nhà cung cấp, URL chuẩn hóa, nhánh đích, mẫu tên tệp;
  - token đã mã hóa;
  - commit và release đã xử lý gần nhất;
  - khóa webhook.
- **Theo dõi nhánh đích**:
  - worker nền hỏi API nhà cung cấp mỗi 15 phút;
  - webhook `POST /v1/repo-hooks/{link}` (ký HMAC hoặc kèm khóa) chỉ kích hoạt việc hỏi ngay, không tin nội dung webhook.
- **Release mới trên nhánh đích** (tag trỏ tới commit thuộc nhánh, phiên bản trong `f-app.toml` lớn hơn bản đã có):
  1. tải mã nguồn tại commit của tag và tệp app khớp mẫu;
  2. tạo phiên bản mới, chạy đúng luồng kiểm tra hiện có (quét gói rồi quét mã nguồn).
- **Commit mới không kèm release**: chỉ quét mã nguồn (kiểm tra sớm). Có phát hiện `critical` thì báo nhà phát triển; không tạo phiên bản, không báo quản trị.
- **Kết quả**:
  - bị từ chối: báo nhà phát triển như hiện nay (email, thông báo), nói rõ đây là bản mới của app nào;
  - qua kiểm tra: báo quản trị (thông báo trong `/admin` và email cho người có vai trò quản trị duyệt app). Phiên bản chờ quản trị duyệt tay (nếu cần) và phát hành.
- **Phát hành chuyển sang quản trị**: nút Phát hành nằm ở hàng "Chờ phát hành" của `/admin/reviews`. Bấm là phát hành tới **mọi người dùng** nền tảng.
- **Bỏ kênh `beta`, phát hành dần theo phần trăm và tạm dừng** (chủ dự án quyết định 07/12/2026).
- **Quay lại phiên bản trước**: bản mới phát hành bị lỗi thì quản trị bấm "Quay lại bản trước" hoặc chọn một phiên bản cụ thể đã phát hành. Các bản lớn hơn bị rút khỏi Store. Launcher tự chuyển về phiên bản đích ở lần kiểm tra cập nhật kế tiếp, kể cả khi phải hạ phiên bản; bản đã rút vẫn mở được tới lúc đó (chủ dự án chọn 07/12/2026). "Gỡ khẩn cấp" sẵn có vẫn dùng cho vấn đề bảo mật.
- **Quét mã nguồn từ GitLab và Azure DevOps**, kể cả repo riêng tư, qua API tải archive của từng nhà cung cấp. Không chạy `git` trên máy chủ.
- **Luồng cũ**: form "Phiên bản mới" và `v-dev publish` vẫn dùng được cho app không liên kết repo (web app, app nộp tay). Nộp tay cũng chuyển sang quản trị phát hành.

## Capabilities

### New Capabilities

- `repo-linked-submission`: hộp thoại nộp app, liên kết repo, theo dõi nhánh đích, tạo phiên bản từ release.

### Modified Capabilities

- `developer-portal`: phát hành chuyển cho quản trị nền tảng; bỏ kênh, phát hành dần và tạm dừng.
- `source-scan`: lấy mã nguồn từ GitHub, GitLab, Azure DevOps, kể cả repo riêng tư.
- `app-review`: phiên bản qua kiểm tra vào hàng chờ phát hành; quản trị được báo.
- `admin-console`: hàng "Chờ phát hành", nút Phát hành, quay lại phiên bản trước.
- `launcher`: tự chuyển về phiên bản đích khi bản đang cài bị rút.

## Impact

- **Máy chủ** (`services/feco-server`):
  - migration `0026_repo_links.sql`;
  - module mới `repo_link.rs` (provider, poll, webhook);
  - sửa `developer.rs` (`release` chuyển quyền), `dev_web.rs` (hộp thoại), `review.rs` (báo quản trị, trạng thái chờ phát hành), `source_scan.rs` (nguồn `repo_link`), `admin.rs` và `templates/admin.html` (hàng chờ phát hành), `i18n*.rs`.
- **VietLauncher máy tính** (`clients/feco-launcher`): `install.rs`, `auth.rs` (`rollout_version`), `main.rs`: hạ phiên bản khi bản đang cài bị rút. VietLauncher di động không cài app desktop nên không đổi.
- **Crate** `veco-codescan`: tải archive GitLab và Azure DevOps bên cạnh `download_github_zip`.
- **Thư viện**: không thêm thư viện mới. Dùng `reqwest`, `hmac`, `sha2`, `aes-gcm` (qua `crypto::DataKey`) đã có.
- **Bảo mật**:
  - token repo mã hóa AES-256-GCM với AAD `repo-token:<link>`;
  - chỉ gửi tới đúng máy chủ của repo;
  - URL GitLab tự cài phải là HTTPS và trỏ tới địa chỉ công cộng (chặn SSRF);
  - không ghi token vào nhật ký.
- **Hành vi đổi với nhà phát triển hiện có**:
  - nút Phát hành và Tạm dừng biến mất khỏi trang app;
  - phiên bản đã duyệt nhưng chưa phát hành chuyển sang hàng chờ của quản trị;
  - bản đang phát hành dần dưới 100% được nâng lên 100% `stable`.
- **Không thuộc phạm vi**:
  - dựng app từ mã nguồn trên máy chủ (CI của nền tảng);
  - Bitbucket, Gitea;
  - SSH URL;
  - đăng nhập OAuth với nhà cung cấp repo (chỉ dùng token dán tay).
