# Quét mã nguồn VietMail v0.1.0

Ngày 16/12/2026 (giờ Việt Nam), chạy `scripts/scan-integration.sh` với commit trong [DESKTOP_PACKAGE](DESKTOP_PACKAGE). Công cụ veco-codescan kiểm tra 388 tệp và tra OSV cho 656 thư viện.

- Một cảnh báo critical tại [ai.rs dòng 844](https://github.com/Qaci-Vietsoft/VietMail/blob/89352815af38408c4035a3361f46d89e5dafcd8e/crates/ui-egui/src/ai.rs#L844). Bài kiểm thử dùng chuỗi mẫu cố định để xác minh đầu ra Debug che khóa. [Ngoại lệ](scan-allow.toml) giới hạn theo tệp, luật và tên biến. Khi đổi commit cần kiểm tra lại vì bộ lọc này không giới hạn theo dòng.
- Sau khi đối chiếu, còn 0 critical, 0 high và 9 medium. Giữ nguyên 7 cảnh báo OSV liên quan đến crypto-bigint, curve25519-dalek, rsa, zbus_names, zvariant và zvariant_derive cùng 2 cảnh báo khóa OpenPGP trong testdata.

Chạy lại bằng `integrations/vietmail/fetch-desktop.sh`. Báo cáo nằm trong `.dev/scans/VietMail-<commit>/`. SHA-256 xác nhận ZIP trùng bản phát hành. Việc quét mã nguồn không chứng minh ZIP có thể dựng lại giống từng byte.
