import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "_sdk"))
import astro

cfg = astro.load_config({"mic": "Microphone", "brb_scene": "Be right back", "delay_s": 5, "only_when_live": True})
p = astro.Plugin().start()
muted_since = None
previous = None
while p.running:
    s = p.state()
    mic = next((a for a in s.get("audio", []) if a.get("name") == cfg["mic"]), None)
    live = s.get("streaming") or not cfg["only_when_live"]
    if mic and live:
        if mic.get("muted"):
            muted_since = muted_since or time.time()
            if time.time() - muted_since >= cfg["delay_s"] and s.get("program") != cfg["brb_scene"]:
                previous = s.get("program")
                p.command("switch_scene", scene=cfg["brb_scene"])
        else:
            muted_since = None
            if previous and s.get("program") == cfg["brb_scene"]:
                p.command("switch_scene", scene=previous)
                previous = None
    time.sleep(1)
