"""Le impostazioni dell'agente, chieste a ludusd che le custodisce (ARCHITETTURA §2, «Impostazioni»). Una variabile `LUDUS_*` vince, e
ludusd lo viene a sapere da questa lettura: la finestra lo scrive accanto alla voce."""

from __future__ import annotations

import os
from collections.abc import Mapping

_HELD = {
    "agent.owner_wait": ("LUDUS_OWNER_TIMEOUT_S", float),
    "agent.thinking": ("LUDUS_DEEPSEEK_THINKING", lambda v: v == "1"),
    "agent.walks": ("LUDUS_WALK", lambda v: v == "1"),
}


def read(daemon, env: Mapping[str, str] = os.environ, by: str | None = "agent") -> dict[str, bool | float | str | None]:
    """Il valore in uso di ogni voce. `DaemonError` se ludusd non le sa dire: senza i tetti scelti dal proprietario non si spende."""
    held = [{"setting": s, "var": var, "value": parse(env[var])} for s, (var, parse) in _HELD.items() if var in env]
    reply = daemon.request("settings_list", **({"by": by} if by else {}), **({"held": held} if held else {}))
    values = {r["setting"]: r["value"] for r in reply["settings"]["rows"]}
    return values | {h["setting"]: h["value"] for h in held}
