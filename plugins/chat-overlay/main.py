import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "_sdk"))
import astro

from collections import deque
cfg = astro.load_config({"source": "Chat", "lines": 6, "max_chars": 70, "ignore": ["nightbot", "streamelements"]})
p = astro.Plugin()
lines = deque(maxlen=cfg["lines"])

def on_chat(e):
    user, text = e.get("user", ""), e.get("text", "")
    if user.lower() in cfg["ignore"] or text.startswith("!"):
        return
    msg = "%s: %s" % (user, text)
    if len(msg) > cfg["max_chars"]:
        msg = msg[: cfg["max_chars"] - 1] + "…"
    lines.append(msg)
    p.set_text(cfg["source"], "\n".join(lines))

p.on_event("chat_message", on_chat)
p.action("clear", "🧹 Clear chat", lambda: (lines.clear(), p.set_text(cfg["source"], " ")))
p.run()
