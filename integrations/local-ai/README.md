# AI tại chỗ: VietLauncher AI (`veco-local-ai`)

Gói `veco-local-ai` cho VietLauncher chạy mô hình AI mở trọng số ngay trên máy người dùng (spec
`local-ai`, thay đổi OpenSpec `openspec/changes/local-ai`). Gói gồm:

- runtime `llama-server` của llama.cpp, V-Eco dựng từ mã nguồn tại tag ghim bên dưới (không dùng
  bản dựng sẵn của upstream, không nhúng giao diện web của llama.cpp);
- một hay nhiều mô hình GGUF và giấy phép của từng mô hình;
- `local-ai.json`: file chạy của runtime và danh sách mô hình kèm yêu cầu phần cứng.

VietLauncher cài gói này qua kho TUF như mọi app (chữ ký, SHA-256, độ dài), chọn mô hình lớn nhất máy
chạy được, chạy runtime ở `127.0.0.1` khi app con cần và tắt sau 10 phút rảnh. Người dùng tắt AI tại
chỗ trong Cài đặt của VietLauncher; khi đó, hoặc khi máy không đủ mạnh, app dùng API AI của máy chủ
V-Eco (`/v1/ai`). Không có đường nào tới dịch vụ AI đám mây.

## Mã nguồn và mô hình ghim

| Phần | Nguồn | Phiên bản | Kiểm tra |
|---|---|---|---|
| llama.cpp (MIT) | https://github.com/ggml-org/llama.cpp | tag `v1.1.1`, commit `1579b02545274244eb159d204218d8dfab37baf0` | tarball SHA-256 `fc070bab744397dba8bff7caf1b14346ff6305418da6a456ac5b74e293e4ed7b` |
| Qwen3.5-9B Q4_K_M (Apache-2.0) | https://huggingface.co/unsloth/Qwen3.5-9B-GGUF (GGUF của https://huggingface.co/Qwen/Qwen3.5-9B) | `Qwen3.5-9B-Q4_K_M.gguf`, 5 680 522 464 byte | SHA-256 `03b74727a860a56338e042c4420bb3f04b2fec5734175f4cb9fa853daf52b7e8` |

- Qwen không phát hành GGUF chính thức cho Qwen3.5-9B; bản GGUF của unsloth giữ giấy phép
  Apache-2.0 của mô hình gốc. Giấy phép đi kèm gói lấy từ kho chính thức `Qwen/Qwen3.5-9B` (`LICENSE`).
- Muse Glimmer 30B (Meta, Apache-2.0) là mô hình mặc định cho máy có GPU từ 24 GB (QUESTIONS.md
  175): thêm vào `local-ai.json` khi có máy dựng và kiểm thử, cùng cách ghim như trên.
- Muse Spark Open (816B, Muse Model License) không nằm trong gói (QUESTIONS.md 176).

## Giấy phép trong runtime

`llama-server` liên kết tĩnh các phần sau (tệp giấy phép chép vào `licenses/` của gói):

| Thành phần | Giấy phép |
|---|---|
| llama.cpp, ggml | MIT |
| cpp-httplib | MIT |
| nlohmann/json | MIT |
| rotate-bits | MIT |
| xxhash | BSD-2-Clause |
| stb_image | MIT (chọn phương án A trong tệp) |
| miniaudio | Unlicense hoặc MIT-0 |
| sheredom/subprocess.h | Unlicense |
| sha1, sha256 | public domain |

Unlicense, MIT-0 và public domain chưa có trong danh sách giấy phép cho phép (spec
`dependency-licensing`). `llama-server` luôn liên kết `mtmd`, nên không bỏ được miniaudio, stb và
hash. Gói chỉ đưa vào kho TUF dev cho tới khi chủ dự án duyệt ngoại lệ trong
`third_party/license-exceptions.toml` (QUESTIONS.md 179).

## Dựng và đăng lên kho dev

Cần CMake và trình biên dịch C++ (Windows: Visual Studio Build Tools có CMake, Ninja; script tự gọi
`vcvars64.bat`).

```bash
# 1. Dựng runtime (tải tarball đúng tag, kiểm SHA-256). LLAMA_CPP_TARBALL: tarball đã tải sẵn.
integrations/local-ai/build.sh ~/.feco-dev-ext/local-ai/runtime
# 2. Sắp gói: runtime, mô hình (kiểm SHA-256), giấy phép, local-ai.json.
integrations/local-ai/package.sh ~/.feco-dev-ext/local-ai/pkg ~/.feco-dev-ext/local-ai/runtime \
    /đường/dẫn/Qwen3.5-9B-Q4_K_M.gguf /đường/dẫn/LICENSE-Qwen3.5-9B.txt
# 3. Ký vào kho TUF dev và ghi danh mục.
scripts/dev-apps.sh local-ai
```

- `LOCAL_AI_NATIVE=1`: dựng cho đúng CPU của máy (nhanh hơn, chỉ dùng trên máy dev); mặc định dựng
  bản chạy được trên mọi CPU x86-64 có AVX2.
- Bản dựng hiện chỉ dùng CPU. CUDA trên máy dev là 11.2, quá cũ cho trình biên dịch hiện tại;
  dựng bản GPU (CUDA hoặc Vulkan) cần bộ công cụ mới (QUESTIONS.md 180).
- Mô hình không đi qua GitHub Releases (giới hạn 2 GB mỗi tệp): bản phát hành thật đặt gói vào kho
  TUF của máy chủ V-Eco.
