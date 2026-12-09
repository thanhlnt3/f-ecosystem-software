# Nhật ký thay đổi

## Chưa phát hành

Trang `/admin/reviews` (hàng chờ duyệt) dễ đọc hơn:

- Mỗi phiên bản có tên app, mã app, và một dải thông tin tách ô: nhà phát triển, nguồn, release, nhánh, commit (liên kết tới trang commit trên GitHub, GitLab hoặc Azure DevOps), thời gian chờ, repo. Trước đây tất cả nằm trên một dòng.
- Hàng "Cần duyệt tay" hiện tên app như hàng "Chờ phát hành", không chỉ mã app.
- Kết quả kiểm tra gói thành bảng: nền tảng, số tệp, kết quả (Sạch, Không đạt, Chưa kết luận) kèm mã độc hoặc lỗi; trước đây là JSON thô.
- Quét mã nguồn hiện số phát hiện theo mức thành nhãn riêng, mức có phát hiện được tô màu. Repo liên kết hiện `repo @ commit` thay vì `source.zip (0 B)`.
- Nút phát hành ngắn lại ("Phát hành 1.3.0"); tên đầy đủ vẫn có cho trình đọc màn hình.

Thay đổi OpenSpec `launcher-store-sync`: Store trong V-Launcher hiện như Store trên web.

- **Xóa app trên cổng nhà phát triển gỡ app khỏi launcher.** Việc xóa giờ xếp thêm `REMOVE_APP` vào hàng đợi TUF, nên app biến khỏi metadata đã ký và khỏi Store của launcher ở lần đồng bộ kế tiếp.
  - App đã xóa trước bản này vẫn còn trong TUF; gỡ một lần bằng `feco-catalog tuf-enqueue remove`.
- **Phần mềm sắp ra mắt trong launcher.** API công khai mới `GET /v1/upcoming` trả tên, nhà phát triển, câu giới thiệu, màu, liên kết trang giới thiệu và logo PNG 128 px.
  - V-Launcher hiện chúng trong Store sau các app đã phát hành, có nhãn "Sắp ra mắt"; bấm vào mở trang giới thiệu trên web. Không mua hay cài được; ẩn khi lọc theo nhóm.
  - Danh sách được lưu cục bộ để xem khi ngoại tuyến. Liên kết chỉ mở khi cùng máy chủ với nền tảng.
  - Logo `assets/logos/upcoming/*-128.png` dựng từ SVG có sẵn.

Thay đổi OpenSpec `repo-linked-submission`: nộp app từ repo, quản trị phát hành và quay lại phiên bản.

- **Nhà phát triển không còn tự phát hành.** Nút Phát hành, Tạm dừng, ô chọn kênh và phần trăm đã gỡ khỏi trang app. `POST /developer/versions/{id}/release` và `/pause` trả 403 `release_by_admin`.
- **Hàng "Chờ phát hành"** ở `/admin/reviews`: người duyệt phát hành bằng một nút, luôn kênh `stable` 100%, tới mọi người dùng.
  - Người duyệt là thành viên tài khoản nhà phát triển của app thì bị từ chối.
  - Mỗi lần phát hành ghi nhật ký kiểm toán `release`, và nhà phát triển nhận email.
  - Người duyệt nhận cảnh báo "… chờ phát hành" khi bản qua kiểm tra tự động, hoặc "… cần duyệt tay"; duyệt xong không báo lần hai.
- **Bỏ phát hành dần.** Migration `0026` nâng bản đang phát hành dưới 100% (hay kênh beta) lên 100% `stable`. Bản đang tạm dừng giữ nguyên.
- **Nộp app từ repo**: hộp thoại "Nộp app" trên `/developer`, cho GitHub, GitLab và Azure DevOps.
  - Mỗi release có tên là phiên bản SemVer thành một phiên bản và qua cùng luồng kiểm duyệt. Commit mới trên nhánh đích được quét sớm.
  - Token chỉ đọc được mã hóa và không bao giờ hiện lại. Webhook ký bằng khóa riêng của liên kết, khóa chỉ hiện một lần.
  - Trang app có mục "Repo": Chủ sở hữu và Quản trị sửa nhánh, mẫu tên tệp, token; tạm dừng hoặc tiếp tục; tạo lại khóa webhook.
