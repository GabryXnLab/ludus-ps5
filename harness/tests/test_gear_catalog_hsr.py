"""L'importatore di Honkai: Star Rail su pagine finte con la forma di quelle vere."""

import json

import pytest

from ludus import gear_catalog as gc

PNG = b"\x89PNG\r\n\x1a\nprova"
CREDIT = {"id": "2", "num": 100}


def point(anchor, levels, skill=None, properties=()):
    return {
        "anchor": anchor,
        "max_level": len(levels),
        "level_up_skills": [{"id": skill}] if skill else [],
        "levels": [{"properties": list(properties), "materials": m} for m in levels],
    }


def role(role_id, name, path, trees=("t1", "t2", "t3", "t4")):
    return {"id": role_id, "name": name, "path": path, "element": "Thunder", "skill_trees": list(trees), "icon": f"icon/{role_id}.png"}


def tables():
    caps = [[CREDIT, {"id": "50", "num": n}] for n in range(1, 7)] + [[]]
    # Al livello 80 si sommano 79 passi.
    grows = {s: {"base": 100, "step": 10} for s in ("hp", "atk", "def")} | {"spd": {"base": 100, "step": 0}}
    grows |= {"crit_rate": {"base": 0.05, "step": 0}, "crit_dmg": {"base": 0.5, "step": 0}}
    return {
        "info": {"version": "9.9"},
        "characters": {
            "1": role("1", "Ann", "A", ("t1", "t2", "t3", "t4", "t1bis")),
            "2": role("2", "Twin", "A"),
            "3": role("3", "Twin", "B"),
            "8001": role("8001", "{NICKNAME}", "A"),
            "8002": role("8002", "{NICKNAME}", "A"),
        },
        "character_promotions": {k: {"materials": caps, "values": [{}] * 6 + [grows]} for k in ("1", "2", "3", "8001", "8002")},
        "character_skills": {"s1": {"type": "Normal"}},
        "character_skill_trees": {
            "t1": point("Point01", [[], [CREDIT]], "s1"),
            "t1bis": point("Point01", [[], [CREDIT]], "s1"),
            "t2": point("Point05", [[]]),
            "t3": point("Point06", [[CREDIT]]),
            "t4": point("Point09", [[CREDIT]], properties=[{"type": "HPAddedRatio", "value": 0.04}, {"type": "SpeedDelta", "value": 2}]),
        },
        "light_cones": {"20": {"id": "20", "name": "Cone", "path": "A", "rarity": 4, "icon": "icon/20.png"}},
        "light_cone_promotions": {"20": {"materials": caps, "values": [{}] * 6 + [grows]}},
        "light_cone_ranks": {"20": {"properties": [[{"type": "BaseSpeed", "value": 12}, {"type": "CriticalChanceBase", "value": 0.18}], [{"type": "BaseSpeed", "value": 14}, {"type": "CriticalChanceBase", "value": 0.21}]]}},
        "relics": {
            "1": {"name": "Hat", "set_id": "101", "icon": "icon/hat.png"},
            "2": {"name": "Hat", "set_id": "101", "icon": "icon/hat.png"},
        },
        "relic_sets": {
            "101": {"name": "Four", "icon": "icon/4.png", "desc": ["a", "b"], "properties": [[{"type": "SpeedAddedRatio", "value": 0.06}], []]},
            "301": {"name": "Two", "icon": "icon/2.png", "desc": [""], "properties": [[]]},
        },
        "relic_main_affixes": {f"5{n}": {"affixes": {"1": {"property": "SpeedDelta", "base": 4.032, "step": 1.4}}} for n in range(1, 7)},
        "items": {k: {"name": f"Item {k}", "icon": f"icon/i{k}.png", "come_from": ["Here"]} for k in ("2", "50", "213", "223")},
        "paths": {"A": {"name": "Alpha"}, "B": {"name": "Beta"}},
        "elements": {"Thunder": {"icon": "icon/thunder.png"}},
        "AvatarRelicRecommend": [
            {
                "AvatarID": 1,
                "Set4IDList": [101],
                "Set2IDList": [301],
                "PropertyList3": ["CriticalChanceBase"],
                "PropertyList4": ["SpeedDelta"],
                "PropertyList5": ["IceAddedRatio", "ThunderAddedRatio"],
                "PropertyList6": ["SPRatioBase"],
                "SubAffixPropertyList": ["SpeedDelta", "CriticalChanceBase"],
            }
        ],
        "AvatarEquipRecommend": [{"AvatarID": 1, "EquipmentList": [20]}],
        "CocoonConfig": [
            {"ID": 7, "MappingInfoID": 70, "FarmType": "RELIC", "StaminaCost": 40},
            {"ID": 7, "MappingInfoID": 70, "FarmType": "RELIC", "StaminaCost": 40, "WorldLevel": 6},
            {"ID": 8, "MappingInfoID": 80, "FarmType": "COCOON2", "StaminaCost": 30},
        ],
        "MappingInfo": [
            {"ID": 70, "Name": {"Hash": 5}, "DisplayItemList": [], "ShowMonsterList": [1]},
            {
                "ID": 70, "WorldLevel": 6, "Name": {"Hash": 5}, "ShowMonsterList": [1, 2],
                "DisplayItemList": [{"ItemID": 22}, {"ItemID": 81013}, {"ItemID": 81012}],
            },
        ],
        "MonsterConfig": [{"MonsterID": 1, "StanceWeakList": ["Thunder", "Ice"]}, {"MonsterID": 2, "StanceWeakList": ["Thunder"]}],
        "TextMapEN": {"5": "Path of Four"},
        "ExpType": [{"TypeID": t, "Level": n, "Exp": n * 10 * t} for t in (1, 2) for n in range(1, 80)] + [{"TypeID": 1, "Level": 80}],
        "EquipmentExpType": [{"ExpType": t, "Level": n, "Exp": n * t} for t in (1, 2, 3) for n in range(1, 80)],
    }


