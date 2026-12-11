# Design

## G1. Gỡ khỏi kho dev

Mỗi app trong `thesisai`, `f-notes`, `f-timer`, `kibi`, `bottom`, `eframe-template`:

1. `veco-tuf remove --app <id>`: bỏ mọi target của app khỏi metadata TUF đã ký (không thu hồi). Launcher không còn thấy app trong Cửa hàng; bản đã cài vẫn mở được.
2. `veco-catalog remove <id> "<lý do>"`: gỡ app khỏi danh mục V-Store, ghi nhật ký kiểm toán.
3. Xóa `.dev/catalog-<id>.json`. Xóa client OAuth của app trong Hydra và tệp `.dev/<id>-client-id`, `.dev/thesisai-client-secret`.

Giống `scripts/dev-launcher.sh remove-demo`. Không cần lệnh mới.

## G2. Mã nguồn

| Phần | Xử lý |
|---|---|
| `integrations/thesisai/` | Xóa |
| `examples/apps/` | Xóa; bỏ ba member trong `Cargo.toml` |
| Logo sáu app | Xóa. Ba test dùng `kibi-128.png` làm ảnh mẫu chuyển sang `f-launcher-128.png` |
| `dev-apps.sh` | Bỏ `samples`, `opensource`, `icons`, `thesisai`, `all` |
| `dev-launcher.sh` | Bỏ `publish`, `revoke` (diễn tập trên Ghi chú). Thử tự cập nhật vẫn dùng `publish-self` |
| CI | Bỏ job `thesisai-fe`. `scan-integrations-all.sh` quét Mentor (hai commit), BinhAI Office, VPdf |
| Danh mục mẫu di động | ThesisAI → BinhAI Office (`web`), kibi → VPdf (`windows-x64`), giữ Sổ tay Pro (app web trả phí) |

## G3. Tên app trong scenario cũ

Các scenario của launcher-sidebar-and-web-apps, improve-launcher-experience và mobile-launcher dùng ThesisAI, Ghi chú, kibi, bottom làm ví dụ cho tính năng chung: app web, tìm kiếm, app terminal, trang chi tiết. Các tính năng đó vẫn còn, nên các scenario giữ nguyên. Test tương ứng vẫn dùng các tên đó làm dữ liệu giả, không đưa app nào vào kho.

Riêng yêu cầu "Quét lại app tích hợp định kỳ" của dependency-rescan nêu đích danh app được quét, nên được sửa.

## G4. Dựng lại

Dựng bản release trên máy dev, chung `CARGO_TARGET_DIR=C:/t/feco-test`, rồi chép sang `C:\t\feco-run`:

- **Máy tính**: `feco-launcher`, `f-builder` (workspace riêng `clients/f-builder`).
- **Web**: `veco-server` (giao diện web nằm trong máy chủ) và `veco-catalog`.
- **Di động**: `flutter build web`. Máy dev không có Android SDK, Xcode nên APK, iOS do `release.yml` dựng.
