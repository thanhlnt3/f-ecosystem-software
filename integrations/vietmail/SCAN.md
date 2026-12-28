# Quét mã nguồn VietMail v0.2.1

Ngày 28/12/2026 (giờ Việt Nam), chạy `scripts/scan-integration.sh` với commit trong [DESKTOP_PACKAGE](DESKTOP_PACKAGE). Công cụ veco-codescan kiểm tra 522 tệp và tra OSV cho 656 thư viện.

- Một cảnh báo critical tại [ai.rs dòng 1359](https://github.com/Qaci-Vietsoft/VietMail/blob/b02b6cd41549c30f9c635f978e91c51c1670aee4/crates/ui-egui/src/ai.rs#L1359), cùng bài kiểm thử và cùng dòng như bản 0.2.0: chuỗi mẫu cố định để xác minh đầu ra Debug che khóa. [Ngoại lệ](scan-allow.toml) giới hạn theo tệp, luật và tên biến. Khi đổi commit cần kiểm tra lại vì bộ lọc này không giới hạn theo dòng.
- Sau khi đối chiếu, còn 0 critical, 0 high và 10 medium: 9 cảnh báo như bản 0.2.0 (7 cảnh báo OSV liên quan đến crypto-bigint, curve25519-dalek, rsa, zbus_names, zvariant và zvariant_derive cùng 2 cảnh báo khóa OpenPGP trong testdata) và một cảnh báo mới, zbus 5.19.0 (RUSTSEC-2026-0724). Thư viện này chỉ dùng cho D-Bus trên Linux, không nằm trong bản Windows, và phiên bản không đổi so với 0.2.0.
- Từ bản 0.2.0 có phần chạy Claude Code, Codex CLI và Gemini CLI đã cài trên máy người dùng. VietMail chỉ tìm các công cụ này trong `PATH`, thư mục npm toàn cục và `~/.local/bin`, không tự cài, và không gửi thư mã hóa tới AI.
- Bản 0.2.1 khởi chạy VietWord, VietCell, VietSlide, VietPDF và VietCalendar đã cài từ VietLauncher: đọc `state.json` của launcher và chỉ nhận đường dẫn nằm trong thư mục `apps` (VietCalendar còn được tìm ở `%LOCALAPPDATA%\Programs`; tệp `suite-apps.json` tùy chọn của VietMail có thể chỉ định app khác), bỏ các biến `FECO_*` của phiên VietMail và đặt `FECO_APP_DATA_DIR` là thư mục dữ liệu của app được mở.

Chạy lại bằng `integrations/vietmail/fetch-desktop.sh`. Báo cáo nằm trong `.dev/scans/VietMail-<commit>/`. SHA-256 xác nhận ZIP trùng bản phát hành. Việc quét mã nguồn không chứng minh ZIP có thể dựng lại giống từng byte.
