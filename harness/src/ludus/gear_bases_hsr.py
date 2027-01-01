"""Le basi di Honkai: Star Rail (`ludus_gear::goal::Bases`), da StarRailRes come il resto del catalogo.

`properties` di coni e set contiene solo i bonus sempre attivi, che la scheda mostra; quelli «in battaglia» stanno nel
testo e restano fuori. Personaggi e coni sono al livello 80, le reliquie a 5 stelle al +15, le Tracce tutte prese. Il cono
vale al grado 1: quello posseduto non si legge ancora dal gioco.
"""

from __future__ import annotations

LEVEL = 80
MAX_GEAR_LEVEL = 15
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
OUTSIDE = {"AllDamageTypeAddedRatio", "ElationDamageAddedRatioBase", "HealTakenRatio"}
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
        if found := STATS.get(prop["type"]):
            stat, scale = found
            given[stat] = round(given.get(stat, 0.0) + prop["value"] * scale, 4)
        elif prop["type"] not in OUTSIDE:
            unknown.append(f"statistica sconosciuta «{prop['type']}»")
    return given, unknown


def grown(promotions: dict, stats: tuple[str, ...]) -> dict[str, float]:
    last = promotions["values"][-1]
    return {s: round(last[s]["base"] + last[s]["step"] * (LEVEL - 1), 4) for s in stats}


def role_base(char: dict, promotions: dict, trees: dict) -> dict:
    base = INNATE | grown(promotions, ("hp", "atk", "def", "spd"))
    base |= {s: round(promotions["values"][-1][s]["base"] * 100, 4) for s in ("crit_rate", "crit_dmg")}
    # Chi ha una versione potenziata elenca due alberi con gli stessi punti.
    versions: list[dict[str, list]] = [{}, {}]
    for node in char["skill_trees"]:
        point = trees[node]
        gives = [p for level in point["levels"] for p in level["properties"]]
        versions[point["anchor"] in versions[0]][point["anchor"]] = gives
    tree, unknown = total([p for gives in versions[0].values() for p in gives])
    if total([p for gives in (versions[0] | versions[1]).values() for p in gives])[0] != tree:
        unknown.append("le Tracce della versione potenziata danno altro, e quale sia attiva non si legge")
    return {"base": base, "bonus": {"tracce": tree}, "unknown": unknown}


def weapon_base(promotions: dict, rank: dict) -> dict:
    first, *more = [at_rank(promotions, given, n) for n, given in enumerate(rank["properties"], 1)]
    # Un cono su tre non dà statistiche fisse: i gradi sono uguali e non si scrivono.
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


def build(table: dict, roles: list[str]) -> tuple[dict, list[str]]:
    mains: dict[str, dict[str, float]] = {}
    for n, slot in enumerate(SLOTS, 1):
        mains[slot] = {}
        for affix in table["relic_main_affixes"][f"5{n}"]["affixes"].values():
            stat, scale = STATS[affix["property"]]
            mains[slot][stat] = round((affix["base"] + affix["step"] * MAX_GEAR_LEVEL) * scale, 4)
    bases = {
        "rarity": 5,
        "level": LEVEL,
        "scaled": SCALED,
        "crit": {"rate": "crit_rate", "dmg": "crit_dmg"},
        "roles": {r: role_base(table["characters"][r], table["character_promotions"][r], table["character_skill_trees"]) for r in roles},
        "weapons": {c: weapon_base(table["light_cone_promotions"][c], table["light_cone_ranks"][c]) for c in table["light_cones"]},
        "sets": {s["name"]: set_base(s) for s in table["relic_sets"].values()},
        "mains": mains,
        "fixed": {},
    }
    notes = [f"basi: {kind} {key}: {note}" for kind in ("roles", "weapons", "sets") for key, e in bases[kind].items() for note in e["unknown"]]
    return bases, notes