def run(tmp_path, pages):
    def fetch(url):
        return PNG if url.endswith(".png") else json.dumps(pages[url.rsplit("/", 1)[1].removesuffix(".json")]).encode()

    return gc.import_catalog("hsr", fetch, tmp_path / "data", tmp_path / "cache")


def test_costs_names_and_guides(tmp_path):
    target, catalog, warnings = run(tmp_path, tables())
    assert json.loads(target.read_bytes()) == catalog
    assert [r["name"] for r in catalog["roles"]] == ["Ann", "Twin: Alpha", "Twin: Beta", "Trailblazer: Alpha"]
    tracks = catalog["roles"][0]["tracks"]
    assert set(tracks) == {"level", "skill.basic", "ability.1", "node.1"}
    assert tracks["skill.basic"] == [{"to": 2, "cost": {"credit": 100}}]
    # Da 20 a 21 si paga l'ascensione, con l'esperienza del livello 20 e la sua tassa.
    assert tracks["level"][19] == {"to": 21, "cost": {"credit": 120, "item_50": 1, "role_exp": 200}}
    assert tracks["level"][-1]["to"] == 80
    cone = catalog["weapons"][0]["tracks"]["weapon"]
    assert cone[19] == {"to": 21, "cost": {"credit": 120, "item_50": 1, "weapon_exp": 40}}
    assert catalog["gear_sets"] == {"Hat": ["Four"]}
    assert catalog["icons"]["roles"]["1"].startswith("icons/")

    [guide] = catalog["guides"]
    assert (guide["role"], guide["sets"]) == ("1", ["Four", "Two"])
    assert guide["mains"]["planar_sphere"] == ["lightning"], "il bonus di un altro elemento non serve"
    assert guide["weights"] == {"spd": 1.0, "crit_rate": 0.9}
    assert sum("senza guida" in w for w in warnings) == 3
    assert guide["weapons"] == ["20"]
    assert (catalog["arms"]["weapons"]["20"], catalog["arms"]["roles"]["1"], catalog["arms"]["roles"]["3"]) == ("Alpha", "Alpha", "Beta")


