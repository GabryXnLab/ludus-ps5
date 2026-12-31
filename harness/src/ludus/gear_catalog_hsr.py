"""Catalogo di Honkai: Star Rail, per `python -m ludus.gear_catalog hsr`.

Testi e costi da `Mar-7th/StarRailRes`; set, principali e secondarie consigliati dal client (`AvatarRelicRecommend`).
"""

from __future__ import annotations

from pathlib import Path

from ludus import gear_bases_hsr
from ludus.gear_catalog import Fetch, ImportFailed, Pages, level_steps

RES = "https://raw.githubusercontent.com/Mar-7th/StarRailRes/master/"
CLIENT = "https://raw.githubusercontent.com/DimbreathBot/TurnBasedGameData/HEAD/ExcelOutput/"

CAPS = (20, 30, 40, 50, 60, 70, 80)  # livello massimo di ogni ascensione, personaggi e coni
# Crediti per punto di esperienza: dal prezzo dei libri nel gioco, non ancora riletto a schermo.
ROLE_FEE, WEAPON_FEE = 0.1, 0.5
WEAPON_EXP = {3: 1, 4: 2, 5: 3}  # rarità del cono -> ExpType
SKILLS = {
    "Normal": "skill.basic",
    "BPSkill": "skill.skill",
    "Ultra": "skill.ultimate",
    "Talent": "skill.talent",
    "MemospriteSkill": "skill.memosprite_skill",
    "MemospriteTalent": "skill.memosprite_talent",
    "ElationDamage": "skill.elation",
}
PROPERTIES = {
    "HPAddedRatio": "hp_pct", "AttackAddedRatio": "atk_pct", "DefenceAddedRatio": "def_pct", "AttackDelta": "atk",
    "SpeedDelta": "spd", "CriticalChanceBase": "crit_rate", "CriticalDamageBase": "crit_dmg",
    "BreakDamageAddedRatioBase": "break", "HealRatioBase": "heal", "SPRatioBase": "energy",
    "StatusProbabilityBase": "effect_hit", "StatusResistanceBase": "effect_res",
    "PhysicalAddedRatio": "physical", "FireAddedRatio": "fire", "IceAddedRatio": "ice", "ThunderAddedRatio": "lightning",
    "WindAddedRatio": "wind", "QuantumAddedRatio": "quantum", "ImaginaryAddedRatio": "imaginary",
}  # fmt: skip
ELEMENTS = {
    "Physical": "physical", "Fire": "fire", "Ice": "ice", "Thunder": "lightning", "Wind": "wind",
    "Quantum": "quantum", "Imaginary": "imaginary",
}  # fmt: skip
SLOTS = {"PropertyList3": "body", "PropertyList4": "feet", "PropertyList5": "planar_sphere", "PropertyList6": "link_rope"}
FIXED = {"head": ["hp"], "hands": ["atk"]}
# La guida dà le secondarie solo in ordine: il peso di ogni posto è una scelta nostra.
WEIGHTS = (1.0, 0.9, 0.7, 0.5, 0.3)
FARMED = ["head", "hands", "body", "feet"]  # i posti dei set che escono dalle caverne
RESOURCES = {"role_exp": ("Character EXP", "213"), "weapon_exp": ("Light Cone EXP", "223")}


TEXTS = CLIENT.replace("ExcelOutput", "TextMap") + "TextMapEN.json"


def resource(item: str) -> str:
    return "credit" if item == "2" else f"item_{item}"


def cost(materials: list[dict]) -> dict[str, int]:
    return {resource(m["id"]): m["num"] for m in materials}


def leveling(promotions: list[list[dict]], exp: dict[int, int], key: str, fee: float) -> list[dict]:
    """I materiali dell'ascensione n si pagano sul primo livello oltre il suo tetto; `exp[n]` porta da n a n+1."""
    steps, previous, unlock = [], 1, {}
    for top, materials in zip(CAPS, promotions, strict=True):
        steps += level_steps(previous, top, lambda n: exp[n - 1], key, unlock, fee)
        previous, unlock = top, cost(materials)
    for step in steps:
        paid = step["cost"]
        paid["credit"] = paid.get("credit", 0) + paid.pop("shell_credit", 0)
    return steps


