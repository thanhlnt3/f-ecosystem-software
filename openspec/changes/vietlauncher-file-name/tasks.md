# Tasks

## 1. Thực hiện

- [x] 1.1 Pipeline desktop đóng gói `VietLauncher-<phiên bản>-<nền tảng>.zip` (Windows, macOS, Linux); `scripts/dev-launcher.sh publish-self` ký tên mới; scenario "Gói phát hành mang tên VietLauncher": test `clients/feco-launcher/tests/release_file_names.rs`
  - Xác minh (19/12/2026): `cargo test -p feco-launcher --test release_file_names` đạt 3/3.
- [x] 1.2 `deploy/publish-launcher.sh` ký bằng tên mới, nhận cả tệp `f-launcher-…` của bản dựng trước; scenario "Bản dựng trước vẫn ký bằng tên mới": test `release_file_names::server_publish_signs_under_vietlauncher_name` và `bash -n`
  - Xác minh (19/12/2026): test đạt, `bash -n` sạch. Chưa chạy trên máy ảo (cần Blob và kho TUF thật).
- [x] 1.3 Scenario "Tải bản mới nhất mang tên VietLauncher": test `download_web::tests::auto_download_is_newest_vietlauncher_file`; ký VietLauncher 1.26.0 vào kho dev và tải thử `/download/auto`
  - Xác minh (19/12/2026): `cargo test -p feco-server --lib -- download_web tuf_files` đạt 18/18; `publish-self` ký `VietLauncher-1.26.0-windows-x64.zip` vào `.dev/tuf/repo`; `/download/auto` (Windows) trỏ tới tệp này, `Content-Disposition: attachment; filename="VietLauncher-1.26.0-windows-x64.zip"`.
- [x] 1.4 Tài liệu triển khai, README (VI/EN), CHANGELOG
  - Xác minh: `python -I scripts/check-docs-i18n.py` đạt.
- [x] 1.5 `openspec validate vietlauncher-file-name --strict`
  - Xác minh: hợp lệ; `openspec validate --all --strict` 58/58.
