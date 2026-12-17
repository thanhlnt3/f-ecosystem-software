## ADDED Requirements

### Requirement: Trang bắt đầu của cổng nhà phát triển
Trang `/developer` SHALL cho thấy rõ hai cách đưa app lên V-Eco: liên kết repo Git, hoặc tự tải gói lên (trang app hay `v-dev`). Khi chưa có app, trang MUST trình bày hai cách này cạnh nhau, mỗi cách một nút, kèm liên kết tới hướng dẫn; trang MUST không hiện trường thiết lập đăng nhập (loại client, địa chỉ chuyển hướng) trước khi người dùng chọn tạo app. Tạo app desktop MUST không bắt buộc địa chỉ chuyển hướng. Mục token cho `v-dev` SHALL chỉ hiện khi đã có app, trong phần gập.

#### Scenario: Chưa có app
- **GIVEN** chủ sở hữu tài khoản nhà phát triển chưa có app nào
- **WHEN** mở `/developer`
- **THEN** trang có hai lựa chọn "Từ repo Git" (nút "Liên kết repo") và "Tự tải lên" (nút "Tạo app"), liên kết tới hướng dẫn, không có ô địa chỉ chuyển hướng hiện sẵn và không có mục token cho `v-dev`

#### Scenario: Tạo app desktop không nhập địa chỉ chuyển hướng
- **WHEN** nhà phát triển tạo app desktop "soundlab" chỉ với mã và tên
- **THEN** app được tạo với địa chỉ chuyển hướng `http://127.0.0.1/callback`, sửa được trên trang app

#### Scenario: App có máy chủ riêng vẫn cần địa chỉ chuyển hướng
- **WHEN** nhà phát triển tạo app loại máy chủ mà không nhập địa chỉ chuyển hướng
- **THEN** việc tạo bị từ chối với lỗi "Cần từ 1 đến 10 địa chỉ chuyển hướng."

#### Scenario: Đã có app
- **GIVEN** tài khoản đã có app SoundLab
- **WHEN** mở `/developer`
- **THEN** danh sách app đứng trước dòng "App mới" có hai nút "Liên kết repo" và "Tạo app", và mục "Công cụ dòng lệnh (v-dev)" ở dạng gập
