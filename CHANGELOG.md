# Nhật ký thay đổi

## Chưa phát hành

**Thêm app và phát hành phiên bản từ trang web** (thay đổi OpenSpec `admin-app-releases`, chủ dự án yêu cầu ngày 29/12/2026): mục mới "Quản lý ứng dụng" trên header (`/manage-apps`) cho Người duyệt thêm app bằng hộp thoại (app hiện "Sắp ra mắt" tới khi có bản đầu), xem phiên bản mới và phát hành. Máy chủ kiểm GitHub Releases của từng app mỗi giờ, chép gói mới về nơi lưu gói, kiểm SHA-256, tệp chạy, mã độc và mã nguồn; cảnh báo khi thiếu gói Windows, macOS hay Linux. Máy prod đặt `FECO_APP_RELEASES_FROM` để chỉ phát hành phiên bản đã có ở Cửa hàng dev. Bí mật nghi bị lộ và lỗ hổng thư viện trong mã nguồn chỉ cảnh báo; mã có dấu hiệu độc hại thì chặn. Mỗi tệp trong gói được tới 400 MB (trước 256 MB; VietPDF 0.2.6 cho Linux có tệp chạy 261 MB); `deploy.sh` tự tạo lại container `clamav` theo cấu hình mới. 8 app đang có được thêm sẵn liên kết GitHub khi máy chủ khởi động. Hướng dẫn và quy tắc đặt tên release: `docs/ops/deployment.md` mục 11.

**VietLauncher cho macOS là `VietLauncher.app` trong DMG, tải được từ trang `/download`** (thay đổi OpenSpec `launcher-macos-app-bundle`, đề xuất ngày 25/12/2026): trước đây pipeline chỉ zip tệp chạy, nên Finder hiện "Unix Executable File". Nay `clients/feco-launcher/packaging/macos/package.sh` dựng DMG để cài lần đầu và zip chứa cùng `.app` để tự cập nhật; `publish-launcher.sh` ký cả hai, DMG mang nền tảng riêng `macos-arm64-dmg` nên VietLauncher đã cài không nhận nhầm. Trang `/download` đưa DMG cho macOS kèm các bước cài mới. Chạy từ `.app` thì tự cập nhật thay cả gói; bản cũ (tệp chạy trần) vẫn tự cập nhật như trước. Tùy chọn `--with-apps` đóng kèm VietCalendar, VietMeet, VietNotion, VietWord chỉ dùng cho bản thử nội bộ, pipeline không bật (QUESTIONS.md 230). Chưa có Developer ID nên macOS chặn lần mở đầu.

Sửa lỗi cài gói lớn bằng VietLauncher (chủ dự án báo ngày 22/12/2026): cài VietPDF 0.2.3 (100 MB) báo "Đang ngoại tuyến (… reqwest::Error { kind: Body, source: TimedOut })". Client TUF của launcher dùng HTTP mặc định của `tough`, giới hạn **30 giây cho cả lần tải kể cả lúc nhận gói**, và máy chủ không nhận `Range` nên `tough` không tải tiếp được. Nay: launcher tải gói với giới hạn 30 phút (metadata vẫn 30 giây; tính năng `http` mới của `feco-tuf`); `/tuf/targets/*` nhận `Range` một khoảng (206, `Accept-Ranges: bytes`, 416 khi ngoài tệp, `If-Range`), đọc từ giữa tệp trên đĩa hay Blob (`Store::get_stream_from`), nên launcher đã cài và trình duyệt tải tiếp sau khi bị ngắt; tải gói bị ngắt báo "Tải gói bị gián đoạn… Hãy thử lại." thay vì "ngoại tuyến" kèm cấu trúc lỗi. Phần máy chủ có tác dụng ngay khi triển khai; giới hạn 30 phút cần bản VietLauncher mới.

**Gộp `main` (1.26.2) vào `dev`** (chủ dự án yêu cầu ngày 26/12/2026): `dev` nhận bản vá wasmtime 51.0.2, test E2E theo trang Store mới, VietPDF 0.2.4 và VietNotion 1.7.0.

Thay đổi OpenSpec `github-desktop-release` (chủ dự án yêu cầu ngày 17/12/2026):

- **GitHub Actions dựng app desktop và tải lên Azure Blob Storage** (`desktop.yml`, `desktop-build.yml`), cùng luồng với pipeline Azure: tag đi dev, chờ duyệt, rồi prod. Thiết lập: `docs/ops/deployment.md` mục 8.
- **Tự tăng phiên bản**: gộp pull request vào `dev` thì `auto-tag.yml` tạo tag tiếp theo (`v1.2.3` → `v1.2.4`; từ ngày 22/12/2026 có hậu tố `.launcher`, chỉ dựng VietLauncher) và chạy `desktop.yml`.
- **`release.yml` chỉ còn chạy tay**: tag `v*` không còn tự tạo bản phát hành nháp, APK và gói iOS Simulator.
- **VietLauncher trên Blob ở `downloads/vietlauncher/`**, gói tên `VietLauncher-<phiên bản>-<nền tảng>.zip` (thay đổi `vietlauncher-file-name`; `publish-launcher.sh` vẫn nhận gói cũ tên `vietlauncher-…`, `f-launcher-…` và ký bằng tên mới) (trước: `f-launcher/`, `f-launcher-…zip`); `deploy/publish-launcher.sh` đọc từ đó, mã app `vietlauncher` bị cấm ở cổng nhà phát triển.
- **Workflow `ci.yml` chỉ chạy cho nhánh và pull request**, không chạy lại cho tag.

## 1.27.0 (28/12/2026)

**VietMail 0.2.1** (tag `v0.2.1`, `b02b6cd`, chủ dự án yêu cầu ngày 28/12/2026): sửa các lỗi tester báo ở bản 0.2.0. Phần đọc thư mới giữ bố cục và cho sao chép nội dung, ẩn ảnh từ xa cho tới khi người dùng bấm hiện; thay tệp quá lớn bằng liên kết tải về; In ngay mở hộp thoại in; cảnh báo tên người quen từ địa chỉ lạ. Tệp Word, Excel, PowerPoint, PDF và lời mời họp mở bằng các app đã cài từ VietLauncher, trên đúng dữ liệu của app đó. Ghim ZIP phát hành mới (SHA-256 `4121d967…`). Quét lại bằng `veco-codescan`: critical 0, high 0, medium 10; mục mới là zbus 5.19.0 (RUSTSEC-2026-0724), chỉ dùng trên Linux, không nằm trong bản Windows (SCAN.md).

**Vá lỗ hổng `zbus` của VietLauncher trên Linux** (RUSTSEC-2026-0724, chủ dự án duyệt ngày 28/12/2026): `zbus-secret-service-keyring-store` 1.0.1 → 2.0.0, kéo theo `secret-service` 6.0.0 và `zbus` 6.9.0. Trước bản vá, một chương trình khác trên cùng máy có thể làm launcher mất kết nối D-Bus tới Secret Service. Cách tìm mục đã lưu không đổi nên không phải đăng nhập lại. Bản Windows và macOS không có thư viện này. Gỡ ba ngoại lệ RUSTSEC-2026-0370, 0371, 0372 trong `deny.toml` vì đã hết `zbus` 5.

**CI ổn định hơn** (chủ dự án yêu cầu ngày 27/12/2026): Kratos của job `infra` lưu trong PostgreSQL thay vì SQLite trong bộ nhớ, nên hết lỗi 500 "Could not update flow" do khóa bảng (QUESTIONS.md mục 120); test quét mã độc trong chat chờ cảnh báo quản trị được ghi xong; sửa các chỗ clippy của Rust 1.101 báo lỗi.

**VietNotion 1.8.0** (tag `VietNotion-v1.8`, `dafa52b`, nhóm VietNotion yêu cầu ngày 26/12/2026): logo VietNotion chính thức, nút đổi Sáng / Tối / Theo máy ở trang giới thiệu, nút Nhập tệp ở thanh bên và Trang chủ, đường dẫn trang, mục Trợ lý AI trong Cài đặt, trang chưa đặt tên tự lấy tên từ dòng đầu. Sửa 4 lỗi soạn thảo đợt kiểm thử 25/12: kéo thả khối trong app desktop, Telex lặp ký tự với phím tắt Markdown, gạch chân và màu chữ mất sau khi tải lại, chữ và hàng bảng bị nhân đôi khi mạng chậm. Không cần quyền mới. Quét lại bằng `veco-codescan`: critical 0, high 0, không có phát hiện mới (SCAN.md).

**VietNotion 1.7.0** (tag `VietNotion-v1.7`, `71973d5`, nhóm VietNotion yêu cầu ngày 22/12/2026): hướng dẫn sử dụng ngay trong app, tour ngắn tự mở lần đầu ở Trang chủ (5 bước) và khi mở trang đầu tiên (5 bước), xem lại bằng nút Hướng dẫn ở chân thanh bên; tour chạy trong trang web VietNotion, không cần quyền mới. Quét lại bằng `veco-codescan`: critical 0, high 0; cho phép thêm parse5 7.3.0 (GHSA-wp8c-jm64-5g84) vì chỉ là thư viện chạy test của app web, không vào bản dựng hay gói desktop (SCAN.md).

## 1.26.2 (21/12/2026)

**Cập nhật VietWord, VietSlide, VietMeet trong Cửa hàng dev** (chủ dự án yêu cầu ngày 21/12/2026). Đối chiếu commit ghim của 10 app con với repo gốc. VietCalendar, VietMail, VietPDF và BinhAI Office không có bản mới. VietNotion chỉ thêm bộ câu hỏi đo tìm kiếm, VietCell `main` đang lỗi CI và Mentor 0.2.5 là gói do tác giả dựng: ba app này giữ bản cũ. Ba app được cập nhật:

- **VietWord 0.1.2**: tag `v0.1.0`, `c7f8230`, bản phát hành đầu tiên của VietWord. Có trộn thư theo 4 bước và trợ lý AI trong khung bên cạnh như VietSlide (gói ChatGPT, Claude Code, khóa API hoặc mô hình trên máy).
- **VietSlide 0.2.1-beta**: `main`, `0829276`, 19 commit sửa lỗi sau `v0.2-beta`: giao diện theo đợt kiểm tra chất lượng, từ chối .pptx hỏng và liên kết không an toàn, âm thanh xuất MP4 và lời thuyết minh.
- **VietMeet 0.1.2**: `main`, `88c4094`, các mốc M11–M17: ghi hình cuộc họp, gọi 1:1, gửi tệp trong phòng, trạng thái và thông báo. Đường đăng nhập F-Eco mới của VietMeet chưa khớp với V-Eco (QUESTIONS.md 229). libwebrtc giữ bản đã duyệt.

Quét lại bằng `veco-codescan`: critical 0 và high 0 cho cả ba. Thư viện bên thứ ba đều có giấy phép trong danh sách cho phép.

## 1.26.1 (19/12/2026)

**VietLauncher tải từ trang web máy dev chạy được ngay** (thay đổi OpenSpec `vietlauncher-dev-download`, chủ dự án báo ngày 19/12/2026): tệp tải từ `/download` trên máy dev báo "thiếu FECO_LAUNCHER_CLIENT_ID" vì gói do `scripts/dev-launcher.sh publish-self` ký là bản dựng không có cấu hình đóng gói sẵn, chỉ chạy được khi `.dev/run-launcher.ps1` đặt biến môi trường. Nay `publish-self` tự dựng bản release với máy chủ, Hydra, client ID và `root.json` của máy dev đóng gói sẵn; biến lúc dựng mới, tùy chọn `FECO_LAUNCHER_BUILTIN_HYDRA` cho Hydra khác địa chỉ máy chủ (không đặt thì như trước: Hydra cùng địa chỉ máy chủ). Bản phát hành từ pipeline Azure vốn đã đóng gói sẵn cấu hình nên không bị. Kho dev: thu hồi `VietLauncher-1.26.0`, ký `VietLauncher-1.26.0-1`.

**Tệp tải VietLauncher mang tên VietLauncher** (thay đổi OpenSpec `vietlauncher-file-name`, chủ dự án yêu cầu ngày 19/12/2026): gói VietLauncher người dùng tải về nay tên `VietLauncher-<phiên bản>-<nền tảng>.zip` ở pipeline desktop, khi ký vào kho TUF trên máy chủ (`deploy/publish-launcher.sh`, kể cả bản dựng trước có tên `f-launcher-…`) và ở kho dev (`scripts/dev-launcher.sh publish-self`). Mã app `feco-launcher` giữ nguyên để VietLauncher đã cài vẫn tự cập nhật. Trang tải `/download/auto` trên máy dev tải `feco-launcher-1.17.0` vì kho TUF dev chỉ có bản đó (ký ngày 23/11/2026); máy chủ chọn đúng bản mới nhất trong kho, nên chỉ cần ký bản mới (QUESTIONS.md 228).

**Gộp `releases` vào `main`**: `main` lên 1.26.0 với PR #10, #11, #12, #15.

**Test E2E sau PR #15**: `web_apps_and_server_side_login` kiểm nền tảng theo bố cục mới của trang chi tiết Store (`<dd>Web</dd>` thay cho `<span>Web</span>`); job CI `infra` trên `releases` lỗi vì test chưa theo.

**VietBuilder: wasmtime 51.0.2** (CI `f-builder` báo RUSTSEC-2026-0691, 0692, 0693 ngày 18/12/2026): nâng wasmtime và cranelift lên bản vá (51.0.1 → 51.0.2, 0.138.1 → 0.138.2) trong `clients/f-builder/Cargo.lock`. wasmtime chỉ được dựng khi bật tính năng `wasm-plugins` (không pipeline nào bật), nên các gói đã phát hành không chứa mã bị ảnh hưởng.

## 1.26.0 (18/12/2026)

Thay đổi OpenSpec `store-detail-like-upcoming` (chủ dự án yêu cầu ngày 18/12/2026): trang chi tiết `/store/<id>` có phần đầu cùng khung với trang sắp ra mắt (logo lớn theo màu đã thiết kế, đoạn giới thiệu; nút cài chỉ ở khung cài đặt, bảng thông tin kẻ từng dòng), dùng chung khu ảnh với trang sắp ra mắt (3 ảnh mỗi trang, phóng to, chú thích) và hiện mô tả theo quy ước `## Nhóm` / `- Tính năng: mô tả` thành danh sách tính năng; trang và thẻ Store ưu tiên logo SVG đã thiết kế. Ra mắt mà `app.json` không có `icon_file` thì app nhận logo đã thiết kế; danh mục để trống giữ giá trị đang có. `veco-catalog add-app` với app đã có chỉ đổi các trường có trong tệp và không rỗng. Thẻ app hiện ảnh sản phẩm đầu tiên sau biểu tượng, không có ảnh thì nền chung có hoa văn trống đồng.

Thay đổi OpenSpec `screenshots-on-blob` (chủ dự án yêu cầu ngày 18/12/2026): **ảnh chụp màn hình lưu trên Blob**, container riêng tư `screenshots` (đã tạo ở `vietsoftstoragedev` và `vietsoftstorageprod`), khóa theo SHA-256; CSDL chỉ giữ khóa, loại, kích thước, chú thích (migration `0032`); máy chủ vẫn phục vụ ở `/upcoming/<app>/shots/<n>`, nay kèm `?v=` để trình duyệt giữ ảnh một năm. Lệnh mới `veco-catalog set-screenshots --app <app> shots.json` chỉ thay ảnh của app đã lên kệ. Ra mắt bằng `--launch` lấy tên, nhà phát triển, mô tả và ảnh đã nạp lúc sắp ra mắt khi `app.json` để trống. Phát hành phiên bản mới hay `add-app` với `"screenshots": []` không còn xóa ảnh. Ảnh nạp trước đó (trong CSDL) vẫn hiện.

Thay đổi OpenSpec `hide-developer-nav` (chủ dự án yêu cầu ngày 18/12/2026): **tạm ẩn các lối dẫn tới Cổng nhà phát triển** trên web: mục "Nhà phát triển" ở menu, cột "Nhà phát triển" ở chân trang ("Chính sách nội dung" chuyển sang cột Hỗ trợ), slide "App của bạn ở đây", mục VietBuilder và phần "Bán ứng dụng" trên Trang chủ, lối tắt Cổng nhà phát triển ở trang tài khoản, lời mời nhà phát triển ở trang Sắp ra mắt và liên kết tài liệu ở trang Chính sách nội dung. `/developer`, `/developer/docs` vẫn mở được bằng địa chỉ; thông báo gửi cho nhà phát triển vẫn dẫn tới trang của họ.

Thay đổi OpenSpec `hide-preferences-link` (chủ dự án yêu cầu ngày 18/12/2026): **tạm ẩn lối vào trang Giao diện** (`/preferences`) ở menu tài khoản, chân trang và trang tài khoản; trang vẫn mở được bằng địa chỉ, lựa chọn đã lưu vẫn áp dụng, chủ đề và ngôn ngữ vẫn chọn được ở thanh trên cùng.

Sửa trang "Đang tải VietLauncher": liên kết tải bản cho máy khác (macOS, Linux) thiếu kiểu nút nên hiện thành liên kết thô, biểu tượng lệch dòng.

**VietMail 0.2.0** (tag `v0.2.0`, `128d129`, chủ dự án yêu cầu ngày 18/12/2026): trợ lý AI kết nối qua Claude Code trên máy hoặc khóa API, Ctrl+J để viết thư cùng AI, Cài đặt có menu bên trái, kiểm tra chính tả tiếng Việt, tìm kiếm trên máy chủ khi gõ và nhiều bản sửa từ 0.1.0. Ghim ZIP phát hành mới (SHA-256 `a1537d7f…`). Quét lại bằng `veco-codescan`: critical 0, high 0, medium 9 như bản 0.1.0; ngoại lệ chuỗi mẫu trong test AI cập nhật theo dòng mới (SCAN.md).

