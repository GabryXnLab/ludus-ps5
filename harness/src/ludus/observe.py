"""Osservazione compatta (ARCHITETTURA §8.3, `proto/schemas/observation.schema.json`).

La percezione produce il dizionario completo; `delta` lo riduce a ciò che è cambiato sulla stessa
schermata e `render` lo scrive nel testo che vede l'LLM (~60-150 token).
"""

from __future__ import annotations

# Campi che, se uguali alla osservazione precedente sulla stessa schermata, non si ripetono.
_STICKY = ("focus", "el", "conf_low")
MAX_EL = 8
LOW_CONF = 0.7


def delta(prev: dict | None, cur: dict) -> dict:
    """`cur` intera se la schermata è cambiata (o è la prima), altrimenti solo i campi cambiati."""
    if prev is None or _screen(prev) != _screen(cur) or _screen(cur) is None:
        return dict(cur)
    out = {"t": cur["t"], "delta": True, "scr": cur["scr"]}
    for key in _STICKY:
        if cur.get(key) != prev.get(key):
            # focus perso o conf_low rientrata: nel delta va detto esplicitamente.
            out[key] = cur.get(key, None if key == "focus" else False if key == "conf_low" else [])
    for key in ("ev", "last"):
        if key in cur:
            out[key] = cur[key]
    return out


def _screen(obs: dict) -> str | None:
    scr = obs.get("scr")
    return scr["id"] if scr else None


def render(obs: dict) -> str:
    scr = obs.get("scr")
    # Né il tempo né la confidenza in cifre: cambiano a ogni corsa e a temperatura 0 bastavano a far divergere le
    # scelte di DeepSeek a schermo uguale (MISURE §Varianza); la confidenza bassa resta come «?».
    head = ["Δ"] if obs.get("delta") else []
    head.append(f"scr={scr['id']}{'?' if scr['conf'] < LOW_CONF else ''}" if scr else "scr=?")
    if "focus" in obs:
        head.append(f"focus={obs['focus'] if obs['focus'] is not None else '-'}")
    if obs.get("conf_low"):
        head.append("conf_low")
    lines = [" ".join(head)]
    el = obs.get("el")
    if el is not None and (el or obs.get("delta")):
        items = [_element(e) for e in el[:MAX_EL]]
        if len(el) > MAX_EL:
            items.append(f"+{len(el) - MAX_EL}")
        lines.append("el: " + (" ".join(items) if items else "-"))
    if obs.get("ev"):
        lines.append("ev: " + " · ".join(_event(e) for e in obs["ev"]))
    if "last" in obs:
        last = obs["last"]
        note = f" {last['note']}" if last.get("note") else ""
        lines.append(f"last: act\"{last['act']}\" →{note} {last['result']}")
    return "\n".join(lines)


def _element(e: dict) -> str:
    box = f"@{e['box'][0]},{e['box'][1]}" if "box" in e else ""
    return f"{e['n']}\"{e['text']}\"{box}"


def _event(e: dict) -> str:
    kind = e["type"]
    if kind == "notif":
        return f"+notif\"{e['text']}\""
    if kind == "reflex.fired":
        return f"reflex {e['rule']}" + (f"×{e['count']}" if e.get("count") else "")
    if kind == "audio":
        return f"audio:{e['label']}"
    if kind == "screen.changed":
        return f"screen {e.get('prev', '?')}→{e['screen']}"
    if kind == "unknown_screen":
        return "unknown_screen" + (f"~{e['best']}" if e.get("best") else "")
    if kind == "stream":
        return f"stream:{e['state']}"
    if kind.startswith(("goal.", "action.")):
        ref = e.get("goal_id") or e.get("action_id")
        return f"{kind} {ref}" + (f" {e['reason']}" if e.get("reason") else "")
    if kind == "safety":
        return f"safety:{e['reason']}"
    rest = {k: v for k, v in e.items() if k not in ("t", "type", "wake_agent")}
    return kind + (f" {rest}" if rest else "")
