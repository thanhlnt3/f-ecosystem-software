# Spec Delta

## Purpose

Bảng quản trị có hàng "Chờ phát hành" để người duyệt phát hành phiên bản đã duyệt tới mọi người dùng.

## ADDED Requirements

### Requirement: Phát hành phiên bản
Trang `/admin/reviews` SHALL có hàng "Chờ phát hành" liệt kê phiên bản đã duyệt nhưng chưa phát hành, sắp theo thời gian chờ. Mỗi dòng hiện:
- app, phiên bản, nhà phát triển;
- nguồn (nộp tay, hay release kèm commit);
- tóm tắt kiểm tra tự động và đường dẫn tới báo cáo quét.

Người duyệt app SHALL phát hành một phiên bản từ hàng này bằng một nút, không chọn kênh hay phần trăm. Phiên bản được phát hành MUST hiện với mọi người dùng nền tảng: trên Store, và là bản cập nhật cho mọi launcher đang cài app, trong thời gian lan truyền của danh mục (5 phút).

Người duyệt MUST không phát hành được app của tài khoản nhà phát triển mà mình là thành viên. Mỗi lần phát hành MUST ghi nhật ký kiểm toán (người làm, phiên bản). Nhà phát triển SHALL nhận email khi phiên bản được phát hành.

Các vai trò quản trị khác MUST không thấy nút Phát hành, và lời gọi trực tiếp MUST bị từ chối với mã 403.

#### Scenario: Phát hành từ hàng chờ
- **GIVEN** SoundLab 1.2.0 đang phát hành và 1.3.0 ở hàng "Chờ phát hành"
- **WHEN** người duyệt bấm Phát hành SoundLab 1.3.0
- **THEN** 1.3.0 rời khỏi hàng chờ, nhật ký kiểm toán có dòng `release` của người duyệt, và nhà phát triển nhận email
- **AND** trang Store hiện 1.3.0 với mọi người dùng, và mọi launcher đang có SoundLab đều nhận bản cập nhật 1.3.0

#### Scenario: Tự phát hành app của mình
- **GIVEN** người duyệt là thành viên tài khoản nhà phát triển của SoundLab
- **WHEN** người đó bấm Phát hành SoundLab 1.3.0
- **THEN** nền tảng từ chối và báo cần người duyệt khác

#### Scenario: Vai trò Hỗ trợ
- **WHEN** tài khoản có vai trò Hỗ trợ gọi API phát hành
- **THEN** lời gọi bị từ chối với mã 403

### Requirement: Quay lại phiên bản trước
Khi một phiên bản đã phát hành có lỗi, người duyệt app SHALL quay app về một phiên bản đã phát hành trước đó. Trang app trong bảng quản trị có:
- nút "Quay lại bản trước";
- nút "Quay lại phiên bản…" để chọn một phiên bản cụ thể.

Chỉ chọn được phiên bản đã từng phát hành, chưa bị thu hồi, và nhỏ hơn bản hiện tại. Quyết định MUST kèm lý do. Hộp xác nhận SHALL nêu các phiên bản sẽ bị rút, và các nền tảng mà phiên bản đích không có gói.

Sau khi quay lại:
- mọi phiên bản lớn hơn phiên bản đích MUST chuyển sang trạng thái "Đã rút": ẩn khỏi Store và không còn được đề xuất cho launcher;
- phiên bản đích SHALL là bản hiện hành trên Store và là bản launcher nhận, trong thời gian lan truyền của danh mục (5 phút);
- gói của phiên bản đích SHALL được dùng lại từ kho phân phối, không cần nộp hay ký lại;
- phiên bản đã rút MUST không bị thu hồi: người dùng vẫn mở được cho tới khi launcher chuyển về phiên bản đích.

