"""Scrive games/hsr/profile.json. Numeri dai dati del client 4.8.0: Mar-7th/StarRailRes (index_new/en/relic_*_affixes.json)
e DimbreathBot/TurnBasedGameData (ExcelOutput/RelicExpType.json). Uso: python games/genera_hsr.py"""
import json, pathlib

P = lambda i, *n: {"id": i, "names": list(n), "percent": True}
F = lambda i, *n: {"id": i, "names": list(n), "percent": False}
ELEMENTS = ["physical", "fire", "ice", "lightning", "wind", "quantum", "imaginary"]
stats = [F("hp", "HP"), F("atk", "ATK"), F("def", "DEF"), F("spd", "SPD"), P("hp_pct", "HP"), P("atk_pct", "ATK"), P("def_pct", "DEF"),
         P("crit_rate", "CRIT Rate"), P("crit_dmg", "CRIT DMG"), P("break", "Break Effect"), P("heal", "Outgoing Healing Boost"),
         P("energy", "Energy Regeneration Rate"), P("effect_hit", "Effect Hit Rate"), P("effect_res", "Effect RES")]
stats += [P(e, f"{e.capitalize()} DMG Boost") for e in ELEMENTS]
# Crediti di ogni passo: una stima, la stessa che conta il farm (drops.json).
CREDITS = json.loads(pathlib.Path(__file__).with_name("hsr").joinpath("drops.json").read_text())["credits"]["rarities"]
# Esperienza cumulata a +3, +6…
EXP = {5: [2400, 7500, 17500, 37000, 76000], 4: [1800, 5500, 13000, 27500], 3: [1200, 3800, 8800], 2: [720, 2250]}
# Primo tiro e passo dei tre possibili, per rarità.
ROLLS = {
    5: dict(hp=(33.87, 4.23376), atk=(16.935, 2.11688), spd=(2, .3), pct=(3.456, .432), dfp=(4.32, .54), cr=(2.592, .324), cd=(5.184, .648)),
    4: dict(hp=(27.096, 3.387), atk=(13.548, 1.6935), spd=(1.6, .2), pct=(2.7648, .3456), dfp=(3.456, .432), cr=(2.0736, .2592), cd=(4.1472, .5184)),
    3: dict(hp=(20.322, 2.54025), atk=(10.161, 1.27013), spd=(1.2, .1), pct=(2.0736, .2592), dfp=(2.592, .324), cr=(1.5552, .1944), cd=(3.1104, .3888)),
    2: dict(hp=(13.548, 1.6935), atk=(6.77401, .846751), spd=(1, .1), pct=(1.3824, .1728), dfp=(1.728, .216), cr=(1.0368, .1296), cd=(2.0736, .2592)),
}
KIND = {"hp": "hp", "atk": "atk", "def": "atk", "spd": "spd", "hp_pct": "pct", "atk_pct": "pct", "def_pct": "dfp", "crit_rate": "cr",
        "crit_dmg": "cd", "effect_hit": "pct", "effect_res": "pct", "break": "cd"}
# Peso d'uscita, misurato con games/misura_tiri.py su 2.228 reliquie a +0 del proprietario (30/12/2026).
WEIGHT = {"hp": 9.3, "atk": 9.5, "def": 8.4, "spd": 4.3, "hp_pct": 9.6, "atk_pct": 11.8, "def_pct": 9.2, "crit_rate": 7.1, "crit_dmg": 7.0,
          "effect_hit": 8.2, "effect_res": 7.4, "break": 8.4}
