"""App mẫu Python hỏi AI qua V-SDK (spec local-ai): được VietLauncher mở trên máy có gói "VietLauncher
AI" thì dùng AI tại chỗ (câu hỏi không rời khỏi máy); không thì đăng nhập với scope ``ai`` và
dùng AI của máy chủ V-Eco.

    cargo build -p fsdk-c
    FSDK_LIBRARY=target/debug/fsdk_c.dll python sdk/python/examples/ask_ai.py "Câu hỏi của bạn"
"""

import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import fsdk  # noqa: E402


def main() -> int:
    question = " ".join(sys.argv[1:]) or "Giới thiệu ngắn về Hà Nội trong hai câu."
    session = None
    try:
        if not os.environ.get("FECO_AI_URL"):
            # Không có AI tại chỗ: cần phiên có scope `ai` để dùng AI của máy chủ.
            scopes = os.environ.get("FSDK_SCOPES", "openid offline_access profile")
            os.environ["FSDK_SCOPES"] = scopes if "ai" in scopes.split() else f"{scopes} ai"
            session = fsdk.Session.auto()
        ai = fsdk.ai(session)
        print("AI tại chỗ (trên máy này)" if ai.is_local else "AI của máy chủ V-Eco", file=sys.stderr)
        print(ai.ask(question))
        return 0
    except fsdk.FsdkError as e:
        if e.error == "ai_busy":
            print("AI đang bận, thử lại sau ít phút.", file=sys.stderr)
        else:
            print(f"lỗi: {e} (request_id {e.request_id})", file=sys.stderr)
        return 1
    finally:
        if session is not None:
            session.close()


if __name__ == "__main__":
    sys.exit(main())
