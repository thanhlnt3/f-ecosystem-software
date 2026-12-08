# Quét VietCalendar trước khi tích hợp

Quét bằng `feco-codescan` trên bản checkout tại đúng commit ghim trong `VIETCALENDAR_COMMIT` (repo `XyzHuy/vietcalendar` hiện ở chế độ private).

- **Ngày quét**: 2026-12-08
- **Repo**: https://github.com/XyzHuy/vietcalendar
- **Commit**: `b397a4bf462200c976b2c8b0ac89e23004de1bae`
- **Phạm vi**: 454 tệp (14203 KB), 1026 thư viện đọc từ lockfile (`Cargo.lock` 656 crates.io, `pnpm-lock.yaml` 370 npm), đã tra OSV.dev.

## Số phát hiện

| Mức | Còn lại | Đã cho phép |
|---|---|---|
| critical | 0 | 0 |
| high | 2 | 0 |
| medium | 14 | 0 |
| info | 0 | 0 |

### High (2 phát hiện — npm `pnpm-lock.yaml`)

| Thư viện | Phiên bản | Mã | Nội dung |
|---|---|---|---|
| `tinypool` | 1.1.1 | GHSA-5gmw-xhrv-c9v3, GHSA-85c8-ppgw-ccpr | Prototype Pollution gadget trong vitest worker/run options (devDependency phục vụ test web, không nằm trong `vietcalendar-desktop` hay `apps/api-rs`). |

### Medium (14 phát hiện)

- **Cargo.lock (11)**: `chrono` 0.4.45 (`RUSTSEC-2026-0543`), `chrono-tz` 0.10.4 (`RUSTSEC-2026-0555`), `crypto-bigint` 0.5.5 (`RUSTSEC-2026-0387`), `curve25519-dalek` 4.1.3 (`RUSTSEC-2026-0620`), `libsqlite3-sys` 0.30.1 (`RUSTSEC-2026-0459`), `rsa` 0.9.10 (`GHSA-c38w-74pg-36hr`, `RUSTSEC-2023-0071`), `unsafe-libyaml` 0.2.11 (`RUSTSEC-2024-0449`), `zbus_names` 4.3.5 (`RUSTSEC-2026-0371`), `zvariant` / `zvariant_derive` 5.15.1 (`RUSTSEC-2026-0370`, `RUSTSEC-2026-0372`).
- **pnpm-lock.yaml (3)**: `@vitest/mocker` 3.2.7 (`GHSA-82fw-gwwq-j7x9`, `GHSA-qxg6-89mg-rqv8`), `vitest` 3.2.7 (`GHSA-82fw-gwwq-j7x9`).

## Rà tay

- **Bí mật**: không có khóa thật, token hay tệp `.env` trong mã nguồn.
- **Giấy phép**: `apps/desktop/LICENSE` là MIT; `apps/desktop/vendor/fsdk` là `MIT OR Apache-2.0` lấy từ F-Eco.
- **Xác thực F-Eco**: `apps/api-rs/src/feco.rs` kiểm tra token F-Eco qua JWKS hoặc OAuth2 introspection (chỉ chấp nhận HTTPS hoặc loopback HTTP), đối chiếu `sub` pairwise với bảng `app_user` (`feco_issuer`, `feco_subject`) và yêu cầu `email_verified = true` từ `/v1/me`.

## Kết luận

**Đạt để tích hợp.** Không có phát hiện `critical`. Hai phát hiện `high` nằm trong `tinypool` (devDependency của Vitest trong `pnpm-lock.yaml`), không đi vào gói desktop Rust.
