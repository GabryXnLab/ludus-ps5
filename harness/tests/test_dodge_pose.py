"""Livello 2 della schivata imparata: immagini finte, tempi in ms."""
import pytest

np = pytest.importorskip("numpy")

from functools import partial
from pathlib import Path

from ludus import dodge_learn
from ludus.dodge_learn import CUE, FREE, Game, Score
from ludus.dodge_pose import (
    best_threshold,
    closeness,
    features,
    judge_pose,
    press_now,
    presses,
    since_anchor,
)

Step = partial(dodge_learn.Step, Game.load(Path(__file__).resolve().parents[2] / "games/zzz/dodge.json"))
T = np.arange(0, 2000, 50)
HIT = [Step("b", FREE, hits=(1000,), at=0, end=2000)]


def test_da_premere_solo_con_l_anticipo_giusto():
    y = press_now(T, HIT)
    assert (T[y].min(), T[y].max()) == (550, 750)   # più 80 ms di ritardo: 630-830, cioè 370-170 prima


def test_un_lampo_di_una_sola_immagine_non_preme():
    p = np.where(T == 600, 1.0, 0.0)
    assert presses(T, p, 0.5, HIT[0]) == ()
    assert presses(T, np.where((T == 600) | (T == 650), 1.0, 0.0), 0.5, HIT[0]) == (730,)


def test_prende_un_colpo_senza_segnale_e_conta_il_vuoto():
    p = np.where((T >= 600) & (T <= 700), 0.9, 0.0)
    assert judge_pose(T, p, 0.5, HIT) == Score(won=1)
    assert judge_pose(T, np.where(T < 150, 0.9, 0.0), 0.5, HIT) == Score(lost=1, empty=1)


def test_soglia_mai_se_la_posa_non_rende():
    assert best_threshold(lambda th: Score(empty=0 if th > 1 else 5)) > 1


def test_stessa_posa_con_altra_luce_si_somiglia():
    a = np.random.default_rng(0).integers(0, 200, (6, 16, 16)).astype(float)
    assert np.allclose((features(a) * features(a * 0.5 + 30)).sum(1), 1, atol=1e-4)


def test_vicinanza_nel_tempo_solo_con_lo_stesso_segnale():
    kind, tau = since_anchor(np.array([100, 600, 3000]), [Step("b", CUE, at=0, end=1700)])
    d = closeness((kind, tau), (kind, tau))
    assert d[0, 0] == 0 and d[0, 1] == pytest.approx(0.5) and d[0, 2] == 1
