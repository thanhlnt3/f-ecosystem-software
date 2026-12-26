# Tasks

## 1. Thực hiện

- [x] 1.1 `FECO_LAUNCHER_BUILTIN_HYDRA` (build.rs, `config::Builtin`); scenario "Hydra đóng gói sẵn phải dùng HTTPS": test `config::tests::built_in_hydra_must_use_https`, `config::tests::dev_built_in_values_with_separate_hydra`
  - Xác minh (19/12/2026): `cargo test -p feco-launcher --lib config::` đạt 8/8; clippy `-D warnings` sạch.
- [x] 1.2 `publish-self` dựng bản release với cấu hình máy dev đóng gói sẵn; test `release_file_names::dev_publish_self_builds_with_dev_config`
  - Xác minh (19/12/2026): test đạt, `bash -n` sạch.
- [x] 1.3 Scenario "Bản tải từ web máy dev chạy được ngay": thu hồi `VietLauncher-1.26.0` trong kho dev, `publish-self 1.26.0-1`, tải từ `/download/auto`, giải nén, chạy không có biến `FECO_*` (chỉ thư mục dữ liệu riêng)
  - Xác minh (19/12/2026): tệp `VietLauncher-1.26.0-1-windows-x64.zip`; cửa sổ VietLauncher mở, không báo lỗi; thư mục dữ liệu có `tuf/root.json`, `targets.json`, `state.json` (đã đồng bộ kho qua máy chủ dev).
- [x] 1.4 README (VI/EN), CHANGELOG
  - Xác minh: `python -I scripts/check-docs-i18n.py` đạt.
- [x] 1.5 `openspec validate vietlauncher-dev-download --strict`
