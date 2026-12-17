# Spec Delta

## Purpose

Nhà phát triển nộp app một lần qua hộp thoại có liên kết repo. Nền tảng tự theo dõi nhánh đích, tự lấy mã nguồn và tệp app của bản mới, rồi chạy lại luồng kiểm tra.

## ADDED Requirements

### Requirement: Hộp thoại nộp app
Trang `/developer` SHALL có nút "Nộp app" mở hộp thoại gồm các trường:
- URL repo (bắt buộc);
- token chỉ đọc (tùy chọn);
- nhánh đích (bắt buộc, ví dụ `releases`);
- mẫu tên tệp release (bắt buộc với GitHub và GitLab);
- tệp app cho mỗi nền tảng khai trong manifest (bắt buộc);
- tên app và mô tả (bắt buộc).

#### Scenario: Thiếu gói cho một nền tảng
- **GIVEN** manifest khai `windows-x64` và `linux-x64`
- **WHEN** nhà phát triển chỉ đính kèm gói `windows-x64`
- **THEN** hộp thoại báo thiếu gói `linux-x64`

### Requirement: Xử lý khi nộp app
Khi nộp qua hộp thoại nộp app, nền tảng SHALL:
1. kiểm tra repo và nhánh đọc được;
2. đọc `f-app.toml` ở gốc repo tại commit mới nhất của nhánh đích;
3. tạo app, liên kết repo và phiên bản đầu;
4. lưu tệp app và gửi phiên bản đi kiểm duyệt.

Tên và mô tả trong hộp thoại SHALL là tên và mô tả hiện trên Store; tên trong manifest MUST trùng tên trong hộp thoại, nếu không việc nộp bị từ chối.

#### Scenario: Nộp lần đầu thành công
- **GIVEN** repo GitHub công khai có nhánh `releases` chứa `f-app.toml` hợp lệ, phiên bản 1.0.0, nền tảng `windows-x64`
- **WHEN** nhà phát triển điền hộp thoại, đính kèm gói `windows-x64` và bấm Nộp
- **THEN** app và phiên bản 1.0.0 được tạo ở trạng thái "Chờ duyệt"
- **AND** liên kết repo lưu commit đầu nhánh `releases` làm commit đã xử lý

### Requirement: Báo lỗi khi nộp app
Mọi lỗi khi nộp qua hộp thoại nộp app MUST được báo ngay trong hộp thoại, nêu rõ trường sai, và MUST không để lại app hay phiên bản dở dang.

#### Scenario: Nhánh không tồn tại
- **WHEN** nhà phát triển nhập nhánh đích `release` mà repo chỉ có `releases`
- **THEN** hộp thoại báo "Không tìm thấy nhánh release trong repo" và không có app nào được tạo

#### Scenario: Thiếu manifest
- **WHEN** nhánh đích không có `f-app.toml` ở gốc
- **THEN** hộp thoại báo "Không tìm thấy f-app.toml ở gốc nhánh releases" và không có app nào được tạo

### Requirement: Quyền mở hộp thoại nộp app
Hộp thoại nộp app MUST chỉ mở được với người có vai trò Chủ sở hữu, Quản trị hoặc Phát triển của tài khoản nhà phát triển đã chấp nhận thỏa thuận.

#### Scenario: Tài khoản chưa chấp nhận thỏa thuận
- **GIVEN** tài khoản nhà phát triển chưa chấp nhận thỏa thuận
- **WHEN** người có vai trò Chủ sở hữu của tài khoản đó tìm cách mở hộp thoại nộp app
- **THEN** hộp thoại không mở và không có app nào được tạo

### Requirement: Nhà cung cấp repo
Nền tảng SHALL nhận URL repo HTTPS của:
- GitHub (`https://github.com/<chủ>/<repo>`);
- GitLab, gồm `gitlab.com` và máy chủ GitLab tự cài (`https://<máy>/<nhóm>/.../<repo>`);
- Azure DevOps (`https://dev.azure.com/<tổ chức>/<dự án>/_git/<repo>`).

URL khác, URL SSH và URL `http://` MUST bị từ chối. Máy chủ GitLab tự cài MUST phân giải tới địa chỉ IP công cộng; địa chỉ nội bộ, loopback và link-local MUST bị từ chối khi nộp và mỗi lần truy cập.

