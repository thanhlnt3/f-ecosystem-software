# Design

## Context

`repo-linked-submission` đã có client GitHub (`RepoClient`), quét mã nguồn và chống SSRF, nhưng đi qua tài khoản nhà phát triển, `f-app.toml` và kiểm chữ ký mã. App con của VietSoft không có các thứ đó và đang phát hành qua hàng đợi ký với `--launch`. Thay đổi này dùng lại client, quét và hàng đợi ký, với bảng riêng.

## Goals / Non-Goals

**Goals:** thêm app, thấy phiên bản mới và phát hành mà không cần SSH; prod phát hành đúng tệp đã thử ở dev.

**Non-Goals:** sửa thông tin app sau khi thêm (dùng `veco-catalog add-app`), bỏ liên kết, tự phát hành không cần người bấm, dựng app từ mã nguồn, phát hành VietLauncher.

## Decisions

- **D1. Quy tắc release.** Tag `v<SemVer>`; tệp `<mã app>-<phiên bản>-<nền tảng>.zip`, nền tảng `windows-x64`, `macos-arm64`, `linux-x64`; zip chứa chính app. Tên cũ nằm trong bảng `LEGACY` của `app_releases.rs`; xóa dòng của app khi nhóm đã chuyển.
- **D2. Chỉ chép bản cần.** Bản mới hơn bản đang phát hành, hoặc chính bản đó khi còn thiếu nền tảng; tối đa 5 bản. Bản thử (`-beta.1`) được tính. Bản không còn cần và chưa phát hành bị xóa khỏi nơi lưu gói ở lần kiểm sau.
- **D3. Kiểm trước khi phát hành được.** SHA-256 so với `digest` của GitHub, bố cục zip, có tệp chạy đúng nền tảng và không chỉ là bộ cài, quét mã độc. Mã nguồn ở commit của tag được quét bằng `feco-codescan`: mã có dấu hiệu độc hại thì không phát hành được; bí mật nghi bị lộ và lỗ hổng thư viện thì cảnh báo kèm tên tệp (kiểm với repo thật ngày 29/12/2026: VietPDF 0.2.6 có mật khẩu cố định trong tệp test, chặn thì không ai phát hành được). Cổng nhà phát triển vẫn chặn cả hai. Giới hạn quét virus mỗi tệp tăng từ 256 lên 400 MB (dùng chung với cổng nhà phát triển), vì VietPDF 0.2.6 cho Linux có tệp chạy 261 MB. Không kiểm chữ ký mã vì app con chưa có chứng thư.
- **D4. Phát hành qua hàng đợi ký.** Mỗi nền tảng một yêu cầu `publish` kèm `LaunchHook`, nên Cửa hàng và VietLauncher đổi cùng lúc như đường CLI. Trạng thái trên trang tính từ `catalog_versions` và `tuf_jobs`, không lưu hai nơi.
- **D5. Prod đọc kho TUF của dev.** Root đầu tiên lấy qua HTTPS từ `FECO_APP_RELEASES_FROM`; sau đó `tough` kiểm chữ ký, hạn và SHA-256. Prod không cần khóa hay tài khoản Blob của dev, và chỉ thấy thứ đã phát hành ở dev. Thông tin app để nhập lấy từ metadata đã ký; giá không có trong metadata nên quản trị nhập lại.
- **D6. Tệp chạy.** Máy chủ tìm tệp chạy trong zip và chọn sẵn tệp đã dùng ở bản trước; không chắc thì quản trị chọn trong hộp thoại phát hành.

## Risks / Trade-offs

- GitHub không có token chỉ cho 60 yêu cầu mỗi giờ cho một IP: đặt `FECO_GITHUB_TOKEN` (chỉ đọc).
- Nhóm app thay tệp sau khi đã phát hành: bản đã phát hành giữ nguyên, trang cảnh báo.
- Hàng đợi ký xử lý từng nền tảng: một nền tảng lỗi thì các nền tảng khác vẫn lên; trang hiện lỗi và cho bấm lại.
