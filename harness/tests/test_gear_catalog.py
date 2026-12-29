import json
from pathlib import Path

import pytest

from ludus import gear_catalog as gc

FIXTURES = Path(__file__).parent / "fixtures" / "gear"
TABLES = json.loads((FIXTURES / "tables.json").read_text())


def fake_fetch(url: str) -> bytes:
    if url.endswith("README.md"):
        return b"> Game Version: 9.9.0</br>"
    pages = {
        gc.API + "character": {"roleList": [{"Id": 1}]},
        gc.API + "character/1": "character",
        gc.API + "weapon": {"weapons": [{"Id": 5}]},
        gc.API + "weapon/5": "weapon",
        gc.API + "echo": TABLES["echo"],
        gc.API + "item/2": {"Name": "Moneta di prova"},
        gc.API + "item/50": "item",
        gc.DATA + "BinData/role_level/rolelevelconsume.json": TABLES["role_level"],
        gc.DATA + "BinData/weapon/weaponlevel.json": TABLES["weapon_level"],
        gc.DATA + "BinData/VisionRecommend/phantomrecommend.json": TABLES["phantomrecommend"],
        gc.DATA + "BinData/VisionRecommend/refinerecommend.json": TABLES["refinerecommend"],
    }
    page = pages[url]
    if isinstance(page, str):
        return (FIXTURES / f"{page}.json").read_bytes()
    return json.dumps(page).encode()


def run(tmp_path: Path, fetch=fake_fetch):
    return gc.import_catalog("wuwa", fetch, tmp_path / "data", tmp_path / "cache")


def test_ascension_totals_and_step_offsets(tmp_path):
    target, catalog, warnings = run(tmp_path)
    assert not warnings
    assert json.loads(target.read_bytes()) == catalog
    tracks = catalog["roles"][0]["tracks"]
    # Un passo per livello con la tassa in crediti; l'ascensione si paga sul primo livello oltre il tetto.
    assert tracks["level"] == [
        {"to": 2, "cost": {"role_exp": 10, "shell_credit": 4}},
        {"to": 3, "cost": {"item_50": 4, "role_exp": 20, "shell_credit": 107}},
        {"to": 4, "cost": {"role_exp": 30, "shell_credit": 10}},
        {"to": 5, "cost": {"item_50": 8, "role_exp": 40, "shell_credit": 314}},
    ]
    # L'arma la scrive sul tetto precedente: stesso risultato solo spostando di un posto.
    assert catalog["weapons"][0]["tracks"]["weapon"] == [
        {"to": 2, "cost": {"weapon_exp": 1}},
        {"to": 3, "cost": {"item_50": 6, "shell_credit": 100, "weapon_exp": 2}},
        {"to": 4, "cost": {"weapon_exp": 3}},
        {"to": 5, "cost": {"item_50": 7, "shell_credit": 200, "weapon_exp": 4}},
    ]
    assert tracks["skill.normal"] == [{"to": 2, "cost": {"shell_credit": 15}}, {"to": 3, "cost": {"item_50": 3}}]
    assert tracks["inherent.1"] == [{"to": 1, "cost": {"shell_credit": 10}}]
    assert tracks["node.1"] == [{"to": 1, "cost": {"item_50": 1}}]
    assert catalog["resources"]["item_50"] == "Piuma di prova"
    assert catalog["sources"] == {"item_50": {"place": "Sfida di prova; Negozio"}}
    assert catalog["gear_sets"] == {"Eco di prova": ["Set di prova"]}


def test_guide_weights_and_mains(tmp_path):
    catalog = run(tmp_path)[1]
    guide = catalog["guides"][0]
    # Il nucleo abbina guida e personaggio per id: col nome ogni personaggio resterebbe senza guida.
    assert guide["role"] == catalog["roles"][0]["id"]
    assert guide["sets"] == ["Set di prova"]
    # Elemento 2 = fusion: il glacio dello stesso set serve ad altri.
    assert guide["mains"] == {"cost4": ["crit_rate", "crit_dmg"], "cost3": ["atk_pct", "fusion"]}
    assert guide["weights"] == {
        "atk": 0.3,
        "atk_pct": 0.7,
        "basic": 0.21,
        "crit_dmg": 1.0,
        "crit_rate": 1.0,
        "energy": 0.4,
        "skill": 0.35,
    }
    assert guide["source"] == "calcolata dai dati del client 9.9.0"


def test_support_and_undecidable_role():
    char = json.loads((FIXTURES / "character.json").read_text())
    char["Tags"] = [{"TagName": "Support and Healer"}]
    assert gc.weights_for(char, True)[0] == {"hp_pct": 0.7, "energy": 1.0}
    char["Tags"] = []
    weights, note = gc.weights_for(char, False)
    assert weights == {} and "non determinabili" in note


def test_override_wins(tmp_path):
    chosen = {"role": "Prova", "source": "a mano", "sets": [], "mains": {}, "weights": {"hp": 1}}
    path = tmp_path / "data/ludus/games/wuwa/guides.override.json"
    path.parent.mkdir(parents=True)
    path.write_text(json.dumps([chosen]))
    catalog = run(tmp_path)[1]
    assert catalog["guides"] == [chosen | {"role": catalog["roles"][0]["id"]}]


def test_network_error_keeps_old_catalog(tmp_path):
    target = run(tmp_path)[0]
    before = target.read_bytes()

    def broken(url: str) -> bytes:
        if url.endswith("weapon"):
            raise OSError("rete giù")
        return fake_fetch(url)

    with pytest.raises(gc.ImportFailed, match="api/en/weapon: rete giù"):
        run(tmp_path, broken)
    assert target.read_bytes() == before
    assert list(target.parent.iterdir()) == [target]
