"""Livello 1 della schivata imparata: tempi in ms, nessun contenuto del gioco."""
import json
import re
from dataclasses import replace
from functools import partial
from pathlib import Path

from ludus import dodge_learn
from ludus.dodge_learn import (
    AFTER_PERFECT,
    AGAIN,
    CUE,
    LIVE,
    RETIRED,
    SHADOW,
    Evidence,
    Game,
    Score,
    Trial,
    evaluate,
    held_out,
    learn,
    playable,
    score,
)
from ludus.verdict import Signals

PROFILE = Path(__file__).resolve().parents[2] / "games/zzz/dodge.json"
GAME = Game.load(PROFILE)
Step, steps = partial(dodge_learn.Step, GAME), partial(dodge_learn.steps, GAME)
CHAIN = GAME.general
GENERAL = {CUE: (110,), AFTER_PERFECT: (), AGAIN: ()}


def test_un_altro_gioco_ha_il_suo_giudice_e_le_sue_costanti():
    # Nessun segnale di Zenless: il nucleo vede solo ciò che il giudice gli dice.
    other = replace(GAME, judge=lambda presses, hits: Evidence({}, [], hits), lead=(50, 100), general={**CHAIN, CUE: (300,)})
    (s,) = dodge_learn.steps(other, "b", [1000], [1700], [])
    assert score((430,), s).lost == 1 and score((630,), s).won == 1
    assert learn([s]) == other.general


def test_il_nucleo_non_nomina_giochi():
    src = Path(dodge_learn.__file__).parent
    for f in ("dodge_learn.py", "dodge_service.py", "dodge_enemy.py", "dodge_versions.py", "dodge_pose.py", "precursor.py"):
        assert not re.search("zenless|zzz|ludus.verdict", (src / f).read_text(), re.IGNORECASE), f
    assert json.loads(PROFILE.read_text())["judge"] == "ludus.dodge_judge_zzz"


def rustler(battle, n=6, hit=680):
    return [Step(battle, CUE, hits=(hit + 10 * i,)) for i in range(n)]


def test_passi_dalle_ancore():
    s = steps("b", [1000], Signals(chimes=[(1290, 0.5)], hits=[2500]), [1104])
    assert [(x.kind, x.hits, x.presses) for x in s] == [(CUE, (), ((104, True),)), (AFTER_PERFECT, (1210,), ())]
    assert s[1].ready == (0, 1314)   # una schivata già spesa


def test_seconda_perfetta_della_serie_e_un_ancora_diversa():
    s = steps("b", [1000], Signals(chimes=[(1290, 0.5), (1960, 0.5)]), [1104, 1800])
    assert [x.kind for x in s] == [CUE, AFTER_PERFECT, AGAIN]


def test_suono_tardivo_segna_il_colpo():
    # Tasto a 1000, suono a 1300: il colpo era lì, quindi anche un tasto a 1130 l'avrebbe preso.
    s = steps("b", [900], Signals(chimes=[(1300, 0.5)]), [1000])[0]
    assert s.good == (20, 240)


def test_tratti_senza_segnale_contano_tutti_i_colpi():
    s = steps("b", [1000], Signals(chimes=[], hits=[500, 1480, 4000]), [], until=5000)
    assert [(x.kind, x.at, x.end, x.hits) for x in s] == [("free", 0, 1000, (500,)), (CUE, 1000, 2700, (480,)), ("free", 2700, 5000, (1300,))]
    assert evaluate(CHAIN, s) == Score(won=1, lost=2, empty=1)


def test_tratto_cieco_non_insegna():
    assert steps("b", [1000], Signals(chimes=[], blind=[(1200, 1500)]), []) == []


def test_colpo_preso_solo_con_l_anticipo_giusto():
    s = Step("b", CUE, hits=(700,))
    assert score((430,), s) == Score(won=1)
    assert score((110,), s) == Score(lost=1, empty=1)
    assert score((), s) == Score(lost=1)


def test_la_prova_vera_vince_sulla_stima():
    assert score((366,), Step("b", CUE, hits=(600,), presses=((366, False),))) == Score(lost=1, direct=1)


def test_esito_ignoto_non_e_una_riuscita():
    # Quel giorno fu perfetta a 450; di un tasto a 800 non si sa niente.
    assert score((800,), Step("b", CUE, presses=((450, True),))) == Score(unknown=1)


def test_colpo_mentre_i_tasti_sono_ignorati_si_conta_a_parte():
    assert score((), Step("b", CUE, hits=(500, 800))) == Score(lost=1, deaf=1)


def test_ricarica_e_distanza_minima():
    assert playable((110, 300, 500, 900), Step("b", CUE)) == [110, 500]
    assert playable((340, 1400), Step("b", AFTER_PERFECT, ready=(1300, 1350))) == [1400]


def test_impara_il_nemico_lento_che_un_tasto_subito_non_prende():
    data = rustler("a") + rustler("b") + rustler("c")
    got, _ = held_out(data)
    assert (got.won, got.lost, got.empty) == (18, 0, 0)
    assert evaluate(GENERAL, data).won == 0


def test_pochi_esempi_resta_la_strategia_generale():
    assert learn(rustler("a", 4)) == CHAIN


def test_promozione_solo_con_numeri_e_ritiro():
    t, plan = Trial("lento"), {**GENERAL, CUE: (430,)}
    for b in "ab":
        t.shadow(plan, GENERAL, rustler(b, 8))
    assert t.state == SHADOW and "1 battaglie" in t.why
    t.shadow(plan, GENERAL, rustler("c", 8))
    assert t.state == LIVE
    t.real([True] * 9 + [False])
    assert t.state == LIVE, "un errore su dieci con una promessa del 100 %"


def test_ritiro_se_va_peggio_della_promessa():
    t = Trial("x", state=LIVE, attacks=20, expected=16)
    t.real([True] * 8 + [False] * 2)
    assert t.state == LIVE
    t.real([False] * 8)
    assert t.state == RETIRED and "77%" in t.why


def test_pari_al_generale_non_si_promuove():
    t = Trial("x")
    for b in "abc":
        t.shadow(GENERAL, GENERAL, [Step(b, CUE, hits=(400,))] * 10)
    assert t.state == SHADOW and "non è provato" in t.why


def test_una_battaglia_sola_si_giudica_con_la_strategia_generale():
    got, plans = held_out(rustler("a"))
    assert list(plans) == [tuple(CHAIN.items())] and got.won + got.lost == 6
