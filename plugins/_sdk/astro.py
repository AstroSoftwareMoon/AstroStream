"""Tiny helper for AstroStream plugins (protocol v1, standard library only).

A plugin is a normal program. AstroStream writes one JSON object per line
to its stdin and reads one JSON object per line from its stdout.

    import astro
    p = astro.Plugin()
    p.on_event("scene_changed", lambda e: p.log("now on " + e["scene"]))
    p.action("hello", "Say hello", lambda: p.command("show_alert", kind="custom", user="Hello!"))
    p.run()                      # blocks; returns when AstroStream closes
"""
import json
import sys
import threading
import queue
import itertools


class Plugin:
    def __init__(self):
        self._lock = threading.Lock()
        self._ids = itertools.count(1)
        self._pending = {}
        self._events = {}
        self._actions = {}
        self._any = []
        self.api = None
        self.language = "en"
        self.running = True

    # ---- sending -------------------------------------------------------
    def _send(self, obj):
        with self._lock:
            sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
            sys.stdout.flush()

    def log(self, message):
        self._send({"type": "log", "message": str(message)})

    def command(self, cmd, wait=False, timeout=5.0, **params):
        """Runs an AstroStream command, e.g. command("switch_scene", scene="Main").
        With wait=True returns the reply dict ({"ok": bool, ...})."""
        rid = next(self._ids)
        q = queue.Queue(maxsize=1) if wait else None
        if q:
            self._pending[rid] = q
        body = {"cmd": cmd}
        body.update(params)
        self._send({"type": "request", "id": rid, "command": body})
        if q:
            try:
                return q.get(timeout=timeout)
            except queue.Empty:
                return {"ok": False, "error": "timeout"}
            finally:
                self._pending.pop(rid, None)
        return None

    def state(self):
        """Current state: scenes, program, streaming, audio, destinations…"""
        r = self.command("get_state", wait=True)
        return (r or {}).get("state") or {}

    def set_text(self, source, text):
        self.command("set_text", source=source, text=text)

    # ---- receiving -----------------------------------------------------
    def on_event(self, name, fn):
        self._events.setdefault(name, []).append(fn)

    def on_any_event(self, fn):
        self._any.append(fn)

    def action(self, action_id, label, fn):
        """Adds a button to the quick panel (and a hotkey target)."""
        self._actions[action_id] = fn
        self._send({"type": "register_action", "action": action_id, "label": label})

    def _dispatch(self, msg):
        t = msg.get("type")
        if t == "hello":
            self.api = msg.get("api")
            self.language = msg.get("language", "en")
        elif t == "response":
            q = self._pending.get(msg.get("id"))
            if q:
                q.put(msg.get("reply") or {})
        elif t == "event":
            ev = msg.get("event") or {}
            for fn in self._events.get(ev.get("event"), []) + self._any:
                threading.Thread(target=self._safe, args=(fn, ev), daemon=True).start()
        elif t == "action":
            fn = self._actions.get(msg.get("action"))
            if fn:
                threading.Thread(target=self._safe, args=(fn,), daemon=True).start()
        elif t == "shutdown":
            self.running = False

    def _safe(self, fn, *args):
        try:
            fn(*args)
        except Exception as e:  # never let a handler kill the plugin
            self.log("error: %r" % (e,))

    def run(self):
        for line in sys.stdin:
            line = line.strip()
            if not line:
                continue
            try:
                msg = json.loads(line)
            except ValueError:
                continue
            self._dispatch(msg)
            if not self.running:
                break
        self.running = False

    def start(self):
        """Runs the reader in the background (for plugins with their own loop)."""
        threading.Thread(target=self.run, daemon=True).start()
        return self


def load_config(defaults):
    """Merges config.json next to the plugin over `defaults`."""
    import os
    cfg = dict(defaults)
    path = os.path.join(os.path.dirname(os.path.abspath(sys.argv[0])), "config.json")
    try:
        with open(path, encoding="utf-8") as f:
            cfg.update(json.load(f))
    except FileNotFoundError:
        with open(path, "w", encoding="utf-8") as f:
            json.dump(cfg, f, indent=2, ensure_ascii=False)
    except ValueError:
        pass
    return cfg