#### Scenario: URL nội bộ bị chặn
- **WHEN** nhà phát triển nhập `https://gitlab.internal.local/a/b` phân giải tới `10.0.0.5`
- **THEN** hộp thoại báo URL repo phải trỏ tới máy chủ công cộng

#### Scenario: URL SSH
- **WHEN** nhà phát triển nhập `git@github.com:acme/app.git`
- **THEN** hộp thoại báo chỉ nhận URL HTTPS

### Requirement: Token repo riêng tư
Token chỉ đọc SHALL được mã hóa khi lưu và MUST không bao giờ hiện lại trên giao diện, trong API, email, nhật ký hay báo cáo. Token MUST chỉ được gửi tới máy chủ của chính repo đó. Nhà phát triển SHALL thay hoặc xóa được token. Khi nhà cung cấp trả 401 hoặc 403, nền tảng SHALL tạm dừng theo dõi liên kết và báo nhà phát triển cập nhật token.

#### Scenario: Repo riêng tư
- **GIVEN** repo GitLab riêng tư và token có quyền `read_repository`
- **WHEN** nhà phát triển nộp app kèm token
- **THEN** việc nộp thành công và trang app hiện "Token: đã lưu", không hiện token

#### Scenario: Token hết hạn
- **GIVEN** token của liên kết bị thu hồi
- **WHEN** lần hỏi định kỳ nhận HTTP 401
- **THEN** liên kết chuyển "Cần cập nhật token", nhà phát triển nhận thông báo, và không có lần hỏi nào nữa cho tới khi token được thay

### Requirement: Theo dõi nhánh đích
Nền tảng SHALL hỏi nhà cung cấp về đầu nhánh đích và danh sách release ít nhất 15 phút một lần cho mỗi liên kết đang hoạt động. Mỗi liên kết SHALL có địa chỉ webhook và khóa riêng. Webhook hợp lệ SHALL kích hoạt việc hỏi trong vòng 1 phút. Nền tảng MUST không tin nội dung webhook: nó chỉ kích hoạt việc hỏi lại qua API. Webhook sai chữ ký MUST bị từ chối với HTTP 401.

Hai lần xử lý cùng một liên kết MUST không chạy đồng thời. Một commit hoặc release MUST chỉ được xử lý một lần.

#### Scenario: Hỏi định kỳ phát hiện commit mới
- **GIVEN** liên kết đã xử lý commit `a1…`
- **WHEN** nhánh đích có commit `b2…` và tới lần hỏi định kỳ
- **THEN** commit `b2…` được xử lý đúng một lần

#### Scenario: Webhook kích hoạt ngay
- **WHEN** GitHub gửi sự kiện `push` có `X-Hub-Signature-256` đúng
- **THEN** liên kết được hỏi lại trong vòng 1 phút

#### Scenario: Webhook giả
- **WHEN** có yêu cầu tới địa chỉ webhook với chữ ký sai
- **THEN** máy chủ trả 401 và không hỏi lại repo

### Requirement: Bản mới từ release
Release mới SHALL tạo một phiên bản mới khi đủ các điều kiện:
- tag trỏ tới commit thuộc lịch sử nhánh đích;
- `f-app.toml` tại commit đó có phiên bản lớn hơn mọi phiên bản đã có của app;
- tên tag là phiên bản đó, có thể kèm tiền tố `v`.

Release không đủ điều kiện, hoặc thiếu tệp cho một nền tảng, MUST không tạo phiên bản; nhà phát triển SHALL được báo lý do.

#### Scenario: Phiên bản không tăng
- **GIVEN** đã có 1.3.0
- **WHEN** release `v1.2.9` được tạo
- **THEN** không có phiên bản nào được tạo, và nhà phát triển được báo phiên bản phải lớn hơn 1.3.0

#### Scenario: Thiếu tệp release
- **WHEN** release `v1.4.0` không có tệp khớp `soundlab-1.4.0-windows-x64.zip`
- **THEN** không có phiên bản nào được tạo, và nhà phát triển được báo tên tệp còn thiếu

