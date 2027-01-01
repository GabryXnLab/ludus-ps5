"""Stato simbolico dagli eventi di ludusd e misure su un albero LAN."""

from __future__ import annotations

import time

from .observe import delta, render

# Eventi che entrano in `ev`: gli altri (action.*, screen.changed) sono già in `last` e `scr`.
_EV_TYPES = {"notif", "safety", "unknown_screen", "reflex.fired", "rule_suspended", "audio",
             "stream", "goal.done", "goal.failed", "owner_input", "action.preempted",
             "action.cancelled"}  # fmt: skip


class Perception:
    """Stato simbolico ricostruito dagli eventi di ludusd, per l'osservazione compatta."""

    def __init__(self, t0: float | None = None):
        self.t0 = time.monotonic() if t0 is None else t0
        self.t = 0.0
        self.scr: dict | None = None
        self.ev: list[dict] = []
        self.owner_active = False
        self.prev_obs: dict | None = None

    def feed(self, e: dict) -> None:
        self.t = max(self.t, float(e.get("t", 0.0)))
        kind = e.get("type")
        if kind == "screen.changed":
            self.scr = {"id": e["screen"], "conf": e["conf"]}
        elif kind == "unknown_screen":
            self.scr = None
        elif kind == "owner_input":
            self.owner_active = e.get("state") == "active"
        if kind in _EV_TYPES:
            self.ev.append(e)

    def observation(self, last: dict | None = None, el: list[dict] | None = None) -> dict:
        obs: dict = {"t": self.t, "scr": self.scr}
        if el is not None:
            obs["el"] = el
        if self.ev:
            obs["ev"], self.ev = self.ev, []
        if last is not None:
            obs["last"] = last
        return obs

    def text(self, obs: dict, full: bool = False) -> str:
        shown = dict(obs) if full else delta(self.prev_obs, obs)
        self.prev_obs = obs
        return render(shown)


def count_button(tree: dict, button: str) -> int:
    kind = tree["kind"]
    if kind == "press":
        return int(tree["button"] == button)
    if kind == "sequence":
        return sum(count_button(s, button) for s in tree["steps"])
    if kind == "parallel":
        return sum(count_button(t["action"], button) for t in tree["tracks"])
    return 0


def count_x(tree: dict) -> int:
    return count_button(tree, "X")


def lan_ms(tree: dict) -> int:
    """Durata nominale di un albero LAN, per il timeout dell'attesa di `action.done`."""
    kind = tree["kind"]
    if kind == "press":
        return tree["hold_ms"]
    if kind in ("trigger",):
        return tree["ms"]
    if kind == "wait":
        return tree["timeout_ms"]
    if kind == "stick":
        return tree["motion"].get("ms", 100)
    if kind == "sequence":
        return sum(lan_ms(s) for s in tree["steps"])
    return max(t["at_ms"] + lan_ms(t["action"]) for t in tree["tracks"])
