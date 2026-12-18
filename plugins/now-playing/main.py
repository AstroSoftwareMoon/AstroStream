import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "_sdk"))
import astro

cfg = astro.load_config({"source": "Now playing", "file": "", "prefix": "♪ "})
p = astro.Plugin().start()
last = None
if not cfg["file"]:
    p.log("now-playing: set \"file\" in config.json")
while p.running:
    try:
        with open(cfg["file"], encoding="utf-8", errors="replace") as f:
            text = f.read().strip()
    except OSError:
        text = ""
    if text != last:
        p.set_text(cfg["source"], (cfg["prefix"] + text) if text else " ")
        last = text
    time.sleep(1)
