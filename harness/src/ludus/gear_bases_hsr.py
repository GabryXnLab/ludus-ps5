"""Le basi di Honkai: Star Rail (`ludus_gear::goal::Bases`), da StarRailRes come il resto del catalogo.

`properties` di coni e set contiene solo i bonus sempre attivi, che la scheda mostra; quelli «in battaglia» stanno nel
testo e restano fuori. I valori sono quelli al massimo (livello 80, reliquie a 5 stelle al +15, Tracce tutte prese); `climb`,
`starts` e `lesser` dicono quanto vale chi al massimo non è: crescita per livello, principale a +0, altre rarità.
"""

from __future__ import annotations

LEVEL = 80
# Nome nella fonte -> statistica, e per quanto si moltiplica: le percentuali sono frazioni.
STATS = {
    "HPDelta": ("hp", 1), "AttackDelta": ("atk", 1), "DefenceDelta": ("def", 1), "SpeedDelta": ("spd", 1),
    "HPAddedRatio": ("hp_pct", 100), "AttackAddedRatio": ("atk_pct", 100), "DefenceAddedRatio": ("def_pct", 100), "SpeedAddedRatio": ("spd_pct", 100),
    "CriticalChanceBase": ("crit_rate", 100), "CriticalDamageBase": ("crit_dmg", 100), "BreakDamageAddedRatioBase": ("break", 100),
    "HealRatioBase": ("heal", 100), "SPRatioBase": ("energy", 100), "StatusProbabilityBase": ("effect_hit", 100), "StatusResistanceBase": ("effect_res", 100),
    "PhysicalAddedRatio": ("physical", 100), "FireAddedRatio": ("fire", 100), "IceAddedRatio": ("ice", 100), "ThunderAddedRatio": ("lightning", 100),
    "WindAddedRatio": ("wind", 100), "QuantumAddedRatio": ("quantum", 100), "ImaginaryAddedRatio": ("imaginary", 100),
}  # fmt: skip
# Bonus veri che il profilo del gioco non ha fra le statistiche: nessuna soglia può chiederli.
OUTSIDE = {"ElationDamageAddedRatioBase", "HealTakenRatio"}
# La scheda lo somma a ogni elemento (letto il 1/1/2027: Jingliu con «A Secret Vow», Ghiaccio 55,8 % e gli altri 20 %).
ALL_DAMAGE = "AllDamageTypeAddedRatio"
ELEMENTS = ("physical", "fire", "ice", "lightning", "wind", "quantum", "imaginary")
SCALED = {"hp": "hp_pct", "atk": "atk_pct", "def": "def_pct", "spd": "spd_pct"}
# Non sono nella tabella del personaggio: l'energia parte dal 100 %, i bonus da zero.
INNATE = {"energy": 100.0} | dict.fromkeys(
    ("break", "heal", "effect_hit", "effect_res", "physical", "fire", "ice", "lightning", "wind", "quantum", "imaginary"), 0.0
)
SLOTS = ("head", "hands", "body", "feet", "planar_sphere", "link_rope")


def total(properties: list[dict]) -> tuple[dict[str, float], list[str]]:
    """La somma dei bonus, e i nomi che non si conoscono."""
    given: dict[str, float] = {}
    unknown = []
    for prop in properties:
        if prop["type"] == ALL_DAMAGE:
            given |= {e: round(given.get(e, 0.0) + prop["value"] * 100, 4) for e in ELEMENTS}
        elif found := STATS.get(prop["type"]):
            stat, scale = found
            given[stat] = round(given.get(stat, 0.0) + prop["value"] * scale, 4)
        elif prop["type"] not in OUTSIDE:
            unknown.append(f"statistica sconosciuta «{prop['type']}»")
    return given, unknown


def grown(promotions: dict, stats: tuple[str, ...]) -> dict[str, float]:
    last = promotions["values"][-1]
    return {s: round(last[s]["base"] + last[s]["step"] * (LEVEL - 1), 4) for s in stats}


def climb(promotions: dict, stats: tuple[str, ...]) -> list[dict]:
    """Un passo per ascensione: fino a che livello vale, il valore al livello 1 e quanto si aggiunge a ogni livello."""
    passes = zip(CAPS, promotions["values"], strict=True)
    return [{"to": to, "first": {s: v[s]["base"] for s in stats}, "each": {s: v[s]["step"] for s in stats}} for to, v in passes]


CAPS = (20, 30, 40, 50, 60, 70, 80)


