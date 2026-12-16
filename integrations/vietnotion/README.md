# Tích hợp VietNotion với V-Eco

VietNotion là không gian làm việc tri thức tiếng Việt của Viện QACI (Rust + React, PostgreSQL). Các tính năng chính:
- trang theo khối (tiêu đề, danh sách, bảng, công thức, khối mã, sơ đồ), bảng dữ liệu nhiều kiểu xem, thư viện mẫu;
- tìm kiếm khớp cả khi gõ không dấu;
- chia sẻ và phân quyền theo trang, lời mời, thùng rác, lịch sử phiên bản, cộng tác thời gian thực;
- Hỏi VietNotion: trả lời trên tài liệu của người dùng, có dẫn nguồn; văn bản được che thông tin định danh (tên, số căn cước, số điện thoại, mã số thuế) trước khi gửi cho mô hình ngôn ngữ;
- xuất toàn bộ nội dung ra Markdown.

## Mã nguồn

| Phần | Repo | Tag | Commit đã dùng |
|---|---|---|---|
| Vỏ app desktop (`desktop`, Tauri 2) và manifest `desktop/f-app.toml` | https://github.com/Qaci-Vietsoft/VietNotion | `VietNotion-v1.3` | `a26ff6421690fb523128bf283930c6a2d6a3e138` |

- Trong V-Eco, VietNotion là **app desktop** (Windows x64, macOS arm64 và x64): V-Launcher cài, mở, cập nhật và gỡ `vietnotion-desktop` như mọi app con.
- Gói chỉ chứa **vỏ ứng dụng** (Tauri, khoảng 10 MB). Vỏ mở bản VietNotion đang chạy trên mạng tại https://vietnotion-qaci.pages.dev trong một cửa sổ riêng, nên cần có mạng:
  - giao diện chạy trên Cloudflare Pages;
  - máy chủ API (Rust) chạy trên Azure Container Apps, cơ sở dữ liệu PostgreSQL trên Neon;
  - mô hình ngôn ngữ cho Hỏi VietNotion do máy chủ gọi, sau bước che định danh.
- VietNotion có hệ thống tài khoản riêng (Firebase Authentication: Google hoặc email), nên **chưa đăng nhập bằng V-Eco**: `f-app.toml` không khai scope và V-Launcher mở app không xin mã khởi chạy (cùng cách với VietPDF). Nối với OIDC của V-Eco là việc để sau.
- Chính sách riêng tư (bắt buộc trong manifest): https://github.com/Qaci-Vietsoft/VietNotion/blob/main/PRIVACY.md.

## Dựng gói

V-Eco tự dựng gói từ mã nguồn. Cần Rust (1.85+), Node.js (22+) và Git (trên Windows dùng Git Bash).

```bash
integrations/vietnotion/build.sh
scripts/dev-apps.sh vietnotion
```

`build.sh` làm các bước sau:
1. lấy repo `Qaci-Vietsoft/VietNotion` ở đúng commit trên vào `$FECO_EXT_DIR/vietnotion/src` (mặc định `~/.feco-dev-ext/vietnotion/src`; đặt `VIETNOTION_SRC` để dùng bản checkout có sẵn ở đúng commit);
2. chạy `npm ci --ignore-scripts` trong `desktop/`, rồi `npx tauri build -- --locked` (macOS: `--bundles app`, các nền tảng khác: `--no-bundle`);
3. chạy `v-dev validate` trên `desktop/f-app.toml`;
4. sắp gói vào `~/.feco-dev-ext/vietnotion/pkg` (hoặc thư mục truyền vào tham số 1) gồm tệp chạy theo nền tảng (`vietnotion-desktop.exe`, `VietNotion.app` hoặc `vietnotion-desktop`), `assets/`, `licenses/` (`LICENSE`, `V-ECO-NOTICE.md`) và `SOURCE.txt`; trên Windows/macOS chạy thêm `v-dev pack`.

`scripts/dev-apps.sh vietnotion` ký gói vào kho TUF dev và ghi danh mục V-Store. VietNotion không dùng V-SDK nên không tạo client OAuth.

Lưu ý trên Windows: nếu tên thư mục người dùng có ký tự đặc biệt hoặc dấu cách, đặt `FECO_EXT_DIR=D:/veco-dev-ext` để tránh lỗi đường dẫn giữa Git Bash và Python.

## Bản phát hành chưa ký

Gói dựng bằng `build.sh` chưa ký mã (Authenticode, Developer ID). Dùng được với V-Launcher dev; bản phát hành thật qua `v-dev publish` cần ký theo `docs/integration-guide.md` mục 8.

Bản cài độc lập (`.dmg`, `.msi`, `-setup.exe`) do CI của VietNotion dựng khi đẩy tag `VietNotion-v*`, đăng ở trang Releases của repo VietNotion, cũng chưa ký.

## Đã thử trên máy dev (16/12/2026, bản 1.3)

- Dựng và đóng gói bằng `integrations/vietnotion/build.sh` trên macOS arm64 tại commit `a26ff642` (tag `VietNotion-v1.3`): `tauri build --bundles app --locked`, `v-dev validate` (`vietnotion 1.3.0 hợp lệ (windows-x64, macos-arm64, macos-x64)`) và `v-dev pack` (ra `macos-arm64.zip`) đều qua.
- Quét `Qaci-Vietsoft/VietNotion@a26ff6421690fb523128bf283930c6a2d6a3e138` bằng `scripts/scan-integration.sh` (xem `SCAN.md`).
- Chưa thử chạy trực tiếp `veco-server` / V-Launcher và chưa dựng trên Windows trong phiên này.

## Quét bảo mật và giấy phép

- Kết quả quét: `SCAN.md` (ngoại lệ trong `scan-allow.toml`).
- Giấy phép và nguồn: `NOTICE.md`.
