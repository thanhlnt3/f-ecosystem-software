"""Test của binding Python (không cần máy chủ): nạp thư viện, báo lỗi đúng định dạng, kiểm chữ ký
webhook. Luồng đăng nhập thật được kiểm ở E2E `sdk_end_to_end` của veco-server.

    FSDK_LIBRARY=target/debug/fsdk_c.dll python -m unittest discover -s sdk/python/tests
"""

import hashlib
import hmac
import os
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import fsdk  # noqa: E402


class FsdkTest(unittest.TestCase):
    def test_abi(self):
        self.assertEqual(fsdk.abi_version(), 1)

    def test_errors_are_structured(self):
        for key in ("FECO_CLIENT_ID", "FECO_LAUNCH_CODE"):
            os.environ.pop(key, None)
        with self.assertRaises(fsdk.FsdkError) as ctx:
            fsdk.Session.from_launcher(code="ma")
        self.assertEqual(ctx.exception.error, "sdk_error")
        self.assertIn("FECO_CLIENT_ID", ctx.exception.message)
        with self.assertRaises(fsdk.FsdkError) as ctx:
            fsdk.Session.from_launcher()
        self.assertEqual(ctx.exception.error, "not_launched")
        with self.assertRaises(fsdk.FsdkError):
            fsdk.Session.from_launcher(code="ma", client_id="app", issuer="http://127.0.0.1:9/",
                                       server="http://127.0.0.1:9/")

    def test_webhook_signature(self):
        body = b'{"event":"user.revoked"}'
        mac = hmac.new(b"bi-mat", b"1000." + body, hashlib.sha256).hexdigest()
        header = f"t=1000,v1={mac}"
        self.assertTrue(fsdk.verify_webhook("bi-mat", header, body, 1100))
        self.assertFalse(fsdk.verify_webhook("khac", header, body, 1100))
        self.assertFalse(fsdk.verify_webhook("bi-mat", header, body, 2000))

    def test_ai_prefers_local_and_reports_busy(self):
        import json
        import threading
        from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

        seen = []

        class Fake(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def reply(self, status, value):
                data = json.dumps(value).encode()
                self.send_response(status)
                self.send_header("content-type", "application/json")
                self.send_header("content-length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def do_GET(self):
                seen.append((self.path, self.headers.get("authorization")))
                self.reply(200, {"data": [{"id": "qwen3.5-9b"}]})

            def do_POST(self):
                seen.append((self.path, self.headers.get("authorization")))
                self.rfile.read(int(self.headers.get("content-length", "0")))
                if sum(1 for p, _ in seen if p.endswith("chat/completions")) > 1:
                    self.reply(503, {"error": "ai_busy", "message": "busy", "message_vi": "bận",
                                     "request_id": "r"})
                else:
                    self.reply(200, {"choices": [{"message": {"content": "Xin chào"}}]})

        server = ThreadingHTTPServer(("127.0.0.1", 0), Fake)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        os.environ["FECO_AI_URL"] = f"http://127.0.0.1:{server.server_address[1]}/v1"
        os.environ["FECO_AI_KEY"] = "khoa"
        try:
            ai = fsdk.ai()
            self.assertTrue(ai.is_local)
            self.assertEqual(ai.ask("chào"), "Xin chào")
            with self.assertRaises(fsdk.FsdkError) as ctx:
                ai.ask("nữa")
            self.assertEqual(ctx.exception.error, "ai_busy")
            self.assertTrue(all(auth == "Bearer khoa" for _, auth in seen), seen)
            ai.close()
        finally:
            server.shutdown()
            del os.environ["FECO_AI_URL"], os.environ["FECO_AI_KEY"]
        # Chưa đăng nhập, không có AI tại chỗ: báo bận, không có đường lên máy chủ.
        with self.assertRaises(fsdk.FsdkError) as ctx:
            fsdk.ai()
        self.assertEqual(ctx.exception.error, "ai_busy")
        # Chọn đám mây mà chưa đăng nhập: lỗi cấu hình, không hỏi AI tại chỗ.
        os.environ["FECO_AI_MODE"] = "cloud"
        try:
            with self.assertRaises(fsdk.FsdkError) as ctx:
                fsdk.ai()
            self.assertEqual(ctx.exception.error, "sdk_error")
        finally:
            del os.environ["FECO_AI_MODE"]


if __name__ == "__main__":
    unittest.main()
