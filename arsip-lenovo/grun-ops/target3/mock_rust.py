"""Pengganti sementara Rust di 127.0.0.1:3001 untuk uji kondisi briefing Operations.

Mode:
  empty  -> 200, fixture Morning Board dengan field report kosong
  fail   -> 503, sama seperti Rust saat sumber tidak tersedia
Token Operations dibaca dari GRUN_HERMES_OPERATIONS_TOKEN (dimuat dari rust.env), tidak dicetak.
Hanya untuk uji; jalankan saat Rust asli dihentikan, lalu jalankan ulang Rust.
"""
import hmac
import json
import os
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

MODE = sys.argv[1]
assert MODE in ("empty", "fail")
TOKEN = os.environ["GRUN_HERMES_OPERATIONS_TOKEN"]
PATH = "/api/hermes/rooms/operations-performance/report"


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        auth = self.headers.get("Authorization", "")
        ok = hmac.compare_digest(auth.encode(), f"Bearer {TOKEN}".encode())
        if self.path != PATH:
            status, body = 404, {"error": "Not Found"}
        elif not ok:
            status, body = 401, {"error": "Unauthorized"}
        elif MODE == "fail":
            status, body = 503, {"error": "Service Unavailable"}
        else:
            status, body = 200, {"title": "Morning Board demo", "room": "operations-performance",
                                 "source": "Fixture sintetis", "report": ""}
        data = json.dumps(body, ensure_ascii=False).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)
        print(f"mock[{MODE}] GET {self.path} auth={'ok' if ok else 'bad'} -> {status}", flush=True)

    def log_message(self, *args):
        pass


ThreadingHTTPServer(("127.0.0.1", 3001), Handler).serve_forever()
