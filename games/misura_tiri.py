"""Con che peso esce ogni secondaria, misurato su un inventario letto: massima verosimiglianza per estrazioni senza rimpiazzo, sulla rarità
più alta. Dice anche quanti pezzi a +0 nascono col massimo di secondarie. Uso: misura_tiri.py <profile.json> <inventory.json|shelf.json> [+0]
Con «+0» solo i pezzi mai potenziati, che nessuno ha scelto di crescere. Chi ha smontato i pezzi brutti falsa comunque un po' la misura.
Con «--principali» stampa invece quante volte esce ogni principale per posto (e quanti pezzi per posto): i numeri di drops.json."""
import collections
import itertools
import json
import math
import sys


def pieces(path: str) -> list[dict]:
    data = json.load(open(path))
    return data["gear"] if isinstance(data, dict) else [x["item"]["gear"]["gear"] for x in data if "gear" in x["item"]]


def mains(profile: dict, gear: list[dict]) -> dict:
    """Posto → principale → conteggio, per ogni posto del profilo."""
    return {
        slot["id"]: {m: sum(g["slot"] == slot["id"] and g["main"] == m for g in gear) for m in slot["mains"]}
        for slot in profile["slots"]
    }


def fit(seen: collections.Counter, stats: list[str]) -> tuple[dict, collections.Counter, float]:
    """Pesi, conteggi e quanto i pesi spiegano meglio di «tutte uguali» (2·Δlog-verosimiglianza, da confrontare con χ²)."""
    weight, first = {s: 1.0 for s in stats}, None
    for _ in range(25):
        count, exposure, likely = collections.Counter(), collections.Counter(), 0.0
        for (subs, main), n in seen.items():
            whole, total, acc = sum(weight[s] for s in stats if s != main), 0.0, collections.Counter()
            # L'ordine d'uscita non si sa: si contano tutti, ognuno con la sua probabilità.
            for order in itertools.permutations(subs):
                left, chance, steps = whole, 1.0, []
                for s in order:
                    chance *= weight[s] / left
                    steps.append(left)
                    left -= weight[s]
                total += chance
                gone = set()
                for s, l in zip(order, steps):
                    for t in stats:
                        if t != main and t not in gone:
                            acc[t] += chance / l
                    gone.add(s)
            likely += n * math.log(total)
            count.update({s: n for s in subs})
            exposure.update({t: n * a / total for t, a in acc.items()})
        first = likely if first is None else first
        weight = {s: count[s] / exposure[s] for s in stats}
        scale = sum(weight.values())
        weight = {s: w / scale for s, w in weight.items()}
    return weight, count, 2 * (likely - first)


def main() -> None:
    profile = json.load(open(sys.argv[1]))
    top = max(r["id"] for r in profile["rarities"])
    stats = [s["stat"] for s in profile["subs"]]
    gear = [g for g in pieces(sys.argv[2]) if g["rarity"] == top]
    if "--principali" in sys.argv:
        kept = [g for g in gear if "+0" not in sys.argv or g["level"] == 0]
        for slot, counts in mains(profile, kept).items():
            print(slot, sum(counts.values()), json.dumps(counts))
        return
    print("secondarie a +0:", dict(collections.Counter(len(g["subs"]) for g in gear if g["level"] == 0)))
    gear = [g for g in gear if g["subs"] and ("+0" not in sys.argv or g["level"] == 0)]
    banned = lambda g: g["main"] if profile["main_excludes_sub"] and g["main"] in stats else ""
    weight, count, gain = fit(collections.Counter((frozenset(s["stat"] for s in g["subs"]), banned(g)) for g in gear), stats)
    print(f"{len(gear)} pezzi; contro «tutte uguali»: χ² {gain:.1f} con {len(stats) - 1} gradi")
    for s in stats:
        print(f"{s:12} {100 * weight[s]:5.2f} ± {100 * weight[s] / math.sqrt(count[s]):.2f}")


if __name__ == "__main__":
    main()
