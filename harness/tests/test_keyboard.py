import json
from pathlib import Path

import pytest

from ludus.keyboard import Grid, Key, keys_from_ocr, moves

FIX = Path(__file__).resolve().parents[2] / "fixtures" / "keyboard"


def load(name: str) -> Grid:
    d = json.loads((FIX / f"{name}.ocr.json").read_text())
    keys = keys_from_ocr(d["lines"], d["boxes"], tuple(d["crop"]), d["scale"])
    grid = Grid.from_keys(keys)
    assert grid is not None
    return grid


def test_solo_token_di_un_carattere_e_coordinate_a_schermo():
    keys = keys_from_ocr(["Ab", "G"], [[0, 0, 10, 10], [100, 200, 40, 40]], (175, 168, 755, 342), 2)
    assert keys == [Key("G", 175 + 60, 168 + 110)]


def test_griglia_maiuscole():
    g = load("ps5-it-abc-g")
    assert g.find("G") == (2, 4)  # fuoco misurato su G: riga a..l, quinta colonna
    assert g.find("Q") == (1, 0) and g.find("2") == (0, 1) and g.find("M") == (3, 6)
    assert g.find("g") is None
    assert round(g.px) in range(44, 47) and round(g.py) in range(41, 44)
    assert g.cell_of(396, 279) == (2, 4)


def test_griglia_minuscole_e_sequenza_provata_dal_vivo():
    g = load("ps5-it-abc-b-typed-ab")
    assert g.find("b") == (3, 4) and g.find("a") == (2, 0)
    # «Ab» dal fuoco su G: LT×4 su A, poi da A (2,0) a b (3,4) dopo il passaggio al minuscolo.
    assert moves((2, 4), (2, 0)) == "LT\nLT\nLT\nLT"
    assert moves((2, 0), g.find("b")) == "DN\nRT\nRT\nRT\nRT"


def test_ripiego_qwerty_solo_per_lettere_non_lette():
    g = load("ps5-it-abc-b-typed-ab")
    assert g.find("i") is None
    assert g.guess("i") == (1, 7)
    assert g.guess("l") == (2, 8)
    assert g.guess("t") == (1, 4)
    assert g.guess("à") is None


def test_moves():
    assert moves((1, 1), (1, 1)) == ""
    assert moves((3, 2), (1, 5)) == "UP\nUP\nRT\nRT\nRT"
    assert moves((0, 0), (2, 0)) == "DN\nDN"


def test_poche_letture_niente_griglia():
    assert Grid.from_keys([Key("a", 0, 0)]) is None


@pytest.mark.parametrize("name", ["ps5-it-abc-g", "ps5-it-abc-b-typed-ab"])
def test_ogni_tasto_letto_sta_nella_sua_cella(name):
    d = json.loads((FIX / f"{name}.ocr.json").read_text())
    g = load(name)
    keys = keys_from_ocr(d["lines"], d["boxes"], tuple(d["crop"]), d["scale"])
    for k in keys:
        assert abs(g.x0 + g.cell_of(k.cx, k.cy)[1] * g.px - k.cx) < g.px * 0.4
