"""L'importatore di Zenless Zone Zero su tabelle finte con la forma di quelle vere."""

import json

import pytest

from ludus import gear_catalog as gc
from ludus import gear_catalog_zzz as zz

PNG = b"\x89PNG\r\n\x1a\nprova"


def pay(*items):
    return [{zz.ITEM: item, zz.AMOUNT: n} for item, n in items]


def agent(name, job, elements):
    return {
        "Name": name,
        "ProfessionType": job,
        "ElementTypes": elements,
        "CircleIcon": f"/ui/zzz/{name}.png",
        "Skins": {"77": {"CircleIcon": f"/ui/zzz/{name}_01.png"}},
        "BaseProps": {"11101": 617, "12101": 127, "20101": 500, "30501": 120, "21301": 0},
        "GrowthProps": {"11101": 837238, "12101": 76728},
        "PromotionProps": [{"11101": 0, "12101": 0}, {"11101": 2117, "12101": 226}],
        "CoreEnhancementProps": [{"12101": 0, "11102": 0}, {"12101": 75, "11102": 1800}],
    }


def engine(name, job, rarity=4):
    second = {"PropertyId": 20103, "PropertyValue": 960}
    return {"ItemName": name, "Rarity": rarity, "ProfessionType": job, "ImagePath": f"/ui/zzz/{name}.png", "MainStat": {"PropertyId": 12101, "PropertyValue": 50}, "SecondaryStat": second}


def tables():
    """L'agente 1 e il W-Engine 20 stanno nel client; 2 e 21 sono usciti dopo, con specialità ed elemento uguali."""
    guide = {zz.ROW: 1, zz.SUBS: [20103, 12102], "EAINCNMKFPF": [20103], "DDOFFFHCNOF": [31703, 31603, 23103], "KLDEEHOFLBG": [12102]}
    guide |= {"IEKBEGKPJMK": 100, "NKBFLFIAMDC": 200, "COPKPOLGAMD": 300, "DAKLMDGKFNI": [100, 300], "CGJONMDDKOM": [200, 100], "MNAHLLNPPAJ": []}
    return {
        "avatars": {"1": agent("A", "Anomaly", ["FireFrost", "Ice"]), "2": agent("B", "Anomaly", ["Ice"])},
        "weapons": {"20": engine("E", "Anomaly"), "21": engine("F", "Anomaly")},
        "equipments": {"Suits": {str(n): {"Icon": f"/ui/zzz/s{n}.png", "Name": f"s{n}", "SetBonusProps": p} for n, p in ((100, {"20103": 800}), (200, {}), (300, {"12102": 1000}))}},
        "locs": {"en": {"A": "Ann", "B": "Bea", "E": "Eng", "F": "Fen", "s100": "Four", "s200": "Both", "s300": "Two"}},
        "TextMap_EN": {"A_FullName": "Ann Smith", "B_FullName": "Bea", "m50": "Seal", "m60": "Chip", "m70": "Weekly", "m80": "Boss", "m90": "Part"},
        "AvatarLevel": [{zz.LEVEL: n, zz.EXP: 10 * n} for n in range(1, 61)],
        "AvatarLevelAdvance": [{zz.AGENT: 1, zz.TOP_LEVEL: top, zz.STAGE_ITEMS: pay((10, top), (50, 1)) if top < 60 else []} for top in zz.CAPS],
        "AvatarSkillLevel": [
            {zz.AGENT: 1, zz.SKILL: s, zz.SKILL_LEVEL: n, zz.SKILL_ITEMS: pay((10, 5), (60, n)) if n < 3 and s != 5 else []} for s in (0, 1, 2, 3, 5, 6) for n in (1, 2, 3)
        ],
        "AvatarPassiveSkill": [
            {zz.AGENT: 1, zz.CORE_LEVEL: 2, zz.CORE_ITEMS: pay((10, 8), (70, 4), (80, 2))},
            {zz.AGENT: 1, zz.CORE_LEVEL: 1, zz.CORE_ITEMS: pay((10, 7))},
        ],
        "Weapon": [{zz.ITEM: 20, zz.BREAKS: "|".join(f"10:{n},90:{n}" for n in range(1, 6))}],
        "WeaponLevel": [{zz.RARITY: 4, zz.LEVEL: n, zz.EXP: 100 + n, zz.LEVEL_MAIN: 94090 if n == 60 else 0} for n in range(61)],
        "WeaponStar": [{zz.RARITY: 4, zz.STAR: n, zz.STAR_MAIN: 8922 * n, zz.STAR_SECOND: 3000 * n} for n in range(6)],
        "EquipmentAuto": [guide, guide | {zz.ROW: 1000}],
        "Item": [{zz.ROW: n, zz.NAME: f"m{n}"} for n in (50, 60, 70, 80, 90)],
    }


