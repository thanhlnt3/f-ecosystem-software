"""Sinh phần cấu hình Kratos cho "Đăng nhập bằng Google" (Gmail) trên máy dev.

Client OAuth của Google do chủ dự án tạo trong Google Cloud Console (README, mục "Đăng nhập bằng
Google"); client ID và secret không nằm trong repo. Script đọc chúng từ biến môi trường
FECO_GOOGLE_CLIENT_ID và FECO_GOOGLE_CLIENT_SECRET, hoặc từ tệp bí mật (không commit)
.dev/google-oidc-client-id và .dev/google-oidc-client-secret, rồi ghi một tệp YAML bổ sung cho
kratos.yml (nhà cung cấp `google` của Kratos, mapper dùng chung nhúng dạng base64://).

Dùng: python -I scripts/kratos-google-config.py <thư mục repo> <tệp ra>
Thoát với mã 3 (không ghi gì) khi chưa có client ID hoặc secret. Không in secret ra màn hình.
"""

import base64
import json
import os
import pathlib
import sys


def secret(root: pathlib.Path, env: str, name: str) -> str:
    value = os.environ.get(env, "").strip()
    if not value:
        path = root / ".dev" / name
        if path.is_file():
            value = path.read_text(encoding="utf-8").strip()
    return value


def main() -> int:
    root = pathlib.Path(sys.argv[1])
    out = pathlib.Path(sys.argv[2])
    client_id = secret(root, "FECO_GOOGLE_CLIENT_ID", "google-oidc-client-id")
    client_secret = secret(root, "FECO_GOOGLE_CLIENT_SECRET", "google-oidc-client-secret")
    if not client_id or not client_secret:
        return 3
    mapper = (root / "infra" / "kratos" / "oidc" / "mapper.jsonnet").read_bytes()
    provider = {
        "id": "google",
        "provider": "google",
        "label": "Google",
        "client_id": client_id,
        "client_secret": client_secret,
        "mapper_url": "base64://" + base64.b64encode(mapper).decode(),
        "scope": ["openid", "email", "profile"],
    }
    # JSON là YAML hợp lệ: không cần thư viện YAML, giá trị được thoát đúng.
    doc = {"selfservice": {"methods": {"oidc": {"config": {"providers": [provider]}}}}}
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(doc, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    try:
        os.chmod(out, 0o600)
    except OSError:
        pass
    print(f"Đăng nhập bằng Google: đã bật (client ID {client_id[:12]}…)", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
