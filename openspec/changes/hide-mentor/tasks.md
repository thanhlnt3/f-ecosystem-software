# Tasks

## 1. Thực hiện

- [x] 1.1 `DEFAULT_HIDDEN_APPS` thêm `mentor`; bản mẫu của app di động ẩn `mentor`; xác minh bằng test của `feco-config`, `flutter test`
  - Xác minh (17/12/2026): `feco-config` 32 test (`local_ai_and_binhai_are_hidden_by_default` kiểm danh sách `binhai-office`, `mentor`); `feco-server --lib` 211 test; `flutter test` 36 test, `flutter analyze` không lỗi.
- [x] 1.2 README hai thứ tiếng, CHANGELOG, QUESTIONS.md 220; xác minh bằng `scripts/check-docs-i18n.py` và `openspec validate hide-mentor --strict`
  - Xác minh (17/12/2026): `check-docs-i18n.py` đủ 8 cặp; `openspec validate hide-mentor --strict` hợp lệ.
- [x] 1.3 Dựng lại máy chủ, chép vào `C:\t\feco-run`, khởi động lại máy chủ dev; kiểm `/v1/catalog` và `/store/mentor`
  - Xác minh (17/12/2026): máy chủ dev bản mới: `/v1/catalog` không có Mentor, `hidden_apps` = `binhai-office`, `mentor`, `veco-local-ai`, `veco-local-ai-*`; `/store/mentor` và `/v1/catalog/mentor` trả 404; `/store/vietpdf` trả 200.