- **Quay lại phiên bản trước**: trang app quản trị `/admin/apps/{app}` có "Quay lại bản trước" và "Quay lại phiên bản…", kèm hộp xác nhận và lý do.
  - Các bản lớn hơn thành "Đã rút" (`withdrawn`): ẩn khỏi Store, không thu hồi trong TUF, không phát hành lại được.
  - `GET /v1/catalog/{app}/update` nhận `installed` và trả `rollback: true` khi bản đang cài đã rút.
  - V-Launcher chuyển về bản đích ở lần kiểm tra kế tiếp, kể cả khi tắt tự cập nhật. Nó dùng lại bản trên máy nếu còn, đợi app đóng, giữ dữ liệu cục bộ và báo một lần.
- **Tài liệu**: `/developer/docs#repo` hướng dẫn tạo token chỉ đọc, cài webhook cho từng nhà cung cấp, mẫu tên tệp release, và giữ dữ liệu tương thích ngược khi app có thể bị quay lại.
- Câu hỏi mở: QUESTIONS.md 147–153.

Thay đổi OpenSpec `developer-portal-start`: trang bắt đầu của cổng nhà phát triển.

- Khi chưa có app, `/developer` cho chọn "Từ repo Git" (nút "Liên kết repo") hoặc "Tự tải lên" (nút "Tạo app"), kèm liên kết tới hướng dẫn. Khi đã có app, danh sách đứng đầu và dòng "App mới" có hai nút.
- Hộp thoại tạo app chỉ cần mã và tên; loại app và địa chỉ chuyển hướng ở phần "Thiết lập đăng nhập (không bắt buộc)". App desktop không nhập địa chỉ chuyển hướng nhận `http://127.0.0.1/callback`.
- Token cho `f-dev` ở phần gập "Công cụ dòng lệnh (f-dev)", chỉ hiện khi đã có app.

Thay đổi OpenSpec `linux-app-packages`: nộp app cho Linux.

- `f-app.toml` nhận `os = "linux"`; nền tảng `linux-x64`, `linux-arm64`. Hộp thoại "Nộp app", `f-dev publish` và repo liên kết nhận gói Linux.
- Gói Linux không cần chữ ký mã; tệp chạy phải là tệp ELF. Kiểm tra tự động so kiến trúc ELF (x86-64, AArch64) với manifest.
- V-Launcher đặt quyền `0755` cho tệp chạy chính sau khi cài, kể cả khi zip nén trên Windows.
- Cửa hàng web có bộ lọc "Linux".

Thay đổi OpenSpec `disable-azure-devops-repos`: tạm tắt repo Azure DevOps.

- Nộp app từ repo chỉ nhận GitHub và GitLab. URL Azure DevOps bị từ chối với lỗi "Tạm chưa nhận repo Azure DevOps; dùng repo GitHub hoặc GitLab."
- Liên kết Azure DevOps có sẵn chuyển "Tạm dừng" ở lần hỏi kế tiếp, nhà phát triển nhận một thông báo; "Tiếp tục theo dõi" bị từ chối (`repo_provider_disabled`).
- Biến mới `FECO_REPO_AZURE_DEVOPS` (mặc định tắt) bật lại Azure DevOps.

Thay đổi OpenSpec `desktop-release-environments`: bản dựng desktop cho dev và prod.

- Pipeline desktop dựng và tải lên dev trước. Lần chạy từ tag đi tiếp tới prod sau khi dev thành công và người duyệt của môi trường `vietsoft-prod` đồng ý: dựng lại với cấu hình của prod (variable group `vietsoft-prod`, secure file `vietsoft-prod-1.root.json`) và tải lên Blob của prod.
- Một tag phát hành cùng phiên bản cho cả hai môi trường. Lần chạy không từ tag chỉ có dev.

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
- Kiểm tra trước khi gộp: không xung đột với `main`; clippy sạch; unit test của `feco-launcher`, `feco-core`, `feco-server` qua. Job `secrets` của lượt chạy `pull_request` lỗi vì gitleaks-action thiếu quyền đọc PR (`Resource not accessible by integration`); lượt chạy `push` cùng commit đã quét sạch.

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
  - `feco-codescan`: 0 phát hiện, 236 thư viện npm sạch trên OSV.dev;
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
- Trang Hàng chờ duyệt có mục **Cảnh báo kiểm duyệt (30 ngày)**: lỗ hổng mới, mã độc phát hiện muộn. Lọc được theo loại, tìm, sắp xếp. Trước đây cảnh báo chỉ có trong email và `feco-catalog`.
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
  - `Repo::maintain` trong `feco-tuf` ký lại `timestamp`, `snapshot` khi còn dưới một nửa thời hạn, và `targets` khi còn dưới một phần ba;
  - feco-server chạy việc này lúc khởi động và mỗi 5 phút khi có `FECO_TUF_REPO`;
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
- feco-server nhận `FECO_SMTP_URL_FILE` (tệp bí mật); lỗi cấu hình không lộ nội dung tệp.
- README có mục "Gửi email tới hòm thư thật" (Gmail với mật khẩu ứng dụng; tên miền riêng khi triển khai).

