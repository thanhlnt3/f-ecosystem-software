# Tasks

## 1. Bộ quét và duyệt app

- [x] 1.1 `osv::finding_severity`: OSV CRITICAL thành `critical`; xác minh bằng unit test và test với OSV giả, scenario "Lỗ hổng CRITICAL", "Thư viện có lỗ hổng"
  - Xác minh: `osv::tests::finding_severities` (CRITICAL/HIGH/MODERATE/LOW/không rõ; GHSA `critical` chữ thường; CVSS 9.8); `tests/scan.rs::critical_advisory_is_critical` (OSV giả: `next` 16.4.0 CRITICAL thành `critical` nhóm `vulnerability` có `[CRITICAL]`; lệnh thoát mã 2, cho phép theo `contains` mã GHSA thì thoát 0); `vulnerable_library_via_osv` vẫn qua.
- [x] 1.2 `source_scan::decide`: lỗ hổng thư viện `critical` chuyển duyệt tay, bí mật `critical` vẫn bị từ chối; xác minh bằng unit test, scenario "Lỗ hổng CRITICAL cần người duyệt", "Lỗ hổng thư viện CRITICAL không tự duyệt", "Bí mật lộ bị từ chối"
  - Xác minh: `source_scan::tests::critical_vulnerability_goes_to_manual_review` (1 lỗ hổng `critical`: duyệt tay "1 phát hiện cần xem", tóm tắt `critical` 1; thêm `high`: "2 phát hiện"; thêm bí mật `critical`: từ chối, lý do chỉ nêu bí mật); `decision_table` vẫn qua.

## 2. App tích hợp

- [x] 2.1 Quét lại mọi app tích hợp với mức mới; ghim thesisai-fe `5ef6f33` và sinh lại `thesisai-fe.patch`; cho phép `cross-spawn` GHSA-ghv9-86vm-4v8m theo mã (chủ dự án duyệt 09/12/2026); xác minh bằng `scripts/scan-integrations-all.sh`, scenario "App tích hợp có lỗ hổng CRITICAL"
  - Xác minh: với commit cũ `6718221` và chưa cho phép, lệnh thoát khác 0 (thesisai-fe critical 3; BinhAI Office critical 1). Sau khi ghim và cho phép: thoát 0; thesisai-fe critical 0 (đã cho phép 1), high 2; BinhAI Office critical 0 (đã cho phép 1), high 2; Mentor ×2, thesisai-be, VPdf không có `critical`. Bản vá mới áp được bằng `git apply` lên `5ef6f33` và trùng phần `src/` của bản vá cũ. Job CI `thesisai-fe` (`npm ci`, `next build`) và `integration-scan` chạy trên GitHub.

## 3. Tài liệu

- [x] 3.1 CHANGELOG, QUESTIONS.md (91, 109, 130, 142), `SCAN.md` và `NOTICE.md` của ThesisAI, `SCAN.md` của BinhAI Office, bảng mức trong design S1 của chat-and-source-scan
  - Xác minh: `openspec validate osv-critical-severity --strict`.
