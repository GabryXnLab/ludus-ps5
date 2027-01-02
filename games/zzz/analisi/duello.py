# duello.py cartella : criterio delle 8+8 battaglie di Ambusher, piano imparato contro regole vive (handoff/traccia-d/IMPARA.md, §«Prova dal vivo del piano di Ambusher»).
# Scritto e provato su dati finti prima di giocare: dopo la prima battaglia vera non si cambia. Legge ordine.txt (nome braccio secondi, in ordine di gioco) e, per battaglia,
# segnali-, suoni-, numero-, eventi- e meta-, come li lascia duello.sh. Il confronto si stampa solo a 8+8 valide: prima si dice quante ne mancano e se ci si deve fermare.
import json
import re
import sys
from dataclasses import dataclass
from itertools import combinations
from math import comb
from pathlib import Path

from ludus.damage_number import Spot, hits
from ludus.dodge_learn import Game
from ludus.verdict import SIMPLE, Signals, judge

PLAN, LIVE = "piano", "vive"
EACH, MAX_P = 8, 0.05
STOP_AFTER, STOP_AT = 10, 3         # 3 perfette o meno sui primi 10 attacchi del piano
MIN_SHARE = 0.9                     # una battaglia più corta di così si rifà
GAME = Game.load(Path(__file__).resolve().parents[1] / "dodge.json")


@dataclass(frozen=True)
class Battle:
    name: str
    arm: str
    attacks: tuple[bool, ...] = ()  # in ordine di tempo: perfetta, oppure primo colpo di una serie
    empty: int = 0                  # tasti né perfetti né in tempo per un colpo
    simple: int = 0                 # schivate semplici: fuori dal criterio, ma si dicono
    invalid: str = ""

    @property
    def rate(self):
        return sum(self.attacks) / len(self.attacks)


def battle(name, arm, presses, signals, game=GAME):
    """Gli attacchi di una battaglia: perfette più primo colpo di ogni serie. A meno di 760 ms da un altro colpo nessun tasto serve (§DB.15)."""
    dark = lambda t: any(a <= t <= b for a, b in signals.blind)
    presses = [p for p in presses if not dark(p)]
    won = [p for p in game.judge(presses, signals).perfect]
    first = [h for i, h in enumerate(signals.hits) if (not i or h - signals.hits[i - 1] >= game.deaf_after_hit + game.lead[0]) and not dark(h)]
    useful = lambda p: p in won or any(h - game.lead[1] <= p <= h - game.lead[0] for h in signals.hits)
    simple = sum(v.outcome == SIMPLE for v in judge([(p, game.button) for p in presses], signals))
    attacks = tuple(ok for _, ok in sorted([(p, True) for p in won] + [(h, False) for h in first]))
    return Battle(name, arm, attacks, sum(not useful(p) for p in presses), simple, "" if attacks else "nessun attacco")


def read(folder, name, arm, seconds):
    d = Path(folder)
    try:
        s, meta = json.loads((d / f"segnali-{name}.json").read_text()), json.loads((d / f"meta-{name}.json").read_text())
        film = [(t, [Spot(*q) for q in r]) for t, r in map(json.loads, (d / f"numero-{name}.jsonl").read_text().splitlines())]
        sounds, events = (d / f"suoni-{name}.txt").read_text(), (d / f"eventi-{name}.jsonl").read_text()
    except (OSError, ValueError) as e:
        return Battle(name, arm, invalid=f"non si legge: {e}")
    events = [json.loads(x)["event"] for x in events.splitlines() if x.endswith("}")]
    if any(e.get("type") == "rule_suspended" for e in events):
        return Battle(name, arm, invalid="regola sospesa")
    fired = {e["rule"] for e in events if e.get("type") == "reflex.fired"}
    if any(e.get("shadow") for e in events if e.get("type") == "reflex.fired"):
        return Battle(name, arm, invalid="in ombra: nessun tasto vero")
    mine = {PLAN: {"zzz_ambusher_cue", "zzz_ambusher_perfect", "zzz_ambusher_again"}, LIVE: {"zzz_ambusher_live_cue", "zzz_dodge_chain"}}[arm]
    if not fired or fired - mine:
        return Battle(name, arm, invalid=f"regole scattate: {sorted(fired) or 'nessuna'}")
    if s["press"]:
        return Battle(name, arm, invalid="ha premuto anche il proprietario")
    if not film or film[-1][0] - film[0][0] < seconds * 1000 * MIN_SHARE:
        return Battle(name, arm, invalid="troppo corta")
    # I segnali come in impara.py: la croce vale solo se il suono non c'è stato.
    cues = [int(float(a)) - meta["start_ms"] for a, _ in re.findall(r"([\d.]+) ms\s+punteggio ([\d.]+)", sounds)]
    cues += [c[0] for c in s["cross"] if not any(abs(c[0] - q) < 400 for q in cues) and not any(-150 < c[0] - q < 400 for q, _ in s["chimes"])]
    signals = Signals([tuple(c) for c in s["chimes"]], s["perfect_labels"], s["assist_labels"], hits(film), sorted(cues), [tuple(b) for b in s["blind"]])
    return battle(name, arm, [p for p, b in s["agent"] if b == GAME.button], signals)