### Thư viện

- `url` 2.5.8 lên 2.5.9 (kèm `form_urlencoded` 1.2.3) ở V-Eco và V-Builder, vá RUSTSEC-2026-0592 (tràn stack trong `Url::origin()` với URL `blob:` lồng nhau, công bố 20/11/2026).
- Mật khẩu quản trị viên mặc định tự sinh (dev) luôn có đủ chữ hoa, chữ thường và chữ số, lấy trực tiếp từ nguồn ngẫu nhiên của hệ điều hành. Trước đây khoảng 0,6% lần sinh không có chữ hoa, làm test `password_file_rules` thỉnh thoảng hỏng.

### Kiểm thử

- `feco-tuf`: `maintain_renews_metadata_before_it_expires`.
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
- **Phát hành bằng `feco-catalog release`**: việc định kỳ 10 phút gửi thông báo, trước đây không có.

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

- **Crate và lệnh mới `feco-codescan`** tìm:
  - bí mật lộ (khóa riêng, khóa đám mây, token);
  - mã đáng ngờ (đào tiền ảo, đọc kho mật khẩu trình duyệt, móc bàn phím, tắt Defender, tải rồi chạy);
  - thư viện có lỗ hổng: đọc lockfile Rust, npm, pnpm, yarn, Python, Go và tra OSV.dev; chỉ gửi tên và phiên bản thư viện;
  - giấy phép không khớp manifest.

  Bí mật trong báo cáo được che.
- **Duyệt app**:
  - phiên bản kèm mã nguồn qua trang app, `[source]` trong `f-app.toml`, `PUT /v1/dev/versions/{id}/source` hoặc `f-dev publish --source`;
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

