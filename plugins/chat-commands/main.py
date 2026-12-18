import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "_sdk"))
import astro

cfg = astro.load_config({"allowed_users": [], "brb_scene": "Be right back", "main_scene": "Main", "prefix": "!"})
p = astro.Plugin()
allowed = {u.lower() for u in cfg["allowed_users"]}

def on_chat(e):
    user, text = e.get("user", ""), e.get("text", "").strip()
    if not text.startswith(cfg["prefix"]) or user.lower() not in allowed:
        return
    cmd, _, arg = text[len(cfg["prefix"]):].partition(" ")
    cmd = cmd.lower()
    if cmd == "scene" and arg:
        p.command("switch_scene", scene=arg)
    elif cmd == "brb":
        p.command("switch_scene", scene=cfg["brb_scene"])
    elif cmd == "back":
        p.command("switch_scene", scene=cfg["main_scene"])
    elif cmd == "alert" and arg:
        p.command("show_alert", kind="custom", user=arg[:80])

if not allowed:
    p.log("chat-commands: add your Twitch name to allowed_users in config.json")
p.on_event("chat_message", on_chat)
p.run()
