# Spec Delta

## Purpose

Cổng nhà phát triển: phát hành chuyển cho quản trị nền tảng. Không còn kênh, phát hành dần hay tạm dừng; bản được phát hành tới mọi người dùng.

## MODIFIED Requirements

### Requirement: Nhóm và vai trò
Tài khoản tổ chức SHALL mời được thành viên với vai trò Chủ sở hữu, Quản trị, Phát triển hoặc Chỉ xem. Chỉ Chủ sở hữu và Quản trị MUST sửa được liên kết repo, và chỉ Chủ sở hữu MUST xóa được app. Không vai trò nào của tài khoản nhà phát triển MUST phát hành được phiên bản; việc phát hành do quản trị nền tảng làm (`admin-console`, "Phát hành phiên bản"). Nhà phát triển SHALL thấy trạng thái và thời điểm phát hành của từng phiên bản trên trang app.

#### Scenario: Nhà phát triển gọi API phát hành
- **WHEN** Chủ sở hữu gửi `POST /developer/versions/{id}/release`
- **THEN** nền tảng trả 403 và báo việc phát hành do quản trị V-Eco thực hiện

## REMOVED Requirements

### Requirement: Kênh phát hành và phát hành dần
**Reason**: Chủ sở hữu dự án quyết định (07/12/2026) bỏ kênh `beta`, phát hành dần theo phần trăm và tạm dừng. Khi quản trị nền tảng phát hành, mọi người dùng đều thấy phiên bản mới.

**Migration**:
- Phiên bản đang phát hành dần dưới 100% được nâng lên 100% kênh `stable` khi triển khai.
- Phiên bản đang tạm dừng giữ nguyên cho tới khi quản trị phát hành lại hoặc gỡ.
- Muốn dừng một bản có vấn đề thì dùng "Gỡ khẩn cấp" (`app-review`).
