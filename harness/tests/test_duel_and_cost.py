"""I due calcoli delle prove dal vivo (games/zzz/analisi/duello.py e misura_ascolto.py), su dati finti: il criterio è fissato qui prima di giocare."""
import importlib.util
import json
import random
from pathlib import Path

import pytest

from ludus.verdict import Signals

FOLDER = Path(__file__).resolve().parents[2] / "games/zzz/analisi"


def script(name):
    spec = importlib.util.spec_from_file_location(name, FOLDER / f"{name}.py")
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


duel, cost = script("duello"), script("misura_ascolto")
B, PLAN, LIVE = duel.Battle, duel.PLAN, duel.LIVE


def fight(plan, live, n=15, empty=(5, 10)):
    """8+8 battaglie alternate da `n` attacchi, con le perfette date per ognuna."""
    won = lambda k: tuple(i < k for i in range(n))
    return [b for p, v in zip(plan, live) for b in (B("p", PLAN, won(p), empty[0]), B("v", LIVE, won(v), empty[1]))]


def test_attacks_are_perfects_and_the_first_hit_of_each_series():
    # Perfetta a 1000; serie di tre colpi da 5000, l'ultimo a 800 ms dal secondo; il tasto a 4750 era in tempo, quello a 7000 no.
    s = Signals([(1180, 0.5)], hits=[5000, 5400, 6200], attacks=[900])
    b = duel.battle("b", PLAN, [1000, 4750, 7000], s)
    assert b.attacks == (True, False, False) and b.empty == 1


def test_blind_stretches_do_not_count():
    s = Signals([(1180, 0.5)], hits=[5000], blind=[(4000, 6000)])
    b = duel.battle("b", PLAN, [1000, 4100], s)
    assert b.attacks == (True,) and b.empty == 0


def test_fisher_and_permutation_known_values():
    assert duel.fisher(3, 4, 1, 4) == pytest.approx(17 / 70)     # la signora del tè
    assert duel.fisher(83, 120, 59, 120) < 0.01
    assert 0.05 < duel.fisher(65, 120, 59, 120)
    assert duel.permutation([0.9] * 8, [0.1] * 8) == pytest.approx(1 / 12870)
    assert duel.permutation([0.5] * 8, [0.5] * 8) == 1


def test_passes_only_with_both_tests_and_no_more_empty_presses():
    good = fight([10, 11, 10, 9, 11, 10, 12, 10], [7, 8, 7, 6, 8, 7, 9, 7])
    assert duel.verdict(good)[0] == "passa"
    assert duel.verdict(fight([10, 11, 10, 9, 11, 10, 12, 10], [7, 8, 7, 6, 8, 7, 9, 7], empty=(11, 10)))[0] == "non passa"
    assert duel.verdict(fight([7] * 8, [7] * 8))[0] == "non passa"
    # Fisher da solo direbbe di sì: tre battaglie fortunate non bastano alla permutazione.
    lucky = fight([15, 15, 15, 6, 6, 6, 6, 6], [7, 7, 7, 8, 7, 8, 7, 7])
    won = [sum(sum(b.attacks) for b in lucky if b.arm == a) for a in (PLAN, LIVE)]
    assert duel.fisher(won[0], 120, won[1], 120) <= 0.05 and duel.verdict(lucky)[0] == "non passa"


def test_no_comparison_before_the_end_and_bad_battles_are_replayed():
    bs = fight([15] * 8, [0] * 8)
    state, lines = duel.verdict(bs[:-1])
    assert state == "continua" and lines == ["mancano 1 battaglie vive"]
    bs[3] = B("v", LIVE, invalid="regola sospesa")
    assert duel.verdict(bs)[0] == "continua"
    assert duel.verdict([*bs, B("v", LIVE, (False,) * 15, 9)])[0] == "passa"


def test_stops_for_harm_only_on_the_plan():
    three, four = tuple(i < 3 for i in range(10)), tuple(i < 4 for i in range(10))
    assert duel.verdict([B("p", PLAN, three)])[0] == "ferma"
    assert duel.verdict([B("p", PLAN, four)])[0] == "continua"
    assert duel.verdict([B("p", PLAN, three[:9])])[0] == "continua"
    assert duel.verdict([B("v", LIVE, three), B("p", PLAN, invalid="troppo corta")])[0] == "continua"


def test_false_alarm_and_power_on_simulated_battles():
    """Come nell'handoff: 69 contro 49 % si vede circa 9 volte su 10; a bracci uguali passa al più una volta su venti."""
    rng = random.Random(7)
    def share(p, q, times=60):
        draw = lambda r: [sum(rng.random() < r for _ in range(15)) for _ in range(8)]
        return sum(duel.verdict(fight(draw(p), draw(q)))[0] == "passa" for _ in range(times)) / times
    assert share(0.69, 0.49) >= 0.75
    assert share(0.49, 0.49) <= 0.10


