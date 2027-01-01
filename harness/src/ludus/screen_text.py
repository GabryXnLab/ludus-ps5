"""Funzioni pure su zone del fuoco e righe OCR: colonna, effetto di un'azione, riga a fuoco."""

from __future__ import annotations

import difflib
import re

_VOLATILE = re.compile(r"\d\s*%|\d{1,2}[:.]\d{2}\b")  # percentuali e orari cambiano a ogni lettura

_CLOCK = re.compile(r"\d{1,2}:\d{2}")


def _same_place(a: list[int], b: list[int]) -> bool:
    """Due zone del fuoco con il centro a meno di 16 px: la stessa icona (la soglia di `effect_note`)."""
    return max(abs((a[0] + a[2] / 2) - (b[0] + b[2] / 2)), abs((a[1] + a[3] / 2) - (b[1] + b[3] / 2))) <= 16


def _inside(a: list[int], b: list[int], m: int = 8) -> bool:
    """Zona `a` contenuta nel riquadro `b` (margine `m`): un cambio dentro il riquadro del fuoco, non un fuoco nuovo."""
    return a[0] >= b[0] - m and a[1] >= b[1] - m and a[0] + a[2] <= b[0] + b[2] + m and a[1] + a[3] <= b[1] + b[3] + m


def _same_label(a: str, b: str) -> bool:
    """Stessa voce a meno del rumore dell'OCR (varianza-26 c03: «Catture e rasmissioni» / «Catture e trasmissioni»)."""
    return difflib.SequenceMatcher(None, a, b).ratio() >= 0.85

EDGE_HINT = ("; fine delle voci in quella direzione: se l'obiettivo non è fra quelle viste, sta dentro una di esse, "
             "apri con X la più probabile")

COLUMN_MAX = 25
COLUMN_X_TOL = 40  # px a 1280×720: le voci di una lista hanno lo stesso bordo sinistro, le descrizioni a fianco no


def column_lines(lines: list[str], boxes: list[list[int]], zone: list[int] | None) -> list[str]:
    """Righe della colonna del fuoco, dall'alto: bordo sinistro vicino a quello della prima voce dentro la zona, o
    senza zona il bordo sinistro più comune. Le descrizioni del pannello a destra (impostazioni_sistema) restano fuori."""
    rows = [(b[0], b[1], t.strip()) for t, b in zip(lines, boxes)
            if len(t.strip()) > 1 and not _CLOCK.fullmatch(t.strip()) and not _VOLATILE.search(t)]
    if not rows:
        return []
    if zone:
        zx, zy, zw, zh = zone
        inside = [x for x, y, _ in rows if zx - COLUMN_X_TOL <= x <= zx + zw and zy - 10 <= y <= zy + zh]
        left = min(inside) if inside else None
    else:
        left = None
    if left is None:
        xs = [x for x, _, _ in rows]
        left = max(xs, key=lambda c: sum(abs(x - c) <= COLUMN_X_TOL for x in xs))
    return [t for x, y, t in sorted(rows, key=lambda r: r[1]) if abs(x - left) <= COLUMN_X_TOL]


def merge_column(old: list[str], new: list[str]) -> list[str]:
    """Unisce due letture della stessa lista che scorre: le voci nuove entrano dopo l'ultima già vista che le precede
    (scorrendo giù) o prima della prima (scorrendo su). varianza-28 c03: l'osservazione dava 8 voci e «+1», il resto
    solo nelle immagini, e al bordo l'agente non poteva escludere «Risparmio energetico» dal primo livello."""
    out = list(old)
    pos = -1
    for t in new:
        j = next((i for i, o in enumerate(out) if _same_label(o, t)), None)
        if j is None:
            out.insert(pos + 1, t)
            pos += 1
        else:
            pos = j
    return out[:COLUMN_MAX]

ROW_OVERLAP_TOL = 4  # px a 1280×720: fuochi di righe vicine che si toccano