def fisher(won, n, won0, n0):
    """Una coda: quante volte, per puro caso, `won` su `n` o più."""
    k = won + won0
    return sum(comb(n, i) * comb(n0, k - i) for i in range(won, min(n, k) + 1) if k - i <= n0) / comb(n + n0, k)


def permutation(rates, rates0):
    """Una coda, esatta, sulle quote delle battaglie: 12870 modi con 8+8."""
    pool, n = rates + rates0, len(rates)
    top = sum(rates) - 1e-9          # a bracci pari, una somma più alta vuol dire una media più alta
    return sum(sum(c) >= top for c in combinations(pool, n)) / comb(len(pool), n)


def stop(battles):
    first = [ok for b in battles if b.arm == PLAN and not b.invalid for ok in b.attacks][:STOP_AFTER]
    return len(first) == STOP_AFTER and sum(first) <= STOP_AT


def verdict(battles):
    """(stato, righe). Stato: «ferma», «continua», «passa», «non passa»."""
    good = {a: [b for b in battles if b.arm == a and not b.invalid][:EACH] for a in (PLAN, LIVE)}
    if stop(battles):
        return "ferma", [f"il piano ha {STOP_AT} perfette o meno sui primi {STOP_AFTER} attacchi: si smette"]
    if missing := {a: EACH - len(q) for a, q in good.items() if len(q) < EACH}:
        return "continua", ["mancano " + ", ".join(f"{n} battaglie {a}" for a, n in missing.items())]
    out, t = [], {}
    for a, q in good.items():
        won, n, empty = sum(sum(b.attacks) for b in q), sum(len(b.attacks) for b in q), sum(b.empty for b in q)
        t[a] = won, n, empty / n
        out.append(f"{a}: {won} perfette su {n} attacchi ({won / n:.0%}), a vuoto {empty} ({empty / n:.2f} per attacco), semplici {sum(b.simple for b in q)}, quote {' '.join(f'{b.rate:.0%}' for b in q)}")
    f = fisher(*t[PLAN][:2], *t[LIVE][:2])
    p = permutation([b.rate for b in good[PLAN]], [b.rate for b in good[LIVE]])
    fewer = t[PLAN][2] <= t[LIVE][2]
    out.append(f"Fisher p = {f:.4f}, permutazione p = {p:.4f}, scatti a vuoto {'non superiori' if fewer else 'SUPERIORI'}")
    return "passa" if f <= MAX_P and p <= MAX_P and fewer else "non passa", out


def main(folder):
    order = [x.split() for x in (Path(folder) / "ordine.txt").read_text().splitlines()]
    battles = [read(folder, n, a, int(s)) for n, a, s in order]
    for b in battles:
        print(b.name, f"NON VALE, si rifà: {b.invalid}" if b.invalid else f"vale, {len(b.attacks)} attacchi")
    state, lines = verdict(battles)
    print(*lines, state.upper(), sep="\n")
    return {"continua": 0, "passa": 0, "non passa": 1, "ferma": 3}[state]


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