def site(found):
    def fetch(url):
        if url.startswith(zz.PICTURES):
            return PNG
        name = url.rsplit("/", 1)[1].removesuffix(".json").removesuffix("TemplateTb")
        return json.dumps({"OBF": found[name]} if "/FileCfg/" in url else found[name]).encode()

    return fetch


def catalog(tmp_path, found):
    target, made, warnings = gc.import_catalog("zzz", site(found), tmp_path / "data", tmp_path / "cache")
    assert json.loads(target.read_text()) == made
    return made, warnings


def test_tracks_costs_and_bases(tmp_path):
    made, _ = catalog(tmp_path, tables())
    tracks = made["roles"][0]["tracks"]
    assert set(tracks) == {"level", "core", "skill.basic", "skill.special", "skill.dodge", "skill.chain", "skill.assist"}
    assert [s["to"] for s in tracks["level"]] == list(range(2, 61))
    # Da 10 a 11 si paga anche lo sblocco del tetto 10.
    assert tracks["level"][8] == {"to": 10, "cost": {"role_exp": 90}}
    assert tracks["level"][9] == {"to": 11, "cost": {"denny": 10, "item_50": 1, "role_exp": 100}}
    assert tracks["skill.basic"] == [{"to": 2, "cost": {"denny": 5, "item_60": 1}}, {"to": 3, "cost": {"denny": 5, "item_60": 2}}]
    assert tracks["core"] == [{"to": 1, "cost": {"denny": 7}}, {"to": 2, "cost": {"denny": 8, "item_70": 4, "item_80": 2}}]
    weapon = made["weapons"][0]["tracks"]["weapon"]
    assert (weapon[0], weapon[-1]["to"]) == ({"to": 1, "cost": {"weapon_exp": 100}}, 60)
    assert weapon[10] == {"to": 11, "cost": {"denny": 1, "item_90": 1, "weapon_exp": 110}}

    bases = made["bases"]
    role = bases["roles"]["1"]
    # Le somme note di Miyabi al 60: HP 7673, ATK 880.
    assert (role["base"]["hp"], role["base"]["atk"], role["base"]["crit_rate"], role["base"]["energy"]) == (7673, 880, 5.0, 1.2)
    assert (role["bonus"], role["unknown"]) == ({"abilità Core": {"hp_pct": 18.0}}, [])
    assert bases["weapons"]["20"] == {"base": {"atk": 743}, "bonus": {"seconda statistica": {"crit_rate": 24.0}}, "unknown": []}
    assert bases["sets"]["Four"]["steps"] == [{"pieces": 2, "bonus": {"crit_rate": 8.0}}, {"pieces": 4, "bonus": {}}]


def test_guides_discs_and_traits(tmp_path):
    made, _ = catalog(tmp_path, tables())
    (guide,) = made["guides"]
    # «Both» è sia da 2 sia da 4: vale il massimo. Il fuoco non è l'elemento dell'agente.
    assert guide["sets"] == ["Four", "Both", "Two"] and guide["pieces"] == {"Four": 4, "Both": 4, "Two": 2}
    assert guide["mains"] == {"1": ["hp"], "2": ["atk"], "3": ["def"], "4": ["crit_rate"], "5": ["ice", "pen_ratio"], "6": ["atk_pct"]}
    assert guide["weights"] == {"crit_rate": 1.0, "atk_pct": 0.9}
    assert made["gear_slots"]["Two [4]"] == "4" and made["gear_sets"]["Two [4]"] == ["Two"] and len(made["gear_slots"]) == 18
    assert made["farm"]["traits"]["1"] == {"element": "ice", "kind": "Anomaly", "person": "Ann"}
    assert made["icons"]["role_looks"]["1/77"] != made["icons"]["roles"]["1"]
    assert made["icons"]["gear"]["Two [4]"] == made["icons"]["sets"]["Two"]


