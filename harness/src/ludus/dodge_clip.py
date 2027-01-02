"""I ritagli scritti da `ludusd` (`crates/ludusd/src/clips.rs`): una riga JSON, poi le immagini JPEG una dopo l'altra."""
from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class Clip:
    times: list[int]                # ms sull'orologio del demone, uno per immagine
    images: list[bytes]             # JPEG, `size`
    why: list[tuple[int, str]]      # (ms, `owner:R1` | `daemon:R1` | `rule:<id>`)
    size: tuple[int, int]
    epoch_ms: int                   # ora di calendario dello zero di `times`
    lost: int                       # persi dall'avvio del demone: se cresce fra due ritagli, qualcosa manca


def read(path: Path) -> Clip:
    """ValueError se il file non è intero o non è di questa versione."""
    head, _, body = path.read_bytes().partition(b"\n")
    h = json.loads(head)
    if h["v"] != 1:
        raise ValueError(f"{path.name}: versione {h['v']} sconosciuta")
    if len(h["len"]) != len(h["t"]) or sum(h["len"]) != len(body):
        raise ValueError(f"{path.name}: lunghezze che non tornano")
    images, at = [], 0
    for n in h["len"]:
        images.append(body[at:at + n])
        at += n
    return Clip(h["t"], images, [(t, w) for t, w in h["why"]], (h["width"], h["height"]), h["epoch_ms"], h["lost"])