- **Mentor** (https://github.com/katD2707/agent-mentor-maximum-experience), ứng dụng học tập cho học sinh từ lớp 1 tới đại học và cho giáo viên. Mentor vào Store và V-Launcher dưới hai dạng:
  - app web (mọi máy, kể cả V-Launcher di động);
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
  - `feco-tuf publish --web-url` chỉ nhận `https://`, hoặc `http://localhost` và `http://127.0.0.1`.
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

- ThesisAI (luyện bảo vệ đồ án tốt nghiệp với hội đồng AI) có trong Store và V-Launcher dưới dạng app web, kèm logo của ThesisAI.
- `integrations/thesisai/`: bản vá "Đăng nhập bằng V-Eco" cho hai repo ThesisAI.
  - Backend: Authlib, cột `feco_subject`.
  - Frontend: trang `/auth/feco` và nút đăng nhập.
  - Kèm hướng dẫn chạy cùng V-Eco và ghi nguồn gốc.
- `scripts/dev-apps.sh thesisai`: client OAuth, gói app web, danh mục; in biến môi trường cho backend ThesisAI.

### Sửa lỗi

- `scripts/dev-apps.sh`: trường `icon_file` trong tệp danh mục mất dấu nháy (JSON hỏng) khi app có logo.

### Ghi chú nâng cấp

- Migration `0017_web_apps.sql` chạy tự động khi máy chủ khởi động.
- Cổng nhà phát triển chưa nhận app web; app web được đưa vào bằng `feco-tuf` và `feco-catalog` (QUESTIONS.md 93).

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
  - sổ cái ghi kép, số dư không âm, idempotent; lệnh `feco-catalog wallet-check` kiểm sổ cái;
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
  - logo app được ký trong metadata TUF (`feco-tuf publish --icon`, `feco-tuf set-icon`) và hiện trong launcher và Store (`/store/{id}/icon.png`);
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
  - **Lập trình viên**: vào được Cổng nhà phát triển và dùng `f-dev`;
  - **Quản trị viên**: bảng quản trị với 5 vai trò con như trước, và mọi quyền của Lập trình viên.
- Trang **Phân quyền người dùng** (`/admin/members`, Quản trị hệ thống):
  - đổi vai trò theo email, bắt buộc lý do, ghi nhật ký kiểm toán;
  - không tự đổi vai trò của mình, luôn còn ít nhất một Quản trị hệ thống;
  - duyệt hoặc từ chối yêu cầu quyền Lập trình viên.
- Cổng nhà phát triển:
  - người chưa có quyền thấy trang "Cần quyền Lập trình viên" và gửi được yêu cầu;
  - token `f-dev` của người bị thu hồi quyền bị từ chối ngay (`developer_role_required`);
  - thành viên nhà phát triển có từ trước được cấp sẵn quyền.
- V-Launcher hiện vai trò ở thanh bên, có lối tắt "Cổng nhà phát triển" và "Bảng quản trị".
- `feco-catalog role-set`, `role-requests`, `role-decide`.

### V-Launcher

- Tên phong cách đổi sang tên phổ thông: Giấy da, Bích họa, Trời sao, Hồ sen, Lập thể, Hoa huệ,
  Phố cổ, Sơn mài. Cài đặt của bản 1.2 vẫn đọc đúng.
- Demo App không còn trong kho ứng dụng: `feco-tuf remove` gỡ app khỏi danh mục mà không thu hồi,
  `scripts/dev-launcher.sh remove-demo` dọn môi trường dev cũ.

### Thanh toán và thông báo

- Thông báo và email theo ngôn ngữ người dùng:
  - sửa lỗi đọc nhầm trait `language` thay vì `locale`, khiến mọi người dùng chỉ nhận tiếng Việt;
  - thông báo đơn hàng, thanh toán, hoàn tiền và email hóa đơn có bản tiếng Anh;
  - email kiểm duyệt gửi nhà phát triển có đủ phần tiếng Anh.
- Thông báo thanh toán và hoàn tiền giờ cũng hiện trong trung tâm thông báo (web và V-Launcher).
- `feco-catalog payments-check` kiểm khóa ZaloPay, VNPAY, MoMo và tài khoản MISA bằng truy vấn vô hại.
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
- `f-dev pack` đóng gói và kiểm tra trước khi nộp. Gói của app có `source` phải kèm giấy phép gốc.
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

Bản 1.0 đầu tiên của V-Eco: nền tảng tài khoản, đăng nhập một lần, Store và V-Launcher để
cài và mở các app con, cổng nhà phát triển kèm kiểm duyệt, V-SDK, V-Builder, đơn xây app theo yêu
cầu, thanh toán, bảng quản trị và thông báo.

### Tích hợp app con

- **V-Launcher** (Windows, macOS, Linux): đăng nhập PKCE, đồng bộ danh mục qua TUF, cài và cập
  nhật nguyên tử, quay lại bản trước, gỡ app, chặn bản bị thu hồi, mở app bằng mã khởi chạy
  dùng một lần, API cục bộ để app xin mã mới, app riêng tư, trung tâm thông báo.
- **V-SDK** cho Rust, C (ABI ổn định, phiên bản 1), Python và TypeScript/Node.js: phiên từ
  launcher hoặc đăng nhập trình duyệt, tự làm mới token, `/v1/me`, `/v1/entitlements`, báo lỗi khi
  chạy, kiểm chữ ký webhook. App dùng thư viện OIDC chuẩn cũng tích hợp được.
- **Cổng nhà phát triển** và CLI `f-dev`: manifest `f-app.toml` có trình kiểm tra, nộp gói, kiểm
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
- V-Builder: tạo app từ mô tả hoặc OpenSpec, bộ giám sát chống treo, clean room, nộp lên Store.
- Đơn xây app theo yêu cầu: báo giá theo mốc, bàn giao dưới dạng app riêng tư, nghiệm thu, tranh
  chấp, hủy đơn.
- Thanh toán qua ZaloPay, VNPAY, MoMo (sandbox), hoàn tiền có hai người duyệt, đối soát, hóa đơn
  (bản nháp, hoặc MISA meInvoice khi cấu hình).
- Bảng quản trị 5 vai trò, bắt buộc passkey; thông báo qua email, web và launcher.
- Gói phát hành kèm `THIRD_PARTY_NOTICES` và SBOM CycloneDX cho từng sản phẩm.

### Sửa lỗi trong đợt kiểm tra 1.0

- Mở app từ launcher không còn đòi đồng ý lại mỗi lần khi người dùng đã bỏ qua một scope tùy chọn.
- feco-server gọi được các dịch vụ HTTPS bên ngoài (cổng thanh toán, hóa đơn) khi chạy thật.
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
