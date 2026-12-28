# Tasks

## 1. Thực hiện

- [x] 1.1 `packaging/macos/` (`package.sh`, `Info.plist.in`, `entitlements.plist`, biểu tượng) dựng `VietLauncher.app`, DMG, zip
  - Xác minh (25/12/2026): dựng trên macOS 26.2 (M-series); `hdiutil verify`, `codesign --verify --strict --deep` đạt; `.app` trong DMG và zip giống hệt nhau; mở `.app` bằng `open` với thư mục dữ liệu riêng: cửa sổ hiện, đồng bộ được kho vietsoft-vm-dev.
- [x] 1.2 Tự cập nhật thay cả `.app`, bỏ qua gói không có `.app`; scenario "Thay cả gói .app": test trong `selfupdate.rs`; "Bỏ qua bản cập nhật không có .app": `app_bundle_ignores_updates_without_an_app_bundle`
  - Xác minh (25/12/2026): test đạt; với kho vietsoft-vm-dev, chạy từ `.app` không đề nghị 1.26.4 (gói chỉ có tệp chạy). Chưa thử tự cập nhật thật vì kho chưa có gói `.app` nào.
- [x] 1.3 App đóng kèm (`bundled.rs`, `apps.json`, `fetch-apps.py`, `--with-apps`); scenario "Cài app đóng kèm rồi cập nhật từ kho", "Gói đóng kèm bị sửa": `bundled_app_installs_from_the_app_bundle_and_updates_from_the_store`
  - Xác minh (25/12/2026): test đạt; cài cả 4 app từ DMG vừa dựng bằng thư viện của VietLauncher rồi mở: cả 4 hiện cửa sổ và còn chạy sau 15 giây. Quét commit của 4 bản phát hành bằng `veco-codescan`: critical 0, high 0 (VietMeet `8dc9151`, VietWord `9b0e6f4`, VietCalendar `2157273`, VietNotion `71973d5`).
- [x] 1.4 Pipeline (GitHub Actions, Azure) gọi `package.sh`; `publish-launcher.sh` ký zip có `.app` và DMG; scenario "Pipeline dựng DMG và zip cho macOS": `tests/macos_packaging.rs`, `scripts/test-publish-launcher.sh`; "DMG không phải bản cập nhật": `dmg_in_the_store_is_not_an_update`
  - Xác minh (25/12/2026): test đạt, `bash -n` sạch, YAML đọc được. Chưa chạy trên GitHub Actions, Azure Pipelines và máy ảo.
- [x] 1.5 Trang `/download` đưa DMG cho macOS (vi, en, fr, ja); scenario "Người dùng Mac tải DMG", "Bản mới hơn chỉ có zip": `download_web::tests::mac_downloads_the_dmg`
  - Xác minh (25/12/2026): test đạt. Chưa xem trên máy chủ thật.
- [x] 1.6 README, tài liệu triển khai (VI/EN), CHANGELOG, QUESTIONS 223 và 230
  - Xác minh: `python3 -I scripts/check-docs-i18n.py` đạt.

## 2. Còn mở

- [ ] 2.1 Cài và mở app đóng kèm qua giao diện với tài khoản thật (cần người dùng đăng nhập)
- [ ] 2.2 Ký Developer ID và notarize (cần tài khoản Apple Developer, QUESTIONS 230)
- [ ] 2.3 Mở đúng trang app từ web trên macOS: URL đến qua Apple Event, chưa xử lý (QUESTIONS 223)