def test_domains_say_what_they_give_and_who_is_weak(tmp_path):
    _, catalog, _ = run(tmp_path, tables())
    [domain] = catalog["farm"]["domains"]
    assert (domain["name"], domain["energy"], domain["sets"]) == ("Path of Four", 40, ["Four"])
    assert domain["weak"] == {"ice": 0.5, "lightning": 1.0}
    traits = catalog["farm"]["traits"]
    assert traits["2"] == {"element": "lightning", "kind": "Alpha", "person": "Twin"}
    assert traits["2"]["person"] == traits["3"]["person"], "le forme sono la stessa persona"


def test_an_unknown_property_stops_the_import(tmp_path):
    pages = tables()
    pages["AvatarRelicRecommend"][0]["PropertyList3"] = ["Nuova"]
    with pytest.raises(gc.ImportFailed, match="Nuova"):
        run(tmp_path, pages)
    assert not (tmp_path / "data/ludus/games/hsr/catalog.json").exists()


def test_a_recommended_cone_nobody_knows_stops_the_import(tmp_path):
    pages = tables()
    pages["AvatarEquipRecommend"][0]["EquipmentList"].append(99)
    with pytest.raises(gc.ImportFailed, match="99"):
        run(tmp_path, pages)


def test_bases_are_the_values_at_the_top(tmp_path):
    _, catalog, warnings = run(tmp_path, tables())
    bases = catalog["bases"]
    ann = bases["roles"]["1"]
    assert {k: ann["base"][k] for k in ("hp", "spd", "crit_rate", "energy", "break")} == {"hp": 890, "spd": 100, "crit_rate": 5, "energy": 100, "break": 0}
    assert ann["bonus"] == {"tracce": {"hp_pct": 4, "spd": 2}}
    assert ann["unknown"] == [], "una seconda versione uguale non è un dubbio"
    cone = bases["weapons"]["20"]
    assert (cone["base"]["spd"], cone["bonus"]) == (12, {"passiva di grado 1": {"crit_rate": 18}}), "la velocità base non è un bonus"
    assert [(r["base"].get("spd"), r["bonus"]) for r in cone["ranks"]] == [(14, {"passiva di grado 2": {"crit_rate": 21}})]
    assert bases["sets"]["Four"] == {"steps": [{"pieces": 2, "bonus": {"spd_pct": 6}}, {"pieces": 4, "bonus": {}}], "unknown": []}
    assert bases["mains"]["feet"] == {"spd": 25.032}
    # Un set senza testo non è ancora uscito: «nessun bonus» sarebbe inventato.
    assert bases["sets"]["Two"] == {"steps": [], "unknown": ["effetto da 2 pezzi"]}
    assert any("Two" in w for w in warnings)


def test_two_versions_that_differ_are_not_guessed(tmp_path):
    pages = tables()
    pages["character_skill_trees"]["t4bis"] = point("Point09", [[CREDIT]], properties=[{"type": "AttackAddedRatio", "value": 0.04}])
    pages["characters"]["1"]["skill_trees"] += ["t2", "t3", "t4bis"]
    _, catalog, _ = run(tmp_path, pages)
    roles = catalog["bases"]["roles"]
    assert (len(roles["1"]["unknown"]), roles["2"]["unknown"]) == (1, [])


def test_an_unknown_bonus_is_said(tmp_path):
    pages = tables()
    pages["light_cone_ranks"]["20"]["properties"][0].append({"type": "Nuovo", "value": 1})
    _, catalog, warnings = run(tmp_path, pages)
    assert "Nuovo" in catalog["bases"]["weapons"]["20"]["unknown"][0]
    assert any("Nuovo" in w for w in warnings)