**VietNotion 1.6.0** (tag `VietNotion-v1.6`, `4c35e70`, nhóm VietNotion yêu cầu ngày 18/12/2026): trợ lý AI dùng được Claude, OpenAI hoặc Gemini bằng khoá API riêng của người dùng (khoá giữ trong phiên, máy chủ VietNotion che định danh trước khi gửi, không lưu khoá), chọn màu nhấn, sửa Hỏi VietNotion báo nhầm tìm thấy và khối mã ở giao diện sáng; gộp bản 1.5 (viết thử không cần tài khoản, sửa chung thời gian thực, xuất bản có mật khẩu). Quét lại bằng `veco-codescan`: critical 0, high 0; lý do cho phép lỗ hổng thư viện máy chủ cập nhật theo thư viện thật (libsqlite3-sys, rsa, smallstr, ttf-parser), bỏ mục cho phép `web/**` không còn khớp (SCAN.md).

Gộp PR #8 "Giao diện VietSoft, ra mắt phần mềm sắp ra mắt, trang tải VietLauncher từ TUF" (chủ dự án yêu cầu sửa rồi gộp ngày 17/12/2026): gộp `main` (PR #6); test E2E theo bố cục mới (trang `/` là trang chào, hồ sơ, trạng thái xác minh và liên kết "AI cho app" ở `/account`; biểu tượng trang so với `assets/logos/vietsoft.svg`); tách yêu cầu quá dài của OpenSpec `landing-bronze-chapters` (53/53 hợp lệ).

