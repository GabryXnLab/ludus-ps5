"""Il capo si riconosce dal ritratto; nel dubbio la battaglia non è di nessuno."""
import json
from random import Random

import pytest

from ludus.dodge_diary import Diary
from ludus.dodge_enemy import OTHER, SAME, Bosses, likeness


def portrait(seed):
    r = Random(seed)
    return bytes(r.randrange(20, 200) for _ in range(165))


def mixed(a, b, k):
    return bytes(round(x * (1 - k) + y * k) for x, y in zip(a, b))


def battle(*faces, start=1000, first=0):
    return Diary(0, rules=[(start, "segnale"), (start + 9000, "segnale")], faces=[(start + first + 5000 * i, f) for i, f in enumerate(faces)])


A, B = portrait(1), portrait(2)


def test_lo_stesso_capo_anche_piu_chiaro_e_dopo_un_riavvio(tmp_path):
    b = Bosses(tmp_path / "zzz.json")
    assert [b.who(battle(A, A)), b.who(battle(B, B)), b.who(battle(A))] == ["capo-1", "capo-2", "capo-1"]
    assert Bosses(tmp_path / "zzz.json").who(battle(bytes(x + 40 for x in A))) == "capo-1"


def test_nel_dubbio_nessuno(tmp_path):
    b = Bosses(tmp_path / "zzz.json")
    b.who(battle(A, A))
    half = next(m for k in range(100) if OTHER < likeness(A, m := mixed(A, B, k / 100)) < SAME)
    assert b.who(battle(half, half)) is None
    assert b.who(battle(A, B)) is None                       # due capi
    assert b.who(battle(A, A, first=20_000)) is None         # cominciata con altri nemici
    assert b.who(battle()) is None                           # senza barra
    assert b.who(battle(B)) is None                          # una sola immagine non basta per un nome nuovo
    assert list(b.known) == ["capo-1"]


def test_un_elenco_illeggibile_non_e_un_elenco_vuoto(tmp_path):
    (tmp_path / "zzz.json").write_text("{")
    with pytest.raises(json.JSONDecodeError):
        Bosses(tmp_path / "zzz.json")


def test_la_somiglianza_e_quella_di_ludusd():
    """Lo stesso numero sta nel test di `crates/ludusd/src/learned.rs`."""
    face = lambda k: bytes(i * k % 256 for i in range(165))
    assert likeness(face(1), face(3)) == pytest.approx(0.449243226, abs=1e-6)
