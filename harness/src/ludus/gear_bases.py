"""Le basi per calcolare le statistiche finali (`ludus_gear::goal::Bases`), dalle stesse pagine del catalogo.

Vale solo ciò che il gioco mostra sempre nella scheda: un bonus «per 15 s dopo…» resta fuori. Tutto è al livello
massimo; un valore assente nella fonte resta assente qui, e l'obiettivo che ne dipende lo dirà.
"""

from __future__ import annotations

import re
from collections.abc import Callable

NAMES = {
    "HP": "hp", "Max HP": "hp", "ATK": "atk", "DEF": "def", "Crit. Rate": "crit_rate", "Crit. DMG": "crit_dmg", "Energy Regen": "energy",
    "Healing Bonus": "heal", "Glacio DMG Bonus": "glacio", "Fusion DMG Bonus": "fusion", "Electro DMG Bonus": "electro",
    "Aero DMG Bonus": "aero", "Spectro DMG Bonus": "spectro", "Havoc DMG Bonus": "havoc", "Resonance Skill DMG Bonus": "skill",
}  # fmt: skip
SCALED = {"hp": "hp_pct", "atk": "atk_pct", "def": "def_pct"}
ELEMENTS = ("glacio", "fusion", "electro", "aero", "spectro", "havoc")
# `AddProp` dei set: valore in centesimi di punto, o rapporto; le tre di scala sono sempre percentuali.
SET_PROPERTIES = {
    2: "hp_pct", 7: "atk_pct", 10: "def_pct", 10002: "hp_pct", 10007: "atk_pct", 10010: "def_pct", 8: "crit_rate", 9: "crit_dmg", 11: "energy",
    35: "heal", 22: "glacio", 23: "fusion", 24: "electro", 25: "aero", 26: "spectro", 27: "havoc",
    14: "skill",
}  # fmt: skip
# Non sono nella pagina del personaggio. L'energia parte dal 100 % (`EnergyEfficiency` 10000 in `baseproperty` del client);
# i bonus partono da zero.
# Ultimo livello prima di ogni ascensione, e il massimo.
CAPS = (20, 40, 50, 60, 70, 80, 90)
INNATE = {"energy": 100.0, "heal": 0.0, "basic": 0.0, "heavy": 0.0, "skill": 0.0, "liberation": 0.0, **dict.fromkeys(ELEMENTS, 0.0)}
# Principali a 5 stelle in `phantommainpropitem`: gli id 5001-5019 sono i tre slot in fila, 50001-50003 quelle fisse.
MAIN_ITEMS = {"cost4": range(5001, 5007), "cost3": range(5007, 5017), "cost1": range(5017, 5020)}
FIXED_ITEMS = {"cost4": 50001, "cost3": 50003, "cost1": 50002}
MAX_GEAR_LEVEL = 25
PASSIVE = re.compile(r"(?:Increases? ([A-Z][\w. ]*?) by|([A-Z][\w. ]*?) is increased by) ([\d.]+)%(?:/[\d.]+%)*")
# Bonus fisso che la tabella dei set tiene fra gli effetti temporanei, senza il suo valore.
HIDDEN_FIXED = re.compile(r"Increases? the Resonator's (?:ATK|HP|DEF) by \{")
ALL_ELEMENTS = re.compile(r"(?:Grants|Gain|Increases) (?:Attribute DMG Bonus by )?([\d.]+)%(?:/[\d.]+%)*(?: (?:All-)?Attribute DMG Bonus)?")
INHERENT = re.compile(r"[\w ]+ gains ([\d.]+)% ([A-Z]\w+ DMG Bonus)\.|Increase (Healing Bonus) by ([\d.]+)%\.")


def plain(html: str | None) -> str:
    return re.sub(r"<[^>]+>", "", html or "").strip()


def bonus(name: str, value: float) -> dict[str, float] | None:
    stat = NAMES.get(name)
    return {SCALED.get(stat, stat): value} if stat else None


def add(total: dict[str, float], more: dict[str, float]) -> None:
    for stat, value in more.items():
        total[stat] = round(total.get(stat, 0.0) + value, 4)


def climb(table: dict[str, list[tuple[float, float]]]) -> list[dict]:
    """Un passo per ascensione, come in `gear_bases_hsr`. `table`: statistica -> (livello, valore), dove il livello di un'ascensione
    c'è due volte, prima e dopo; fra i due estremi di un passo si sale in linea retta (4.0.0: al più 0,12 HP di scarto)."""
    steps = [{"to": to, "first": {}, "each": {}} for to in CAPS]
    for stat, rows in table.items():
        parts: list[list[tuple[int, float]]] = [[]]
        for level, value in rows:
            # Dopo l'ascensione il personaggio ripete il livello, l'arma scrive «20.5».
            if parts[-1] and int(level) == parts[-1][-1][0]:
                parts.append([])
            parts[-1].append((int(level), value))
        if [p[-1][0] for p in parts] != list(CAPS):
            raise ValueError(f"crescita di {stat}: passi inattesi {[p[-1][0] for p in parts]}")
        for step, part in zip(steps, parts, strict=True):
            (low, first), (high, last) = part[0], part[-1]
            each = (last - first) / (high - low)
            step["first"][stat], step["each"][stat] = round(first - each * (low - 1), 6), round(each, 6)
    return steps


