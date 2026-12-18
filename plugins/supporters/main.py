import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "_sdk"))
import astro

import csv
cfg = astro.load_config({"source": "Credits", "title": "Thank you!"})
here = os.path.dirname(os.path.abspath(__file__))
p = astro.Plugin()
session = []

def on_alert(e):
    a = e.get("alert", {})
    row = [time.strftime("%Y-%m-%d %H:%M:%S"), a.get("kind"), a.get("user"), a.get("amount") or "", a.get("message") or ""]
    with open(os.path.join(here, "supporters.csv"), "a", newline="", encoding="utf-8") as f:
        csv.writer(f).writerow(row)
    if a.get("user") and a.get("kind") != "custom" and a["user"] not in session:
        session.append(a["user"])

def credits():
    names = session[-24:] or ["—"]
    p.set_text(cfg["source"], cfg["title"] + "\n" + "  ·  ".join(names))

p.on_event("alert", on_alert)
p.action("credits", "🎬 Credits", credits)
p.run()