def recorded(folder, name, rule="zzz_ambusher_cue", **over):
    """Una battaglia finta coi file di duello.sh: segnale a 1000, tasto a 1150, perfetta; un colpo a 5000."""
    digit = lambda h: [150, 320, h, 9, 60, 0.7, 150, 16, 36]
    film = [(t, [digit(16 if t < 5100 else 9)] if 5000 <= t < 5800 else []) for t in range(0, 60_000, 50)]
    s = {"press": [], "agent": [[1150, "R1"]], "chimes": [[1330, 0.5]], "perfect_labels": [], "assist_labels": [], "blind": [], "cross": [], **over}
    event = {"type": "reflex.fired", "rule": rule, "shadow": False}
    for file, text in {f"segnali-{name}.json": json.dumps(s), f"meta-{name}.json": '{"start_ms": 7000}', f"suoni-{name}.txt": "8000.0 ms  punteggio 0.40\n",
                       f"numero-{name}.jsonl": "\n".join(map(json.dumps, film)), f"eventi-{name}.jsonl": json.dumps({"t_ms": 8110, "event": event}) + "\n"}.items():
        (folder / file).write_text(text)


def test_reads_a_battle_from_its_files(tmp_path, capsys):
    recorded(tmp_path, "a")
    b = duel.read(tmp_path, "a", PLAN, 60)
    assert (b.attacks, b.empty, b.invalid) == ((True, False), 0, "")
    (tmp_path / "ordine.txt").write_text("a piano 60\nmanca vive 60\n")
    assert duel.main(tmp_path) == 0
    out = capsys.readouterr().out
    assert "a vale, 2 attacchi" in out and "manca NON VALE" in out and out.endswith("CONTINUA\n")


def test_battles_that_do_not_count(tmp_path):
    recorded(tmp_path, "a")
    assert "regole" in duel.read(tmp_path, "a", LIVE, 60).invalid
    assert "corta" in duel.read(tmp_path, "a", PLAN, 90).invalid
    recorded(tmp_path, "b", press=[[3000, "R1"]])
    assert "proprietario" in duel.read(tmp_path, "b", PLAN, 60).invalid
    with (tmp_path / "eventi-a.jsonl").open("a") as f:
        f.write('{"t_ms": 9000, "event": {"type": "rule_suspended", "rule": "zzz_ambusher_cue", "reason": "x"}}\n')
    assert "sospesa" in duel.read(tmp_path, "a", PLAN, 60).invalid


def measured(folder, fps=(30, 30), cpu=(40, 55), lag=(105, 107), fires=15, clips=9):
    """Registro di quattro blocchi da 100 s: coppie (senza, con)."""
    log = []
    for n, arm in enumerate(("senza", "con", "con", "senza"), 1):
        on = arm == "con"
        log.append(f"blocco {n} {arm}")
        log += [f"campione {i * 10**10} frames {i * 10 * fps[on]} cpu {i * 10 * cpu[on]} rss {300000 + 60000 * on} pc {i * 1500}" for i in range(11)]
        log.append(f"raccolti {clips * on} diari {int(on)} kb 9000 persi {2 if on else ''}")
        events = [{"t_ms": i, "event": {"type": "reflex.fired", "rule": r, "lat_ms": lag[on] + i % 5, "shadow": True}} for i in range(fires) for r in cost.RULES]
        (folder / f"eventi-{n}.jsonl").write_text("\n".join(map(json.dumps, events)) + '\n{"t_ms": 9, "ev')
    (folder / "misura.log").write_text("\n".join([*log, "finita", "ripristinato"]))


def test_cost_of_collecting(tmp_path, capsys):
    measured(tmp_path)
    off, on = (cost.arm(cost.blocks(tmp_path), a) for a in ("senza", "con"))
    assert (off["fps"], off["cpu"], on["cpu"]) == pytest.approx((30, 0.40, 0.55)) and on["lost"] == 4
    assert cost.verdict(off, on) == ([], []) and cost.main(tmp_path) == 0 and "non rallenta" in capsys.readouterr().out


@pytest.mark.parametrize("change, word", [({"fps": (30, 29)}, "immagini"), ({"cpu": (40, 95)}, "core"), ({"lag": (105, 120)}, "p95")])
def test_cost_too_high(tmp_path, change, word):
    measured(tmp_path, **change)
    bad, unknown = cost.verdict(*(cost.arm(cost.blocks(tmp_path), a) for a in ("senza", "con")))
    assert word in bad[0] and not unknown


def test_cost_that_cannot_be_told(tmp_path):
    measured(tmp_path, fires=5)
    bad, unknown = cost.verdict(*(cost.arm(cost.blocks(tmp_path), a) for a in ("senza", "con")))
    assert not bad and len(unknown) == 2
    measured(tmp_path, clips=0)
    with pytest.raises(ValueError, match="non ha scritto"):
        cost.blocks(tmp_path)
    (tmp_path / "misura.log").write_text("errore stream non su")
    with pytest.raises(ValueError, match="stream"):
        cost.blocks(tmp_path)
