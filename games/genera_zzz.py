"""Scrive games/zzz/profile.json. Fonti: esperienza dei dischi dal client (malu-no996/ZenlessData 3.2, `EquipmentLevelTemplateTb`);
principali e tiri delle secondarie da ZztIsolation/zzz_calculator (`stat_rules.json`, rarità S) e frzyc/genshin-optimizer
(`libs/zzz/consts/src/disc.ts`, tutte le rarità), che sulla S coincidono. Uso: python games/genera_zzz.py"""
import json, pathlib

P = lambda i, *n: {"id": i, "names": list(n), "percent": True}
F = lambda i, *n: {"id": i, "names": list(n), "percent": False}
ELEMENTS = ["physical", "fire", "ice", "electric", "ether", "wind"]
stats = [F("hp", "HP"), F("atk", "ATK"), F("def", "DEF"), F("pen", "PEN"), F("proficiency", "Anomaly Proficiency"),
         P("hp_pct", "HP"), P("atk_pct", "ATK"), P("def_pct", "DEF"), P("crit_rate", "CRIT Rate"), P("crit_dmg", "CRIT DMG"), P("pen_ratio", "PEN Ratio"),
         P("mastery_pct", "Anomaly Mastery"), P("impact_pct", "Impact"), P("energy_pct", "Energy Regen"),
         # Solo nella scheda dell'agente: i dischi danno la percentuale che le moltiplica.
         F("mastery", "Anomaly Mastery"), F("impact", "Impact"), F("energy", "Energy Regen")]
stats += [P(e, f"{e.capitalize()} DMG Bonus") for e in ELEMENTS]
# Dennies di ogni passo: una stima, la stessa che conta il farm (drops.json).
CREDITS = json.loads(pathlib.Path(__file__).with_name("zzz").joinpath("drops.json").read_text())["credits"]["rarities"]
# Esperienza da un livello al successivo, dal livello 0. Rarità come nel client: 4 = S, 3 = A, 2 = B.
EXP = {4: [480, 720, 1200, 1440, 1680, 2160, 2400, 2640, 3120, 3600, 4080, 5040, 5760, 6480, 7200],
       3: [400, 600, 1010, 1210, 1410, 1810, 2020, 2220, 2620, 3020, 3430, 4250],
       2: [240, 360, 600, 720, 840, 1080, 1200, 1320, 1640]}
# Ogni secondaria ha un tiro solo per rarità.
# HP e ATK dei dischi A e B: letti a schermo il 31/12, 75 e 13, 37 e 6 (la tabella diceva 79 e 15, 39 e 7).
ROLLS = {"hp": (112, 75, 37), "atk": (19, 13, 6), "def": (15, 10, 5), "hp_pct": (3, 2, 1), "atk_pct": (3, 2, 1), "def_pct": (4.8, 3.2, 1.6),
         "crit_rate": (2.4, 1.6, .8), "crit_dmg": (4.8, 3.2, 1.6), "pen": (9, 6, 3), "proficiency": (9, 6, 3)}
rarities = []
for r, exp in EXP.items():
    # Un disco S nasce con 3 o 4 secondarie; una rarità in meno ne toglie una.
    entry = {"id": r, "initial_subs": r, "least_subs": r - 1, "max_subs": 4,
             "steps": [{"to": n + 3, "cost": {"disc_exp": sum(exp[n:n + 3]), "credits": CREDITS[str(r)][n // 3]["credits"]}} for n in range(0, len(exp), 3)]}
    if r != 4:
        entry["tiers"] = {stat: [[t[4 - r], 1]] for stat, t in ROLLS.items()}
    else:
        # 101 dischi su 506 a +0 con quattro; le secondarie escono tutte con lo stesso peso (games/misura_tiri.py).
        entry["odds"] = {"source": "misurate sui primi 604 tuoi dischi (1/1/2027)", "full_start": 0.2}
    rarities.append(entry)
base = ["hp_pct", "atk_pct", "def_pct"]
slots = {"1": ["hp"], "2": ["atk"], "3": ["def"], "4": [*base, "crit_rate", "crit_dmg", "proficiency"], "5": [*base, "pen_ratio", *ELEMENTS],
         "6": [*base, "mastery_pct", "impact_pct", "energy_pct"]}
profile = {
    "id": "zzz", "name": "Zenless Zone Zero", "stats": stats, "slots": [{"id": s, "mains": m} for s, m in slots.items()],
    "pieces": 6, "rarities": rarities, "growth": "reveal_then_boost", "main_excludes_sub": True,
    "builds": {"frames": [list(slots)], "groups": [{"slots": list(slots), "plans": [{"pieces": [4, 2], "worth": 1}, {"pieces": [2, 2, 2], "worth": 0.85}]}]},
    # Tre posti; le squadre consigliate stanno in teams.json, qui solo i compiti che una squadra deve coprire.
    "squad": {
        "seats": [{"duties": ["damage"], "hits": 0.5}, {"duties": ["stun", "support", "damage"]}, {"duties": ["support", "sustain", "damage"]}],
        "duties": {"Attack": [{"does": "damage"}], "Rupture": [{"does": "damage"}], "Armorer": [{"does": "damage"}], "Anomaly": [{"does": "damage"}],
                   "Stun": [{"does": "stun"}], "Support": [{"does": "support"}], "Defense": [{"does": "sustain"}, {"does": "support"}]},
        "ready": {"level": 60, "weapon": 60},
    },
    "subs": [{"stat": stat, "weight": 1.0, "tiers": [[t[0], 1]]} for stat, t in ROLLS.items()],
    # Mai visto in gioco: finché non lo è, il software non propone scarti.
    "labels": {"lock": True, "discard_is_label": False},
    "stamina": {"name": "Battery Charge", "per_day": 240},
    "names": {**{s: f"Disco {s}" for s in slots}, "disc_exp": "Esperienza dischi", "credits": "Dennies", "damage": "attacco", "stun": "stordimento", "support": "supporto",
              "sustain": "difesa", "physical": "fisico", "fire": "fuoco", "ice": "ghiaccio", "electric": "elettrico", "ether": "etere", "wind": "vento",
              "lumiflux": "lumiflux"},
    "estimates": ["rarities 2-3 (tiri, da una fonte sola, e secondarie iniziali)", "stamina.per_day",
                  "arrotondamento a schermo dei valori (truncated)", "costi in Dennies dei potenziamenti (1,5 per punto esperienza, mai visti in gioco)", "builds: valore di 2+2+2",
                  "squad (posti e compiti)"],
}
pathlib.Path(__file__).with_name("zzz").joinpath("profile.json").write_text(json.dumps(profile, ensure_ascii=False, indent=1) + "\n")
