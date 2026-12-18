import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "_sdk"))
import astro

import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
cfg = astro.load_config({"host": "127.0.0.1", "port": 4460, "secret": ""})
p = astro.Plugin().start()
KINDS = {"follow", "subscribe", "resubscribe", "gift_sub", "raid", "cheer", "donation", "custom"}

class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        if cfg["secret"] and self.headers.get("X-Secret") != cfg["secret"]:
            self.send_response(401); self.end_headers(); return
        try:
            body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0)) or 0) or b"{}")
            kind = body.get("kind", "donation")
            kind = kind if kind in KINDS else "custom"
            amount = body.get("amount")
            p.command("show_alert", kind=kind, user=str(body.get("user", "Someone"))[:60],
                      amount=int(amount) if amount is not None else None,
                      message=(str(body["message"])[:200] if body.get("message") else None))
            self.send_response(200)
        except Exception as e:
            p.log("webhook: %r" % (e,))
            self.send_response(400)
        self.end_headers()
    def log_message(self, *a):
        pass

ThreadingHTTPServer((cfg["host"], cfg["port"]), Handler).serve_forever()
