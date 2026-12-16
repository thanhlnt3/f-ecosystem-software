## MODIFIED Requirements

### Requirement: App web BinhAI Office
V-Store SHALL có app web BinhAI Office. Gói app chỉ chứa thông tin app và địa chỉ web; ứng dụng chạy trong trình duyệt. Bản được phục vụ MUST được V-Eco dựng từ mã nguồn tại commit đã quét, với thư viện cài theo lockfile và không chạy script cài đặt của thư viện, khi đưa vào kho (`scripts/dev-apps.sh binhai`). Commit đó MUST được quét lại mỗi khi CI chạy và mỗi tuần.

#### Scenario: Mở BinhAI Office
- **GIVEN** BinhAI Office đã được đưa vào kho
- **WHEN** người dùng mở trang BinhAI Office trên V-Store
- **THEN** trang có nút "Mở ứng dụng web" trỏ tới địa chỉ của app

#### Scenario: Bản dựng sẵn khác mã nguồn
- **GIVEN** `app/dist` của tác giả khác bản V-Eco tự dựng từ mã nguồn
- **WHEN** `scripts/dev-apps.sh binhai` chạy `integrations/binhai-office/build.sh --verify-dist`
- **THEN** script thất bại, liệt kê các tệp khác nhau và không ký gói vào kho

### Requirement: Gói desktop bên ngoài ghim theo mã băm
Khi V-Eco dùng nguyên gói desktop do tác giả một app bên ngoài dựng, V-Eco SHALL ghim phiên bản, commit mã nguồn và SHA-256 của gói. Trước khi đưa gói vào kho, V-Eco MUST quét mã nguồn ở đúng commit đó, MUST so SHA-256 của tệp tải về với giá trị đã ghim, và MUST từ chối gói có đường dẫn tuyệt đối hoặc `..`. Bản phát hành V-Eco MUST không đính kèm gói đó.

#### Scenario: Gói khớp mã băm
- **GIVEN** `DESKTOP_PACKAGE` của Mentor ghim gói 0.2.4 và SHA-256 của nó
- **WHEN** chủ dự án chạy `fetch-desktop.sh` trước khi đưa gói vào kho
- **THEN** mã nguồn ở commit của tag được quét, gói được tải và kiểm, rồi giữ nguyên để ký vào kho

#### Scenario: Gói bị thay
- **GIVEN** tệp tải về có SHA-256 khác giá trị đã ghim
- **WHEN** `fetch-desktop.sh` chạy
- **THEN** script xóa tệp, báo mã băm không khớp và thoát lỗi; gói không được đưa vào kho
