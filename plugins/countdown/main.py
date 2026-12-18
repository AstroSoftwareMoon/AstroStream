import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "_sdk"))
import astro

cfg = astro.load_config({"source": "Countdown", "prefix": "Starting in ", "done_text": "Here we go!", "switch_to": "Main"})
p = astro.Plugin()
end = [0.0]

def start(minutes):
    end[0] = time.time() + minutes * 60

for m in (2, 5, 10):
    p.action("start%d" % m, "⏱ %d:00" % m, lambda m=m: start(m))
p.action("stop", "⏹ Countdown", lambda: end.__setitem__(0, 0.0))

def loop():
    shown = None
    while p.running:
        left = int(end[0] - time.time())
        if end[0] and left >= 0:
            text = "%s%d:%02d" % (cfg["prefix"], left // 60, left % 60)
        elif end[0]:
            text = cfg["done_text"]
            end[0] = 0.0
            if cfg.get("switch_to"):
                p.command("switch_scene", scene=cfg["switch_to"])
        else:
            text = shown
        if text is not None and text != shown:
            p.set_text(cfg["source"], text)
            shown = text
        time.sleep(0.25)

import threading
threading.Thread(target=loop, daemon=True).start()
p.run()
