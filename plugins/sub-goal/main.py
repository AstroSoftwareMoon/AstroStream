import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "_sdk"))
import astro

import json
cfg = astro.load_config({"source": "Sub goal", "goal": 50, "label": "Sub goal"})
here = os.path.dirname(os.path.abspath(__file__))
store = os.path.join(here, "count.json")
p = astro.Plugin()
try:
    count = json.load(open(store))["count"]
except Exception:
    count = 0

def show():
    filled = min(10, int(10 * count / max(1, cfg["goal"])))
    bar = "■" * filled + "□" * (10 - filled)
    p.set_text(cfg["source"], "%s  %s  %d / %d" % (cfg["label"], bar, count, cfg["goal"]))
    json.dump({"count": count}, open(store, "w"))

def on_alert(e):
    global count
    a = e.get("alert", {})
    if a.get("kind") in ("subscribe", "resubscribe"):
        count += 1
    elif a.get("kind") == "gift_sub":
        count += a.get("amount") or 1
    else:
        return
    show()
    if count == cfg["goal"]:
        p.command("show_alert", kind="custom", user="🎉 %s reached!" % cfg["label"])

def reset():
    global count
    count = 0
    show()

p.on_event("alert", on_alert)
p.action("reset", "↺ Sub goal", reset)
p.action("plus", "+1 sub", lambda: on_alert({"alert": {"kind": "subscribe"}}))
show()
p.run()
