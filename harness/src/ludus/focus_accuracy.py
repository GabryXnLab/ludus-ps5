"""Accuratezza del rilevatore del fuoco sugli input veri (F2.2): «effetto giusto su N input».

Legge gli agent.jsonl delle corse (~/.cache/ludus-trial/<etichetta>/<compito>/) e, per ogni act fatto di sole
frecce nella stessa direzione, confronta la nota dell'effetto con la direzione premuta: la verità è l'input, non
l'etichetta di una schermata. Giusto: «fuoco spostato» nella stessa direzione o, su/giù, «la lista è scorsa sotto il
fuoco». Sbagliato: «fuoco spostato» in un'altra direzione. Il resto (direzione ignota, bordo, schermata cambiata,
nessun effetto) non si giudica e si conta a parte. Solo libreria standard: gira anche su ludus-pc con `python3 -`.

Uso: python3 focus_accuracy.py [--dopo AAAA-MM-GG] <dir>…   (cerca agent.jsonl sotto ogni dir; --dopo tiene solo i log
scritti da quel momento, per misurare una sola versione del rilevatore; esce 0 solo con ≥ 100 input giudicati
e ≥ 95 % giusti, la prova di F2.2)
"""

import datetime
import json
import re
import sys
from collections import Counter
from pathlib import Path

WAY = {"UP": "su", "DN": "giù", "LT": "a sinistra", "RT": "a destra"}
MIN_JUDGED, MIN_ACCURACY = 100, 0.95  # prova di F2.2 decisa dal proprietario il 2026-11-28
MOVED = re.compile(r"fuoco spostato( giù| su| a destra| a sinistra)? \(zona")


def verdict(lan: str, out: str) -> str:
    """'giusto' | 'sbagliato' | un motivo per cui l'input non si giudica."""
    keys = {k.split(":")[0] for k in lan.split()}
    if len(keys) != 1 or not keys <= WAY.keys():
        return "non_freccia"
    if "last: act" not in out:
        return "rifiutato"
    want = WAY[keys.pop()]
    m = MOVED.search(out)
    if m:
        if not m.group(1):
            return "direzione_ignota"
        return "giusto" if m.group(1).strip() == want else "sbagliato"
    if "la lista è scorsa sotto il fuoco" in out:
        return "giusto" if want in ("su", "giù") else "sbagliato"
    if "bordo" in out:
        return "bordo"
    if "schermata cambiata" in out or "sei ancora nella home" in out:
        return "schermata"
    if "nessun effetto" in out:
        return "nessun_effetto"
    return "altro"


def measure(paths, since: float = 0) -> tuple[Counter, list]:
    count, wrong = Counter(), []
    for p in paths:
        for f in sorted(Path(p).rglob("agent.jsonl")):
            if f.stat().st_mtime < since:
                continue
            for line in f.open(encoding="utf-8"):
                d = json.loads(line)
                args = d.get("args") or {}
                if d.get("kind") != "tool" or d.get("name") != "act" or not isinstance(args.get("lan"), str):
                    continue
                v = verdict(args["lan"], d.get("out") or "")
                count[v] += 1
                if v == "sbagliato":
                    wrong.append((str(f.parent), args["lan"].split()[0], d["out"].split("→")[-1][:90].strip()))
    return count, wrong


def main(argv) -> int:
    since = 0.0
    if argv[:1] == ["--dopo"]:
        since = datetime.datetime.fromisoformat(argv[1]).timestamp()
        argv = argv[2:]
    count, wrong = measure(argv or ["."], since)
    judged = count["giusto"] + count["sbagliato"]
    for f, key, note in wrong:
        print(f"sbagliato {key}: {note}  [{f}]")
    print("conteggi:", dict(sorted(count.items())))
    if not judged:
        print("nessun input giudicabile")
        return 1
    print(f"accuratezza {count['giusto']}/{judged} = {count['giusto'] / judged:.1%} sugli input di frecce giudicabili")
    ok = judged >= MIN_JUDGED and count["giusto"] / judged >= MIN_ACCURACY
    print(f"prova F2.2 (≥ {MIN_JUDGED} input, ≥ {MIN_ACCURACY:.0%}):", "ok" if ok else "no")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