Sửa "Ứng dụng nổi bật" trên trang chủ web (chủ dự án yêu cầu ngày 17/12/2026): phần này (thêm từ PR #6) chưa lọc app bị ẩn nên vẫn hiện BinhAI Office, Mentor, Local AI, Ministral 3 8B và Qwen 3.5 4B. Nay nó và lưới "Sắp ra mắt" của trang chủ bỏ app bị ẩn như V-Store, và app ẩn không chiếm chỗ trong 8 app nổi bật.

Gộp PR #6, nhánh dev từ Azure DevOps (chủ dự án yêu cầu sửa cho an toàn rồi gộp ngày 17/12/2026): migration mới của nhánh dev đổi số thành `0028_upcoming_apps`, `0029_upcoming_screenshots`, `0030_tuf_jobs`, `0031_repo_links` để giữ nguyên 0023–0027 của `main`; `tuf_queue.rs` không dùng `fetch_update` đã ngừng dùng; tách các yêu cầu OpenSpec quá dài; `f-dev` đóng gói Linux trên Windows giữ quyền chạy; `storage-migrate files` chuyển cả tệp cũ có đường dẫn Windows. CSDL đã chạy số migration cũ của nhánh dev cần sửa trước khi nâng (QUESTIONS.md 212).

Thay đổi OpenSpec `hide-mentor` (chủ dự án yêu cầu ngày 17/12/2026): **tạm ẩn Mentor** (web và desktop) khỏi V-Store, tìm kiếm, Thư viện của VietLauncher, Ứng dụng của tôi và app di động, như BinhAI Office. `FECO_HIDDEN_APPS` mặc định thành `binhai-office,mentor`; `/store/mentor` trả 404. Gói Mentor trong kho không bị thu hồi; đặt `FECO_HIDDEN_APPS=binhai-office` để hiện lại.

Bỏ Mentor khỏi job quét CI (chủ dự án yêu cầu ngày 17/12/2026): repo nguồn `katD2707/agent-mentor-maximum-experience` trả 404 nên `integration-scan` (CI và hằng tuần) không tải được mã Mentor và luôn đỏ. `scripts/scan-integrations-all.sh` không quét Mentor nữa; Mentor vẫn ở Cửa hàng (QUESTIONS.md 220).

Quét BinhAI Office (chủ dự án yêu cầu ngày 17/12/2026): `integrations/binhai-office/scan-allow.toml` cho phép thêm hai lỗ hổng HIGH của `cross-spawn` 7.0.6 (GHSA-m6qr-m48x-3xhh, GHSA-w3gc-668g-rf8f) theo đúng mã, cùng lý do với mục CRITICAL ngày 09/12: thư viện chỉ là công cụ Node khi dựng, bản dựng tĩnh không chứa nó, và tác giả chưa có commit mới. Báo cáo quét nay không còn phát hiện nào chưa xử lý (SCAN.md, QUESTIONS.md 142).

Thay đổi OpenSpec `hide-local-ai-and-binhai` (chủ dự án yêu cầu ngày 17/12/2026): tạm ẩn Local AI và BinhAI Office trên web, VietLauncher và điện thoại.

- **Công tắc `FECO_LOCAL_AI`** (mặc định `false`) và **`FECO_HIDDEN_APPS`** (mã app cách nhau bằng dấu phẩy, `*` ở cuối là tiền tố; mặc định `binhai-office`; `none` là không ẩn gì). Khi Local AI ẩn, gói `veco-local-ai` và `veco-local-ai-*` cũng bị ẩn.
- **Web và API**: app bị ẩn không có trong V-Store, kết quả tìm, Ứng dụng của tôi, `GET /v1/catalog`, `/v1/library`, `/v1/catalog/private`; `/store/{id}` trả 404 và `/v1/catalog/{id}` trả `404 app_hidden`. Khi Local AI ẩn: Trang chủ không có liên kết "AI cho app", `/account/ai` trả 404, mọi tài khoản dùng AI đám mây (không trả `409 ai_local_only`), `PUT /v1/ai/preference` với `"local"` trả `404 local_ai_hidden`. `GET /v1/catalog` có thêm `local_ai` và `hidden_apps`.
- **VietLauncher**: Cửa hàng và Thư viện không có app bị ẩn (danh sách lưu cùng trạng thái, dùng được khi ngoại tuyến); Cài đặt không có mục "AI cho app"; app con nhận `ai_mode=cloud`. Máy chủ cũ không có hai trường mới thì không ẩn gì.
- **Điện thoại**: phần Tài khoản không có lựa chọn nơi chạy AI; dữ liệu mẫu ẩn BinhAI Office như máy chủ.
- Không đổi: lựa chọn AI đã lưu, app đã cài, gói trong kho TUF, bảng quản trị, Developer Portal, API AI đám mây.

Cập nhật app con trong Cửa hàng (chủ dự án yêu cầu ngày 17/12/2026). Mỗi bản được quét bằng `veco-codescan` ở commit mới (không có phát hiện critical), dựng từ mã nguồn, kiểm giấy phép thư viện theo danh sách cho phép rồi ký vào kho TUF dev:

- **VietSlide 0.2.0-beta** (tag `v0.2-beta`, `ced7a75`): thiết kế bài từ câu mô tả, thêm bố cục và chủ đề, lịch sử phiên bản, ghi hình màn hình.
- **VietNotion 1.4.0** (tag `VietNotion-v1.4`, `7f33833`): không gian làm việc dùng chung, bảng vẽ viết tay, công thức KaTeX, nâng thư viện vá lỗ hổng.
- **VietWord 0.1.1** (`main` `fa5a0d3`): ribbon, công cụ ảnh, thẻ Thiết kế, trợ lý AI. `build.sh` tìm giấy phép font ở `vw-layout` (đã chuyển từ `vw-app`).
- **VietPDF 0.2.2** (`mvp-wave1` `75c8f97`): nén nhiều tệp, trợ lý AI dùng khóa riêng, giao diện VietSoft mới.
- **VietCell 0.1.0-preview.20261217** (tag `handoff-2026.12.17-4cd98e8`): ghi chú ô, định dạng có điều kiện, biểu đồ, in và xuất PDF, trợ lý công thức AI. 21 phát hiện high là npm `tar` của công cụ OpenSpec, không vào gói (QUESTIONS.md 213).
- **VietMeet 0.1.1** (`main` `47cdc5c`, mốc MVP M1–M10): cùng bản libwebrtc (`webrtc-sys` 0.4.0) với ngoại lệ FFmpeg LGPL đã duyệt.
- Không đổi: VietCalendar (không có bản mới), VietMail (chưa có ZIP phát hành mới, QUESTIONS.md 215), VietBrowser (vẫn chưa tích hợp, QUESTIONS.md 216).
- Định dạng lại mã Local AI theo `cargo fmt` (CI của `main` báo lỗi từ commit `4f67044`).

Thay đổi OpenSpec `local-ai-model-choice` (chủ dự án yêu cầu ngày 16/12/2026):

- **"VietLauncher AI" đổi tên thành "Local AI"** trong Cửa hàng, VietLauncher (Việt, Anh, Pháp, Nhật), V-SDK, trang tài khoản và tài liệu. Mã app vẫn là `veco-local-ai`; lệnh mới `veco-tuf set-listing` đổi tên, mô tả của phiên bản đã ký mà không đổi tệp, nên máy đã cài không tải lại.
- **Chọn mô hình AI trọng số mở**: Cài đặt → AI cho app → **Mô hình** cho chọn "Tự động theo phần cứng" hoặc một mô hình đã cài; mô hình máy không đủ RAM hay GPU bị khóa; đổi mô hình có hiệu lực từ câu hỏi tiếp theo. Mô hình thêm là gói riêng `veco-local-ai-<mã>` trong Cửa hàng, chạy bằng runtime của Local AI: Qwen3.5 4B (Apache-2.0, 2,7 GB, 8 GB RAM) và Ministral 3 8B Instruct (Apache-2.0, 5,2 GB, 12 GB RAM), ghim SHA-256 trong repo VietAI. Đăng bằng `scripts/dev-apps.sh local-ai-model <mã>`.

Thay đổi OpenSpec `subapp-code-independence` (chủ dự án yêu cầu ngày 16/12/2026): app con trong Cửa hàng có mã độc lập với V-Eco.

- **VietPDF 0.2.5** (28/12/2026): ghim `41fd640`: giao diện tiếng Việt mặc định (kể cả Windows tiếng Anh); sửa lỗi đợt kiểm thử 25/12 (Hủy hộp Bates/Đầu trang và chân trang không để lại thay đổi, mật khẩu sai báo tiếng Việt, hộp ký số dùng "chứng thư số" và không chọn sẵn chứng thư hết hạn, dịch phần còn tiếng Anh, chữ Đ/Ệ trên con dấu nét đậm); `integrations/vietpdf/build.sh` chạy cargo trong thư mục nguồn để đọc `.cargo/config.toml` của VietPDF (trước đó gói dựng bằng script này thiếu bản dịch, giao diện chỉ có tiếng Anh) và đặt `CRAFT_I18N_REQUIRED=1`; quét lại: critical 0, high 0, medium 11 (thêm cảnh báo mới của `zbus`). Trước đó 0.2.4 (24/12/2026) ghim `0844cc7`: sửa lỗi đợt kiểm thử toàn diện 24/12 (JavaScript tắt mặc định trên mọi máy, nén dưới 1 MB, dấu tick ô kiểm, ngày dd/mm/yyyy, khổ A4, con dấu tiếng Việt, dịch phần còn tiếng Anh, Ctrl+Y); quét lại: critical 0, high 0. Trước đó 0.2.3 Refine UI AI (18/12/2026) ghim `d1d1bcc`: cấu hình Trợ lý AI theo kiểu VietSlide (thẻ Tài khoản AI của bạn cho Codex, Claude Code, Gemini CLI với nút Cài đặt/Đăng nhập/Dùng; Cài đặt tự cài bằng npm, tự cài Node.js qua winget nếu thiếu; Đăng nhập mở cửa sổ đăng nhập của công cụ; khóa API ở Tùy chọn khác; Kiểm tra kết nối; Hủy/Lưu cấu hình), khung chat Kết nối AI một chạm / AI đã kết nối; tên tệp NFD kiểu macOS hiện đủ dấu; OCR hàng loạt báo thiếu dữ liệu bằng tiếng Việt; quét lại: critical 0, high 0. Trước đó 0.2.2 ghim `b1031bc`: Trợ lý AI thêm cách không cần khóa (Claude Code, Codex, Gemini CLI đã đăng nhập trên máy), sửa chữ đỏ trùng ID ở thanh điều hướng, bỏ các tùy chọn không có tác dụng. Trước đó (17/12/2026) ghim `75c8f97`; giao diện theo thiết kế VietSoft (thanh điều hướng, ribbon có Lưu, Trợ lý AI dạng chat bên cạnh trang); Trợ lý AI bằng khóa API của người dùng (Gemini, Claude, OpenAI; khóa trong kho bảo mật của máy) và MCP, bỏ VietSoft AI nên `dev-apps.sh vietpdf` không còn đăng ký client OAuth; quét lại: critical 0, high 0. Trước đó 0.2.1 (16/12/2026): ghim commit `1c56d20`; sửa theo rà soát (JavaScript tắt khi khởi động có test, dữ liệu trong `FECO_APP_DATA_DIR`, không còn "PdfCraft"); Trợ lý AI dùng VietSoft AI qua `fsdk::ai` (client OAuth scope `ai`, cổng 47281); 5 ảnh màn hình trên trang cửa hàng (`dev-apps.sh` nhận `SCREENSHOTS`).
- **Bản vá Mentor sang repo riêng** `E:\F-Eco\Mentor-VEco` (git riêng, như VietAI): `mentor-gateway.patch`, `mentor-app.patch`, `tauri.feco.conf.json`, `build-desktop.sh` chuyển nguyên vẹn; `integrations/mentor/` chỉ còn commit ghim, gói desktop ghim mã băm, `fetch-desktop.sh`, cấu hình quét và tài liệu.
- **CI chỉ cho V-Eco**: bỏ job dựng app con `binhai-office`, `vietpdf`, `mentor-desktop`; job `integration-scan` vẫn quét mọi app con ở commit ghim. Job `spec` chạy thêm `scripts/check-integrations.sh`: `integrations/` chỉ có tài liệu, script, cấu hình và tệp ghim.
- **Bản phát hành không kèm Mentor**: bỏ job `mentor` của `release.yml`; gói desktop Mentor đến người dùng qua Cửa hàng. Kiểm BinhAI Office trùng bản của tác giả vẫn chạy khi `scripts/dev-apps.sh binhai`.
- VietBuilder (`clients/f-builder`) là công cụ của nền tảng, không phải app con: giữ trong repo.
- **Máy chủ VietCalendar trên Windows không cần Docker**: `integrations/vietcalendar/dev-server.sh build|postgres|api` dựng `apps/api-rs` từ mã nguồn đã ghim, chạy PostgreSQL riêng ở 5591 và API ở 3191, chỉ đăng nhập bằng V-Eco.
- **VietMail theo PR #5** (Tensh1210): dùng nguyên ZIP phát hành v0.1.0 của tác giả, ghim SHA-256 trong `integrations/vietmail/DESKTOP_PACKAGE`; `fetch-desktop.sh` quét mã nguồn ở commit ghim, tải và kiểm ZIP (mã băm, đúng bốn tệp, CRC); `scripts/dev-apps.sh vietmail` ký nguyên ZIP vào kho. Bỏ `integrations/vietmail/build.sh`: V-Eco không dựng VietMail. Bản 0.1.0 dựng từ mã nguồn trước đó đã gỡ khỏi kho dev (không thu hồi).

Thay đổi OpenSpec `ai-cloud-or-local` (chủ dự án yêu cầu ngày 16/12/2026): người dùng chọn AI chạy trên đám mây hay trên máy, mặc định đám mây; mọi app con dùng cùng một mô hình theo lựa chọn đó.

- **Lựa chọn theo tài khoản** `cloud` (mặc định) hoặc `local`: trang web `/account/ai` (liên kết "AI cho app" ở trang chủ tài khoản, vi/en/fr/ja), Cài đặt > AI cho app trong VietLauncher (hai lựa chọn thay cho ô bật/tắt), tab Tài khoản của app di động. API `GET /v1/ai/preference` (scope `ai` hoặc VietLauncher), `PUT` chỉ cho VietLauncher. Bảng `ai_preferences` (migration 0031) xóa cùng tài khoản; mỗi lần đổi ghi audit `ai.mode_changed`.
- **Không tự chuyển nơi chạy**: chọn `local` thì `POST /v1/ai/chat/completions` trả `409 ai_local_only`, máy chủ không gọi máy suy luận; chọn `cloud` thì VietLauncher không cấp `FECO_AI_URL`, `FECO_AI_KEY`. VietLauncher truyền `FECO_AI_MODE` cho app desktop.
- **V-SDK** `ai()` (Rust, C, Python, TypeScript) theo `FECO_AI_MODE` hoặc lựa chọn của tài khoản; chọn `local` mà AI tại chỗ chưa sẵn sàng thì báo `ai_busy`, không gửi lên máy chủ. Thêm `fsdk::ai_mode`, `aiMode`.
- **Repo VietAI ở `E:\F-Eco\VietAI`** (như VietShield): script dựng runtime, sắp gói và `serve-cloud.sh` (máy suy luận đám mây chạy cùng runtime và mô hình); mô hình 5,3 GB và runtime chuyển khỏi ổ C. `integrations/local-ai/` bị bỏ; `scripts/dev-apps.sh local-ai` đọc gói từ `E:/F-Eco/VietAI/dist/0.1.0` (`VIETAI_DIR`, `LOCAL_AI_PKG`).
- **Đăng nhập bằng Gmail trên web, desktop và di động**: `scripts/dev-local.sh kratos` bật nhà cung cấp Google của Kratos khi có `.dev/google-oidc-client-id` và `.dev/google-oidc-client-secret` (hoặc `FECO_GOOGLE_CLIENT_ID`, `FECO_GOOGLE_CLIENT_SECRET`), qua `scripts/kratos-google-config.py`; VietLauncher và app di động đăng nhập qua cùng trang web nên có nút Google. Client OAuth do chủ dự án tạo trong Google Cloud Console (README, mục Đăng nhập bằng Google).
- **VietCalendar** (PR #4 của XyzHuy, MIT, v0.1.2): `integrations/vietcalendar/` dựng từ mã nguồn ghim, `scripts/dev-apps.sh vietcalendar`, quét mã nguồn.
- **App VietSoft trong Cửa hàng dev**: `integrations/vietslide`, `vietmail`, `vietmeet`, `vietnotion`, `vietcell`, `vietword` (README, NOTICE, `build.sh` dựng từ mã nguồn tại commit ghim; hàm chung `integrations/lib.sh`) và `scripts/dev-apps.sh <app>`. VietMail có client OAuth công khai (redirect `127.0.0.1:47280`). VietCell dựng bằng Rust 1.100.1 (chủ dự án cho phép tải, QUESTIONS.md 189). VietMeet dựng với libwebrtc dựng sẵn của LiveKit, có FFmpeg LGPL liên kết tĩnh theo ngoại lệ đã duyệt trong `third_party/license-exceptions.toml` (QUESTIONS.md 193); `integrations/lib.sh` chạy cargo trong thư mục mã nguồn của app để đọc `.cargo/config.toml` và dừng khi dựng lỗi; VietBrowser chưa có mã nguồn (185).

Thay đổi OpenSpec `local-ai` (chủ dự án yêu cầu ngày 15/12/2026): AI mở trọng số cho mọi app con, ưu tiên chạy trên máy người dùng.

- **AI tại chỗ trong VietLauncher**: gói `veco-local-ai` ("VietLauncher AI") cài qua TUF như mọi app; VietLauncher chọn mô hình theo RAM, VRAM, chạy `llama-server` ở `127.0.0.1` khi app cần, tắt sau 10 phút rảnh. Mỗi lần mở app desktop có `FECO_AI_URL`, `FECO_AI_KEY` riêng, hết hiệu lực khi app đóng. Cài đặt > AI tại chỗ: bật/tắt, trạng thái, phần cứng, số lượt theo app.
- **API AI của máy chủ** cho web, di động, máy yếu: scope mới `ai`; `GET /v1/ai/models`, `POST /v1/ai/chat/completions` (stream được) chuyển tới `FECO_AI_UPSTREAM`; giới hạn mỗi người dùng 20 yêu cầu/phút, 2 cùng lúc; bận thì `503 ai_busy`. Chỉ ghi số token theo app (`ai_usage`, xóa sau 90 ngày và khi xóa tài khoản), không ghi nội dung. Trang quản trị `/admin/ai` (quản trị viên hệ thống): bật/tắt, số lượt theo app.
- **V-SDK**: `ai()` trong Rust, C, Python, TypeScript chọn AI tại chỗ nếu có, không thì máy chủ; AI tại chỗ bận thì báo `ai_busy`, không chuyển lên máy chủ. App mẫu `sdk/python/examples/ask_ai.py`; hướng dẫn tích hợp mục 6.1.
- **`integrations/local-ai/`** (nay là repo VietAI, xem trên): dựng `llama-server` từ llama.cpp v1.1.1 (MIT, chỉ CPU), sắp gói với Qwen3.5-9B Q4_K_M (Apache-2.0, SHA-256 ghim); `scripts/dev-apps.sh local-ai` ký vào kho dev. `scripts/zip-dir.py` ghi tệp lớn theo luồng (zip64, không nén).
- Muse Spark Open không dùng (816B, Muse Model License, QUESTIONS.md 176). Chờ chủ dự án: máy suy luận cho máy chủ (175), ngoại lệ giấy phép Unlicense, MIT-0, public domain trong runtime (179), bản dựng GPU (180).

Trang `/admin/reviews` (hàng chờ duyệt) dễ đọc hơn:

- Mỗi phiên bản có tên app, mã app, và một dải thông tin tách ô: nhà phát triển, nguồn, release, nhánh, commit (liên kết tới trang commit trên GitHub, GitLab hoặc Azure DevOps), thời gian chờ, repo. Trước đây tất cả nằm trên một dòng.
- Hàng "Cần duyệt tay" hiện tên app như hàng "Chờ phát hành", không chỉ mã app.
- Kết quả kiểm tra gói thành bảng: nền tảng, số tệp, kết quả (Sạch, Không đạt, Chưa kết luận) kèm mã độc hoặc lỗi; trước đây là JSON thô.
- Quét mã nguồn hiện số phát hiện theo mức thành nhãn riêng, mức có phát hiện được tô màu. Repo liên kết hiện `repo @ commit` thay vì `source.zip (0 B)`.
- Nút phát hành ngắn lại ("Phát hành 1.3.0"); tên đầy đủ vẫn có cho trình đọc màn hình.

Thay đổi OpenSpec `launcher-store-sync`: Store trong VietLauncher hiện như Store trên web.

- **Xóa app trên cổng nhà phát triển gỡ app khỏi launcher.** Việc xóa giờ xếp thêm `REMOVE_APP` vào hàng đợi TUF, nên app biến khỏi metadata đã ký và khỏi Store của launcher ở lần đồng bộ kế tiếp.
  - App đã xóa trước bản này vẫn còn trong TUF; gỡ một lần bằng `veco-catalog tuf-enqueue remove`.
- **Phần mềm sắp ra mắt trong launcher.** API công khai mới `GET /v1/upcoming` trả tên, nhà phát triển, câu giới thiệu, màu, liên kết trang giới thiệu và logo PNG 128 px.
  - VietLauncher hiện chúng trong Store sau các app đã phát hành, có nhãn "Sắp ra mắt"; bấm vào mở trang giới thiệu trên web. Không mua hay cài được; ẩn khi lọc theo nhóm.
  - Danh sách được lưu cục bộ để xem khi ngoại tuyến. Liên kết chỉ mở khi cùng máy chủ với nền tảng.
  - Logo `assets/logos/upcoming/*-128.png` dựng từ SVG có sẵn.

Thay đổi OpenSpec `repo-linked-submission`: nộp app từ repo, quản trị phát hành và quay lại phiên bản.

- **Nhà phát triển không còn tự phát hành.** Nút Phát hành, Tạm dừng, ô chọn kênh và phần trăm đã gỡ khỏi trang app. `POST /developer/versions/{id}/release` và `/pause` trả 403 `release_by_admin`.
- **Hàng "Chờ phát hành"** ở `/admin/reviews`: người duyệt phát hành bằng một nút, luôn kênh `stable` 100%, tới mọi người dùng.
  - Người duyệt là thành viên tài khoản nhà phát triển của app thì bị từ chối.
  - Mỗi lần phát hành ghi nhật ký kiểm toán `release`, và nhà phát triển nhận email.
  - Người duyệt nhận cảnh báo "… chờ phát hành" khi bản qua kiểm tra tự động, hoặc "… cần duyệt tay"; duyệt xong không báo lần hai.
- **Bỏ phát hành dần.** Migration `0031` nâng bản đang phát hành dưới 100% (hay kênh beta) lên 100% `stable`. Bản đang tạm dừng giữ nguyên.
- **Nộp app từ repo**: hộp thoại "Nộp app" trên `/developer`, cho GitHub, GitLab và Azure DevOps.
  - Mỗi release có tên là phiên bản SemVer thành một phiên bản và qua cùng luồng kiểm duyệt. Commit mới trên nhánh đích được quét sớm.
  - Token chỉ đọc được mã hóa và không bao giờ hiện lại. Webhook ký bằng khóa riêng của liên kết, khóa chỉ hiện một lần.
  - Trang app có mục "Repo": Chủ sở hữu và Quản trị sửa nhánh, mẫu tên tệp, token; tạm dừng hoặc tiếp tục; tạo lại khóa webhook.
- **Quay lại phiên bản trước**: trang app quản trị `/admin/apps/{app}` có "Quay lại bản trước" và "Quay lại phiên bản…", kèm hộp xác nhận và lý do.
  - Các bản lớn hơn thành "Đã rút" (`withdrawn`): ẩn khỏi Store, không thu hồi trong TUF, không phát hành lại được.
  - `GET /v1/catalog/{app}/update` nhận `installed` và trả `rollback: true` khi bản đang cài đã rút.
  - VietLauncher chuyển về bản đích ở lần kiểm tra kế tiếp, kể cả khi tắt tự cập nhật. Nó dùng lại bản trên máy nếu còn, đợi app đóng, giữ dữ liệu cục bộ và báo một lần.
- **Tài liệu**: `/developer/docs#repo` hướng dẫn tạo token chỉ đọc, cài webhook cho từng nhà cung cấp, mẫu tên tệp release, và giữ dữ liệu tương thích ngược khi app có thể bị quay lại.
- Câu hỏi mở: QUESTIONS.md 204–210.

Thay đổi OpenSpec `developer-portal-start`: trang bắt đầu của cổng nhà phát triển.

- Khi chưa có app, `/developer` cho chọn "Từ repo Git" (nút "Liên kết repo") hoặc "Tự tải lên" (nút "Tạo app"), kèm liên kết tới hướng dẫn. Khi đã có app, danh sách đứng đầu và dòng "App mới" có hai nút.
- Hộp thoại tạo app chỉ cần mã và tên; loại app và địa chỉ chuyển hướng ở phần "Thiết lập đăng nhập (không bắt buộc)". App desktop không nhập địa chỉ chuyển hướng nhận `http://127.0.0.1/callback`.
- Token cho `v-dev` ở phần gập "Công cụ dòng lệnh (v-dev)", chỉ hiện khi đã có app.

Thay đổi OpenSpec `linux-app-packages`: nộp app cho Linux.

- `f-app.toml` nhận `os = "linux"`; nền tảng `linux-x64`, `linux-arm64`. Hộp thoại "Nộp app", `v-dev publish` và repo liên kết nhận gói Linux.
- Gói Linux không cần chữ ký mã; tệp chạy phải là tệp ELF. Kiểm tra tự động so kiến trúc ELF (x86-64, AArch64) với manifest.
- VietLauncher đặt quyền `0755` cho tệp chạy chính sau khi cài, kể cả khi zip nén trên Windows.
- Cửa hàng web có bộ lọc "Linux".

Thay đổi OpenSpec `disable-azure-devops-repos`: tạm tắt repo Azure DevOps.

- Nộp app từ repo chỉ nhận GitHub và GitLab. URL Azure DevOps bị từ chối với lỗi "Tạm chưa nhận repo Azure DevOps; dùng repo GitHub hoặc GitLab."
- Liên kết Azure DevOps có sẵn chuyển "Tạm dừng" ở lần hỏi kế tiếp, nhà phát triển nhận một thông báo; "Tiếp tục theo dõi" bị từ chối (`repo_provider_disabled`).
- Biến mới `FECO_REPO_AZURE_DEVOPS` (mặc định tắt) bật lại Azure DevOps.

Thay đổi OpenSpec `desktop-release-environments`: bản dựng desktop cho dev và prod.

- Pipeline desktop dựng và tải lên dev trước. Lần chạy từ tag đi tiếp tới prod sau khi dev thành công và người duyệt của môi trường `vietsoft-prod` đồng ý: dựng lại với cấu hình của prod (variable group `vietsoft-prod`, secure file `vietsoft-prod-1.root.json`) và tải lên Blob của prod.
- Một tag phát hành cùng phiên bản cho cả hai môi trường. Lần chạy không từ tag chỉ có dev.

## 1.25.3 (15/12/2026)

Thay đổi OpenSpec `rename-to-vietlauncher-vietbuilder` (chủ dự án yêu cầu ngày 15/12/2026):

- **Đổi tên V-Launcher thành VietLauncher, V-Builder thành VietBuilder** trên web, launcher desktop và di động, trình tạo app, email, gói cài, README và tài liệu. Tệp chương trình: `vietlauncher`, `vietbuilder`, `vietbuilder-cli`, `vietbuilder-web`. Giữ nguyên: biến môi trường `FECO_*`, `F_BUILDER_*`, tên gói Cargo, mã app `feco-launcher` trong kho phân phối, kho khóa và thư mục dữ liệu (đăng nhập, app đã cài, dự án không mất), tên máy chủ MCP `f-builder`.
- **VietBuilder**: bản nháp `app/f-app.toml` mới đánh dấu `# VIETBUILDER-DRAFT`, bản nháp có dấu cũ vẫn bị chặn nộp; `setup` nhận mục MCP cũ trỏ tới `v-builder-cli` là của mình. Gói cài Windows cài vào `Program Files\VietBuilder`.
- Máy đã cài VietLauncher bản cũ tự cập nhật vẫn giữ tên tệp `v-launcher.exe` (QUESTIONS.md 174).

## 1.25.2 (15/12/2026)

Thay đổi OpenSpec `hide-fcoin-admin` (chủ dự án yêu cầu ngày 15/12/2026, trả lời QUESTIONS.md 145):

- **Ẩn Ví V-Coin trong bảng quản trị** khi `FECO_FCOIN=false` (mặc định): không còn mục "Ví V-Coin" trong thanh điều hướng và trong `admin_sections` của `GET /v1/account/role` (V-Launcher, app di động); `/admin/wallet` và các đường dẫn con trả 404. Lệnh rút, lệnh cấp V-Coin đang chờ giữ nguyên, bật lại `FECO_FCOIN=true` để xử lý (QUESTIONS.md 173).
- **Dev store**: gỡ VPdf 0.2.0 khỏi kho TUF dev và danh mục (`veco-tuf remove --app vpdf`, `veco-catalog remove vpdf`).

Thay đổi OpenSpec `replace-vpdf-with-vietpdf` (chủ dự án đồng ý ngày 14/12/2026): VietPDF của Viện QACI thay VPdf trong kho.

- **Thêm VietPDF** (app desktop Windows x64): `integrations/vietpdf/` dựng gói từ mã nguồn Qaci-Vietsoft/VietPDF và craft-fonts ở commit ghim (`VietPDF.exe`, `vcruntime140.dll`, giấy phép); `scripts/dev-apps.sh vietpdf` ký vào kho dev, ghi danh mục kèm logo.
- **Gỡ VPdf**: xóa `integrations/vpdf/`, lệnh `dev-apps.sh vpdf` và job CI `vpdf`; bản đã cài vẫn mở được (không thu hồi).
- **CI**: job `vietpdf` (Windows) dựng và kiểm gói; quét định kỳ Mentor, BinhAI Office và VietPDF.
- **V-Launcher di động**: danh mục mẫu thay VPdf bằng VietPDF.
- **Rà soát bảo mật VietPDF trước khi gộp**: không có phát hiện critical/high; mặc định không gửi gì ra mạng, không tự cập nhật. Ghi trong `integrations/vietpdf/SCAN.md`: JavaScript trong PDF bật mặc định, nhật ký và từ điển ngoài `FECO_APP_DATA_DIR`, chữ "PdfCraft" còn sót, QUESTIONS.md 171–172. Danh sách giấy phép cho phép thêm IJG, CDLA-Permissive-2.0, Ubuntu-font-1.0 (chủ dự án đồng ý, QUESTIONS.md 170). Sửa định dạng `licenses.rs` làm hỏng CI.
- **`scripts/dev-apps.sh`**: đóng gói zip bằng `scripts/zip-dir.py` (đường dẫn dạng `C:/...`) thay cho Python đọc mã từ stdin; báo lỗi khi thư mục gói rỗng thay vì tạo gói 22 byte.

## 1.25.1 (12/12/2026)

Rà soát bảo mật thanh toán qua cổng (ZaloPay, VNPAY, MoMo), 12/12/2026. Không tìm thấy cách giả mạo thanh toán (chữ ký callback, ràng buộc số tiền, quyền truy cập đều đúng); sửa các lỗi về tiền:

- **Hoàn đủ tiền đơn mua app thì thu lại app**: xóa bản ghi đã mua, thu hồi giấy phép cài theo máy và quyền `license` (app con nhận webhook), đơn `MUA-` chuyển "Đã hoàn tiền" (migration 0029). Hoàn khoản trả thừa hoặc khoản trả khi đã có app nhờ đơn khác không thu lại app.
- **Không tách nhỏ lệnh hoàn để né người duyệt thứ hai**: ngưỡng 10.000.000 ₫ tính trên tổng các lệnh hoàn chưa thất bại của cùng giao dịch, không chỉ lệnh đang tạo (`refunds.two_approvals`).
- **Hủy đơn trong lúc đang ghi nhận khoản đã thu**: cổng đã thu khoản đặt cọc nhưng chưa ghi xong vào đơn thì khách chưa hủy được (trước đây đơn bị hủy, tiền cọc không có lệnh hoàn); ghi nhận "đã thu" khóa khoản phải thu nên không chuyển mốc và gửi email hai lần.
- **Khoản đã thu nhưng ghi nhận dừng giữa chừng được làm nốt**: worker thanh toán tìm giao dịch thành công mà khoản phải thu vẫn "Chờ" quá 2 phút (ví dụ MoMo nhận 204 dù xử lý lỗi nên không gửi lại IPN), cấp app, cộng V-Coin hoặc bắt đầu mốc; lỗi thì báo quản trị viên một lần.
- **Đơn mua app theo giá cũ**: chỉ trả được khi app còn bày bán và giá chưa đổi; khác thì đơn bị hủy, người mua bấm Mua lại.
- **Kết quả lệnh hoàn**: VNPAY `vnp_TransactionStatus` 09 (từ chối) là thất bại, mã lạ để quản trị viên kiểm tra; MoMo mã 99 hoặc không có mã là "Đang hoàn" thay vì thất bại (lệnh thất bại không tính vào tổng đã hoàn nên dễ hoàn lần nữa).

## 1.25.0 (12/12/2026)

Thay đổi OpenSpec `integration-proposals` (chủ dự án yêu cầu ngày 12/12/2026): lập trình viên, công ty gửi đề xuất tích hợp app; người duyệt quét bảo mật, kiểm tra vi phạm và duyệt.

- **Gửi đề xuất** ở `/developer/integrations`: mã app, tên, mô tả, giấy phép khai báo, loại app, redirect URI và nguồn mã (repo công khai GitHub hoặc GitLab.com kèm commit 40 ký tự, hoặc zip tối đa 200 MB); tối đa 5 đề xuất mở mỗi tài khoản; người đề xuất theo dõi trạng thái, rút, gửi lại khi được yêu cầu sửa hoặc khi quét lỗi.
- **Quét tự động** (worker 10 giây của máy chủ): tải mã qua `codeload.github.com` hoặc `gitlab.com/<dự án>/-/archive/<commit>/...zip` (`FECO_GITLAB_URL`), giải nén an toàn, quét bằng `feco-codescan`; lỗi mạng thử lại sau 10 phút, tối đa 5 lần; repo riêng tư hoặc commit không tồn tại báo lỗi và gửi email.
- **Kiểm tra vi phạm**: bí mật lộ, mã đáng ngờ mức cao chặn duyệt; lỗ hổng thư viện cần người duyệt xác nhận kèm lý do; giấy phép GPL/AGPL/SSPL trong mã chặn, giấy phép không khớp khai báo cần xem; mã app đã dùng hoặc sai dạng chặn; tên giả thương hiệu V-Eco chặn, trùng tên app trong kho cần xem.
- **Vai trò quản trị mới "Duyệt tích hợp"** (`integration_reviewer`, migration 0024): hàng chờ `/admin/integrations`, quét lại, ghi chú nội bộ, yêu cầu sửa, từ chối, duyệt với bốn mục kiểm tra tay (nội dung, khớp mô tả, quyền riêng tư, thương hiệu). Duyệt tạo app trong Developer Portal của tài khoản đề xuất, ghi nhật ký kiểm toán và gửi thông báo, email. Người duyệt là thành viên tài khoản đề xuất không được quyết định.
- **CI**: bước E2E của job `infra` chạy thêm `e2e_integrations`; `vnd_purchase_and_device_licenses` lọc danh mục theo giá kèm tag riêng để không nhận danh sách cũ từ bộ đệm 60 giây của máy chủ.
- **Kiểm thử**: `tests/e2e_integrations.rs` (GitHub, GitLab, zip giả trên loopback; quyền Viewer, tài khoản khác, quản trị không có vai trò; xung đột lợi ích), `feco-codescan` thêm kiểm thử tải GitLab.

## 1.24.1 (12/12/2026)

Bản 1.24.0 (11/12/2026) chỉ được dựng thành bản nháp, không phát hành; mọi thay đổi của nó nằm trong mục này.

- **Bảo mật**:
  - `lettre` 0.11.24 lên 0.11.26 (kéo theo `email-encoding` 0.4.4), vá RUSTSEC-2026-0665 đến 0669: chèn lệnh SMTP qua ký tự xuống dòng, chèn tiêu đề, đọc tệp ngoài thư mục của `FileTransport`, biên MIME đoán được trên wasm, chuyển xuống dòng tốn thời gian bậc hai. Máy chủ gửi email bằng `lettre`.
  - V-Builder: `ecdsa` 0.17.0 bị rút khỏi crates.io (yanked), lên 0.17.1.
- **CI (`vpdf`)**: Git Bash trên máy CI windows-latest không còn `unzip`; `integrations/vpdf/build.sh` cho `fetch-native.sh` của VPdf một `unzip` nhỏ dùng `tar.exe` có sẵn trong Windows.

Thay đổi OpenSpec `rename-to-v-eco` (chủ dự án yêu cầu ngày 11/12/2026): hệ sinh thái đổi tên từ F-Eco sang V-Eco, các ứng dụng đổi tiền tố "F-" thành "V-".

- **Tên hiển thị**: V-EcoSystem-Software, V-Eco, V-Launcher, V-Builder, V-Store, V-Coin, V-SDK trên web, V-Launcher, V-Builder, app di động, email, trang đăng nhập, tài liệu và spec. Mục cũ trong nhật ký này cũng dùng tên mới.
- **Tên file chạy**: `veco-server`, `veco-catalog`, `veco-tuf`, `veco-codescan`, `veco-license-check`, `veco-sbom`, `veco-demo-app`, `v-launcher`, `v-dev`, `v-builder`, `v-builder-cli`, `v-builder-web`. Script chạy, đóng gói, CI và tài liệu dùng tên mới; gói Windows (MSI, zip) và macOS (DMG) của V-Builder chứa `v-builder` và `v-builder-cli`.
- **Không đổi**: biến môi trường `FECO_*`, `F_BUILDER_*`; tên gói Cargo (`cargo run -p feco-server`); mã app trong kho TUF (`feco-launcher` cho gói tự cập nhật); thư mục dữ liệu `F-Eco\Launcher`, kho khóa "F-Eco Launcher" và thư mục dự án `Documents\F-Builder`, nên đăng nhập, app đã cài và dự án vẫn còn sau khi cập nhật; tên máy chủ MCP `f-builder`. `v-builder-cli setup` nhận và cập nhật mục MCP cũ trỏ tới `f-builder-cli`.

Thay đổi OpenSpec `vnd-prices-and-device-licenses` (chủ dự án yêu cầu ngày 10/12/2026): giá app bằng Việt Nam Đồng, mua qua cổng thanh toán, bản cài chỉ có giá trị trên máy đã cài.

- **Giá bằng ₫**: `developer_apps.price_vnd` và `catalog_apps.price_vnd` là giá chính (migration 0023 đổi giá V-Coin cũ theo 1 V-Coin = 1.000 ₫). Cổng nhà phát triển đặt giá bằng ₫ (0 đến 100.000.000 ₫); V-Store, trang app, bộ lọc giá, `/v1/catalog` (`price_vnd`), VietLauncher và điện thoại hiện giá bằng ₫. Bộ lọc giá và ô đặt giá không còn bị ẩn cùng V-Coin.
- **Mua app qua cổng**: `POST /store/{id}/pay` tạo đơn mua app (`app_orders`, mã `MUA-000001`) và khoản phải thu `payment_requests.app_order_id`, rồi sang trang chọn ZaloPay, VNPAY, MoMo. Cổng xác nhận đã thu thì ghi `app_purchases` (`price_vnd`, `app_order_id`) và quyền `license` (`vnd:MUA-...`) trong một giao dịch, gửi thông báo và email. Bấm Mua lần nữa khi chưa trả thì dùng lại đơn đang chờ; trả hai lần thì khoản sau được hoàn tự động. Lịch sử thanh toán, trang kết quả ("Về trang app") và danh sách giao dịch trong trang quản trị có đơn mua app. Chưa có hóa đơn điện tử cho đơn mua app (QUESTIONS.md 148). Mua bằng V-Coin vẫn còn khi `FECO_FCOIN=true`.
- **Giấy phép cài theo máy**: `POST /v1/licenses` (token của V-Launcher) cấp giấy phép ký Ed25519 (`ring`, khóa dẫn xuất từ `FECO_DATA_KEY`) cho (người dùng, app, mã máy); app có giá chưa mua trả `402 purchase_required`. `GET /v1/licenses?device=` và `GET /v1/licenses/key`. Mã khởi chạy của app desktop trong danh mục cần trường `device` có giấy phép còn hiệu lực, không thì `403 license_required`. Trang Ứng dụng của tôi có mục "Máy đã cài" và nút "Gỡ máy này".
- **V-Launcher**: mã máy từ hệ điều hành (băm SHA-256, không bao giờ thay bằng mã ngẫu nhiên); cài app cần đăng nhập ("Đăng nhập để cài") và xin giấy phép trước khi tải; chỉ mở và cập nhật app có giấy phép đúng máy, bản cài chép từ máy khác hiện "Bản cài này không thuộc máy này" với nút Cài lại; bản cài có từ trước được kích hoạt ở lần đăng nhập đầu tiên; giấy phép của máy bị gỡ trên web bị bỏ khi đồng bộ. App có giá bằng ₫ hiện nút "Mua · 49.000 ₫" mở trang app trên web.
- **Điện thoại**: giá bằng ₫ (`price_vnd`), nút "Mua · 49.000 ₫" mở trang app trên web.

Thay đổi OpenSpec `hide-fcoin` (chủ dự án yêu cầu ngày 10/12/2026): tạm ẩn V-Coin trên toàn hệ thống.

- **Công tắc `FECO_FCOIN`** của máy chủ, mặc định `false` (ẩn). Đặt `FECO_FCOIN=true` để bật lại như bản 1.23.0. Dữ liệu ví, lịch sử và app đã mua giữ nguyên.
- **Web**:
  - bỏ mục "Ví V-Coin" trên thanh trên cùng và các liên kết tới ví ở Trang chủ, Ứng dụng của tôi, Dự án, trang vai trò;
  - `/wallet`, `/wallet/...`, `/store/{id}/buy`, `/projects/{id}/fund`, `/developer/apps/{id}/price` trả 404;
  - app có giá hiện "Chưa mở bán"; người đã mua vẫn thấy "Đã mua" và cài được;
  - V-Store bỏ bộ lọc giá; Cổng nhà phát triển bỏ ô đặt giá;
  - Dự án vẫn tìm người, thương lượng, ký hợp đồng, nhắn tin; phần ký quỹ và số dư bị ẩn, thay bằng ghi chú "Ký quỹ đang tạm đóng".
- **API**: `/v1/catalog` và `/v1/wallet` có trường `fcoin`; `POST /v1/wallet/purchases` trả `404 fcoin_hidden` khi ẩn.
- **V-Launcher**: bỏ nút ví ở thanh bên, thanh trên và mục Ví trong menu "V-Eco trên web"; app có giá chưa mua hiện "Chưa mở bán". Máy chủ cũ không có trường `fcoin` thì coi như bật.
- **Điện thoại**: bỏ tab Ví; app có giá chưa mua hiện nút "Chưa mở bán" không bấm được.
- **Không đổi**: callback và IPN của cổng thanh toán, việc hết hạn lệnh nạp, trang quản trị Ví V-Coin (để Tài chính xử lý lệnh rút, lệnh hoàn đang chờ), nghiệm thu dự án đã ký quỹ từ trước.
- Kỹ thuật: template đánh dấu phần V-Coin bằng `<!--fcoin-->`, `<!--nofcoin-->`; middleware `fcoin::gate` chặn đường dẫn và lọc dấu trong trang HTML.

- **CI (`licenses`, `f-builder`)**: serde, serde_core, serde_derive 1.0.229 bị rút khỏi crates.io (yanked), nên `cargo-deny` báo lỗi. Hai `Cargo.lock` (V-Eco và V-Builder) hạ về 1.0.228, bản có sẵn trong bộ nhớ đệm, không tải thêm. `cargo deny check` qua ở cả hai workspace.

Thay đổi OpenSpec `remove-store-apps` (chủ dự án yêu cầu ngày 09/12/2026): gỡ ThesisAI và các app nhỏ khỏi kho.

- **Kho ứng dụng** chỉ còn Mentor, VPdf và BinhAI Office.
  - Đã gỡ ThesisAI (frontend và backend), Ghi chú (`f-notes`), Bấm giờ (`f-timer`), kibi, bottom, eframe template.
  - Kho dev: `veco-tuf remove` và `veco-catalog remove`, như Demo App; đã xóa client OAuth của các app này trong Hydra.
  - Máy đã cài vẫn mở được bản đã cài.
- **Đã xóa khỏi repo**: `integrations/thesisai/`, `examples/apps/` (ba crate mẫu), logo của sáu app.
- **Script**:
  - `scripts/dev-apps.sh` bỏ `samples`, `opensource`, `icons`, `thesisai`, `all`;
  - `scripts/dev-launcher.sh` bỏ `publish`, `revoke`; thử tự cập nhật vẫn dùng `publish-self`.
- **CI**: bỏ job `thesisai-fe`. `integration-scan` (CI và hằng tuần) quét Mentor, BinhAI Office, VPdf.
- **V-Launcher di động**: danh mục mẫu (`FECO_DEMO=true`) có BinhAI Office, VPdf, Sổ tay Pro.
- **Tài liệu**: README hai thứ tiếng (các bước 15–20 cũ thành 14–19), `docs/github-apps.md`, `docs/integration-guide.md`.
- Câu hỏi mở: gỡ app trên máy chủ thật có cần báo người đang cài hay thu hồi hẳn (QUESTIONS.md 144).

Thay đổi OpenSpec `osv-critical-severity`: lỗ hổng thư viện mức CRITICAL được đếm là `critical`.

- **Bộ quét** (`veco-codescan`): lỗ hổng OSV mức CRITICAL thành phát hiện `critical`; trước đây thành `high`. Vì thế quét ThesisAI sau 1.23.0 ghi "critical 0, high 13" dù có hai lỗ hổng chạy mã từ xa của Next.js 16.4.0. HIGH vẫn `high`; MODERATE, LOW, không rõ vẫn `medium`.
- **Duyệt app** không đổi cách xử lý lỗ hổng thư viện:
  - lỗ hổng `critical` chuyển duyệt tay ("Quét mã nguồn: N phát hiện cần xem"), không tự từ chối;
  - bí mật, mã đáng ngờ, giấy phép mức `critical` vẫn bị từ chối.
- **Quét tích hợp** (`integration-scan`, hằng tuần và trong CI): lỗ hổng CRITICAL chưa được cho phép làm job thất bại. Lỗ hổng thật chỉ được cho phép theo đúng mã lỗ hổng (`contains`), kèm lý do và mục QUESTIONS.md.
- **ThesisAI**:
  - frontend ghim commit `5ef6f33`, nơi upstream đã tự nâng Next.js lên 16.4.6 và bỏ `shadcn`;
  - `thesisai-fe.patch` chỉ còn trang `/auth/feco` và nút đăng nhập V-Eco;
  - thesisai-fe nay có giấy phép Apache-2.0.
- **`cross-spawn` 7.0.6** (GHSA-ghv9-86vm-4v8m, CRITICAL, công bố 01/12/2026) trong thesisai-fe và BinhAI Office: chỉ dùng khi phát triển hoặc dựng. Được cho phép theo mã GHSA (chủ dự án duyệt 09/12/2026); cần tác giả nâng lên 7.1.0 (QUESTIONS.md 142).
- Kiểm thử: `osv::tests::finding_severities`, `tests/scan.rs::critical_advisory_is_critical` (OSV giả), `source_scan::tests::critical_vulnerability_goes_to_manual_review`.

## 1.23.0 (05/12/2026)

Thay đổi OpenSpec `fcoin-payments-hardening`: rà soát thanh toán và ví V-Coin, sửa 13 chỗ hở.

- **Lịch sử thanh toán** (`/payments`) có lệnh nạp V-Coin ("Nạp V-Coin · N V-Coin", liên kết về `/wallet`) và lệnh hoàn của lệnh rút. Trước đây trang chỉ đọc giao dịch của đơn xây app.
- **Hóa đơn điều chỉnh** chỉ lập khi giao dịch có hóa đơn gốc. Rút V-Coin về lệnh nạp (không xuất hóa đơn) không còn gửi cảnh báo `invoice_failed` cho quản trị viên.
- **Lệnh hoàn**:
  - Cổng chưa cấu hình trên máy chủ: lệnh hoàn thất bại ngay, lệnh rút thất bại và V-Coin về ví. Trước đây lệnh treo ở "Đang xử lý".
  - Cổng không trả lời khi gửi lệnh hoàn: lệnh giữ "Đang xử lý" (cổng có thể đã hoàn). Tài chính xem trang của cổng rồi ghi kết quả ở `/admin/refunds` (**Cổng đã hoàn** kèm mã hoàn, hoặc **Cổng không hoàn** kèm lý do) hoặc bằng `veco-catalog refund-resolve`. Quản trị viên không kết thúc lệnh hoàn của lệnh rút của chính mình; mỗi lần ghi có nhật ký kiểm toán `payment.refund_resolve`.
- **Đối soát** không dừng khi cổng không trả lời một giao dịch: giao dịch đó được ghi chênh lệch `query_failed`, các giao dịch sau vẫn được đối soát.
- **Mua app trọn vẹn**:
  - Trừ V-Coin và cấp quyền `license` trong cùng một giao dịch CSDL; trước đây lỗi giữa hai bước làm mất V-Coin mà không có app.
  - Hai yêu cầu mua cùng lúc: một yêu cầu thành công, yêu cầu kia nhận `409 already_owned`, chỉ trừ một lần.
  - `expected_price` bắt buộc (`400 invalid_request` nếu thiếu), để người dùng không trả giá khác giá đã thấy.
  - Ví không đủ: `402 insufficient_funds` có thêm `shortfall` và `topup_url`; trang app trên V-Store ghi "Còn thiếu N V-Coin" kèm liên kết **Nạp V-Coin**.
- **Không còn lệnh treo**: worker thanh toán hủy lệnh nạp chưa trả tiền sau 30 phút, và gửi tiếp lệnh rút đã duyệt mà chưa có lệnh hoàn (máy chủ dừng giữa hai bước). `veco-catalog payments-due` in thêm hai số này.
- **Thống kê ví** tính V-Coin chuyển hoặc cấp từ quản trị viên vào nhóm "Chuyển khoản", nên tổng theo nhóm khớp biểu đồ theo tháng. Hoàn ký quỹ vẫn trừ vào nhóm chi "Dự án" (`fcoin-wallet-and-marketplace` R9 được sửa theo).
- **Bộ lọc lịch sử ví** không còn hai lựa chọn trùng nhau; lọc "Chuyển, cấp V-Coin" gồm cả V-Coin được chuyển lẫn được cấp.
- **Ví bị khóa** trên web: nạp V-Coin trả `423` như API (trước đây `400`).
- Không đổi: giới hạn đổi tỷ giá 20% mỗi lần.
- Câu hỏi mở: một quản trị viên Tài chính tự kết thúc lệnh hoàn (QUESTIONS.md 140); trạng thái hoàn của VNPAY và MoMo chưa thử với cổng thật (QUESTIONS.md 141).
- Kiểm thử: E2E `fcoin_payments_hardening_end_to_end` (cổng ZaloPay giả có chế độ lỗi khi hoàn và khi truy vấn), unit test thống kê theo nhóm.
- Mã hoàn của cổng mà Tài chính nhập được lưu ở `refunds.gateway_refund_id`; trước đó ghi vào cột `gateway_ref` (UNIQUE) nên nhập trùng mã thì báo lỗi chung chung.

Bảo trì phụ thuộc và CI (chủ dự án duyệt ngày 07/12/2026):

- `pin-project-lite` 0.2.17 bị gỡ khỏi crates.io (yank): nâng 0.2.19 ở Cargo.lock gốc và của V-Builder.
- `serde_json` 1.0.154 → 1.0.157 (RUSTSEC-2026-0649, -0650: bỏ qua kiểm tra JSON và tràn ngăn xếp qua `RawValue`) ở Cargo.lock gốc và của V-Builder; chủ dự án duyệt ngày 08/12/2026.
- V-Builder: wasmtime 49 → 51.0.1 (Apache-2.0 WITH LLVM-exception), vá 14 cảnh báo RUSTSEC-2026-0633…0648. wasmtime chỉ có trong bản dựng bật `wasm-plugins` (mặc định tắt); không phải sửa mã.
- **Hạn mức lưu artifact**: repo riêng tư đã dùng hết hạn mức lưu artifact Actions của tháng 12 (240 artifact cũ, 4,3 GB, đã xóa), nên mọi bước `upload-artifact` hỏng.
  - `release.yml`: khi đẩy tag, mỗi job dựng đưa gói thẳng vào bản phát hành nháp (`scripts/release-upload.sh`); job cuối tải về để tính `SHA256SUMS.txt` và ghi chú phát hành. Tệp của bản phát hành không tính vào hạn mức Actions. Chạy tay không có tag thì vẫn giữ artifact 3 ngày.
  - CI: artifact của VPdf, Mentor và quét tích hợp chỉ để tiện xem, hết hạn mức thì không làm hỏng job; gitleaks không lưu báo cáo thành artifact (kết quả vẫn trong nhật ký, job vẫn hỏng khi có rò rỉ).
- Test `loadtest::tests::paces_requests` chạy nhiều luồng và không giới hạn yêu cầu đang bay dưới tổng số yêu cầu, để máy CI Windows chậm không làm test hỏng.

## 1.22.0 (27/11/2026)

Thay đổi OpenSpec `f-builder-feco-look`: V-Builder theo giao diện V-Launcher, chữ tiếng Việt hiện đủ dấu.

- **Lỗi phông tiếng Việt**:
  - Nguyên nhân: DM Sans nhúng trong V-Builder thiếu 70 chữ tiếng Việt có dấu (ả, ạ, ằ, ơ, ư, ự…) và mũi tên. Bản dựng không có bộ phông tùy chọn hiện các chữ đó bằng phông khác nét hoặc thành ô vuông ("Settings □ AI").
  - V-Builder đọc phông giao diện của hệ điều hành theo cùng danh sách với V-Launcher: Segoe UI và Segoe UI Semibold trên Windows; Arial trên macOS; Noto Sans hoặc DejaVu Sans trên Linux.
  - Phông chỉ được dùng khi đọc được và có đủ 146 chữ tiếng Việt cùng mũi tên. V-Builder kiểm bằng `skrifa`, thư viện egui đang dùng (MIT OR Apache-2.0, không thêm crate mới). Tệp hỏng bị bỏ qua, app không dừng.
  - `F_BUILDER_UI_FONT=<đường dẫn .ttf>` chọn phông khác. DM Sans và bộ phông tùy chọn vẫn là phông dự phòng.
- **Giao diện như V-Launcher**:
  - bảng màu sáng (nền `#f6f8fc`, thanh bên và thẻ trắng) và tối của launcher;
  - bo góc Trang nhã: 14 cho nút, 16 cho thẻ;
  - nút chính, mục đang chọn ở thanh bên và các bước đã xong tô màu V-Eco `#0f6b5c`, chữ trắng.
  - Chữ đạt tương phản WCAG AA, kể cả khi di chuột hay bấm nút.
- **Mặc định chủ đề sáng** như V-Launcher. Người đã lưu chủ đề giữ lựa chọn của mình.
- Câu hỏi mở: V-Builder có nên theo màu nhấn và phong cách người dùng chọn trong V-Launcher không (QUESTIONS.md 139).
- Test giao diện của V-Builder dùng phông đóng gói sẵn, không dùng phông của máy. Lý do: trên Ubuntu, DejaVu Sans làm dòng thấp hơn và hai test khung Tác tử hỏng. Việc chọn phông hệ thống có unit test riêng.
- **CI Mentor**: test "adds a deadline by text" của Mentor gõ hạn "25/11" không có năm, nên hỏng từ 26/11/2026 (job `mentor-desktop`). `mentor-app.patch` cố định ngày trong test đó là 20/11/2026. Bản 0.2.4 của tác giả còn đúng test này (QUESTIONS.md 137).

## 1.21.0 (25/11/2026)

Thay đổi OpenSpec `launcher-linux-keyring`: V-Launcher đăng nhập được trên Linux.

- **Kho bảo mật trên Linux**: V-Launcher lưu refresh token qua Secret Service (D-Bus), giao diện chung của GNOME Keyring, KWallet và KeePassXC.
  - Thư viện `zbus-secret-service-keyring-store` 1.0.1 (MIT OR Apache-2.0), thuần Rust, mã hóa phiên bằng RustCrypto; không cần `libdbus` hay OpenSSL. Chỉ biên dịch cho Linux. Chủ dự án cho phép thêm ngày 25/11/2026.
  - Không có Secret Service hoặc kho đang khóa: launcher báo cần GNOME Keyring, KWallet hoặc KeePassXC đang chạy và đã mở khóa, và không lưu token ra tệp. Lỗi khởi tạo kho không bị ghi nhớ: cài hoặc mở khóa xong thì bấm Đăng nhập lại, không cần mở lại launcher.
  - `deny.toml`: ngoại lệ có hạn cho RUSTSEC-2026-0370, 0371, 0372. Đây là cảnh báo `zvariant`, `zbus_names`, `zvariant_derive` ngừng bảo trì vì đã gộp vào zbus 6, không phải lỗ hổng. Gỡ khi thư viện Secret Service chuyển sang zbus 6. Chủ dự án duyệt ngày 25/11/2026.
- **CI**: job `rust (ubuntu-latest)` chạy GNOME Keyring không giao diện, kiểm lưu, đọc, xóa token qua Secret Service, và kiểm thông báo khi không có D-Bus.
- **README** hai thứ tiếng: mục "Cài đặt từ bản phát hành" cho Windows, macOS, Linux và điện thoại; Linux ghi cách dùng Secret Service.

Thay đổi OpenSpec `mentor-desktop-0.2.4`: app desktop Mentor 0.2.4.

- **Quét trước khi tích hợp** (tag `v0.2.4`, commit `c7ac6f2`): critical 0, high 0, medium 9 (`url`, `cookie` chưa nâng; `glib` chỉ trên Linux; còn lại ngừng bảo trì). Chi tiết trong `integrations/mentor/SCAN.md`.
- **Gói của tác giả, ghim theo mã băm**: `integrations/mentor/DESKTOP_PACKAGE` (SHA-256 `3032e27f…ae369`, khớp mã băm GitHub công bố). `fetch-desktop.sh` quét mã nguồn ở commit của tag, tải gói, so SHA-256, kiểm cấu trúc gói; Windows Defender không phát hiện mối đe dọa.
- **Mentor 0.2.4 tự chứa**: `Mentor.exe` tự bật gateway đi kèm; giao diện Làng gà; tài khoản Mentor tạo ngay trên máy. **Chưa đăng nhập bằng V-Eco** (bản vá cũ không áp được), chưa ký Authenticode (QUESTIONS.md 137).
- **Bản phát hành V-Eco** đính gói Mentor 0.2.4 nguyên vẹn (job `mentor` của `release.yml` dùng `fetch-desktop.sh`) thay cho bản 0.2.2 tự dựng. Bản web vẫn là 0.2.2 có vá đăng nhập V-Eco.
- **Kho dev**: `scripts/dev-apps.sh mentor` có `MENTOR_DESKTOP_VERSION` và `MENTOR_SKIP_WEB=1`; quét hằng tuần thêm commit của gói desktop.

## 1.20.0 (23/11/2026)

Gộp PR [#1](https://github.com/thanhlnt3/f-ecosystem-software/pull/1) "Polish UI across V-Eco apps" (`87abdb6`, đóng góp của collaborator), và cập nhật README.

- **Web**:
  - người chưa đăng nhập thấy trang chào mới, giới thiệu Store, cổng nhà phát triển, quyền riêng tư, kèm nút Đăng ký và Đăng nhập;
  - thanh trên cùng, chữ và khoảng cách được làm lại (`base.html`);
  - chuỗi mới có đủ tiếng Việt, Anh, Pháp, Nhật.
- **V-Launcher**:
  - mặc định mới: phong cách Trang nhã, chủ đề sáng, ô lưới lớn, cửa sổ 1280 × 800. Cài đặt đã lưu không đổi;
  - đầu trang Thư viện có phần "Không gian của bạn": lời chào, số app đã cài, số bản cập nhật;
  - thanh bên rộng hơn, chấm trạng thái kết nối; cửa sổ hẹp hơn 840 px (trước là 720 px) thì thanh bên tự thu gọn;
  - Chân phương dùng bảng màu theo màu nhấn, chữ trên nút tự chọn trắng hoặc đen cho đủ tương phản.
- **Bảng màu chung** (`feco-core`): Chân phương và Trang nhã chuyển sang tông xanh lục lam; V-Launcher di động dùng cùng màu thương hiệu.
- **README** (Việt, Anh): cập nhật lên 1.20.0, bổ sung tóm tắt các tính năng từ 1.6.0 tới nay (ví V-Coin, tin nhắn, bộ lọc quản trị, thông báo cập nhật, V-Launcher tự cập nhật, quét mã nguồn, app tích hợp, V-Launcher di động, email thật) và giao diện mới. Từ bản này, mỗi lần nâng phiên bản đều cập nhật README.
- **Bảo mật thư viện**: nâng `cookie` 0.18.2 → 0.18.3 (RUSTSEC-2026-0594, nonce của cookie mã hóa có thể lặp khi tiến trình `fork()`; V-Eco không fork nên không bị ảnh hưởng, nhưng `cargo deny` chặn bản cũ). Chủ dự án cho phép nâng ngày 24/11/2026.
- Kiểm tra trước khi gộp: không xung đột với `main`; clippy sạch; unit test của `feco-launcher`, `feco-core`, `veco-server` qua. Job `secrets` của lượt chạy `pull_request` lỗi vì gitleaks-action thiếu quyền đọc PR (`Resource not accessible by integration`); lượt chạy `push` cùng commit đã quét sạch.

## 1.19.0 (23/11/2026)

Thay đổi OpenSpec `vpdf-integration`: đưa app desktop VPdf (https://github.com/thanhlnt3/vpdf, tag `v0.2.0`) vào kho.

- **Quét trước khi tích hợp** (`2b5971b`):
  - 0 critical, 0 high; 5 medium là thư viện ngừng bảo trì và `url` 2.5.8;
  - rà tay việc tải và nạp PDFium/qpdf (SHA-256 ghim), mạng (offline), bí mật;
  - chi tiết trong `integrations/vpdf/SCAN.md`.
- **Giấy phép**:
  - VPdf dùng MIT hoặc Apache-2.0;
  - tám ngoại lệ của thư viện native (FreeType, IJG, libpng-2.0, AGG, MIT-Modern-Variant, LLVM-exception, VC++ runtime) được chủ dự án duyệt ngày 23/11/2026 (`integrations/vpdf/NOTICE.md`);
  - gói kèm thư mục `licenses/`.
- **Dựng từ mã nguồn**: `integrations/vpdf/build.sh` tải PDFium `chromium/8138` và qpdf 12.4.2 bằng script của VPdf, chạy `cargo build --release --locked`, rồi sắp gói gồm `vpdf-app.exe`, các DLL và giấy phép.
- **CI**:
  - job mới `vpdf` (Windows) dựng gói và kiểm gói đủ tệp;
  - `integration-scan` quét lại VPdf ở mỗi lần CI và mỗi thứ Hai.
- **Danh mục dev**: `scripts/dev-apps.sh vpdf` ký gói desktop và ghi Store.
- **CI Android**: job `mobile-android` dọn dung lượng đĩa trước khi cài trình giả lập. Máy CI đã hết đĩa khi cài ảnh hệ thống.

## 1.18.0 (23/11/2026)

Thay đổi OpenSpec `binhai-office-integration`: đưa app web BinhAI Office (https://github.com/binhtran89/Demo_CraftAnything) vào kho, sau khi quét bảo mật.

- **Quét trước khi tích hợp** (commit `86a1fa3`):
  - `veco-codescan`: 0 phát hiện, 236 thư viện npm sạch trên OSV.dev;
  - rà tay: không có bí mật, không gọi mạng ra ngoài, Markdown được thoát HTML trước khi hiển thị, tệp dự án của công cụ dựng app không có dữ liệu cá nhân;
  - chi tiết trong `integrations/binhai-office/SCAN.md`.
- **Dựng từ mã nguồn**:
  - `integrations/binhai-office/build.sh` cài thư viện với `npm ci --ignore-scripts` rồi `npm run build`;
  - `--verify-dist` kiểm bản tự dựng trùng từng tệp (SHA-256) với `app/dist` của tác giả. Hiện trùng khớp.
- **CI**:
  - job mới `binhai-office` dựng và so `dist`;
  - `integration-scan` (mỗi lần CI và mỗi thứ Hai) quét lại BinhAI Office cùng Mentor và ThesisAI.
- **Danh mục dev**: `scripts/dev-apps.sh binhai` ký gói app web (`http://localhost:5180/`) và ghi Store.
- **Giấy phép**: repo chưa có giấy phép; chủ dự án xác nhận tác giả cho phép V-Eco tích hợp (`NOTICE.md`).

## 1.17.0 (23/11/2026)

Ba thay đổi OpenSpec: `dependency-rescan`, `launcher-self-update`, cùng việc cập nhật Mentor và ThesisAI, sau khi quét lại toàn bộ app con trong kho.

### Quét lại toàn bộ app con (23/11/2026)

- **7 app thật** (kibi, bottom, eframe-template, Ghi chú, Bấm giờ, Mentor, ThesisAI): không có phát hiện `critical`.
- **Lỗ hổng mức high**: Mentor có 5 (`pypdf`, `soupsieve`); ThesisAI frontend có 1 (`zod` 3, đã biết).
- **Bản mới ở kho gốc**: Mentor 0.2.2 (3 commit), ThesisAI frontend (2 commit), backend (1 commit). kibi, bottom, eframe-template đang ở bản mới nhất.
- **CSDL dev**: dọn 268 app thử sót lại từ E2E chạy nhầm vào cơ sở dữ liệu `feco`. Có sao lưu `C:\t\backup\feco-dev-2026-11-23.dump`.

### Quét lại định kỳ cả lỗ hổng thư viện (`dependency-rescan`)

- Lần quét lại 7 ngày của các phiên bản đang phát hành giờ quét lại cả mã nguồn đã nộp và tra lại OSV.dev. Trước đây chỉ quét gói.
- **Lỗ hổng `high`/`critical` mới**:
  - nhà phát triển nhận email nêu thư viện, mã lỗ hổng và cách sửa;
  - quản trị viên có cảnh báo `new_vulnerability`, kèm số người đang cài;
  - mỗi lỗ hổng báo một lần; không tự thu hồi phiên bản.
- Trang Hàng chờ duyệt có mục **Cảnh báo kiểm duyệt (30 ngày)**: lỗ hổng mới, mã độc phát hiện muộn. Lọc được theo loại, tìm, sắp xếp. Trước đây cảnh báo chỉ có trong email và `veco-catalog`.
- Workflow mới `integration-scan.yml` quét lại Mentor và ThesisAI mỗi thứ Hai. Script dùng chung: `scripts/scan-integrations-all.sh`.
- `e2e_auth` mặc định dùng cơ sở dữ liệu `feco_e2e`, không còn ghi vào CSDL dev.

### V-Launcher tự cập nhật (`launcher-self-update`)

- Gói V-Launcher nằm trong kho phân phối với mã app dành riêng `feco-launcher`, không hiện trong Cửa hàng.
- Sau mỗi lần đồng bộ, V-Launcher tải bản mới hơn về nền. Gói được kiểm bằng chữ ký, hash và độ dài của kho; gói bị sửa bị từ chối và ghi sự kiện bảo mật.
- Khi tải xong, V-Launcher hiện nút **Khởi động lại để cập nhật**. Bản mới được cài lúc khởi động; cài lỗi thì giữ bản cũ.
- `scripts/dev-launcher.sh publish-self` ký bản vừa dựng vào kho dev.
- Còn chờ chứng thư: kiểm Authenticode và Developer ID của bản mới, notarize (task 6.6).

### Mentor 0.2.2 và ThesisAI

- **Mentor** `5ad3c9f` (0.2.2):
  - bản vá của V-Eco nâng `pypdf` 6.21.4, `soupsieve` 4.1.3, `opentelemetry-api` 1.45.2, `url` 2.5.9;
  - phát hiện high giảm từ 5 xuống 2. Còn `soupsieve` 2.10, chỉ dùng cho Python dưới 3.11.5 (`integrations/mentor/SCAN.md`).
- **ThesisAI**: frontend `6718221`, backend `db66b57`. Bản vá áp được không cần sửa, quét như trước.

### Kiểm thử

- **E2E** `source_scan_end_to_end`:
  - quét lại không có lỗ hổng mới thì không báo;
  - OSV giả công bố lỗ hổng mới thì có email nêu `GHSA-e2e0-late-0002`, có cảnh báo quản trị, phiên bản vẫn phát hành, trang phiên bản có 2 dòng;
  - quét lại lần nữa không báo thêm;
  - Hàng chờ duyệt hiện cảnh báo, lọc theo loại được.
- **V-Launcher**:
  - `self_update_downloads_verifies_and_installs_on_restart`: kho TUF thật, gói bị sửa, chờ cài, thay tệp, bản bị thu hồi;
  - `selfupdate::tests`: thay tệp, bỏ bản chờ cũ hoặc không an toàn, đặt lại bản cũ khi chép lỗi.

## 1.16.0 (22/11/2026)

Thay đổi OpenSpec `distribution-upkeep-and-real-email`.

### Hết thông báo "Đang ngoại tuyến" và "Metadata … ExpiredMetadata"

- **Nguyên nhân**:
  - metadata `timestamp` của kho phân phối TUF chỉ có hạn 1 giờ (chống tấn công "đóng băng"), nhưng không có gì ký lại định kỳ;
  - V-Launcher coi mọi lần đồng bộ lỗi là ngoại tuyến, nên hiện cả "Đang ngoại tuyến" lẫn chuỗi lỗi kỹ thuật.
- **Máy chủ**:
  - `Repo::maintain` trong `veco-tuf` ký lại `timestamp`, `snapshot` khi còn dưới một nửa thời hạn, và `targets` khi còn dưới một phần ba;
  - veco-server chạy việc này lúc khởi động và mỗi 5 phút khi có `FECO_TUF_REPO`;
  - máy chủ tắt nhiều ngày thì tự sửa khi bật lại.
- **V-Launcher**:
  - metadata hết hạn hoặc không hợp lệ không còn bị coi là ngoại tuyến;
  - trang Cửa hàng hiện một thông báo dễ hiểu, bốn thứ tiếng, không có chi tiết kỹ thuật; thông báo tự mất khi lần đồng bộ sau thành công;
  - chi tiết vẫn ghi trong nhật ký sự kiện (`expired_metadata`).
- **Điện thoại**:
  - máy chủ trả lỗi thì báo "Máy chủ V-Eco đang gặp lỗi", không còn báo nhầm là mất kết nối;
  - quay lại app sau lỗi thì tự tải lại.
- Web không dùng kho phân phối nên không bị ảnh hưởng.

### Gửi email tới hòm thư thật

- `scripts/dev-local.sh kratos` lấy SMTP từ `FECO_SMTP_URL` hoặc `.dev/smtp-url`, địa chỉ gửi từ `FECO_EMAIL_FROM` hoặc `.dev/smtp-from`. Trước đây máy chủ SMTP của Kratos bị gán cứng là Mailpit.
- veco-server nhận `FECO_SMTP_URL_FILE` (tệp bí mật); lỗi cấu hình không lộ nội dung tệp.
- README có mục "Gửi email tới hòm thư thật" (Gmail với mật khẩu ứng dụng; tên miền riêng khi triển khai).

### Thư viện

- `url` 2.5.8 lên 2.5.9 (kèm `form_urlencoded` 1.2.3) ở V-Eco và V-Builder, vá RUSTSEC-2026-0592 (tràn stack trong `Url::origin()` với URL `blob:` lồng nhau, công bố 20/11/2026).
- Mật khẩu quản trị viên mặc định tự sinh (dev) luôn có đủ chữ hoa, chữ thường và chữ số, lấy trực tiếp từ nguồn ngẫu nhiên của hệ điều hành. Trước đây khoảng 0,6% lần sinh không có chữ hoa, làm test `password_file_rules` thỉnh thoảng hỏng.

### Kiểm thử

- `veco-tuf`: `maintain_renews_metadata_before_it_expires`.
- **E2E** `developer_portal_end_to_end`: máy chủ tắt 3 ngày, việc định kỳ ký lại, launcher đồng bộ được.
- **V-Launcher**: `expired_metadata_is_not_offline_and_clears_after_renewal`; `fake_manifest_is_rejected` cập nhật.
- **Điện thoại**: widget test `scenario_loi_may_chu_va_quay_lai`.
- **feco-config**: `smtp_url_from_secret_file`.

## 1.15.0 (21/11/2026)

Thay đổi OpenSpec `admin-list-tools`: lọc, sắp xếp và tìm kiếm trong bảng quản trị, dùng chung trên web, V-Launcher máy tính và điện thoại.

### Bảng quản trị trên web

- **Thanh công cụ chung** cho mọi danh sách: hàng chờ duyệt app, đơn xây app, hoàn tiền, phân quyền (yêu cầu vai trò và người có quyền), dự án, báo cáo tin nhắn, hàng chờ rút và yêu cầu cấp V-Coin.
  - Tìm kiếm không phân biệt hoa thường và dấu tiếng Việt ("au lac" tìm được "Âu Lạc"); nhiều từ thì phải khớp tất cả.
  - Lọc trạng thái và khoảng ngày.
  - Sắp xếp: thứ tự mặc định (ưu tiên như trước), mới nhất, cũ nhất, người gửi A–Z, Z–A.
  - "Xóa lọc", "Đang hiện N/M"; điều kiện nằm trên địa chỉ trang.
- **Người gửi** hiện trên từng dòng: nhà phát triển ở hàng chờ duyệt, email khách hàng ở đơn, người tạo lệnh hoàn tiền, người báo cáo tin nhắn.
- Danh sách đơn lọc được cả đơn đã xong và đã hủy (mặc định vẫn chỉ đơn đang mở). Báo cáo tin nhắn hiện tới 500 báo cáo (trước là 100).
- Trên điện thoại, bảng cuộn ngang và thanh công cụ xuống dòng.
- Trang "Hỗ trợ người dùng" giữ cách tìm theo đúng email hoặc mã đơn, để không lộ danh sách người dùng.

### V-Launcher máy tính và điện thoại

- `GET /v1/account/role` trả thêm `admin_sections`: các mục quản trị tài khoản được vào.
- **V-Launcher**: nút "Bảng quản trị" mở menu trang chủ quản trị và từng mục.
- **Điện thoại**: tab Tài khoản có thẻ "Bảng quản trị" cho quản trị viên, bốn thứ tiếng.
- Chỉ mở địa chỉ HTTPS (HTTP chỉ với máy dev). Thao tác quản trị vẫn trên web, với passkey như trước.

### Kiểm thử

- **E2E** `admin_list_tools`:
  - tìm theo người gửi không dấu;
  - đơn đã xong, sắp xếp theo người gửi, lọc theo ngày;
  - lọc trạng thái báo cáo tin nhắn;
  - xóa lọc;
  - `admin_sections` theo vai trò.
- **Unit test**:
  - `listing::tests`;
  - V-Launcher: `admin_sections_are_parsed_safely`, `admin_section_labels`;
  - điện thoại: `admin_sections_from_the_server`.
- **Widget test**: `scenario_bang_quan_tri_tren_dien_thoai`, `scenario_nguoi_dung_thuong_khong_co_bang_quan_tri`.

## 1.14.0 (21/11/2026)

Thay đổi OpenSpec `app-update-notices`: rà soát việc phát hiện app con có bản mới và báo người dùng trên V-Launcher máy tính, web và điện thoại. Kèm bản sửa lỗ hổng Next.js của ThesisAI (QUESTIONS.md 109).

### Thông báo cập nhật app

- **Đúng lúc**: thông báo gửi khi một phiên bản được phát hành trên kênh ổn định cho mọi thiết bị (100%). Phát hành 10%, kênh beta, tạm dừng và đổi phần trăm không còn gửi thông báo.
- **Một lần**: mỗi phiên bản chỉ được báo một lần (bảng `app_update_notices`, migration `0022`). Phát hành lại cùng phiên bản không gửi lần nữa. App lên nhiều bản liền thì chỉ báo bản mới nhất.
- **Đúng người**: chỉ người đang cài bản cũ hơn. Người đã nhận bản mới qua phát hành dần và người đã gỡ app không nhận.
- **Phát hành bằng `veco-catalog release`**: việc định kỳ 10 phút gửi thông báo, trước đây không có.

### "Ứng dụng của tôi" trên web và điện thoại

- "Có bản mới" chỉ tính bản phát hành trên kênh ổn định cho mọi thiết bị. Trước đây bản beta, bản 10% và bản tạm dừng cũng làm hiện nhãn này.
- `DELETE /v1/catalog/installs/{app}`: V-Launcher báo đã gỡ app. App rời danh sách (trừ app đã mua) và không còn nhận thông báo cập nhật.

### V-Launcher máy tính

- Báo máy chủ phiên bản đang cài sau khi cập nhật một app, cập nhật tất cả, tự cập nhật và quay lại bản trước. Trước đây chỉ báo khi cài hoặc mua, nên web và điện thoại vẫn hiện "Có bản mới" sau khi đã cập nhật.
- Báo máy chủ khi gỡ app.
- Huy hiệu Thư viện, nút "Cập nhật tất cả (N)" và tự cập nhật không tính bản đã "Bỏ qua bản này", khớp với hộp thoại và dải thông báo. Mục "Cập nhật lên" của từng app vẫn cài được bản đó.

### Điện thoại

- Quay lại app từ nền thì tải lại "Ứng dụng của tôi" và thông báo, trước đây chỉ tải lại tin nhắn.
- Tab "Ứng dụng của tôi" có huy hiệu số app có bản mới, kèm dòng "Số app có bản mới: N. Mở V-Launcher trên máy tính để cập nhật." (bốn thứ tiếng).
- App web không còn nhãn "Có bản mới", vì app web luôn mở bản mới nhất.

### ThesisAI: Next.js 16.4.6

- `integrations/thesisai/thesisai-fe.patch` nâng Next.js từ 16.4.0 lên 16.4.6. Bản này vá hai lỗ hổng CRITICAL chạy mã từ xa không cần đăng nhập (GHSA-2464-fhr4-w9xw, GHSA-673q-mjm6-r5xr) và GHSA-p3m5-59mp-jv5r.
- Lockfile cũng nâng `undici`, `body-parser`, `systeminformation`, `hono`, `fast-uri`, `qs` trong khoảng phiên bản cho phép.
- Quét lại: high từ 10 xuống 1, medium từ 19 xuống 1. Còn `zod` 3 của công cụ `shadcn`, xem `integrations/thesisai/SCAN.md`.
- Job CI mới `thesisai-fe`: áp bản vá lên commit đã ghi, `npm ci`, `next build`.

### Kiểm thử

- **E2E**:
  - `app_update_notices`: kênh beta, người đã có bản mới, phát hành bằng công cụ vận hành, gỡ app, app đã mua;
  - `developer_portal_end_to_end`: phát hành 10%, tạm dừng, 100%, phát hành lại, qua cổng nhà phát triển thật.
- **V-Launcher**: `update_all_leaves_skipped_versions`, `reports_installed_version_and_uninstall`.
- **Điện thoại**: widget test `scenario_bao_ban_moi_tren_dien_thoai`.

## 1.13.0 (20/11/2026)

Thay đổi OpenSpec `oidc-login-and-token-reuse`: xong phần lập trình của task 2.3 và 2.5 trong `add-f-ecosystem-platform`.

### Đăng nhập bằng Google và GitHub

- Kratos bật phương thức `oidc`. Nhà cung cấp khai báo khi triển khai bằng `SELFSERVICE_METHODS_OIDC_CONFIG_PROVIDERS`; client ID và secret không nằm trong repo.
- Nút "Đăng nhập bằng Google/GitHub" và "Đăng ký bằng …" bốn thứ tiếng.
- **Email**:
  - chỉ nhận email nhà cung cấp đã xác minh, và tính là đã xác minh trên V-Eco (`infra/kratos/oidc/mapper.jsonnet`);
  - email chưa xác minh thì phải nhập email và xác minh như thường.
- **Liên kết tài khoản**: email trùng tài khoản có sẵn thì phải đăng nhập bằng mật khẩu cũ một lần, không tự gộp.
- **Sau khi đăng nhập**: `/auth/after-login` ghi nhật ký kiểm toán `auth.login` (phương thức `oidc`), báo thiết bị mới, hủy yêu cầu xóa tài khoản đang chờ. Mỗi phiên một lần; chỉ chuyển tới đường dẫn trong V-Eco.

### Cảnh báo refresh token bị dùng lại

- **`POST /oauth2/token` của V-Eco**:
  - chuyển nguyên yêu cầu tới Hydra;
  - tài liệu discovery của Hydra trỏ `token_endpoint` về đây (`webfinger.oidc_discovery.token_url`);
  - V-Launcher máy tính đổi token qua đây.
- **V-Eco chỉ lưu băm SHA-256** của refresh token (`0021_refresh_tokens.sql`), xóa sau 31 ngày.
- **Khi Hydra từ chối một refresh token đã biết, còn hạn**:
  - người dùng nhận một thông báo và email "Bảo mật" cho mỗi chuỗi phiên, ghi app, thời điểm, thiết bị và IP;
  - có nhật ký kiểm toán `auth.refresh_token_reused`;
  - Hydra đã thu hồi cả chuỗi; các thiết bị khác không bị đăng xuất.
- Gỡ quyền app ở "Ứng dụng đã kết nối" không gây cảnh báo.

### Kiểm thử và CI

- **E2E**:
  - `external_login_with_fake_oidc_provider`: nhà cung cấp OIDC giả chạy trong test, ID token ES256;
  - `refresh_token_reuse_alert`.
- CI chạy Kratos với `infra/docker-compose.e2e.yml` (mạng của máy, `kratos.e2e-oidc.yml`) và bắt buộc test OIDC (`FECO_E2E_OIDC=1`).
- `scripts/dev-local.sh kratos` nhận `FECO_KRATOS_E2E_OIDC=1`.

## 1.12.0 (19/11/2026)

Thay đổi OpenSpec `chat-and-source-scan`: chat giữa khách hàng và nhà phát triển, quét mã nguồn trước khi duyệt và trước khi tích hợp.

### Chat

- **Hội thoại trực tiếp**:
  - nút **Nhắn nhà phát triển** ở trang app trong Store và ở danh sách nhà phát triển trong Dự án;
  - mỗi cặp khách hàng và nhà phát triển có một hội thoại;
  - nhà phát triển chặn được; ai cũng báo cáo được (Hỗ trợ xử lý ở `/admin/chat-reports`).
- **Hội thoại dự án** thay luồng tin nhắn cũ; tin cũ được chuyển sang và tính là đã đọc. Quản lý dự án gửi tin trong hội thoại khi xử lý tranh chấp.
- **Tin nhắn**:
  - tối đa 5.000 ký tự;
  - một tệp đính kèm tối đa 20 MB, quét mã độc trước khi tải được; tệp có mã độc bị chặn và quản trị được báo;
  - đánh dấu đã đọc, số chưa đọc ở thanh trên cùng.
- **Giới hạn**: 20 hội thoại mới mỗi 24 giờ, 30 tin mỗi phút.
- **Tin đến ngay** trên web (Server-Sent Events, PostgreSQL `LISTEN/NOTIFY` giữa các máy chủ).
- **V-Launcher máy tính**: mục "Tin nhắn" ở thanh bên (có huy hiệu), danh sách, luồng tin, gửi tin, hỏi tin mới mỗi 5 giây.
- **V-Launcher di động**: tab "Tin nhắn" (sáu tab); phiên bản app lấy từ một hằng số, test so với `pubspec.yaml`.
- **API** `/v1/chat/*` cho launcher.
- **Thông báo**:
  - nhóm "Tin nhắn" (bật mặc định, tắt email được);
  - chỉ ghi người gửi, không chép nội dung, tối đa một lần mỗi 15 phút cho mỗi hội thoại;
  - thông báo tin nhắn dự án cũng không còn trích nội dung.

### Quét mã nguồn

- **Crate và lệnh mới `veco-codescan`** tìm:
  - bí mật lộ (khóa riêng, khóa đám mây, token);
  - mã đáng ngờ (đào tiền ảo, đọc kho mật khẩu trình duyệt, móc bàn phím, tắt Defender, tải rồi chạy);
  - thư viện có lỗ hổng: đọc lockfile Rust, npm, pnpm, yarn, Python, Go và tra OSV.dev; chỉ gửi tên và phiên bản thư viện;
  - giấy phép không khớp manifest.

  Bí mật trong báo cáo được che.
- **Duyệt app**:
  - phiên bản kèm mã nguồn qua trang app, `[source]` trong `f-app.toml`, `PUT /v1/dev/versions/{id}/source` hoặc `v-dev publish --source`;
  - quét mã nguồn chạy sau khi gói sạch:
    - phát hiện nghiêm trọng thì từ chối (`source_scan`);
    - phát hiện mức cao thì chuyển duyệt tay;
  - báo cáo hiện cho nhà phát triển và người duyệt.
- **Trước khi tích hợp app bên ngoài**:
  - `scripts/scan-integration.sh`;
  - `integrations/<app>/SCAN.md` và `scan-allow.toml` cho Mentor và ThesisAI;
  - job CI `integration-scan`;
  - `build-desktop.sh` quét Mentor trước khi dựng.
- **Cấu hình mới**: `FECO_OSV_URL`, `FECO_OSV`, `FECO_SOURCE_FETCH_URL`.
- **Kiểm thử**: E2E `e2e_chat`, `e2e_source_scan` (cơ sở dữ liệu riêng); `FECO_E2E_DATABASE_URL` cho `e2e_auth`;
  máy chủ E2E nâng hạn mức theo IP; integration test iOS có hạn 20 phút mỗi lần thử để Simulator treo không giữ CI 6 giờ.

## 1.11.0 (19/11/2026)

Thay đổi OpenSpec `mentor-integration`: Mentor trong V-Eco.

- **Mentor** (https://github.com/katD2707/agent-mentor-maximum-experience), ứng dụng học tập cho học sinh từ lớp 1 tới đại học và cho giáo viên. Mentor vào Store và VietLauncher dưới hai dạng:
  - app web (mọi máy, kể cả VietLauncher di động);
  - app desktop Windows.
- **Đăng nhập Mentor bằng tài khoản V-Eco** (`integrations/mentor/`, bản vá cho gateway và app Mentor):
  - OIDC authorization code + PKCE, client phía máy chủ, thư viện Authlib;
  - chỉ quay về địa chỉ app được phép, trả mã dùng một lần sống 120 giây; token phiên không nằm trong địa chỉ;
  - lần đầu đăng nhập tạo tài khoản học sinh; giáo viên do quản trị Mentor nâng vai trò (`set-role`);
  - đăng nhập bằng mật khẩu của Mentor vẫn giữ.
- **`scripts/dev-apps.sh mentor`**: client OAuth, target web (mở thẳng đăng nhập V-Eco), target desktop khi có `MENTOR_DESKTOP_ZIP`, logo, danh mục Store.
- **CI và bản phát hành**:
  - job `mentor-desktop` lấy Mentor đúng commit, áp bản vá, chạy pytest và vitest của Mentor, rồi dựng app desktop bằng Tauri;
  - bản phát hành kèm `mentor-<phiên bản>-windows-x64.zip`.
- **Thư viện của máy chủ** (cảnh báo RustSec mới):
  - `lettre` 0.11.23 lên 0.11.24 (RUSTSEC-2026-0560 tới 0565);
  - bỏ `humantime` (ngừng bảo trì, RUSTSEC-2026-0542), đọc và ghi thời điểm RFC 3339 bằng thư viện `time` sẵn có.
- **V-Builder**: `wasmtime` 49.0.5 lên 49.0.6 (RUSTSEC-2026-0566 tới 0570).

## 1.10.0 (17/11/2026)

Thay đổi OpenSpec `mobile-launcher`: V-Launcher trên điện thoại.

- **Ứng dụng mới `clients/feco-mobile`** (Flutter 3.50), gói `vn.feco.launcher`, biểu tượng là logo V-Launcher.
  - Android 10 (API 29) trở lên, nhắm Android 16 (API 36); iOS 18 trở lên. Theo số liệu tháng 10–11/2026, các phiên bản này chiếm khoảng 95% máy Android và 98% iPhone đang dùng.
  - Đăng nhập bằng tài khoản V-Eco qua trình duyệt hệ thống (OIDC, PKCE, AppAuth). Refresh token trong Keychain hoặc Keystore; tự làm mới khi API trả 401.
  - Năm tab: Ứng dụng của tôi, Cửa hàng (tìm, lọc nhóm, mở và thêm app web, app desktop ghi "Dùng trên máy tính qua V-Launcher"), Ví (số dư, mua app, báo số còn thiếu, mở trang nạp và rút), Thông báo, Tài khoản.
  - Bốn thứ tiếng: tiếng Việt, English, Français, 日本語.
  - Chế độ dữ liệu mẫu `--dart-define=FECO_DEMO=true`.
- **Máy chủ**:
  - `FECO_MOBILE_CLIENT_ID`: client di động là app bên thứ nhất, không hỏi đồng ý, gọi được API dành cho launcher (trừ mã khởi chạy);
  - API mới `GET /v1/library`;
  - `scripts/dev-launcher.sh setup` tạo client di động.
- **CI**: `flutter analyze`, unit test và widget test; integration test trên Android emulator API 29 và 36 và trên iOS Simulator.
- **Bản phát hành** kèm `feco-mobile-<phiên bản>.apk` (ký bằng khóa debug, chỉ để cài thử) và `feco-mobile-<phiên bản>-ios-simulator.zip`.

## 1.9.0 (16/11/2026)

Thay đổi OpenSpec `production-readiness`: chuẩn bị phát hành production.

### Tài khoản quản trị viên mặc định

- Máy chủ luôn bảo đảm tài khoản `FECO_ADMIN_EMAIL` tồn tại, hoạt động, email đã xác minh, đủ năm vai trò quản trị. Việc kiểm chạy lúc khởi động và mỗi 10 phút.
- Tài khoản này không bị hạ vai trò, bỏ vai trò Quản trị hệ thống, hay xóa.
- Mật khẩu ban đầu lấy từ tệp `FECO_ADMIN_PASSWORD_FILE` (tối thiểu 12 ký tự). Dev tự sinh vào `.dev/admin-password`. Production thiếu biến thì không khởi động.

### Quản trị viên chuyển V-Coin

- Ở trang Ví V-Coin của bảng quản trị, vai trò Tài chính chuyển V-Coin cho một người dùng đã xác minh email. Có hai nguồn:
  - **Ví của tôi**;
  - **Quỹ nền tảng**: phát hành thêm V-Coin; từ 1.000.000 ₫ cần một quản trị viên Tài chính khác duyệt.
- Bắt buộc lý do; không chuyển cho chính mình; gửi lại biểu mẫu không chuyển hai lần.
- Người nhận có thông báo và email; nhật ký kiểm toán ghi mọi lần chuyển. Hai loại bút toán mới `admin_transfer`, `admin_grant` (migration 0018).

### Sửa lỗi bảo mật và chức năng (rà soát trước production)

Rà soát ba vùng: xác thực và web, luồng tiền, launcher và chuỗi tin cậy TUF.

- **Xác thực và web**:
  - liên kết bàn giao dự án chỉ nhận http/https (chặn XSS `javascript:`);
  - thao tác tài khoản nhà phát triển kiểm vai trò nền tảng;
  - chỉ tin `X-Forwarded-For` từ proxy khai báo ở `FECO_TRUSTED_PROXIES`;
  - chặn chuyển hướng mở qua ký tự điều khiển;
  - chặn xóa tài khoản khi còn đơn, dự án, ký quỹ, số dư hoặc lệnh rút;
  - OAuth tôn trọng `prompt=login`, `max_age` và gửi `acr`/`amr`;
  - chỉ cấp hoặc duyệt vai trò cho email đã xác minh;
  - cookie CSRF dùng tiền tố `__Host-` trên https;
  - kiểm duyệt viên không tự duyệt app của tài khoản mình là thành viên;
  - API chỉ nhận access token, không nhận refresh token;
  - thêm thử thách chống bot Cloudflare Turnstile (`FECO_CHALLENGE_PROVIDER=turnstile`), nhờ đó production khởi động được.
- **Luồng tiền**:
  - lệnh hoàn chưa rõ kết quả (lỗi đường truyền, chữ ký phản hồi sai) không bị coi là thất bại;
  - chuyển trạng thái hoàn tiền có điều kiện, không gửi hay kết thúc hai lần;
  - quản trị viên không tự duyệt lệnh rút của mình, và lệnh của ví đã khóa không được duyệt;
  - ngưỡng hai người duyệt tính theo tổng rút 24 giờ;
  - mỗi lần đổi tỷ giá tối đa 20%;
  - lệnh nạp hết hạn sau 30 phút hoặc khi tỷ giá đổi;
  - callback lặp lại làm nốt việc cộng V-Coin hoặc bắt đầu đơn nếu lần trước dừng giữa chừng;
  - giao dịch nạp chỉ hoàn qua lệnh rút;
  - chấp nhận báo giá một lần;
  - bên của dự án không xử lý tranh chấp;
  - không xuất hóa đơn dịch vụ xây app cho lệnh nạp.
- **Launcher và TUF**:
  - thu hồi khẩn cấp được cả target đã gỡ; ký TUF trước khi đổi cơ sở dữ liệu;
  - khóa tệp khi ghi kho TUF;
  - logo PNG tối đa 1024 px;
  - chặn gói zip có hai mục trùng tên trên NTFS;
  - tệp chạy chỉ gồm `[A-Za-z0-9._/-]`, đổi tệp chạy hay chế độ terminal thì phải duyệt thủ công;
  - mã khởi chạy chỉ cấp cho app người dùng được dùng (đã mua, app riêng của mình);
  - quét gói mở zip một lần, tối đa 10.000 mục và 256 MB mỗi tệp;
  - chưa đồng bộ quá 7 ngày thì không mở app;
  - kiểm trùng tên target;
  - so địa chỉ bằng `Url`;
  - callback OAuth bỏ qua `state` sai;
  - launcher bản release bắt buộc `FECO_LAUNCHER_SERVER` và `FECO_LAUNCHER_HYDRA`.

### Khác

- CI tự kiểm gitleaks bắt được khóa giả (task 1.3); task 2.4 đã xác minh.

### Ghi chú nâng cấp

- Đặt `FECO_ADMIN_EMAIL`, `FECO_ADMIN_PASSWORD_FILE` ở staging và production.
- Production cần `FECO_CHALLENGE_PROVIDER=turnstile` cùng `FECO_TURNSTILE_SITE_KEY`, `FECO_TURNSTILE_SECRET_KEY`. Nếu chạy sau reverse proxy, đặt `FECO_TRUSTED_PROXIES`.
- Launcher bản release cần `FECO_LAUNCHER_SERVER` và `FECO_LAUNCHER_HYDRA`.
- Migration 0018 chạy tự động.

## 1.8.0 (16/11/2026)

Thay đổi OpenSpec `role-at-registration`.

- **Chọn vai trò khi đăng ký**: trang đăng ký có ô Vai trò với năm lựa chọn:
  - Người dùng phổ thông (mặc định);
  - Khách hàng cá nhân;
  - Khách hàng doanh nghiệp;
  - Lập trình viên cá nhân;
  - Công ty phát triển phần mềm.
- **Thông tin tổ chức**: Khách hàng doanh nghiệp và Công ty phát triển phần mềm phải nhập tên pháp lý và mã số thuế. Thiếu hoặc sai thì không tạo tài khoản; trang đăng ký hiện lỗi dưới ô sai và giữ giá trị đã nhập (trừ mật khẩu). Vai trò lạ (ví dụ `admin`) bị từ chối.
- **Yêu cầu chờ duyệt**: vai trò khác Người dùng phổ thông tạo yêu cầu đang chờ (ghi "Chọn khi đăng ký"), và quản trị viên nhận cảnh báo. Trong lúc chờ, tài khoản là Người dùng phổ thông.
- **Trang "Đã gửi email"**: nói vai trò đã chọn cần quản trị viên duyệt. Trang giống hệt nhau dù email mới hay đã có tài khoản; email đã có tài khoản không tạo yêu cầu.
- **Trang Phân quyền**:
  - mỗi yêu cầu ghi nguồn ("Chọn khi đăng ký" hoặc "Trang Vai trò") và trạng thái xác minh email;
  - duyệt, hoặc từ chối kèm lý do; người dùng nhận thông báo và email.
- Các trường vai trò là trường của V-Eco: không gửi tới Kratos, không đổi schema danh tính, không có migration mới.

## 1.7.0 (16/11/2026)

Thay đổi OpenSpec `launcher-sidebar-and-web-apps`.

### Thanh bên của V-Launcher

- Nút ẩn/hiện cạnh logo và phím tắt Ctrl+B: thanh bên thu gọn còn 56 px, chỉ có icon.
- Ở chế độ thu gọn:
  - tooltip ghi tên từng mục;
  - số thông báo chưa đọc và số bản cập nhật hiện thành huy hiệu ("9+" khi trên 9);
  - mọi chức năng vẫn còn: đồng bộ, V-Eco trên web, bảng quản trị, cổng nhà phát triển, ví, đăng nhập, đăng xuất.
- Launcher nhớ lựa chọn trong `settings.json` (`sidebar_collapsed`); cửa sổ hẹp hơn 720 px thì thanh bên tự thu gọn.

### App web

- **Metadata TUF**: thêm trường `web_url`, ký cùng target nền tảng `web`.
  - `veco-tuf publish --web-url` chỉ nhận `https://`, hoặc `http://localhost` và `http://127.0.0.1`.
  - Địa chỉ có tên đăng nhập hay mật khẩu bị từ chối.
- **V-Launcher**:
  - hiện app web trên mọi hệ điều hành, nhãn "App web";
  - "Thêm" ghi app vào Thư viện; "Mở" mở địa chỉ bằng trình duyệt, không cấp mã khởi chạy;
  - app có gói cho máy đang dùng thì dùng gói đó.
- **Store**:
  - cột `catalog_apps.web_url` (migration `0017_web_apps.sql`);
  - trang app có nút "Mở ứng dụng web", nền tảng ghi "Web";
  - bộ lọc Windows, macOS, Linux vẫn hiện app web;
  - trang "Ứng dụng của tôi" có nút "Mở" cho app web.
- **Đăng nhập**: app web dùng client OAuth phía máy chủ (client secret, PKCE, `sub` pairwise). E2E kiểm cả trường hợp sai secret và địa chỉ chuyển hướng lạ.

### ThesisAI

- ThesisAI (luyện bảo vệ đồ án tốt nghiệp với hội đồng AI) có trong Store và VietLauncher dưới dạng app web, kèm logo của ThesisAI.
- `integrations/thesisai/`: bản vá "Đăng nhập bằng V-Eco" cho hai repo ThesisAI.
  - Backend: Authlib, cột `feco_subject`.
  - Frontend: trang `/auth/feco` và nút đăng nhập.
  - Kèm hướng dẫn chạy cùng V-Eco và ghi nguồn gốc.
- `scripts/dev-apps.sh thesisai`: client OAuth, gói app web, danh mục; in biến môi trường cho backend ThesisAI.

### Sửa lỗi

- `scripts/dev-apps.sh`: trường `icon_file` trong tệp danh mục mất dấu nháy (JSON hỏng) khi app có logo.

### Ghi chú nâng cấp

- Migration `0017_web_apps.sql` chạy tự động khi máy chủ khởi động.
- Cổng nhà phát triển chưa nhận app web; app web được đưa vào bằng `veco-tuf` và `veco-catalog` (QUESTIONS.md 93).

## 1.6.0 (15/11/2026)

Gồm hai thay đổi OpenSpec: `fcoin-wallet-and-marketplace` và `launcher-logos-and-updates`.

### V-Coin và chợ phần mềm

- **Sáu vai trò nền tảng**:
  - Người dùng phổ thông;
  - Khách hàng cá nhân;
  - Khách hàng doanh nghiệp;
  - Lập trình viên cá nhân (lập trình viên có từ trước giữ nguyên quyền);
  - Công ty phát triển phần mềm;
  - Quản trị viên.

  Trang Vai trò (`/account/role`) để xin vai trò. Vai trò doanh nghiệp và công ty khai tên pháp lý và mã số thuế. Quản trị hệ thống duyệt ở trang Phân quyền.
- **Ví V-Coin** cho mọi tài khoản:
  - sổ cái ghi kép, số dư không âm, idempotent; lệnh `veco-catalog wallet-check` kiểm sổ cái;
  - tỷ giá do Tài chính đặt, kèm lý do và lịch sử; ban đầu 1 V-Coin = 1.000 ₫;
  - nạp qua ZaloPay, VNPAY, MoMo;
  - rút về giao dịch nạp (qua cổng) hoặc chuyển khoản ngân hàng: V-Coin bị giữ ngay, lệnh từ 10.000.000 ₫ cần hai người duyệt, số tài khoản được mã hóa;
  - lịch sử có lọc và phân trang; thống kê thu chi 12 tháng.
- **Mua app bằng V-Coin**:
  - nhà phát triển đặt giá ở Cổng nhà phát triển;
  - Store hiện giá V-Coin kèm số tiền quy đổi;
  - người mua nhận quyền sử dụng `license`; người bán nhận V-Coin trừ phí nền tảng (mặc định 0).
- **Dự án phần mềm**:
  - hồ sơ nhận việc, khách hàng gửi yêu cầu, thương lượng giá và thời hạn;
  - ký quỹ V-Coin, bàn giao, yêu cầu sửa, chấp nhận thì chuyển V-Coin cho người nhận việc;
  - tranh chấp do Quản lý dự án giải ngân, hoàn hoặc chia;
  - hợp đồng: doanh nghiệp hoặc công ty lập từ mẫu, hai bên ký bằng họ tên, lưu SHA-256; dự án có hợp đồng thì phải ký đủ mới ký quỹ được.
- **Bảng quản trị**:
  - trang Ví V-Coin: số liệu, biểu đồ 30 ngày, tỷ giá, phí, hàng đợi lệnh rút, khóa ví, tra giao dịch;
  - trang Dự án;
  - yêu cầu vai trò hiện vai trò xin và thông tin doanh nghiệp.
- **V-Launcher**:
  - số dư V-Coin ở thanh bên (bấm vào thì mở trang ví);
  - nút "Mua · N V-Coin" cho app có giá, hộp thoại xác nhận (số dư sau khi mua, hoặc số còn thiếu kèm nút Nạp V-Coin), mua xong cài ngay;
  - tên sáu vai trò.
- **API mới**: `GET /v1/wallet`, `POST /v1/wallet/purchases` (chỉ token của launcher); mã lỗi `insufficient_funds`, `wallet_frozen`, `price_changed`, `already_owned`...

### Logo, cửa sổ, đồng bộ tính năng, gợi ý cập nhật

- **Logo**:
  - logo V-Launcher mới: chữ F nghiêng ba màu, dùng cho biểu tượng cửa sổ, thanh bên và biểu tượng trang web;
  - logo app được ký trong metadata TUF (`veco-tuf publish --icon`, `veco-tuf set-icon`) và hiện trong launcher và V-Store (`/store/{id}/icon.png`);
  - logo bottom, kibi, eframe template lấy từ repo gốc; logo Ghi chú và Bấm giờ do V-Eco thiết kế.
- **Cửa sổ**: launcher mở giữa màn hình. Cài đặt và chi tiết app mở giữa màn hình và là cửa sổ chặn: cửa sổ chính bị phủ mờ, bấm vào thì đưa cửa sổ con lên trước.
- **Gợi ý cập nhật**:
  - sau mỗi lần đồng bộ, launcher báo bản mới của app đã cài: phiên bản cũ → mới, ghi chú phát hành;
  - các nút Cập nhật, Bỏ qua bản này, Cập nhật tất cả, Để sau;
  - Thư viện có băng nhắc.
- **Đồng bộ launcher và web**:
  - web có trang "Ứng dụng của tôi" (`/library`, báo bản mới);
  - launcher có menu "V-Eco trên web" (hồ sơ, ví, ứng dụng của tôi, dự án, đơn xây app, thông báo).

### Ghi chú nâng cấp

- Migration `0015_fcoin.sql` và `0016_app_icons.sql` chạy tự động khi máy chủ khởi động.
- Gắn logo cho app dev: `scripts/dev-apps.sh icons`.
- Rút V-Coin đổi được ra tiền thật, cần ý kiến pháp lý trước khi mở cho người dùng thật (QUESTIONS.md 85). `FECO_WALLET_WITHDRAWALS=false` tắt việc tạo lệnh rút mới.

## 1.5.0 (15/11/2026)

Thay đổi OpenSpec `launcher-windows-and-web-profile`, cùng nhóm task 15 (yêu cầu chung và ra mắt).

### V-Launcher

- Nút công cụ dùng icon kèm tooltip thay cho chữ: Cài đặt, Lưới, Danh sách, Xóa bộ lọc, Đồng bộ,
  Đăng xuất, Bảng quản trị, Cổng nhà phát triển, menu thao tác, Mã nguồn, Website, Quay lại, Gỡ, app
  trước và sau. Nút chính (Mở, Cài, Cập nhật, Đăng nhập) và mục thanh bên có icon đi kèm chữ. Icon
  vẽ bằng nét, đổi màu theo phong cách; không thêm phông hay ảnh.
- Cài đặt và trang chi tiết app mở trong cửa sổ riêng của hệ điều hành. Mỗi app một cửa sổ (tối đa
  6), bấm lại thì cửa sổ đó hiện lên trước; Esc đóng cửa sổ; hộp thoại cài, gỡ hiện ở cửa sổ nơi
  bấm.
- Ô lưới trong Thư viện và Cửa hàng cùng kích thước, xếp liền nhau và trải đều chiều rộng.
- Đo thời gian khởi động: `FECO_LAUNCHER_STARTUP_PROBE`, `scripts/measure-launcher-startup.ps1`.

### Web

- Trang hồ sơ cho người đã đăng nhập: ảnh đại diện chữ cái, vai trò, ngày tham gia, thẻ số liệu
  (ứng dụng đã kết nối, thiết bị, đơn hàng, thông báo chưa đọc), lối tắt bảo mật (kèm trạng thái
  xác thực hai lớp), quyền riêng tư, mua sắm, công cụ theo vai trò.
- Tiếng Pháp (QUESTIONS 79): nút FR ở thanh trên cùng, tự nhận trình duyệt tiếng Pháp, đủ 585 chuỗi giao diện web.
- Trang trạng thái công khai `/status` và `/status.json`: tự kiểm tra tài khoản, đăng nhập cho app
  và cơ sở dữ liệu mỗi phút; hai lần lỗi liên tiếp mở sự cố; tỉ lệ sẵn sàng 24 giờ và 30 ngày.
- Dashboard quản trị đếm người dùng tối đa mỗi 10 phút (QUESTIONS 80).

### Vận hành và ra mắt (nhóm task 15)

- Kiểm thử tải `/v1/me` (`load_v1_me`): 1.000 yêu cầu/giây trong 30 giây, 0 lỗi, p95 2,9 ms trên
  máy dev ([biên bản](docs/reports/2026-11-15-performance.md)).
- Diễn tập sao lưu liên tục và khôi phục: `scripts/backup-drill.sh`
  ([biên bản](docs/ops/drills/2026-11-15-backup-drill.md), [cách vận hành](docs/ops/status-and-backup.md)).
- Tài liệu có bản tiếng Anh (`README.en.md`, `docs/en/`); CI kiểm bằng
  `scripts/check-docs-i18n.py`. Email bảo mật có test bảo đảm luôn song ngữ.
- Bản nháp hồ sơ dữ liệu cá nhân và chuyển dữ liệu ra nước ngoài: `docs/legal/data-inventory.md`
  (chờ luật sư, QUESTIONS 82).

### Môi trường dev

- Kratos và Hydra lưu dữ liệu trong SQLite (`infra/.data`): tài khoản và client OAuth còn sau khi
  khởi động lại. `FECO_DEV_MEMORY=1` trở về chạy trong bộ nhớ.

## 1.4.0 (14/11/2026)

Thay đổi OpenSpec `web-ui-and-japanese`.

### Tiếng Nhật

- V-Launcher có tiếng Nhật (日本語) trong Cài đặt → Giao diện, cùng tiếng Việt, tiếng Anh, tiếng
  Pháp. Chữ Nhật dùng phông có sẵn của hệ điều hành (Yu Gothic, Meiryo, MS Gothic trên Windows;
  Hiragino trên macOS; Noto CJK hoặc IPA trên Linux), không đóng gói phông. Có thể chỉ định bằng
  `FECO_LAUNCHER_JA_FONT`.
- Trang web có tiếng Nhật: nút VI · EN · 日本語 ở thanh trên cùng, `/lang/ja`, tự nhận trình duyệt
  gửi `Accept-Language: ja`. Toàn bộ chuỗi giao diện web có bản tiếng Nhật; nội dung hệ thống tạo
  chưa có bản tiếng Nhật (thông báo của Kratos, email) hiện bằng tiếng Anh.
- Hồ sơ người dùng nhận ngôn ngữ `ja` (schema danh tính Kratos).

### Giao diện web

- Thiết kế mới: thanh trên cùng (Tài khoản, Cửa hàng, Đơn hàng, Thông báo, Nhà phát triển), chọn
  ngôn ngữ, lối tới trang **Giao diện**; dải màu trang trí theo phong cách.
- Trang **Giao diện** (`/preferences`): ngôn ngữ, phong cách (10 phong cách như V-Launcher), chủ đề
  (theo hệ thống, sáng, tối), màu nhấn, mật độ (thường, gọn), cỡ chữ 90–125%. Lưu trong cookie
  `feco_ui`, áp dụng từ lần vẽ đầu của mọi trang, không cần JavaScript; giá trị hỏng về mặc định.
- Bảng màu dùng chung: `feco_core::ui_palette` là nguồn duy nhất cho V-Launcher và CSS của web
  (`/ui.css`), có kiểm thử độ tương phản WCAG 2.1.
- Đổi ngôn ngữ giờ quay lại đúng trang đang xem.

### Bảng quản trị

- Bố cục mới với thanh bên và trang **Tổng quan**: thẻ số liệu theo vai trò con (yêu cầu quyền
  Lập trình viên và số người dùng cho Quản trị hệ thống; phiên bản chờ duyệt thủ công cho Người
  duyệt app; đơn sắp trễ cho Quản lý dự án; lệnh hoàn chờ duyệt, doanh thu 30 ngày và biểu đồ
  doanh thu 14 ngày cho Tài chính). Bấm thẻ để tới mục tương ứng.
- `FECO_ADMIN_PASSKEY_OPTIONAL=true` bỏ yêu cầu passkey của bảng quản trị, **chỉ khi
  `FECO_ENV=dev`** (WebAuthn không chạy trên địa chỉ 127.0.0.1). Mọi trang quản trị hiện cảnh báo;
  staging và production từ chối khởi động nếu đặt biến này.

## 1.3.0 (14/11/2026)

Thay đổi OpenSpec `platform-roles`, cùng các thay đổi về thanh toán và thông báo.

### Phân quyền người dùng

- Ba vai trò nền tảng:
  - **Người sử dụng ứng dụng** (mặc định);
  - **Lập trình viên**: vào được Cổng nhà phát triển và dùng `v-dev`;
  - **Quản trị viên**: bảng quản trị với 5 vai trò con như trước, và mọi quyền của Lập trình viên.
- Trang **Phân quyền người dùng** (`/admin/members`, Quản trị hệ thống):
  - đổi vai trò theo email, bắt buộc lý do, ghi nhật ký kiểm toán;
  - không tự đổi vai trò của mình, luôn còn ít nhất một Quản trị hệ thống;
  - duyệt hoặc từ chối yêu cầu quyền Lập trình viên.
- Cổng nhà phát triển:
  - người chưa có quyền thấy trang "Cần quyền Lập trình viên" và gửi được yêu cầu;
  - token `v-dev` của người bị thu hồi quyền bị từ chối ngay (`developer_role_required`);
  - thành viên nhà phát triển có từ trước được cấp sẵn quyền.
- V-Launcher hiện vai trò ở thanh bên, có lối tắt "Cổng nhà phát triển" và "Bảng quản trị".
- `veco-catalog role-set`, `role-requests`, `role-decide`.

### V-Launcher

- Tên phong cách đổi sang tên phổ thông: Giấy da, Bích họa, Trời sao, Hồ sen, Lập thể, Hoa huệ,
  Phố cổ, Sơn mài. Cài đặt của bản 1.2 vẫn đọc đúng.
- Demo App không còn trong kho ứng dụng: `veco-tuf remove` gỡ app khỏi danh mục mà không thu hồi,
  `scripts/dev-launcher.sh remove-demo` dọn môi trường dev cũ.

### Thanh toán và thông báo

- Thông báo và email theo ngôn ngữ người dùng:
  - sửa lỗi đọc nhầm trait `language` thay vì `locale`, khiến mọi người dùng chỉ nhận tiếng Việt;
  - thông báo đơn hàng, thanh toán, hoàn tiền và email hóa đơn có bản tiếng Anh;
  - email kiểm duyệt gửi nhà phát triển có đủ phần tiếng Anh.
- Thông báo thanh toán và hoàn tiền giờ cũng hiện trong trung tâm thông báo (web và V-Launcher).
- `veco-catalog payments-check` kiểm khóa ZaloPay, VNPAY, MoMo và tài khoản MISA bằng truy vấn vô hại.
- Lỗi khi cổng thanh toán trả trang HTML (ví dụ 403 do chặn IP) được báo rõ mã HTTP.
- Hướng dẫn đăng ký và cấu hình cổng thanh toán, hóa đơn điện tử, tên miền email:
  `docs/payments-setup.md`.

## 1.2.0 (13/11/2026)

Thay đổi OpenSpec `launcher-personalization`: tùy biến giao diện V-Launcher.

- **Ngôn ngữ**: tiếng Việt (mặc định), tiếng Anh, tiếng Pháp, chọn ở Cài đặt → Giao diện → Ngôn
  ngữ.
  - Đổi ngay, và được nhớ cho lần mở sau.
  - Mọi chữ trên giao diện launcher đều được dịch, kể cả tên nhóm, kiểu sắp xếp và tên phong cách.
  - Nội dung do nhà phát triển viết giữ nguyên ngôn ngữ gốc.
  - Một test tự động báo lỗi khi có chuỗi giao diện chưa dịch.
- **Phong cách**, chọn ở Cài đặt → Giao diện → Phong cách, có ô xem trước:
  - **Chân phương** (mặc định);
  - **Trang nhã**: nút và thẻ bo tròn;
  - tám phong cách lấy cảm hứng từ bảng màu của họa sĩ: Leonardo da Vinci, Michelangelo, Vincent
    van Gogh, Claude Monet, Pablo Picasso, Tô Ngọc Vân, Bùi Xuân Phái, Nguyễn Gia Trí.

  Phong cách họa sĩ có bảng màu, bo góc và dải họa tiết riêng. Chúng chỉ dùng màu và hình khối do
  V-Eco tự vẽ, không dùng hình ảnh tác phẩm. Mọi phong cách đạt độ tương phản WCAG 2.1 và được kiểm
  bằng test tự động.
- Màu cảnh báo và màu lỗi đổi theo nền sáng hoặc tối, nên dễ đọc hơn.
- CI kiểm `Cargo.lock` của cả hai workspace khớp `Cargo.toml` (workflow release dựng bằng
  `--locked`).

## 1.1.0 (13/11/2026)

Thay đổi OpenSpec `improve-launcher-experience`. Gồm cả các bản sửa của 1.0.1.

### V-Launcher

- Bố cục mới:
  - thanh bên với Thư viện, Cửa hàng, Thông báo, Cài đặt và tài khoản;
  - Thư viện và Cửa hàng xem theo lưới hoặc danh sách, nhớ lựa chọn;
  - tìm không dấu, lọc theo nhóm;
  - sắp xếp theo tên, lần mở gần nhất, ngày cài, nhóm hoặc dung lượng.
- Trang Cài đặt:
  - chủ đề sáng, tối hoặc theo hệ thống; màu nhấn; cỡ chữ 80–150%;
  - bố cục mặc định, cỡ ô lưới, trang mở đầu, mô tả ngắn, chế độ gọn;
  - tự động cập nhật, tài khoản, thông tin phiên bản;
  - khôi phục mặc định.

  Cài đặt lưu trong `settings.json` trên máy. File hỏng thì dùng giá trị mặc định.
- Hiện mô tả ngắn, nhóm, nhà phát triển và liên kết mã nguồn từ metadata TUF đã ký. Biểu tượng là
  chữ cái đầu, màu cố định theo app.
- App có cờ `terminal` mở trong cửa sổ terminal riêng: Windows dùng console mới, macOS dùng
  Terminal.
- Trang chi tiết app: bấm vào app trong Thư viện hoặc Cửa hàng để xem biểu tượng, tên, giới thiệu,
  tính năng, liên kết GitHub và website, phiên bản mới nhất và đã cài, ngày phát hành, dung lượng,
  các nền tảng chạy được, có gì mới trong bản mới nhất; nút Cài, Cập nhật, Mở, Gỡ, Quay lại bản
  trước. Nút **‹ Trước** / **Sau ›** và phím mũi tên chuyển sang app kề bên theo thứ tự đang
  hiển thị; Esc quay lại.
- Renderer wgpu và giờ địa phương (như 1.0.1).

### Nhà phát triển

- `f-app.toml` có thêm `source` (địa chỉ mã nguồn, HTTPS), `terminal`, `website`, `features`
  (tối đa 12 dòng) và `release_notes`.
- Máy chủ ký vào target TUF các trường mô tả ngắn, giới thiệu, tính năng, nhóm, nhà phát triển,
  mã nguồn, website, ghi chú phát hành, giấy phép, thời điểm phát hành, terminal. `release_notes`
  cũng là lịch sử thay đổi của phiên bản trên Store. App không khai scope thì target không có
  `client_id`.
- `v-dev pack` đóng gói và kiểm tra trước khi nộp. Gói của app có `source` phải kèm giấy phép gốc.
- App mẫu dùng V-SDK: Ghi chú (`examples/apps/f-notes`) và Bấm giờ (`examples/apps/f-timer`).
- `scripts/dev-apps.sh` đưa vào môi trường dev hai app mẫu và các app mã nguồn mở dựng từ GitHub
  (kibi, bottom, eframe template). Cách làm có trong `docs/github-apps.md`.

## 1.0.1 (13/11/2026)

Bản vá cho V-Launcher.

- **V-Launcher hiện cửa sổ trắng trên một số máy Windows.** Trên Windows 10 với card NVIDIA,
  renderer glow (OpenGL) của eframe 0.37 không vẽ được gì. Launcher chuyển sang renderer wgpu
  (DirectX 12 trên Windows, Metal trên macOS, Vulkan trên Linux). Tệp chạy lớn hơn một chút; các
  thư viện mới đều MIT hoặc Apache-2.0 và có trong `THIRD_PARTY_NOTICES` và SBOM của gói.
- Thời điểm đồng bộ và thời điểm của thông báo trong launcher hiện theo giờ của máy, không còn
  hiện giờ UTC.
- V-SDK cho Python và TypeScript có số phiên bản 1.0.1, mã không đổi.

## 1.0.0 (13/11/2026)

Bản 1.0 đầu tiên của V-Eco: nền tảng tài khoản, đăng nhập một lần, Store và VietLauncher để
cài và mở các app con, cổng nhà phát triển kèm kiểm duyệt, V-SDK, VietBuilder, đơn xây app theo yêu
cầu, thanh toán, bảng quản trị và thông báo.

### Tích hợp app con

- **V-Launcher** (Windows, macOS, Linux): đăng nhập PKCE, đồng bộ danh mục qua TUF, cài và cập
  nhật nguyên tử, quay lại bản trước, gỡ app, chặn bản bị thu hồi, mở app bằng mã khởi chạy
  dùng một lần, API cục bộ để app xin mã mới, app riêng tư, trung tâm thông báo.
- **V-SDK** cho Rust, C (ABI ổn định, phiên bản 1), Python và TypeScript/Node.js: phiên từ
  launcher hoặc đăng nhập trình duyệt, tự làm mới token, `/v1/me`, `/v1/entitlements`, báo lỗi khi
  chạy, kiểm chữ ký webhook. App dùng thư viện OIDC chuẩn cũng tích hợp được.
- **Cổng nhà phát triển** và CLI `v-dev`: manifest `f-app.toml` có trình kiểm tra, nộp gói, kiểm
  tra chữ ký mã, kênh stable và beta, phát hành dần theo phần trăm, số liệu tổng hợp, webhook.
- **Kiểm duyệt**: quét tự động bằng hai engine, duyệt thủ công kèm khác biệt quyền, chính sách
  nội dung, kháng nghị, gỡ khẩn cấp, quét lại 7 ngày.
- Hướng dẫn: [`docs/integration-guide.md`](docs/integration-guide.md).

### Tài khoản và dữ liệu

- Ory Kratos và Hydra: đăng ký, xác minh email, TOTP, passkey, mã khôi phục, thiết bị và đăng
  xuất từ xa, đặt lại mật khẩu, xóa tài khoản sau 30 ngày chờ.
- Đồng ý theo từng scope, định danh pairwise cho từng app, trang "Ứng dụng đã kết nối", thu hồi,
  xuất dữ liệu cá nhân.
- Giới hạn tần suất, nhật ký kiểm toán chỉ ghi thêm, cảnh báo đăng nhập lạ, mã hóa dữ liệu nhạy
  cảm khi lưu.

### Sản phẩm và vận hành

- Store: tìm kiếm không dấu, bộ lọc, đánh giá, báo cáo vi phạm.
- VietBuilder: tạo app từ mô tả hoặc OpenSpec, bộ giám sát chống treo, clean room, nộp lên Store.
- Đơn xây app theo yêu cầu: báo giá theo mốc, bàn giao dưới dạng app riêng tư, nghiệm thu, tranh
  chấp, hủy đơn.
- Thanh toán qua ZaloPay, VNPAY, MoMo (sandbox), hoàn tiền có hai người duyệt, đối soát, hóa đơn
  (bản nháp, hoặc MISA meInvoice khi cấu hình).
- Bảng quản trị 5 vai trò, bắt buộc passkey; thông báo qua email, web và launcher.
- Gói phát hành kèm `THIRD_PARTY_NOTICES` và SBOM CycloneDX cho từng sản phẩm.

### Sửa lỗi trong đợt kiểm tra 1.0

- Mở app từ launcher không còn đòi đồng ý lại mỗi lần khi người dùng đã bỏ qua một scope tùy chọn.
- veco-server gọi được các dịch vụ HTTPS bên ngoài (cổng thanh toán, hóa đơn) khi chạy thật.
- Số hóa đơn trùng được báo lỗi thay vì bị bỏ qua.

### Giới hạn đã biết

Bản 1.0 chưa dùng cho người dùng cuối thật. Còn mở (chi tiết trong
`openspec/changes/add-f-ecosystem-platform/tasks.md` và `QUESTIONS.md`):

- Hạ tầng staging, production và IaC (1.4); máy ảo cô lập để quét và chạy thử app (9.1); môi trường
  sandbox cho nhà phát triển (8.6).
- Đăng nhập Google và GitHub (2.3), một số chính sách phiên (2.4, 2.5).
- Khóa root TUF trong KMS và lễ xoay khóa thật (5.1, 5.3).
- Launcher tự cập nhật và bộ cài đã ký mã (6.6): bản 1.0 phát hành chương trình chưa ký.
- Thanh toán thật: thử callback và hoàn tiền với sandbox thật, khóa VNPAY và MoMo (13.2); tài khoản
  MISA (13.4); tên miền email với SPF, DKIM, DMARC (14.3).
- Rà soát pháp lý: chính sách quyền riêng tư, điều khoản (3.6, 12.6), quy trình sự cố (4.5), lưu trữ
  dữ liệu (15.4); kiểm thử tải (15.2), trang trạng thái (15.3), kiểm thử xâm nhập (15.6); dịch đủ
  tiếng Anh (15.1).
