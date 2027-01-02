"""Giudice dell'esito di una reazione in Zenless (DB.6b): dopo il fatto, a regole, senza modelli.

Riuscita = schivata perfetta, quella col rallentatore (proprietario, 1/1/2027). Le prove le dà il gioco: il suono della
perfetta, la scritta sotto il contatore, i punti vita in cifre. Ciò che non si può provare è `undetermined` e non
entra mai fra le riuscite. I segnali li estrae `games/zzz/analisi/segnali.py`.
"""
from __future__ import annotations

from dataclasses import dataclass, field

PERFECT, PARRY, ASSIST, HIT, SIMPLE, NOT_PERFECT, UNDETERMINED = (
    "perfetta", "parata", "assist", "colpito", "semplice", "non perfetta", "NON DETERMINABILE")

# Il suono esce 165-200 ms dopo il tasto; se si preme presto aspetta il colpo, fino a ~700.
CHIME_AFTER = (120, 750)
CHIME_SURE, CHIME_MAYBE = 0.27, 0.22
LABEL_AFTER_CHIME = (-100, 700)
ASSIST_AFTER = (100, 1300)
# Lampo viola dello scontro: 395-575 ms dopo L1 nelle 17 parate misurate. Chi entra cambia le cifre dei punti vita.
CLASH_AFTER = (200, 900)
CLASH_HIDES_HITS = (-450, 450)
HIT_AFTER = (-100, 700)   # poco prima del tasto = premuto a colpo già arrivato
# Dal segnale al colpo: la croce precede il colpo di 130-520 ms.
ATTACK_BEFORE, ATTACK_AFTER = 700, 150


@dataclass(frozen=True)
class Signals:
    """Istanti in ms sull'orologio della registrazione. `blind` = tratti senza contatore a schermo (filmati, menu)."""
    chimes: list[tuple[int, float]]
    perfect_labels: list[int] = field(default_factory=list)
    assist_labels: list[int] = field(default_factory=list)
    hits: list[int] = field(default_factory=list)
    attacks: list[int] = field(default_factory=list)
    blind: list[tuple[int, int]] = field(default_factory=list)
    clashes: list[int] = field(default_factory=list)


@dataclass(frozen=True)
class Verdict:
    at: int
    button: str
    outcome: str
    why: str
    evidence_at: int | None = None


def _first(xs: list[int], lo: int, hi: int) -> int | None:
    return min((x for x in xs if lo <= x <= hi), default=None)


def judge(presses: list[tuple[int, str]], s: Signals) -> list[Verdict]:
    """Un verdetto per pressione di R1 o L1. Un suono appartiene a una sola pressione: l'ultima che può averlo dato."""
    presses = sorted(presses)
    owner: dict[int, tuple[int, float]] = {}
    for c, score in sorted(s.chimes):
        near = [i for i, (p, _) in enumerate(presses) if CHIME_AFTER[0] <= c - p <= CHIME_AFTER[1]]
        if near and owner.get(near[-1], (0, 0.0))[1] < score:
            owner[near[-1]] = (c, score)
    parried: dict[int, int] = {}   # uno scontro appartiene al primo L1 che può averlo dato: una ripetizione non conta due volte
    for c in sorted(s.clashes):
        first = next((i for i, (p, b) in enumerate(presses) if b == "L1" and CLASH_AFTER[0] <= c - p <= CLASH_AFTER[1]), None)
        if first is not None:
            parried.setdefault(first, c)
    return [Verdict(p, b, PARRY, f"scontro viola a +{parried[i] - p} ms", parried[i]) if i in parried
            else _one(p, b, owner.get(i), s) for i, (p, b) in enumerate(presses)]


def real_hits(hits: list[int], clashes: list[int]) -> list[int]:
    """Senza i cali dati dal cambio di personaggio attorno a una parata: lì le cifre sono di un altro."""
    return [h for h in hits if not any(CLASH_HIDES_HITS[0] <= h - c <= CLASH_HIDES_HITS[1] for c in clashes)]


def _one(p: int, button: str, chime: tuple[int, float] | None, s: Signals) -> Verdict:
    if chime:
        c, score = chime
        label = _first(s.perfect_labels, c + LABEL_AFTER_CHIME[0], c + LABEL_AFTER_CHIME[1])
        if score >= CHIME_SURE or (score >= CHIME_MAYBE and label is not None):
            return Verdict(p, button, PERFECT, f"suono {score:.2f} a +{c - p} ms" + (" e scritta" if label is not None else ""), c)
        if score >= CHIME_MAYBE:
            return Verdict(p, button, UNDETERMINED, f"suono debole {score:.2f} senza scritta", c)
    hit = _first(s.hits, p + HIT_AFTER[0], p + HIT_AFTER[1])
    if hit is not None:
        return Verdict(p, button, HIT, f"punti vita calati a {hit - p:+d} ms", hit)
    if button == "L1" and (a := _first(s.assist_labels, p + ASSIST_AFTER[0], p + ASSIST_AFTER[1])) is not None:
        return Verdict(p, button, ASSIST, f"scritta a +{a - p} ms", a)
    if any(a < p + CHIME_AFTER[1] and p < b for a, b in s.blind):
        return Verdict(p, button, UNDETERMINED, "contatore non visibile")
    if (a := _first(s.attacks, p - ATTACK_BEFORE, p + ATTACK_AFTER)) is not None:
        return Verdict(p, button, SIMPLE, f"attacco a {a - p:+d} ms, nessun colpo e nessun suono", a)
    return Verdict(p, button, NOT_PERFECT, "nessun suono, colpo o attacco annunciato: semplice o a vuoto")
