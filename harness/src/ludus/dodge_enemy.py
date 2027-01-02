"""Chi è il nemico di una battaglia (handoff/traccia-d/IMPARA.md, voce I5): oggi solo i capi, dal ritratto accanto alla barra.

Una battaglia appartiene a un capo se il suo ritratto è a schermo dall'inizio ed è sempre lo stesso. Un ritratto mai visto
diventa «capo-N»; uno che somiglia a metà non si attribuisce. I nemici senza barra in alto restano ignoti.
"""
from __future__ import annotations

import json
from math import sqrt
from pathlib import Path

from ludus.dodge_diary import Diary

SAME = 0.8           # docs/MISURE.md §DB.17: lo stesso capo 0,89 o più, due volti della squadra 0,51, senza barra 0,09 o meno
OTHER = 0.65         # fra i due non si sa
FIRST = 10_000       # ms fra il primo segnale e il primo ritratto: oltre, la battaglia era cominciata con altri


def likeness(a: bytes, b: bytes) -> float:
    """Correlazione fra due ritratti in grigi: non conta se l'immagine è più chiara o più scura."""
    if len(a) != len(b):
        raise ValueError(f"ritratti di misura diversa: {len(a)} e {len(b)}")
    ma, mb = sum(a) / len(a), sum(b) / len(b)
    va, vb = [x - ma for x in a], [x - mb for x in b]
    size = sqrt(sum(x * x for x in va) * sum(x * x for x in vb))
    return sum(x * y for x, y in zip(va, vb)) / size if size else 0.0


class Bosses:
    """I capi già visti di un gioco, un file JSON nome → ritratto."""

    def __init__(self, path: Path):
        self.path = path
        # Il file che manca è «nessun capo visto»; uno illeggibile è un errore.
        self.known: dict[str, bytes] = {k: bytes.fromhex(v) for k, v in json.loads(path.read_text()).items()} if path.exists() else {}

    def who(self, d: Diary) -> str | None:
        marks = [t for t, _ in d.rules] + d.hits()
        if not d.faces or not marks or d.faces[0][0] > min(marks) + FIRST:
            return None
        faces = [f for _, f in d.faces]
        if any(likeness(faces[0], f) < SAME for f in faces):
            return None
        near = {name: likeness(faces[0], f) for name, f in self.known.items()}
        best = max(near, key=lambda n: near[n], default=None)
        if best is not None and near[best] >= SAME:
            return best
        if best is not None and near[best] > OTHER:
            return None
        # Un lampo può somigliare a una barra: per un nome nuovo ne servono due.
        if len(faces) < 2:
            return None
        name = f"capo-{len(self.known) + 1}"
        self.known[name] = faces[0]
        self._save()
        return name

    def _save(self) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        part = self.path.with_suffix(".part")
        part.write_text(json.dumps({k: v.hex() for k, v in self.known.items()}))
        part.replace(self.path)
