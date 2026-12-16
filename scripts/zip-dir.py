"""Đóng gói thư mục thành zip cho kho TUF dev (dùng bởi scripts/dev-apps.sh).

    python -I scripts/zip-dir.py THƯ-MỤC TỆP-ZIP

Đường dẫn trong zip dùng '/', mọi tệp có quyền 755 (file chạy trên macOS/Linux). Tệp lớn hơn
64 MB (ví dụ mô hình AI) được ghi theo luồng và không nén, để không đọc cả tệp vào bộ nhớ.
"""
import os
import shutil
import sys
import zipfile

BIG = 64 << 20

src, out = sys.argv[1:3]
if not os.path.isdir(src):
    sys.exit(f"không thấy thư mục gói: {src}")
count = 0
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    for root, _, files in os.walk(src):
        for f in sorted(files):
            path = os.path.join(root, f)
            info = zipfile.ZipInfo(os.path.relpath(path, src).replace(os.sep, "/"))
            info.external_attr = 0o755 << 16
            big = os.path.getsize(path) > BIG
            info.compress_type = zipfile.ZIP_STORED if big else zipfile.ZIP_DEFLATED
            with open(path, "rb") as fh:
                if big:
                    info.file_size = os.path.getsize(path)
                    with z.open(info, "w", force_zip64=True) as dst:
                        shutil.copyfileobj(fh, dst, 1 << 20)
                else:
                    z.writestr(info, fh.read())
            count += 1
if count == 0:
    os.remove(out)
    sys.exit(f"thư mục gói rỗng: {src}")
