import json
from pathlib import Path

import pytest

from ludus import gear_catalog as gc

FIXTURES = Path(__file__).parent / "fixtures" / "gear"
TABLES = json.loads((FIXTURES / "tables.json").read_text())


WEBP = b"RIFF\x00\x00\x00\x00WEBPprova"


def fake_fetch(url: str) -> bytes:
    if url.startswith(gc.RESOURCES):
        return WEBP
    if url.endswith("README.md"):
        return b"> Game Version: 9.9.0</br>"
    pages = {
        gc.API + "character": {"roleList": [{"Id": 1}]},
        gc.API + "character/1": "character",
        gc.API + "weapon": {"weapons": [{"Id": 5, "Type": 2}]},
        gc.API + "weapon/5": "weapon",
        gc.API + "echo": TABLES["echo"],
        gc.API + "item/2": {"Name": "Moneta di prova"},
        gc.API + "item/50": "item",
        **{gc.API + f"item/{i}": {"Name": "Scorta"} for i in gc.PROFILE_ITEMS.values()},
        gc.DATA + "BinData/role_level/rolelevelconsume.json": TABLES["role_level"],
        gc.DATA + "BinData/weapon/weaponlevel.json": TABLES["weapon_level"],
        gc.DATA + "BinData/VisionRecommend/phantomrecommend.json": TABLES["phantomrecommend"],
        gc.DATA + "BinData/VisionRecommend/refinerecommend.json": TABLES["refinerecommend"],
    } | {
        f"{gc.DATA}BinData/phantom/{name}.json": [] for name in ("phantomitem", "phantomrarity", "phantommainpropitem", "phantomgrowth", "phantomfetter")
    }
    page = pages[url]
    if isinstance(page, str):
        return (FIXTURES / f"{page}.json").read_bytes()
    return json.dumps(page).encode()


def run(tmp_path: Path, fetch=fake_fetch):
    return gc.import_catalog("wuwa", fetch, tmp_path / "data", tmp_path / "cache")


def test_ascension_totals_and_step_offsets(tmp_path):
    target, catalog, warnings = run(tmp_path)
    # I dati di prova non hanno icone: l'unico avviso ammesso è il loro segnaposto.
    assert all(w.startswith("icone ") for w in warnings)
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


def test_alternate_look_shares_the_sets_of_its_echo(tmp_path):
    echo = lambda name, group: {"Name": name, "FetterGroups": [{"Id": group, "Name": f"Set {group}"}]}

    def fetch(url: str) -> bytes:
        if url != gc.API + "echo":
            return fake_fetch(url)
        more = [echo("Phantom: Uno", 91), echo("Uno", 92), echo("Phantom: Solo", 93)]
        return json.dumps({"Echo": TABLES["echo"]["Echo"] + more}).encode()

    sets = run(tmp_path, fetch)[1]["gear_sets"]
    assert set(sets["Phantom: Uno"]) == set(sets["Uno"]) == {"Set 91", "Set 92"}
    assert sets["Phantom: Solo"] == ["Set 93"]


def test_every_item_of_an_echo_gives_its_sets(tmp_path):
    group = lambda n: {"Id": n, "Name": f"Set {n}"}
    echoes = [{"Name": "Uno", "FetterGroups": [group(1)], "ItemIds": [10, 11, 99]}, {"Name": "Due", "FetterGroups": [group(2)]}, *TABLES["echo"]["Echo"]]
    items = [{"ItemId": 11, "FetterGroup": [2, 7]}, {"ItemId": 10, "FetterGroup": [1]}]
    pages = {gc.API + "echo": {"Echo": echoes}, gc.DATA + "BinData/phantom/phantomitem.json": items}
    _, catalog, _ = run(tmp_path, lambda url: json.dumps(pages[url]).encode() if url in pages else fake_fetch(url))
    assert catalog["gear_sets"]["Uno"] == ["Set 1", "Set 2"]