def role_tracks(char: dict, promotions: dict, trees: dict, skills: dict, exp: dict[int, int]) -> dict[str, list]:
    tracks = {"level": leveling(promotions[char["id"]]["materials"], exp, "role_exp", ROLE_FEE)}
    # Chi ha una versione potenziata elenca due alberi con gli stessi punti e gli stessi costi: vale il primo.
    points: dict[str, dict] = {}
    for node in char["skill_trees"]:
        points.setdefault(trees[node]["anchor"], trees[node])
    abilities = nodes = 0
    for _, point in sorted(points.items()):
        steps = [{"to": n, "cost": cost(level["materials"])} for n, level in enumerate(point["levels"], 1) if level["materials"]]
        if not steps:
            continue
        if point["max_level"] > 1:
            track = SKILLS[skills[point["level_up_skills"][0]["id"]]["type"]]
        elif point["levels"][0]["properties"]:
            nodes += 1
            track = f"node.{nodes}"
        else:
            abilities += 1
            track = f"ability.{abilities}"
        if track in tracks:
            raise ImportFailed(f"{char['id']}: due percorsi «{track}»")
        tracks[track] = steps
    return tracks


def role_name(char: dict, path: str, repeated: bool) -> str:
    """Un nome per ogni versione: a schermo il protagonista ha il nome del giocatore, e March 7th ha due Vie."""
    name = "Trailblazer" if char["name"] == "{NICKNAME}" else char["name"]
    return f"{name}: {path}" if repeated else name


def guide_for(role: str, row: dict, cones: list[str], sets: dict[str, str], element: str, version: str) -> dict:
    try:
        mains = {slot: [PROPERTIES[p] for p in row[key]] for key, slot in SLOTS.items()}
        subs = [PROPERTIES[p] for p in row["SubAffixPropertyList"]]
        wanted = [sets[str(s)] for s in row["Set4IDList"] + row["Set2IDList"]]
    except KeyError as err:
        raise ImportFailed(f"guida di {role}: valore sconosciuto {err}") from err
    own = set(ELEMENTS.values()) - {element}
    return {
        "role": role,
        "source": f"consigli del client {version}; pesi dall'ordine delle secondarie",
        "sets": wanted,
        "mains": FIXED | {slot: [m for m in found if m not in own] for slot, found in mains.items()},
        "weights": dict(sorted(zip(subs, WEIGHTS, strict=False))),
        "weapons": cones,
    }


def known_cones(role: str, recommended: dict[str, list[str]], cones: dict[str, dict]) -> list[str]:
    """I coni consigliati dal client, il migliore per primo. Chi non è nell'elenco non ne ha."""
    found = recommended.get(role, [])
    if unknown := [c for c in found if c not in cones]:
        raise ImportFailed(f"{role}: coni consigliati sconosciuti {unknown}")
    return found


def farm_domains(cocoons: list[dict], mapping: list[dict], monsters: list[dict], texts: dict, sets: dict[str, str]) -> list[dict]:
    """Le caverne al livello del mondo più alto: set, energia, e quanti dei nemici mostrati sono deboli a ogni elemento."""
    top: dict[int, dict] = {}
    for row in cocoons:
        if row["FarmType"] == "RELIC" and row.get("WorldLevel", 0) >= top.get(row["ID"], {}).get("WorldLevel", 0):
            top[row["ID"]] = row
    shown = {(m["ID"], m.get("WorldLevel", 0)): m for m in mapping}
    weak = {m["MonsterID"]: m["StanceWeakList"] for m in monsters}
    domains = []
    for row in top.values():
        info = shown[row["MappingInfoID"], row.get("WorldLevel", 0)]
        # Il premio «81103» è la reliquia segnaposto del set 110.
        relics = {str(i["ItemID"])[1:4]: None for i in info["DisplayItemList"] if 80000 < i["ItemID"] < 90000}
        enemies = [weak[m] for m in info["ShowMonsterList"]]
        found = [ELEMENTS[e] for enemy in enemies for e in enemy]
        domains.append({
            "id": str(row["ID"]),
            "name": texts[str(info["Name"]["Hash"])],
            "energy": row["StaminaCost"],
            "sets": [sets[s] for s in relics],
            "slots": FARMED,
            "weak": {e: round(found.count(e) / len(enemies), 2) for e in sorted(set(found))},
        })  # fmt: skip
        if not relics:
            raise ImportFailed(f"dominio {row['ID']} senza set")
    return domains