tiers = lambda r, stat: [[round(ROLLS[r][KIND[stat]][0] + n * ROLLS[r][KIND[stat]][1], 4), 1] for n in range(3)]
rarities = []
for r, cum in EXP.items():
    steps = [{"to": 3 * (i + 1), "cost": {"relic_exp": c - (cum[i - 1] if i else 0), "credits": CREDITS[str(r)][i]["credits"]}} for i, c in enumerate(cum)]
    # Un 5 stelle nasce con 3 o 4 secondarie (visti tutti e due il 2026-12-30), una rarità in meno ne toglie una.
    entry = {"id": r, "initial_subs": r - 1, "least_subs": r - 2, "max_subs": 4, "steps": steps}
    if r != 5:
        entry["tiers"] = {stat: tiers(r, stat) for stat in KIND}
    else:
        entry["odds"] = {"source": "misurate sulle tue reliquie mai potenziate (2.228, 30/12/2026)", "full_start": 0.2}
    rarities.append(entry)
base = ["hp_pct", "atk_pct", "def_pct"]
profile = {
    "id": "hsr", "name": "Honkai: Star Rail", "stats": stats,
    "slots": [{"id": "head", "mains": ["hp"]}, {"id": "hands", "mains": ["atk"]},
              {"id": "body", "mains": [*base, "crit_rate", "crit_dmg", "heal", "effect_hit"]}, {"id": "feet", "mains": [*base, "spd"]},
              {"id": "planar_sphere", "mains": [*base, *ELEMENTS]}, {"id": "link_rope", "mains": [*base, "break", "energy"]}],
    "pieces": 6, "rarities": rarities,
    # Quattro posti, e i compiti per via (Path) che una squadra deve coprire.
    "squad": {
        "seats": [{"duties": ["damage"], "hits": 0.5}, {"duties": ["sustain"]}, {"duties": ["support", "damage"]}, {"duties": ["support", "damage"]}],
        "duties": {"Destruction": [{"does": "damage"}], "The Hunt": [{"does": "damage"}], "Erudition": [{"does": "damage"}], "Elation": [{"does": "damage"}],
                   "Harmony": [{"does": "support"}], "Nihility": [{"does": "damage", "wants": "crit_rate"}, {"does": "support", "lacks": "crit_rate"}],
                   "Remembrance": [{"does": "damage", "wants": "crit_rate"}, {"does": "support", "lacks": "crit_rate"}],
                   "Abundance": [{"does": "sustain"}], "Preservation": [{"does": "sustain"}]},
        "ready": {"level": 80, "weapon": 70},
    },
    "builds": {"frames": [["head", "hands", "body", "feet", "planar_sphere", "link_rope"]],
               "groups": [{"slots": ["head", "hands", "body", "feet"], "plans": [{"pieces": [4], "worth": 1}, {"pieces": [2, 2], "worth": 0.85}]},
                          {"slots": ["planar_sphere", "link_rope"], "plans": [{"pieces": [2], "worth": 1}]}]},
    "growth": "reveal_then_boost", "main_excludes_sub": True, "truncated": True,
    "subs": [{"stat": k, "weight": WEIGHT[k], "tiers": tiers(5, k)} for k in KIND],
    # Lo smontaggio distrugge le reliquie segnate: finché non è provato in gioco il software non propone scarti.
    "labels": {"lock": True, "discard_is_label": False, "lock_grown": True, "prized": 0.7},
    "stamina": {"name": "Trailblaze Power", "per_day": 240},
    "names": {"head": "Testa", "hands": "Mani", "body": "Corpo", "feet": "Piedi", "planar_sphere": "Sfera", "link_rope": "Corda",
              "relic_exp": "Esperienza reliquie", "credits": "Crediti",
              "damage": "attacco", "sustain": "cura o difesa", "support": "supporto", "fire": "fuoco", "ice": "ghiaccio",
              "imaginary": "immaginario", "lightning": "fulmine", "physical": "fisico", "quantum": "quanto", "wind": "vento"},
    "estimates": ["subs.weight (misurati su 2.228 reliquie tenute: quelle smontate prima non ci sono)", "rarities 2-4 (secondarie iniziali)", "costi in crediti dei potenziamenti (1,5 per punto esperienza, mai visti in gioco)"],
}
pathlib.Path(__file__).with_name("hsr").joinpath("profile.json").write_text(json.dumps(profile, ensure_ascii=False, indent=1) + "\n")
