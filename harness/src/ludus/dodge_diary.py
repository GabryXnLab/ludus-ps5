"""Il diario d'ascolto scritto da `ludusd` (`crates/ludusd/src/listen.rs`): una riga d'intestazione, poi una riga JSON per fatto.

`ludusd` chiude un file (`.facts`) dopo dieci minuti o un minuto di silenzio; quelli aperti (`.facts.part`) non si leggono.
"""
from __future__ import annotations

import json
from dataclasses import dataclass, field
from pathlib import Path

from ludus.damage_number import Spot, hits


@dataclass
class Diary:
    epoch_ms: int                                           # ora di calendario dello zero dei tempi
    spots: list[tuple[int, list[Spot]]] = field(default_factory=list)
    rules: list[tuple[int, str]] = field(default_factory=list)    # (inizio del suono, o scatto; regola)
    facts: list[tuple[int, str]] = field(default_factory=list)    # `owner:R1`, `daemon:R1`, `rule:<id>`
    faces: list[tuple[int, bytes]] = field(default_factory=list)  # ritratto del capo, in grigi
    plans: list[tuple[int, str | None, int, bool]] = field(default_factory=list)   # da qui vale il piano di (nemico, numero, preme davvero)
    suspended: list[tuple[int, str]] = field(default_factory=list)
    lost: list[tuple[int, int]] = field(default_factory=list)     # persi dall'avvio del demone: attorno a un aumento manca qualcosa
    gaps: list[tuple[int, int]] = field(default_factory=list)     # fra l'ultima riga intera e quella che segnala una perdita

    def hits(self) -> list[int]:
        return hits(self.spots)

    def heard(self, rule: str) -> list[int]:
        return [t for t, r in self.rules if r == rule]


def parse(lines: list[str], epoch_ms: int = 0) -> Diary:
    """Le righe senza intestazione (`ludus reflex listen`). Un'ultima riga a metà, di un demone caduto, non conta."""
    d, before = Diary(epoch_ms), 0
    for i, line in enumerate(lines):
        try:
            n = json.loads(line)
        except json.JSONDecodeError:
            if i == len(lines) - 1:
                break
            raise
        t = n["t"]
        if "spots" in n:
            d.spots.append((t, [Spot(*s) for s in n["spots"]]))
        elif "rule" in n:
            d.rules.append((n.get("onset", t), n["rule"]))
        elif "face" in n:
            d.faces.append((t, bytes.fromhex(n["face"])))
        elif "plan" in n:
            d.plans.append((t, n["plan"], n.get("n", 0), n.get("live", False)))
        elif "fact" in n:
            d.facts.append((t, n["fact"]))
        elif "suspended" in n:
            d.suspended.append((t, n["suspended"]))
        elif "lost" in n:
            d.lost.append((t, n["lost"]))
            d.gaps.append((before, t + 1))
        else:
            raise ValueError(f"riga {i + 1} sconosciuta: {line[:80]}")
        before = t
    return d


def read(path: Path) -> Diary:
    """ValueError se non è di questa versione."""
    head, *lines = path.read_text().splitlines()
    h = json.loads(head)
    if h["v"] != 1:
        raise ValueError(f"{path.name}: versione {h['v']} sconosciuta")
    return parse(lines, h["epoch_ms"])
