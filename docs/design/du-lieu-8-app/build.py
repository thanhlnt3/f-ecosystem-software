"""Chuẩn hóa "Vietsoft danh sach phan mem.xlsx" thành data.js cho trang xem trước index.html.

Chạy:  python -I -X utf8 docs/design/du-lieu-8-app/build.py "<đường dẫn tới .xlsx>"

Kết quả:
- data.js: dữ liệu cho trang xem trước index.html;
- upcoming.json: dữ liệu nạp vào DB bằng `veco-catalog add-upcoming upcoming.json`.

Ảnh chụp màn hình: thêm vào từng phần tử của upcoming.json
    "screenshots": [{"file": "shots/vietword-1.png", "alt": "Mô tả ngắn"}]
(đường dẫn tương đối với upcoming.json; PNG/JPEG/WebP, tối đa 8 ảnh, 2 MB mỗi ảnh, 4096 px).
Không có trường này thì giữ ảnh đã nạp; mảng rỗng thì xóa hết ảnh. Script này không ghi trường đó.

Chỉ dùng thư viện chuẩn (đọc thẳng XML trong tệp .xlsx), không cần cài thêm gói.
Quy tắc chuẩn hóa:
- Dòng 2-24 (VietWord..VietPDF): C = tính năng, D = mô tả, không có nhóm.
- Dòng 25 trở đi (VietBrowser..VietNotion): C = nhóm, D = tính năng, E = mô tả.
- Cột B trống nghĩa là cùng phần mềm với dòng trên.
- Tên hiển thị F- đổi thành V- (V-Eco, V-Launcher, V-Coin, V-SDK); QUESTIONS 197.
- Mô tả cho DB dùng quy ước: "## Nhóm", "- Tính năng: mô tả".
"""

import json
import re
import sys
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path

NS = {
    "m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main",
    "r": "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
}
T = "{%s}t" % NS["m"]

# Thứ tự ưu tiên, màu và tagline lấy từ services/feco-server/src/upcoming.rs và i18n.rs.
PRODUCTS = {
    "VietWord": ("vietword", "#2865F6", "Soạn thảo văn bản tiếng Việt",
                 "Viết, sửa và định dạng văn bản với AI hiểu tiếng Việt."),
    "VietCell": ("vietcell", "#009B58", "Bảng tính",
                 "Tính toán, lập bảng và vẽ biểu đồ; hỏi AI bằng tiếng Việt để tạo công thức."),
    "VietSlide": ("vietslide", "#FFFFFF", "Trình chiếu",
                  "Dựng bài trình chiếu từ dàn ý, chỉnh bố cục và trình chiếu ngay."),
    "VietPDF": ("vietpdf", "#E63450", "Đọc, ký và chỉnh PDF",
                "Mở, ghi chú, ký và tóm tắt tài liệu PDF ngay trên máy của bạn."),
    "VietMail": ("vietmail", "#008FAF", "Thư điện tử",
                 "Hộp thư gọn gàng, có AI giúp soạn và phân loại thư bằng tiếng Việt."),
    "VietCalendar": ("vietcalendar", "#9046E4", "Lịch và lịch hẹn",
                     "Quản lý lịch hẹn và nhắc việc, có cả lịch âm và ngày lễ Việt Nam."),
    "VietNotion": ("vietnotion", "#3F4655", "Ghi chú và tài liệu nhóm",
                   "Ghi chú, wiki và danh sách việc cho cả nhóm ở cùng một chỗ."),
    "VietBrowser": ("vietbrowser", "#64E5BE", "Trình duyệt web",
                    "Duyệt web nhanh, chặn quảng cáo và trình theo dõi, có AI tóm tắt trang."),
}

RENAMES = [("V-Eco", "V-Eco"), ("VietLauncher", "VietLauncher"), ("V-Coin", "V-Coin"), ("V-SDK", "V-SDK")]