def needed(level: dict) -> int:
    """Il livello del personaggio sotto cui il nodo è chiuso: quello scritto, o quello a cui si può fare l'ascensione chiesta."""
    return max(level["level"], CAPS[level["promotion"] - 1] if level["promotion"] else 1)


def role_base(char: dict, promotions: dict, trees: dict) -> dict:
    base = INNATE | grown(promotions, ("hp", "atk", "def", "spd"))
    base |= {s: round(promotions["values"][-1][s]["base"] * 100, 4) for s in ("crit_rate", "crit_dmg")}
    # Chi ha una versione potenziata elenca due alberi con gli stessi punti.
    versions: list[dict[str, list]] = [{}, {}]
    nodes = []
    for node in char["skill_trees"]:
        point = trees[node]
        gives = [p for level in point["levels"] for p in level["properties"]]
        again = point["anchor"] in versions[0]
        versions[again][point["anchor"]] = gives
        if not again:
            nodes += [{"level": needed(level), "gives": total(level["properties"])[0]} for level in point["levels"] if level["properties"]]
    tree, unknown = total([p for gives in versions[0].values() for p in gives])
    if total([p for gives in (versions[0] | versions[1]).values() for p in gives])[0] != tree:
        unknown.append("le Tracce della versione potenziata danno altro, e quale sia attiva non si legge")
    return {"base": base, "bonus": {"tracce": tree}, "unknown": unknown, "climb": climb(promotions, ("hp", "atk", "def")), "nodes": nodes}


def weapon_base(promotions: dict, rank: dict) -> dict:
    first, *more = [at_rank(promotions, given, n) for n, given in enumerate(rank["properties"], 1)]
    # Un cono su tre non dà statistiche fisse: i gradi sono uguali e non si scrivono.
    first["climb"] = climb(promotions, ("hp", "atk", "def"))
    return first | ({"ranks": more} if any(given != rank["properties"][0] for given in rank["properties"]) else {})


def at_rank(promotions: dict, given: list[dict], n: int) -> dict:
    base = grown(promotions, ("hp", "atk", "def"))
    # «Aumenta la velocità base»: si somma alla base, quindi le percentuali la moltiplicano.
    if speed := sum(p["value"] for p in given if p["type"] == "BaseSpeed"):
        base["spd"] = float(speed)
    passive, unknown = total([p for p in given if p["type"] != "BaseSpeed"])
    return {"base": base, "bonus": {f"passiva di grado {n}": passive} if passive else {}, "unknown": unknown}


def set_base(entry: dict) -> dict:
    steps, unknown = [], []
    for pieces, properties, text in zip((2, 4), entry["properties"], entry["desc"], strict=False):
        given, odd = total(properties)
        # Un set annunciato ma non uscito ha testo e bonus vuoti: non è un set senza bonus.
        if odd or not text:
            unknown.append(f"effetto da {pieces} pezzi")
        else:
            steps.append({"pieces": pieces, "bonus": given})
    return {"steps": steps, "unknown": unknown}


def grade(affixes: dict, rarity: int) -> dict:
    """Le principali di una rarità: il valore a livello 0 e quello al massimo, che è tre volte la rarità."""
    found: dict[str, dict[str, dict[str, float]]] = {"mains": {}, "starts": {}}
    for n, slot in enumerate(SLOTS, 1):
        for affix in affixes[f"{rarity}{n}"]["affixes"].values():
            stat, scale = STATS[affix["property"]]
            found["mains"].setdefault(slot, {})[stat] = round((affix["base"] + affix["step"] * rarity * 3) * scale, 4)
            found["starts"].setdefault(slot, {})[stat] = round(affix["base"] * scale, 4)
    return found


def build(table: dict, roles: list[str]) -> tuple[dict, list[str]]:
    grades = {rarity: grade(table["relic_main_affixes"], rarity) for rarity in (5, 4, 3, 2)}
    bases = {
        "rarity": 5,
        "level": LEVEL,
        "scaled": SCALED,
        "crit": {"rate": "crit_rate", "dmg": "crit_dmg"},
        "roles": {r: role_base(table["characters"][r], table["character_promotions"][r], table["character_skill_trees"]) for r in roles},
        "weapons": {c: weapon_base(table["light_cone_promotions"][c], table["light_cone_ranks"][c]) for c in table["light_cones"]},
        "sets": {s["name"]: set_base(s) for s in table["relic_sets"].values()},
        **grades.pop(5),
        "lesser": {str(rarity): found for rarity, found in grades.items()},
        "fixed": {},
    }
    notes = [f"basi: {kind} {key}: {note}" for kind in ("roles", "weapons", "sets") for key, e in bases[kind].items() for note in e["unknown"]]
    return bases, notes