### Requirement: Lấy tệp và mã nguồn của bản mới từ release
Khi release mới tạo phiên bản mới, với mỗi nền tảng trong manifest, nền tảng SHALL tải tệp đính kèm release khớp mẫu tên tệp (`{app}`, `{version}`, `{platform}` được thay). Mã nguồn SHALL được lấy tại commit của tag. Phiên bản SHALL qua đúng luồng kiểm tra tự động như phiên bản nộp tay.

#### Scenario: Release mới qua kiểm tra
- **GIVEN** SoundLab 1.2.0 đã phát hành, liên kết theo dõi nhánh `releases`, mẫu `{app}-{version}-{platform}.zip`
- **WHEN** nhà phát triển tạo release `v1.3.0` trên commit đầu `releases`, đính kèm `soundlab-1.3.0-windows-x64.zip`
- **THEN** phiên bản 1.3.0 được tạo và gửi duyệt mà nhà phát triển không phải làm gì thêm

### Requirement: Bản mới từ tag trên Azure DevOps
Với Azure DevOps (không có release), tag mới trên nhánh đích SHALL tạo phiên bản nháp và báo nhà phát triển tải tệp app lên. Phiên bản chỉ được gửi duyệt khi đủ tệp.

#### Scenario: Tag mới trên Azure DevOps
- **GIVEN** SoundLab liên kết repo Azure DevOps, theo dõi nhánh `releases`, và đã có 1.3.0
- **WHEN** tag `v1.4.0` mới được tạo trên nhánh `releases`
- **THEN** phiên bản nháp 1.4.0 được tạo và nhà phát triển được báo tải tệp app lên
- **AND** 1.4.0 chỉ được gửi duyệt khi đã có đủ tệp cho mọi nền tảng trong manifest

### Requirement: Quét sớm commit mới
Commit mới trên nhánh đích không kèm release SHALL được quét mã nguồn (như `source-scan`). Nền tảng MUST không tạo phiên bản và MUST không báo quản trị. Có phát hiện `critical` thì nhà phát triển SHALL được báo, kèm commit và luật vi phạm, không chép bí mật. Kết quả quét gần nhất SHALL hiện ở trang app của nhà phát triển.

#### Scenario: Bí mật lộ trong commit
- **WHEN** commit mới trên `releases` chứa khóa AWS và không có release
- **THEN** nhà phát triển nhận thông báo "Commit c3d4e5f trên releases có phát hiện nghiêm trọng" và không có phiên bản nào được tạo

### Requirement: Báo kết quả của bản mới
Phiên bản từ liên kết repo bị từ chối SHALL được báo cho nhà phát triển (email và thông báo trong ứng dụng), nêu app, phiên bản, điều khoản và cách sửa, như phiên bản nộp tay. Phiên bản qua kiểm tra tự động SHALL được báo cho quản trị nền tảng theo `app-review` "Báo quản trị phiên bản chờ phát hành".

#### Scenario: Bản mới bị từ chối
- **WHEN** phiên bản 1.3.0 tạo từ release bị từ chối vì mã nguồn có token GitHub thật
- **THEN** nhà phát triển nhận email "SoundLab 1.3.0 bị từ chối" nêu luật và tệp
- **AND** quản trị không nhận thông báo chờ phát hành

### Requirement: Quản lý liên kết repo
Trang app của nhà phát triển SHALL hiện:
- liên kết repo, nhánh đích, mẫu tên tệp;
- trạng thái (đang theo dõi, tạm dừng, cần cập nhật token);
- commit và release đã xử lý gần nhất, thời điểm hỏi gần nhất;
- địa chỉ webhook.

Chủ sở hữu và Quản trị SHALL sửa được nhánh, mẫu, token, tạm dừng hoặc tiếp tục theo dõi, và tạo lại khóa webhook. Khóa webhook MUST chỉ hiện một lần khi tạo. Đổi URL repo MUST không được phép; muốn đổi thì tạo liên kết mới.

#### Scenario: Tạm dừng theo dõi
- **WHEN** Chủ sở hữu bấm "Tạm dừng theo dõi"
- **THEN** các lần hỏi định kỳ bỏ qua liên kết, và webhook trả 202 mà không hỏi repo
