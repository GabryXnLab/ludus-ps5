"""Il giudice di Zenless (`verdict.py`) detto nei termini che `dodge_learn` capisce. Lo nomina `games/zzz/dodge.json`."""
from __future__ import annotations

from collections.abc import Sequence

from ludus.dodge_diary import Diary
from ludus.dodge_learn import Evidence
from ludus.verdict import CHIME_SURE, PERFECT, Signals, judge

CUE, CHIME, CROSS = "zzz_hear_cue", "zzz_hear_perfect", "zzz_hear_cross"
HEARS = frozenset({CUE, CHIME, CROSS})
FOREVER = 10**15


def evidence(presses: Sequence[int], s: Signals) -> Evidence:
    verdicts = judge([(p, "R1") for p in presses], s)
    return Evidence({v.at: v.evidence_at for v in verdicts if v.outcome == PERFECT},
                    [c for c, score in s.chimes if score >= CHIME_SURE], s.hits, s.blind)


def listened(d: Diary) -> tuple[list[int], Signals]:
    """Come `games/zzz/analisi/impara.py`: la croce vale da segnale solo se il suono non c'è stato."""
    cues, chimes = d.heard(CUE), d.heard(CHIME)
    alone = [c for c in d.heard(CROSS) if not any(abs(c - q) < 400 for q in cues) and not any(-150 < c - q < 400 for q in chimes)]
    # Una regola sospesa tace fino al riavvio del demone: da lì un silenzio non dice più niente.
    deaf = [(t, FOREVER) for t, rule in d.suspended if rule in (CUE, CHIME)]
    cues = sorted(cues + alone)
    # La regola scatta solo sopra la sua soglia: ogni suono nel diario è sicuro.
    return cues, Signals([(c, 1.0) for c in chimes], hits=d.hits(), attacks=cues, blind=d.gaps + deaf)