Người duyệt MUST không quay lại được app của tài khoản nhà phát triển mà mình là thành viên. Mỗi lần quay lại MUST ghi nhật ký kiểm toán (người làm, từ phiên bản, về phiên bản, lý do). Nhà phát triển SHALL nhận email nêu lý do. Phiên bản đã rút MUST không phát hành lại được; nhà phát triển sửa lỗi bằng một phiên bản mới, lớn hơn mọi phiên bản đã có, kể cả bản đã rút.

#### Scenario: Quay lại bản trước
- **GIVEN** SoundLab 1.2.0 rồi 1.3.0 đã phát hành, và 1.3.0 lỗi khi mở
- **WHEN** người duyệt bấm "Quay lại bản trước", nhập lý do "1.3.0 lỗi khi mở" và xác nhận
- **THEN** 1.3.0 ở trạng thái "Đã rút", Store hiện 1.2.0, `/v1/catalog/soundlab/update` trả 1.2.0
- **AND** nhà phát triển nhận email kèm lý do, nhật ký kiểm toán có dòng `rollback`

#### Scenario: Quay lại một phiên bản cụ thể
- **GIVEN** SoundLab 1.1.0, 1.2.0, 1.3.0 đã phát hành
- **WHEN** người duyệt chọn "Quay lại phiên bản…" 1.1.0 và xác nhận
- **THEN** cả 1.2.0 lẫn 1.3.0 ở trạng thái "Đã rút", và 1.1.0 là bản hiện hành

#### Scenario: Không chọn được bản đã thu hồi
- **GIVEN** SoundLab 1.2.0 đã bị thu hồi khẩn cấp
- **WHEN** người duyệt mở "Quay lại phiên bản…"
- **THEN** 1.2.0 không có trong danh sách chọn

#### Scenario: Bản mới sau khi quay lại
- **GIVEN** SoundLab 1.3.0 đã rút, 1.2.0 là bản hiện hành
- **WHEN** nhà phát triển tạo release `v1.3.0` lần nữa
- **THEN** không có phiên bản nào được tạo, và nhà phát triển được báo phiên bản phải lớn hơn 1.3.0

### Requirement: Kiểm tra repo ngay
Trang app trong bảng quản trị SHALL hiện liên kết repo của app (nhà cung cấp, repo, nhánh đích, trạng thái, commit và release đã xử lý gần nhất, thời điểm hỏi gần nhất, lỗi gần nhất) và nút "Kiểm tra repo ngay". Nút hỏi repo ngay, không đợi lượt 15 phút, với cùng luồng như lần hỏi định kỳ. Mỗi liên kết MUST được hỏi theo cách này hay qua webhook tối đa một lần mỗi 30 giây. Liên kết đang tạm dừng hay cần token mới MUST không hiện nút, và lời gọi trực tiếp MUST bị từ chối. Chỉ người duyệt app của bảng quản trị SHALL dùng được nút; nhà phát triển và các vai trò quản trị khác MUST bị từ chối. Mỗi lần bấm MUST ghi nhật ký kiểm toán `repo.check`.

#### Scenario: Kiểm tra repo ngay
- **GIVEN** SoundLab liên kết repo, vừa có release `v1.4.0` và lượt hỏi kế tiếp còn 15 phút
- **WHEN** người duyệt bấm "Kiểm tra repo ngay" ở trang app quản trị
- **THEN** SoundLab 1.4.0 được tạo ngay, trang hiện release đã xử lý là `v1.4.0`, nhật ký kiểm toán có dòng `repo.check`

#### Scenario: Bấm liên tiếp
- **WHEN** người duyệt bấm "Kiểm tra repo ngay" hai lần trong 30 giây
- **THEN** lần thứ hai bị từ chối với mã 429 và repo không bị hỏi thêm

#### Scenario: Không phải người duyệt
- **WHEN** nhà phát triển hay tài khoản vai trò Hỗ trợ gửi `POST /admin/apps/{app}/repo-check`
- **THEN** lời gọi bị từ chối với mã 403