def test_who_came_after_the_client_borrows_only_common_costs(tmp_path):
    made, warnings = catalog(tmp_path, tables())
    old, new = (r["tracks"] for r in made["roles"])
    assert new["level"] == old["level"] and new["skill.chain"] == old["skill.chain"]
    assert new["core"][1]["cost"] == {"denny": 8, "item_core_small": 4, "item_core_big": 2}
    assert made["weapons"][1]["tracks"] == made["weapons"][0]["tracks"]
    assert any("agente 2" in w for w in warnings) and any("W-Engine 21" in w for w in warnings) and any("Bea" in w and "senza guida" in w for w in warnings)

    # Due agenti della stessa specialità con costi diversi: niente da prestare a un terzo.
    found = tables()
    found["avatars"]["3"] = agent("A", "Anomaly", ["Ice"])
    found["AvatarLevelAdvance"] += [r | {zz.AGENT: 3, zz.STAGE_ITEMS: pay((10, 1)) if r[zz.STAGE_ITEMS] else []} for r in found["AvatarLevelAdvance"]]
    with pytest.raises(gc.ImportFailed, match="agente 2: costi assenti"):
        catalog(tmp_path / "b", found)


def test_an_unexpected_shape_stops_the_import(tmp_path):
    found = tables()
    del found["Item"][0]
    with pytest.raises(gc.ImportFailed, match="item_50"):
        catalog(tmp_path / "a", found)
    found = tables()
    found["EquipmentAuto"][0][zz.SUBS] = [99999]
    with pytest.raises(gc.ImportFailed, match="99999"):
        catalog(tmp_path / "b", found)
    found = tables()
    del found["AvatarLevel"][3][zz.EXP]
    with pytest.raises(gc.ImportFailed, match="forma inattesa"):
        catalog(tmp_path / "c", found)


def test_later_agents_get_core_and_guide_from_their_page(tmp_path, monkeypatch):
    monkeypatch.setattr(zz, "PAUSE_S", 0)
    found = tables()
    found["avatars"]["1601"] = found["avatars"].pop("2")
    build = lambda sets, mains: {"suit_list": sets, "part_sub_list": mains}
    advice = {"slot4": 300, "slot2": 100, "slot_sub": 200, "part_sub_list": [21103], "part4": {"prop": 12102}}
    advice["alt_build"] = [build([300, 100], [21103]), build([], [31703]), build([], [12102])]
    found["1601"] = {"passive": {"materials": {"1": {"10": 7}, "2": {"10": 8, "80": 4, "75": 2}}}, "fairy_recommend": advice}
    asked = []
    fetch = site(found)
    _, made, warnings = gc.import_catalog("zzz", lambda url: asked.append(url) or fetch(url), tmp_path / "data", tmp_path / "cache")
    assert [url for url in asked if "nanoka" in url] == [zz.LATER_PAGES + "1601.json"]
    late = next(r for r in made["roles"] if r["id"] == "1601")
    assert late["tracks"]["core"][1]["cost"] == {"denny": 8, "item_80": 4, "item_75": 2}
    assert "75" in made["resources"]["item_75"] and any("item_75" in w for w in warnings)
    guide = next(g for g in made["guides"] if g["role"] == "1601")
    assert guide["pieces"] == {"Two": 4, "Four": 2, "Both": 2} and guide["mains"]["4"] == ["crit_dmg"] and "3.4" in guide["source"]
    assert not any("senza guida" in w for w in warnings)

    # Il sito non risponde: il catalogo nasce lo stesso, coi materiali senza nome e senza quella guida.
    def refuses(url):
        if "nanoka" in url:
            raise OSError("403")
        return fetch(url)

    _, made, warnings = gc.import_catalog("zzz", refuses, tmp_path / "data2", tmp_path / "cache2")
    assert [g["role"] for g in made["guides"]] == ["1"] and any("403" in w for w in warnings) and any("senza guida" in w for w in warnings)