def build(fetch: Fetch, cache: Path, game: str = "hsr") -> tuple[dict, list[str]]:
    version = Pages(fetch, cache).get(RES + "info.json", keep=False)["version"]
    pages = Pages(fetch, cache / version)
    table = {
        name: pages.get(f"{RES}index_new/en/{name}.json")
        for name in (
            "characters", "character_promotions", "character_skill_trees", "character_skills", "light_cones",
            "light_cone_promotions", "light_cone_ranks", "relics", "relic_sets", "relic_main_affixes", "items", "paths", "elements",
        )
    }  # fmt: skip
    recommended = {str(r["AvatarID"]): r for r in pages.get(CLIENT + "AvatarRelicRecommend.json")}
    cones = {str(r["AvatarID"]): [str(i) for i in r["EquipmentList"]] for r in pages.get(CLIENT + "AvatarEquipRecommend.json")}
    role_exp = {r["Level"]: r.get("Exp", 0) for r in pages.get(CLIENT + "ExpType.json") if r["TypeID"] == 1}
    weapon_exp: dict[int, dict[int, int]] = {}
    for row in pages.get(CLIENT + "EquipmentExpType.json"):
        weapon_exp.setdefault(row["ExpType"], {})[row["Level"]] = row.get("Exp", 0)

    def icon(entry: dict) -> list[str]:
        return [RES + entry["icon"]] if entry.get("icon") else []

    warnings: list[str] = []
    kinds = ("roles", "role_elements", "weapons", "gear", "sets", "stats", "resources")
    icons: dict[str, dict[str, list[str]]] = {kind: {} for kind in kinds}
    try:
        sets = {k: s["name"] for k, s in table["relic_sets"].items()}
        icons["sets"] = {s["name"]: icon(s) for s in table["relic_sets"].values()}
        icons["stats"] = {ELEMENTS[k]: icon(e) for k, e in table["elements"].items()}

        chars = list(table["characters"].values())
        names = [c["name"] for c in chars]
        roles, guides, traits, arms = {}, [], {}, {"roles": {}, "weapons": {}}
        for char in chars:
            path = table["paths"][char["path"]]["name"]
            name = role_name(char, path, names.count(char["name"]) > 1)
            # I due protagonisti di una Via sono lo stesso personaggio.
            if name in roles:
                continue
            tracks = role_tracks(char, table["character_promotions"], table["character_skill_trees"], table["character_skills"], role_exp)
            roles[name] = {"id": char["id"], "name": name, "tracks": tracks}
            traits[char["id"]] = {"element": ELEMENTS[char["element"]], "kind": path, "person": char["name"]}
            arms["roles"][char["id"]] = path
            icons["roles"][char["id"]] = icon(char)
            icons["role_elements"][char["id"]] = icon(table["elements"][char["element"]])
            if row := recommended.get(char["id"]):
                guides.append(guide_for(char["id"], row, known_cones(char["id"], cones, table["light_cones"]), sets, ELEMENTS[char["element"]], version))
            else:
                warnings.append(f"{name}: nessun consiglio nel client, senza guida")

        bases, notes = gear_bases_hsr.build(table, [r["id"] for r in roles.values()])
        warnings += notes

        weapons = []
        for cone in table["light_cones"].values():
            promotions = table["light_cone_promotions"][cone["id"]]["materials"]
            steps = leveling(promotions, weapon_exp[WEAPON_EXP[cone["rarity"]]], "weapon_exp", WEAPON_FEE)
            weapons.append({"id": cone["id"], "name": cone["name"], "tracks": {"weapon": steps}})
            arms["weapons"][cone["id"]] = table["paths"][cone["path"]]["name"]
            icons["weapons"][cone["id"]] = icon(cone)

        client = (pages.get(f"{CLIENT}{name}.json") for name in ("CocoonConfig", "MappingInfo", "MonsterConfig"))
        domains = farm_domains(*client, pages.get(TEXTS, keep=False), sets)

        gear_sets: dict[str, list[str]] = {}
        for relic in table["relics"].values():
            own = gear_sets.setdefault(relic["name"], [])
            if sets[relic["set_id"]] not in own:
                own.append(sets[relic["set_id"]])
            icons["gear"].setdefault(relic["name"], icon(relic))

        used = {k for e in (*roles.values(), *weapons) for steps in e["tracks"].values() for s in steps for k in s["cost"]}
        resources, sources = {}, {}
        items = {k: ("2" if k == "credit" else k.removeprefix("item_")) for k in used - set(RESOURCES)}
        for key, item_id in sorted(items.items()):
            item = table["items"][item_id]
            resources[key], icons["resources"][key] = item["name"], icon(item)
            if item["come_from"]:
                sources[key] = {"place": "; ".join(item["come_from"])}
        for key, (name, item_id) in RESOURCES.items():
            resources[key], icons["resources"][key] = name, icon(table["items"][item_id])
    except (KeyError, IndexError, TypeError, ValueError) as err:
        raise ImportFailed(f"StarRailRes {version}: forma inattesa ({err!r})") from err
    if not roles or not weapons:
        raise ImportFailed("elenco di personaggi o coni vuoto")
    catalog = {
        "game": game,
        "version": version,
        "roles": list(roles.values()),
        "weapons": weapons,
        "guides": guides,
        "resources": dict(sorted(resources.items())),
        "sources": sources,
        "gear_sets": dict(sorted(gear_sets.items())),
        "icons": icons,
        "bases": bases,
        "arms": arms,
        "farm": {"domains": domains, "traits": traits},
    }
    return catalog, warnings
