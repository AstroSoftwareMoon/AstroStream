import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "_sdk"))
import astro

cfg = astro.load_config({"source": "Uptime", "live_prefix": "● LIVE ", "offline_text": " "})
p = astro.Plugin().start()
last = None
def fmt(s):
    return "%d:%02d:%02d" % (s // 3600, s // 60 % 60, s % 60)
while p.running:
    s = p.state()
    text = cfg["live_prefix"] + fmt(s.get("stream_seconds", 0)) if s.get("streaming") else cfg["offline_text"]
    if text != last:
        p.set_text(cfg["source"], text)
        last = text
    time.sleep(1)