def effect_note(e: dict) -> str:
    """Nota compatta per l'agente da un evento action.effect."""
    kind = e.get("effect")
    if kind == "none":
        note = "nessun effetto visibile (input forse perso)"
    elif kind == "focus" and e.get("to"):
        x, y, w, h = e["to"]
        way = ""
        if e.get("from"):
            fx, fy, fw, fh = e["from"]
            dx, dy = (x + w / 2) - (fx + fw / 2), (y + h / 2) - (fy + fh / 2)
            # Righe delle Impostazioni (varianza-25/33, cancello2-17 c03): il riquadro prima o dopo è a volte solo un
            # pezzo della riga e il centro scorre di lato più che in giù. Un tasto muove lungo un asse: riquadri che
            # condividono metà della larghezza, o pezzi di riga alti uguali a una riga di distanza, sono in colonna.
            overlap = min(x + w, fx + fw) - max(x, fx)
            column = overlap >= min(w, fw) / 2 or (h >= 40 and abs(h - fh) <= 4 and abs(dy) >= 0.8 * h)
            # f22-dump-36b t19/t25: ↑ da una copertina della home (110,80 122×120) porta il fuoco sulla scheda attiva
            # in alto (174,16 274×52), più a destra che sopra; riquadri in righe diverse (fasce verticali disgiunte)
            # sono una mossa su/giù comunque cada il centro.
            rows_apart = min(y + h, fy + fh) - max(y, fy) <= ROW_OVERLAP_TOL
            if max(abs(dx), abs(dy)) > 16:
                vertical = column or rows_apart or abs(dy) >= abs(dx)
                way = (" giù" if dy > 0 else " su") if vertical else (" a destra" if dx > 0 else " a sinistra")
        note = f"fuoco spostato{way} (zona {x},{y} {w}×{h})"
    elif kind == "screen":
        # Senza percentuale: cambiava fra corse uguali e con lei il prompt (MISURE §Varianza).
        note = "schermata cambiata"
    else:
        note = "piccoli cambi senza fuoco"
    if e.get("settled") is False:
        note += ", schermo ancora in movimento"
    return note


def centered_label(lines: list[str], boxes: list[list[int]]) -> str | None:
    """La riga OCR della striscia che sta sopra il centro dell'icona (riquadri a 1280×720 della striscia)."""
    best = None
    for text, (bx, _, bw, _) in zip(lines, boxes):
        if not text.strip() or not bx <= 640 <= bx + bw:
            continue
        d = abs(bx + bw / 2 - 640)
        if best is None or d < best[0]:
            best = (d, text.strip())
    return best[1] if best else None


def shown_lines(lines: list[str], boxes: list[list[int]]) -> tuple[list[str], list[list[int]]]:
    """Righe OCR da mostrare all'agente, senza l'ora della PS5 e i glifi di un carattere (icone lette come «曲»,
    «心», «Q»): a temperatura 0 cambiavano il prompt fra due corse uguali e con lui le scelte (MISURE §Varianza)."""
    keep = [i for i, t in enumerate(lines) if len(t.strip()) > 1 and not _CLOCK.fullmatch(t.strip())]
    return [lines[i] for i in keep], [boxes[i] for i in keep if i < len(boxes)]


def focused(boxes: list[list[int]], zone: list[int] | None) -> int | None:
    """Numero (da 1) della riga di testo che sta di più dentro la zona del fuoco, o None."""
    if not zone:
        return None
    zx, zy, zw, zh = zone
    best, best_area = None, 0
    for i, (x, y, w, h) in enumerate(boxes):
        area = max(0, min(x + w, zx + zw) - max(x, zx)) * max(0, min(y + h, zy + zh) - max(y, zy))
        # Metà della riga dentro la zona: una riga vicina che la sfiora non è il fuoco.
        if area * 2 >= w * h > 0 and area > best_area:
            best, best_area = i + 1, area
    return best
