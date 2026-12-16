# Tasks

## 1. Tích hợp VietPDF

- [x] 1.1 `integrations/vietpdf/` (README ghim commit `8ede511`, `build.sh`, `NOTICE.md`, `scan-allow.toml`), `scripts/dev-apps.sh vietpdf`, logo; xác minh bằng `bash -n`, dựng gói và ký vào kho dev, scenario "Gói VietPDF đủ tệp", "Cửa hàng có VietPDF, không còn VPdf"
  - Xác minh (14/12/2026, Windows, hạ tầng chạy trực tiếp không Docker): `build.sh` với `VIETPDF_SRC` và `VIETPDF_EXE` (bản dựng dev của VietPDF) tạo gói 103 MB, 42 tệp, đủ tệp chạy và giấy phép; `dev-apps.sh vietpdf` ký `vietpdf-0.1.1-windows-x64.zip` vào kho TUF dev và ghi danh mục. VietLauncher dev hiện VietPDF trong Cửa hàng với logo, Viện QACI, nhóm Năng suất, mô tả, tính năng, nút Mã nguồn và Website.
  - Chưa làm: cài, mở, gỡ VietPDF bằng VietLauncher; dựng `--release` bằng `build.sh` (để job CI `vietpdf` làm).
  - Phát hiện khi thử: gói `0.1.0` đầu tiên rỗng (22 byte) vì `zip_dir` dùng Python của Windows không đọc được `~/.feco-dev-ext` khi tên thư mục người dùng có `'`; ký lại thành `0.1.1` với `FECO_EXT_DIR=D:/...`. README ghi cách tránh.
- [x] 1.2 Quét `scripts/scan-integration.sh Qaci-Vietsoft/VietPDF <commit>` và ghi `SCAN.md`; scenario "Quét trước khi tích hợp"
  - Xác minh (14/12/2026): lần đầu 1 critical (`secret.assignment`, mật khẩu mẫu trong test của VietPDF), đã ghi vào `scan-allow.toml` kèm lý do; quét lại critical 0, high 0, medium 9 (thư viện từ pdfcraft), mã thoát 0. Chưa rà tay `build.rs` và `cargo deny check licenses`.

## 2. Gỡ VPdf

- [x] 2.1 Xóa `integrations/vpdf/`; bỏ `vpdf` trong `dev-apps.sh`, `dev-launcher.sh`; job CI `vpdf` thay bằng `vietpdf`; `scan-integrations-all.sh` và hai workflow quét VietPDF; xác minh bằng `bash -n`, YAML hợp lệ, scenario "Quét hằng tuần có VietPDF"
  - Xác minh: `bash -n` qua cho `dev-apps.sh`, `scan-integrations-all.sh`; `ci.yml` và `integration-scan.yml` đọc được bằng YAML; không job nào phụ thuộc job `vpdf`; `scan-integrations-all.sh` đọc được `Qaci-Vietsoft/VietPDF 8ede511…` từ README.
  - Kho dev trên máy thử chưa từng có VPdf; `veco-catalog remove vpdf` báo "app không có hoặc đã bị gỡ". Máy dev khác đã có VPdf thì chạy `veco-tuf remove --app vpdf` và `veco-catalog remove vpdf`.
- [x] 2.2 Danh mục mẫu VietLauncher di động: VPdf → VietPDF; test di động đổi khóa `desktop-vpdf`, `update-vpdf`, `open-vpdf` sang `vietpdf`; scenario "Danh mục mẫu trên điện thoại"
  - Chưa chạy `flutter analyze` và `flutter test` (máy thử không có Flutter); chỉ đổi dữ liệu và khóa, không đổi logic.
- [x] 2.3 `licenses.rs`: mã app mẫu trong test chữ ký đổi `vpdf` → `vietpdf`
  - Chưa chạy lại test `veco-server`; chỉ đổi chuỗi trong cả dữ liệu và phép so sánh.

## 3. Tài liệu

- [x] 3.1 README hai thứ tiếng (bước 6, 18, mục cấu trúc), QUESTIONS.md (135, 136 hết hiệu lực; 167–169), CHANGELOG.md
