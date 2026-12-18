## ADDED Requirements

### Requirement: Logo đã thiết kế giữ khi ra mắt
Phần mềm sắp ra mắt có logo đã thiết kế MUST vẫn có logo đó sau khi ra mắt: `app.json` không có `icon_file` thì máy chủ MUST dùng logo PNG đã thiết kế làm logo của app. Trang và thẻ Store MUST ưu tiên logo SVG đã thiết kế, rồi logo PNG, cuối cùng mới là chữ cái đầu.

#### Scenario: Ra mắt không kèm logo
- **GIVEN** VietWord ở trạng thái sắp ra mắt, có logo đã thiết kế
- **WHEN** quản trị viên ra mắt VietWord với `app.json` không có `icon_file`
- **THEN** VietWord có logo PNG đã thiết kế, và trang `/store/vietword` hiện logo SVG đã thiết kế thay cho chữ cái đầu

### Requirement: Sửa thông tin app từng phần
Với app đã có trong danh mục, `veco-catalog add-app` MUST chỉ đổi các trường có trong tệp và không rỗng; trường không có trong tệp hoặc là chuỗi rỗng MUST giữ giá trị đang có. App chưa có thì ghi như trước.

#### Scenario: Chỉ đổi mô tả
- **GIVEN** VietMail đã lên kệ, có tên, mô tả ngắn, danh mục và giá
- **WHEN** quản trị viên chạy `add-app` với tệp chỉ có `id` và `description`
- **THEN** mô tả của VietMail đổi, còn tên, mô tả ngắn, danh mục, giá, giấy phép và ảnh giữ nguyên

### Requirement: Phần đầu trang chi tiết app giống trang sắp ra mắt
Phần đầu trang chi tiết `/store/<id>` SHALL dùng cùng khung với trang giới thiệu phần mềm sắp ra mắt, với màu đã thiết kế của app nếu có. Trang MUST chỉ có một nút cài (ở khung cài đặt), không lặp ở phần đầu.

#### Scenario: Phần đầu trang chi tiết
- **GIVEN** VietWord đã ra mắt, có màu và logo đã thiết kế
- **WHEN** khách mở `/store/vietword`
- **THEN** phần đầu trang có logo lớn theo màu của app, tên, câu giới thiệu, nhà phát triển và đánh giá, đoạn giới thiệu và ghi chú bản phát hành được ký số và quét bảo mật; nút "Mở trong VietLauncher" chỉ có ở khung cài đặt

### Requirement: Nội dung trang chi tiết app giống trang sắp ra mắt
Trang chi tiết `/store/<id>` SHALL hiện ảnh chụp màn hình bằng cùng khu ảnh với trang giới thiệu phần mềm sắp ra mắt (tối đa 3 ảnh mỗi trang, chọn ảnh để phóng to, chú thích ảnh). Mô tả viết theo quy ước dòng `## Tên nhóm` và `- Tính năng: mô tả` SHALL hiện thành danh sách tính năng theo nhóm, không hiện ký hiệu quy ước; mô tả không có dòng tính năng nào hiện thành đoạn văn như trước.

#### Scenario: VietWord sau khi ra mắt
- **GIVEN** VietWord đã ra mắt, có 3 ảnh và mô tả theo quy ước tính năng
- **WHEN** khách mở `/store/vietword` và chọn ảnh thứ hai
- **THEN** trang hiện danh sách tính năng (không có ký hiệu `##` hay `-` đầu dòng), ảnh mở phóng to ghi "2 / 3"
