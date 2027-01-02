"""Una versione nuova deve battere quella in uso; se delude si torna indietro da soli."""
import json
from functools import partial
from pathlib import Path

import pytest

from ludus import dodge_learn
from ludus.dodge_learn import CUE, FREE, Game
from ludus.dodge_versions import EnemyPlans

GAME = Game.load(Path(__file__).resolve().parents[2] / "games/zzz/dodge.json")
Step = partial(dodge_learn.Step, GAME)


def battle(name, hit, n=8):
    return [Step(name, CUE, hits=(hit + 5 * i,)) for i in range(n)]


def trained(hit=560, battles=5):
    # A 560-595 ms le regole vive (110 e 460) non arrivano: una preme presto, l'altra tardi.
    e = EnemyPlans(GAME, "lento")
    for i in range(battles):
        e.after_battle(battle(f"b{i}", hit))
    return e


def test_la_prima_battaglia_non_promuove_e_chi_batte_le_regole_vive_si():
    e = EnemyPlans(GAME, "lento")
    e.after_battle(battle("a", 560))
    assert e.plan == GAME.general
    e = trained()
    assert len(e.used) == 1 and 560 - 380 <= e.plan[CUE][0] <= 560 - 160


def test_versione_non_migliore_respinta():
    e = trained()
    before = e.plan
    for i in range(6):
        e.after_battle(battle(f"c{i}", 560))      # stesso nemico: lo sfidante è pari a quella in uso
    assert e.plan == before and len(e.used) == 1


def test_il_nemico_cambia_e_dal_vivo_delude_si_torna_al_generale():
    e = trained()
    e.after_battle(battle("d", 900), real=[False] * 10)
    assert e.plan == GAME.general and [v.trial.state for v in e.retired] == ["ritirata"]


def test_si_torna_alla_versione_precedente_e_non_al_generale():
    e = trained()
    first = e.plan
    for i in range(20):
        e.after_battle(battle(f"n{i}", 760, 12))     # ora i colpi arrivano più tardi
    assert len(e.used) == 2 and e.plan != first
    e.after_battle([], real=[False] * 30)
    assert e.plan == first


def test_salvare_e_rileggere_non_cambia_niente(tmp_path):
    e = trained()
    e.after_battle([Step("f", CUE, hits=(900,), presses=((110, None), (460, False)), good=(1, 2)), Step("f", FREE, hits=(5,))])
    e.save(tmp_path / "lento.json")
    assert EnemyPlans.load(GAME, "lento", tmp_path / "lento.json") == e
    assert EnemyPlans.load(GAME, "nuovo", tmp_path / "nuovo.json").examples == []
    (tmp_path / "rotto.json").write_text("{")
    with pytest.raises(json.JSONDecodeError):
        EnemyPlans.load(GAME, "rotto", tmp_path / "rotto.json")
