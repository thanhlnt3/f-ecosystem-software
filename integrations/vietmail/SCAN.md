# Quét mã nguồn VietMail v0.2.0

Ngày 18/12/2026 (giờ Việt Nam), chạy `scripts/scan-integration.sh` với commit trong [DESKTOP_PACKAGE](DESKTOP_PACKAGE). Công cụ veco-codescan kiểm tra 412 tệp và tra OSV cho 656 thư viện.

- Một cảnh báo critical tại [ai.rs dòng 1359](https://github.com/Qaci-Vietsoft/VietMail/blob/128d129029dfa9287dffdb808bd7e11f1a1feb31/crates/ui-egui/src/ai.rs#L1359), cùng bài kiểm thử như bản 0.1.0: chuỗi mẫu cố định để xác minh đầu ra Debug che khóa. [Ngoại lệ](scan-allow.toml) giới hạn theo tệp, luật và tên biến. Khi đổi commit cần kiểm tra lại vì bộ lọc này không giới hạn theo dòng.
- Sau khi đối chiếu, còn 0 critical, 0 high và 9 medium, giống bản 0.1.0: 7 cảnh báo OSV liên quan đến crypto-bigint, curve25519-dalek, rsa, zbus_names, zvariant và zvariant_derive cùng 2 cảnh báo khóa OpenPGP trong testdata.
- Bản 0.2.0 thêm phần chạy Claude Code, Codex CLI và Gemini CLI đã cài trên máy người dùng. VietMail chỉ tìm các công cụ này trong `PATH`, thư mục npm toàn cục và `~/.local/bin`, không tự cài, và không gửi thư mã hóa tới AI.

Chạy lại bằng `integrations/vietmail/fetch-desktop.sh`. Báo cáo nằm trong `.dev/scans/VietMail-<commit>/`. SHA-256 xác nhận ZIP trùng bản phát hành. Việc quét mã nguồn không chứng minh ZIP có thể dựng lại giống từng byte.