def read_rows(path):
    z = zipfile.ZipFile(path)
    shared = []
    if "xl/sharedStrings.xml" in z.namelist():
        for si in ET.fromstring(z.read("xl/sharedStrings.xml")).findall("m:si", NS):
            shared.append("".join(t.text or "" for t in si.iter(T)))
    wb = ET.fromstring(z.read("xl/workbook.xml"))
    rels = {r.get("Id"): r.get("Target") for r in ET.fromstring(z.read("xl/_rels/workbook.xml.rels"))}
    sheet = wb.find("m:sheets", NS)[0]
    target = rels[sheet.get("{%s}id" % NS["r"])].lstrip("/")
    target = target if target.startswith("xl/") else "xl/" + target
    for row in ET.fromstring(z.read(target)).iter("{%s}row" % NS["m"]):
        cells = {}
        for c in row.findall("m:c", NS):
            col = re.match(r"[A-Z]+", c.get("r")).group(0)
            v = c.find("m:v", NS)
            if c.get("t") == "s" and v is not None:
                val = shared[int(v.text)]
            elif c.get("t") == "inlineStr":
                val = "".join(e.text or "" for e in c.iter(T))
            else:
                val = v.text if v is not None else ""
            cells[col] = (val or "").strip()
        yield int(row.get("r")), cells


def rename(text, row, changes):
    out = text
    for old, new in RENAMES:
        out = out.replace(old, new)
    if out != text:
        changes.append({"row": row, "before": text, "after": out})
    return out


def main():
    src = Path(sys.argv[1])
    products, order, changes, notes = {}, [], [], []
    current = None
    for r, c in read_rows(src):
        if r == 1:
            continue
        if c.get("B"):
            current = c["B"]
            if current not in PRODUCTS:
                sys.exit(f"Dòng {r}: phần mềm lạ {current!r}")
            order.append(current)
            products[current] = {"features": [], "first_row": r}
        if current is None:
            continue
        if r <= 24:
            group, title, desc = "", c.get("C", ""), c.get("D", "")
        else:
            group, title, desc = c.get("C", ""), c.get("D", ""), c.get("E", "")
        if not title:
            continue
        products[current]["features"].append({
            "row": r,
            "group": rename(group, r, changes),
            "title": rename(title, r, changes),
            "desc": rename(desc, r, changes),
        })
        if not c.get("A"):
            products[current].setdefault("no_stt", []).append(r)

    out = []
    for name, (slug, tint, tagline, intro) in PRODUCTS.items():  # thứ tự ưu tiên
        p = products[name]
        feats = p["features"]
        lines = [intro, ""]
        last_group = None
        for f in feats:
            if f["group"] and f["group"] != last_group:
                if last_group is not None:
                    lines.append("")
                lines.append(f"## {f['group']}")
                last_group = f["group"]
            lines.append(f"- {f['title']}: {f['desc']}" if f["desc"] else f"- {f['title']}")
        flags = []
        if not any(f["group"] for f in feats):
            flags.append("Chưa chia nhóm tính năng (cột C của Excel là tên tính năng).")
        if p.get("no_stt"):
            flags.append(f"Thiếu STT ở dòng {p['no_stt'][0]}–{p['no_stt'][-1]}.")
        out.append({
            "slug": slug, "name": name, "tint": tint, "tagline": tagline, "intro": intro,
            "rows": [feats[0]["row"], feats[-1]["row"]],
            "features": feats, "flags": flags,
            "description": "\n".join(lines).rstrip() + "\n",
        })

    for p in out:
        for f in p["features"]:
            if "gmail" in f["title"].lower():
                notes.append({"slug": p["slug"], "row": f["row"],
                              "text": f"\"{f['title']}\" nằm trong nhóm \"{f['group']}\": "
                                      "có phải ý là đăng nhập bằng tài khoản V-Eco? (cần hỏi lại)"})
    notes.append({"slug": "vietnotion", "row": products["VietNotion"]["first_row"],
                  "text": "Tên VietNotion chứa nhãn hiệu Notion, cần đổi tên (QUESTIONS 199)."})

    data = {"source": src.name, "products": out, "renames": changes, "notes": notes}
    dest = Path(__file__).with_name("data.js")
    dest.write_text("window.DATA = " + json.dumps(data, ensure_ascii=False, indent=1) + ";\n",
                    encoding="utf-8")
    seed = [{"id": p["slug"], "name": p["name"], "developer": "VietSoft", "summary": p["tagline"],
             "description": p["description"], "tint": p["tint"], "sort_order": i + 1}
            for i, p in enumerate(out)]
    dest.with_name("upcoming.json").write_text(
        json.dumps(seed, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    total = sum(len(p["features"]) for p in out)
    empty = sum(1 for p in out for f in p["features"] if not f["desc"])
    print(f"{dest}: {len(out)} phần mềm, {total} tính năng, {empty} chưa có mô tả, "
          f"{len(changes)} chỗ đổi tên F- thành V-")


if __name__ == "__main__":
    main()
