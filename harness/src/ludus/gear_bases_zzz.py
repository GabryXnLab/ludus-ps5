"""Le basi di Zenless Zone Zero (`ludus_gear::goal::Bases`), dalle stesse tabelle del catalogo.

Agenti e W-Engine sono al livello 60, i dischi S al 15, le abilità Core tutte prese. Entra solo ciò che la scheda dell'agente
mostra fuori dalla battaglia: restano fuori gli effetti dei W-Engine e quelli da 4 pezzi, che il testo del gioco lega
alla battaglia (letti tutti i 30 della 3.2; che la scheda non li sommi non è ancora stato visto a schermo).
"""

from __future__ import annotations

import math

LEVEL = 60
# Statistica del client -> id del profilo, e per quanto si divide: le percentuali sono in centesimi di punto.
STATS = {
    "11101": ("hp", 1), "12101": ("atk", 1), "13101": ("def", 1), "12201": ("impact", 1), "31401": ("mastery", 1), "31201": ("proficiency", 1),
    "20101": ("crit_rate", 100), "21101": ("crit_dmg", 100), "30501": ("energy", 100), "23101": ("pen_ratio", 100),
    "11103": ("hp", 1), "12103": ("atk", 1), "13103": ("def", 1), "31203": ("proficiency", 1), "23203": ("pen", 1),
    "11102": ("hp_pct", 100), "12102": ("atk_pct", 100), "13102": ("def_pct", 100), "12202": ("impact_pct", 100), "30502": ("energy_pct", 100),
    "31402": ("mastery_pct", 100), "20103": ("crit_rate", 100), "21103": ("crit_dmg", 100), "23103": ("pen_ratio", 100),
    "31503": ("physical", 100), "31603": ("fire", 100), "31703": ("ice", 100), "31803": ("electric", 100), "31903": ("ether", 100), "32303": ("wind", 100),
}  # fmt: skip
SCALED = {"hp": "hp_pct", "atk": "atk_pct", "def": "def_pct", "mastery": "mastery_pct", "impact": "impact_pct", "energy": "energy_pct"}
# Laceration, Adrenaline e Sharpness: ogni agente li elenca, nessun disco li dà e il profilo non li ha.
OUTSIDE = {"21301", "32001", "32401"}
ELEMENTS = ("physical", "fire", "ice", "electric", "ether", "wind")
INNATE = {"pen": 0.0, "pen_ratio": 0.0} | dict.fromkeys(ELEMENTS, 0.0)
# Principali di un disco S al 15 (`stat_rules.json` di ZztIsolation/zzz_calculator e genshin-optimizer, uguali).
SHARED = {"hp_pct": 30, "atk_pct": 30, "def_pct": 48}
MAINS = {
    "1": {"hp": 2200},
    "2": {"atk": 316},
    "3": {"def": 184},
    "4": SHARED | {"crit_rate": 24, "crit_dmg": 48, "proficiency": 92},
    "5": SHARED | {"pen_ratio": 24} | dict.fromkeys(ELEMENTS, 30),
    "6": SHARED | {"mastery_pct": 30, "impact_pct": 18, "energy_pct": 60},
}


def add(total: dict[str, float], props: dict[str, float]) -> list[str]:
    """Somma in `total` le statistiche del client; restituisce quelle sconosciute."""
    unknown = []
    for prop, value in props.items():
        if prop in STATS:
            stat, scale = STATS[prop]
            total[stat] = round(total.get(stat, 0.0) + value / scale, 4)
        elif prop not in OUTSIDE:
            unknown.append(f"statistica sconosciuta «{prop}»")
    return unknown


def role_base(agent: dict) -> dict:
    core = agent["CoreEnhancementProps"][-1]
    grown = {p: math.floor(v * (LEVEL - 1) / 10000) for p, v in agent["GrowthProps"].items()}
    # Le percentuali del Core moltiplicano la base: si tengono fra i bonus.
    base, bonus = dict(INNATE), {}
    unknown = []
    for props in (agent["BaseProps"], grown, agent["PromotionProps"][-1], {p: v for p, v in core.items() if p.endswith("1")}):
        unknown += add(base, props)
    unknown += add(bonus, {p: v for p, v in core.items() if not p.endswith("1")})
    return {"base": base, "bonus": {"abilità Core": bonus} if bonus else {}, "unknown": sorted(set(unknown))}


def weapon_base(weapon: dict, growth: tuple[int, int, int]) -> dict:
    """`growth`: crescita del livello 60, dell'ultima avanzata, e della seconda statistica, in decimillesimi."""
    level, star, second_star = growth
    base: dict[str, float] = {}
    second: dict[str, float] = {}
    main, other = weapon["MainStat"], weapon["SecondaryStat"]
    unknown = add(base, {str(main["PropertyId"]): math.floor(main["PropertyValue"] * (1 + (level + star) / 10000))})
    unknown += add(second, {str(other["PropertyId"]): math.floor(other["PropertyValue"] * (1 + second_star / 10000))})
    return {"base": base, "bonus": {"seconda statistica": second}, "unknown": unknown}


def set_base(suit: dict) -> dict:
    """Un effetto da 2 pezzi senza numero (danni di un'abilità, stordimento, scudi) nella scheda non compare: bonus vuoto."""
    given: dict[str, float] = {}
    unknown = add(given, suit["SetBonusProps"])
    return {"steps": [{"pieces": 2, "bonus": given}, {"pieces": 4, "bonus": {}}], "unknown": unknown}


def build(agents: dict, weapons: dict, sets: dict[str, dict], growth: dict[int, tuple[int, int, int]]) -> tuple[dict, list[str]]:
    bases = {
        "rarity": 4,
        "level": LEVEL,
        "scaled": SCALED,
        "crit": {"rate": "crit_rate", "dmg": "crit_dmg"},
        "roles": {i: role_base(a) for i, a in agents.items()},
        "weapons": {i: weapon_base(w, growth[w["Rarity"]]) for i, w in weapons.items()},
        "sets": {name: set_base(s) for name, s in sets.items()},
        "mains": {slot: {stat: float(v) for stat, v in mains.items()} for slot, mains in MAINS.items()},
        "fixed": {},
    }
    notes = [f"basi: {kind} {key}: {note}" for kind in ("roles", "weapons", "sets") for key, e in bases[kind].items() for note in e["unknown"]]
    return bases, notes
