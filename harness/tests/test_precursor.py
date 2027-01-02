from functools import partial
from pathlib import Path

import numpy as np

from ludus import precursor
from ludus.dodge_learn import Game
from ludus.precursor import Track

Miner = partial(precursor.Miner, game=Game.load(Path(__file__).resolve().parents[2] / "games/zzz/dodge.json"))

KNELL, LAG = 7, 600     # il segnale vero: un vettore preciso, 600 ms prima del colpo


def battle(name, seed, strikes, extra=(), silent=()):
    r = np.random.default_rng(seed)
    t = np.arange(0, 20000, 20)
    x = r.normal(size=(len(t), 64)).astype(np.float32)
    knell = np.random.default_rng(KNELL).normal(size=64) * 4
    for s in [*(s - LAG for s in strikes if s not in silent), *extra]:
        x[s // 20] += knell
    return Track(name, t, x / np.linalg.norm(x, axis=1, keepdims=True), np.array(strikes))


A = battle("a", 1, (3000, 8000, 15000))
B = battle("b", 2, (4000, 9000, 13000))
C = battle("c", 3, (5000, 11000), extra=(16000,))


def test_finds_the_signal_and_presses_in_time_on_an_unseen_battle():
    signal, *rest = Miner([A, B, C]).mine(without=2)
    assert not rest and signal.covers == 6 and signal.false == 0 and abs(signal.lag - LAG) <= 60
    presses = signal.presses(C.t, C.x)
    assert [p - s for p, s in zip(presses, (5000, 11000))] == [-270, -270] or all(160 <= s - p <= 380 for p, s in zip(presses, (5000, 11000)))
    assert len(presses) == 3        # il terzo è a vuoto: lì il segnale c'è ma il colpo no


def test_strikes_without_any_signal_get_none():
    silent = [battle(n, s, k, silent=k) for n, s, k in (("a", 4, (3000, 8000, 15000)), ("b", 5, (4000, 9000, 13000)))]
    assert Miner(silent).mine() == []


def test_a_sound_heard_all_the_time_is_no_signal():
    noisy = [battle(n, s, k, silent=k, extra=tuple(range(600, 19000, 900))) for n, s, k in (("a", 6, (3000, 8100, 15000)), ("b", 7, (4000, 9000, 13700)))]
    assert Miner(noisy).mine() == []