def role_base(char: dict) -> dict:
    base = dict(INNATE)
    for prop in char["Properties"]:
        if stat := NAMES.get(prop["Name"]):
            base[stat] = float(str(prop["GrowthValues"][-1]["value"]).rstrip("%"))
    tree: dict[str, float] = {}
    notes = []
    for node in char["SkillTree"]:
        text = plain(node["PropertyNodeDescribe"])
        found = re.fullmatch(r"(.+?) (?:is )?increased by ([\d.]+)%\.?", text)
        gained = bonus(found[1], float(found[2])) if found else None
        if gained is None:
            notes.append(f"nodo non riconosciuto «{text}»")
        add(tree, gained or {})
    passive: dict[str, float] = {}
    for skill in char["Skills"]:
        if skill["SkillType"] == "Inherent Skill" and (found := INHERENT.fullmatch(plain(skill.get("SkillDescribe")))):
            add(passive, bonus(found[2] or found[3], float(found[1] or found[4])) or {})
    grows = {
        NAMES[p["Name"]]: [(r["level"], float(r["value"])) for r in p["GrowthValues"]] for p in char["Properties"] if NAMES.get(p["Name"]) in SCALED
    }
    bonuses = {"albero abilità": tree} | ({"abilità innate": passive} if passive else {})
    return {"base": base, "bonus": bonuses, "unknown": notes, "climb": climb(grows)}


def weapon_base(weapon: dict) -> dict:
    base: dict[str, float] = {}
    second: dict[str, float] = {}
    grows, steps = {}, {}
    for prop in weapon["Properties"]:
        text = prop["GrowthValues"][-1]["Value"]
        if text.endswith("%"):
            add(second, bonus(prop["Name"], float(text.rstrip("%"))) or {})
            for row in prop["GrowthValues"]:
                now = bonus(prop["Name"], float(row["Value"].rstrip("%"))) or {}
                if not steps or now != list(steps.values())[-1]:
                    steps[int(row["Level"])] = now
        else:
            base[NAMES[prop["Name"]]] = float(text)
            grows[NAMES[prop["Name"]]] = [(r["Level"], float(r["Value"])) for r in prop["GrowthValues"]]
    # Solo la prima frase, e solo se è un bonus senza condizioni («When…», «for 10s» restano fuori). Il primo dei cinque
    # valori è il grado 1: il grado posseduto non si legge ancora dal gioco.
    first = re.split(r"(?<=[%s])\.(?:\s|$)", plain(weapon.get("Desc")))[0].strip()
    passive = None
    if found := PASSIVE.fullmatch(first):
        passive = bonus(found[1] or found[2], float(found[3]))
    if passive is None and "Attribute DMG Bonus" in first and (found := ALL_ELEMENTS.fullmatch(first)):
        passive = dict.fromkeys(ELEMENTS, float(found[1]))
    return {"base": base, "bonus": {"seconda statistica": second} | ({"passiva di grado 1": passive} if passive else {}), "unknown": [], "climb": climb(grows), "second": steps}


def set_bonuses(echoes: list[dict], effects: dict[int, list[dict]]) -> dict[str, dict]:
    """Per set: i pezzi richiesti e ciò che danno sempre. Una soglia che la tabella del client non ha è `unknown`."""
    sets: dict[str, dict] = {}
    for group in (g for e in echoes for g in e["FetterGroups"]):
        entry = {"steps": [], "unknown": []}
        for step in group.get("Fetters", []):
            given: dict[str, float] | None = {}
            for prop in effects.get(step["Id"], []):
                stat = SET_PROPERTIES.get(prop["Id"])
                if stat is None or given is None:
                    given = None
                    continue
                add(given, {stat: prop["Value"] * 100 if prop["IsRatio"] and abs(prop["Value"]) < 10 else prop["Value"] / 100})
            if step["Id"] not in effects or given is None or HIDDEN_FIXED.match(plain(step.get("EffectDescription"))):
                entry["unknown"].append(f"effetto da {step['Key']} pezzi")
            else:
                entry["steps"].append({"pieces": step["Key"], "bonus": given})
        sets[group["Name"]] = entry
    return dict(sorted(sets.items()))


def build(chars: list[dict], weapons: dict[int, dict], echoes: list[dict], table: Callable[[str], list]) -> tuple[dict, list[str]]:
    items = {row["Id"]: row for row in table("phantom/phantommainpropitem.json")}
    growth = {(row["GrowthId"], row["Level"]): row["Value"] / 10000 for row in table("phantom/phantomgrowth.json")}
    effects = {row["Id"]: row["AddProp"] for row in table("phantom/phantomfetter.json")}

    def top(item: dict) -> float:
        return item["StandardProperty"] * growth[item["GrowthId"], MAX_GEAR_LEVEL]

    mains = {
        slot: {SET_PROPERTIES[items[i]["PropId"]]: round(top(items[i]) / 100, 2) for i in ids if i in items} for slot, ids in MAIN_ITEMS.items()
    }
    fixed = {slot: {{10002: "hp", 10007: "atk"}[items[i]["PropId"]]: top(items[i])} for slot, i in FIXED_ITEMS.items() if i in items}
    bases = {
        "rarity": 5,
        "level": 90,
        "scaled": SCALED,
        "crit": {"rate": "crit_rate", "dmg": "crit_dmg"},
        "roles": {str(c["Id"]): role_base(c) for c in chars if c.get("Properties")},
        "weapons": {str(i): weapon_base(w) for i, w in weapons.items() if w.get("Properties")},
        "sets": set_bonuses(echoes, effects),
        "mains": mains,
        "fixed": fixed,
    }
    notes = [f"basi: {kind} {key}: {note}" for kind in ("roles", "weapons", "sets") for key, e in bases[kind].items() for note in e["unknown"]]
    return bases, notes
