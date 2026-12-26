"""Lấy gói macOS (arm64) của các app trong apps.json để đóng kèm VietLauncher.app.

    python3 -I packaging/macos/fetch-apps.py THƯ-MỤC-RA THƯ-MỤC-TẢI

THƯ-MỤC-RA phải chưa có. Với mỗi app: tải tệp phát hành trên GitHub (đã có trong THƯ-MỤC-TẢI thì dùng lại),
kiểm SHA-256 ghim trong apps.json, rồi ghi `<app>-<phiên bản>-macos-arm64.zip`. Gói zip giữ nguyên từng
byte; gói dmg thì lấy app bên trong và nén lại. Cuối cùng ghi `bundled.json` để nhúng vào VietLauncher lúc
dựng (FECO_LAUNCHER_BUNDLED_FILE, xem src/bundled.rs). Sai SHA-256 hay thiếu tệp chạy thì dừng.
"""
import base64
import hashlib
import json
import pathlib
import plistlib
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile

PLATFORM = "macos-arm64"
HERE = pathlib.Path(__file__).resolve().parent


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        while block := f.read(1 << 20):
            digest.update(block)
    return digest.hexdigest()


def download(app, cache):
    path = cache / app["asset"]
    if path.is_file() and sha256(path) == app["sha256"]:
        return path
    url = f"https://github.com/{app['repo']}/releases/download/{app['tag']}/{app['asset']}"
    print(f"tải {url}", file=sys.stderr)
    part = path.with_name(path.name + ".part")
    subprocess.run(["curl", "-fsSL", "--proto", "=https", "--retry", "3", "-o", part, url], check=True)
    if sha256(part) != app["sha256"]:
        sys.exit(f"{part}: SHA-256 không khớp apps.json")
    part.replace(path)
    return path


def zip_app(source, out):
    """Nén gói .app với thời gian cố định, để cùng một app luôn cho cùng một zip."""
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for path in sorted(source.rglob("*")):
            if path.is_symlink():
                sys.exit(f"{path}: VietLauncher không nhận gói có liên kết tượng trưng")
            if path.is_file():
                info = zipfile.ZipInfo(path.relative_to(source.parent).as_posix())
                mode = 0o755 if path.stat().st_mode & stat.S_IXUSR else 0o644
                info.external_attr = (stat.S_IFREG | mode) << 16
                info.compress_type = zipfile.ZIP_DEFLATED
                z.writestr(info, path.read_bytes())


def from_dmg(dmg, app_name, out):
    with tempfile.TemporaryDirectory() as mount:
        attach = ["hdiutil", "attach", "-quiet", "-nobrowse", "-readonly", "-mountpoint", mount, dmg]
        subprocess.run(attach, check=True)
        try:
            zip_app(pathlib.Path(mount) / app_name, out)
        finally:
            subprocess.run(["hdiutil", "detach", "-quiet", mount], check=True)


def icon(archive, app_name):
    """Biểu tượng PNG 128 px (base64) từ .icns của app, như logo trong metadata của kho."""
    plist = plistlib.loads(archive.read(f"{app_name}/Contents/Info.plist"))
    name = plist.get("CFBundleIconFile", "")
    if not name:
        return None
    name = name if name.endswith(".icns") else name + ".icns"
    with tempfile.TemporaryDirectory() as tmp:
        icns, png = pathlib.Path(tmp) / "icon.icns", pathlib.Path(tmp) / "icon.png"
        icns.write_bytes(archive.read(f"{app_name}/Contents/Resources/{name}"))
        convert = ["sips", "-s", "format", "png", "-z", "128", "128", icns, "--out", png]
        subprocess.run(convert, check=True, stdout=subprocess.DEVNULL)
        return base64.b64encode(png.read_bytes()).decode()


def main():
    out, cache = (pathlib.Path(p).resolve() for p in sys.argv[1:3])
    out.mkdir(parents=True)
    cache.mkdir(parents=True, exist_ok=True)
    entries = []
    for app in json.loads((HERE / "apps.json").read_text(encoding="utf-8")):
        source = download(app, cache)
        app_name = app["entry"].split("/")[0]
        target = out / f"{app['app']}-{app['version']}-{PLATFORM}.zip"
        if source.suffix == ".dmg":
            from_dmg(source, app_name, target)
        else:
            shutil.copyfile(source, target)
        with zipfile.ZipFile(target) as archive:
            if app["entry"] not in archive.namelist():
                sys.exit(f"{target.name}: không có tệp chạy {app['entry']}")
            logo = icon(archive, app_name)
        site = f"https://github.com/{app['repo']}"
        entries.append(
            {
                "app": app["app"],
                "title": app["title"],
                "version": app["version"],
                "platform": PLATFORM,
                "target": target.name,
                "length": target.stat().st_size,
                "sha256": sha256(target),
                "entry": app["entry"],
                "info": {
                    "summary": app["summary"],
                    "category": "productivity",
                    "developer": "VietSoft",
                    "source": f"{site}/tree/{app['commit']}",
                    "website": site,
                    "features": app["features"],
                    "license": app["license"],
                    "release_notes": f"Bản {app['tag']} đóng kèm VietLauncher.",
                    "icon": logo,
                },
            }
        )
        print(f"{target.name}: {target.stat().st_size} byte", file=sys.stderr)
    (out / "bundled.json").write_text(json.dumps(entries, ensure_ascii=False, indent=1), encoding="utf-8")


main()
