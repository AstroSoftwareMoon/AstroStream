import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "_sdk"))
import astro

cfg = astro.load_config({"source": "Clock", "format": "%H:%M"})
p = astro.Plugin().start()
last = None
while p.running:
    now = time.strftime(cfg["format"])
    if now != last:
        p.set_text(cfg["source"], now)
        last = now
    time.sleep(0.5)