def test_an_echo_name_gives_its_slot_only_when_it_has_one_cost(tmp_path):
    echo = lambda name, rarity: {"Name": name, "Rarity": rarity, "FetterGroups": [{"Id": 1, "Name": "Set 1"}]}
    echoes = [echo("Uno", 0), echo("Tre", 1), echo("Capo", 3), echo("Doppio", 0), echo("Doppio", 2), echo("Nuovo", 9), *TABLES["echo"]["Echo"]]
    costs = [{"Rare": rare, "Cost": cost} for rare, cost in ((0, 1), (1, 3), (2, 4), (3, 4))]
    pages = {gc.API + "echo": {"Echo": echoes}, gc.DATA + "BinData/phantom/phantomrarity.json": costs}
    _, catalog, _ = run(tmp_path, lambda url: json.dumps(pages[url]).encode() if url in pages else fake_fetch(url))
    assert catalog["gear_slots"] == {"Capo": "cost4", "Tre": "cost3", "Uno": "cost1"}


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
    # Armi e soglie sono facoltative.
    for guide in (chosen, chosen | {"weapons": ["5"], "floors": {"energy": 120}}):
        path.write_text(json.dumps([guide]))
        catalog = run(tmp_path)[1]
        assert catalog["guides"] == [guide | {"role": catalog["roles"][0]["id"]}]
    path.write_text(json.dumps([chosen | {"soglie": {}}]))
    with pytest.raises(gc.ImportFailed, match="facoltativi"):
        run(tmp_path)


def test_alternatives_are_added_after_the_mains_of_the_guide(tmp_path):
    def guide(role, feet):
        return {"role": role, "source": "client", "mains": {"feet": feet, "body": ["hp_pct"]}}

    def catalog():
        roles = [{"id": "1", "name": "Clara"}, {"id": "2", "name": "Bailu"}, {"id": "3", "name": "Nuova"}]
        return {"roles": roles, "guides": [guide("1", ["atk_pct"]), guide("2", ["spd"])]}

    path = tmp_path / "alternatives.json"
    before = catalog()
    gc.add_alternatives(before, path)
    assert before == catalog(), "senza il file non cambia niente"
    more = {"role": "Clara", "source": "una guida", "mains": {"feet": ["spd", "atk_pct"]}}
    path.write_text(json.dumps([more]))
    after = catalog()
    gc.add_alternatives(after, path)
    changed = {"role": "1", "source": "client; alternative: una guida", "mains": {"feet": ["atk_pct", "spd"], "body": ["hp_pct"]}}
    assert after["guides"] == [changed, guide("2", ["spd"])]
    for wrong in (more | {"role": "Nuova"}, more | {"role": "Clar"}, more | {"mains": {"feet": ["velocità"]}}, more | {"mains": {"body": ["spd"]}}):
        path.write_text(json.dumps([wrong]))
        with pytest.raises(gc.ImportFailed):
            gc.add_alternatives(catalog(), path)


def test_who_can_wield_what(tmp_path):
    catalog = run(tmp_path)[1]
    [traits] = catalog["farm"]["traits"].values()
    assert (traits["element"], traits["kind"], traits["person"]) == ("fusion", "Main Damage Dealer", "Prova")
    role, weapon = catalog["roles"][0]["id"], catalog["weapons"][0]["id"]
    assert catalog["arms"] == {"roles": {role: "2"}, "weapons": {weapon: "2"}}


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


def with_icons(url: str) -> bytes:
    """Un Echo con un'icona raggiungibile, un set con un percorso interno."""
    if url == gc.API + "echo":
        group = {"Id": 1, "Name": "Set di prova", "Icon": "/Game/Aki/UI/T_Set.T_Set"}
        echo = TABLES["echo"]["Echo"] + [{"Name": "Eco", "IconSmall": gc.RESOURCES + "Data/eco.webp", "FetterGroups": [group]}]
        return json.dumps({"Echo": echo}).encode()
    return fake_fetch(url)


def test_icons_are_downloaded_once_and_recorded_as_relative_paths(tmp_path):
    asked: list[str] = []

    def fetch(url: str) -> bytes:
        asked.append(url)
        return with_icons(url)

    target, catalog, _ = run(tmp_path, fetch)
    path = catalog["icons"]["gear"]["Eco"]
    assert path.startswith("icons/") and (target.parent / path).read_bytes() == WEBP
    assert gc.RESOURCES + "Data/Game/Aki/UI/T_Set.webp" in asked
    assert "Set di prova" in catalog["icons"]["sets"]
    asked.clear()
    assert run(tmp_path, fetch)[1]["icons"] == catalog["icons"]
    assert not [u for u in asked if u.startswith(gc.RESOURCES)]


@pytest.mark.parametrize("answer", [OSError("404"), b"<html>bloccato</html>", WEBP + bytes(gc.MAX_ICON)])
def test_a_missing_or_broken_icon_is_a_placeholder_not_a_failure(tmp_path, answer):
    def fetch(url: str) -> bytes:
        if url.startswith(gc.RESOURCES):
            if isinstance(answer, Exception):
                raise answer
            return answer
        return with_icons(url)

    target, catalog, warnings = run(tmp_path, fetch)
    assert catalog["icons"]["gear"] == {}
    assert any(w.startswith("icone gear: ") for w in warnings)
    assert not list(target.parent.glob("icons/*"))
