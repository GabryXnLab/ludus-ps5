"""Il numero del danno ricevuto (Zenless): dalle macchie rosse di ogni immagine agli istanti dei colpi (docs/MISURE.md §DB.15).

La cifra è rosso cupo con il bordo nero, nasce alta 15-17 px (su 640×360) e in circa 100 ms si rimpicciolisce a 8-10, poi
svanisce. Le scritte dei danni inflitti col fuoco sono arancioni; fiamme e vestiti rossi non hanno il bordo nero e non si
rimpiccioliscono sul posto.
"""
from __future__ import annotations

from collections.abc import Sequence
from typing import NamedTuple


class Spot(NamedTuple):
    y: int
    x: int
    h: int
    w: int
    area: int
    dark: float      # quota di bordo scuro attorno
    r: int = 150
    g: int = 16
    b: int = 36


BORN = (15, 18)      # altezza alla nascita
SHRINK = 0.78        # dopo, l'altezza scende almeno a questa quota
SHRINKS_BY = 350     # entro quanti ms si vede rimpicciolita: con tre o quattro cifre ci mette di più
SETTLE = 200         # le cifre dello stesso numero escono una alla volta, entro questi ms
NEAR = 45            # px fra la cifra nata e la stessa rimpicciolita: con l'inquadratura che gira si sposta
BORN_GREEN = 19      # appena nata è piena e netta; le scritte arancioni sovrapposte ne hanno di più
DARK_BORN, DARK_SMALL = 0.45, 0.25
RED, GREEN, BLUE = (130, 162), (5, 24), (26, 48)   # colore medio della cifra; i danni inflitti col fuoco hanno più verde


def _crimson(s: Spot) -> bool:
    return RED[0] <= s.r <= RED[1] and GREEN[0] <= s.g <= GREEN[1] and BLUE[0] <= s.b <= BLUE[1]


def _close(a: Spot, b: Spot, px: int) -> bool:
    return abs(a.y + a.h / 2 - b.y - b.h / 2) <= px and abs(a.x + a.w / 2 - b.x - b.w / 2) <= px


def hits(frames: Sequence[tuple[int, Sequence[Spot]]]) -> list[int]:
    """Istante (ms) in cui nasce ogni numero. Le cifre nate entro `SETTLE` l'una dall'altra sono un colpo solo."""
    out: list[int] = []
    last = -10**9
    for i, (t, spots) in enumerate(frames):
        for s in spots:
            if not BORN[0] <= s.h <= BORN[1] or s.w > 26 or s.dark < DARK_BORN or s.g > BORN_GREEN or not _crimson(s):
                continue
            before = (q for u, qs in reversed(frames[max(0, i - 4):i]) if t - u <= 150 for q in qs)
            if any(q.h >= 0.8 * s.h and _close(q, s, 12) for q in before):
                continue        # c'era già: non sta nascendo
            after = (q for u, qs in frames[i + 1:i + 12] if u - t <= SHRINKS_BY for q in qs)
            if any(6 <= q.h <= SHRINK * s.h and q.dark >= DARK_SMALL and _crimson(q) and _close(q, s, NEAR) for q in after):
                if t - last > SETTLE:
                    out.append(t)
                last = t
                break
    return out
