"""Scrive games/wuwa/profile.json. I costi vengono dalle tabelle del client (Arikatsu/WutheringWaves_Data, 4.0.0:
phantomlevel, phantomquality, phantommainproperty); valori e probabilità dei tiri sono stime da rileggere in gioco."""
import json, pathlib

P = lambda i, n: {"id": i, "names": [n], "percent": True}
F = lambda i, n: {"id": i, "names": [n], "percent": False}
ELEMENTS = ["glacio", "fusion", "electro", "aero", "spectro", "havoc"]
stats = [F("hp", "HP"), F("atk", "ATK"), F("def", "DEF"), P("hp_pct", "HP"), P("atk_pct", "ATK"), P("def_pct", "DEF"),
         P("crit_rate", "Crit. Rate"), P("crit_dmg", "Crit. DMG"), P("energy", "Energy Regen"), P("heal", "Healing Bonus"),
         P("basic", "Basic Attack DMG Bonus"), P("heavy", "Heavy Attack DMG Bonus"),
         P("skill", "Resonance Skill DMG Bonus"), P("liberation", "Resonance Liberation DMG Bonus")]
stats += [P(e, f"{e.capitalize()} DMG Bonus") for e in ELEMENTS]
# Esperienza cumulata a 5, 10, 15, 20, 25 per rarità; sintonizzatori e moneta di una secondaria.
EXP = {5: [4400, 16500, 39600, 79100, 142600], 4: [3520, 13200, 31680, 63280], 3: [1760, 6600, 15840]}
COIN = {5: 2000, 4: 1000, 3: 500}
rarities = []
for r, cum in EXP.items():
    steps = [{"to": 5 * (i + 1), "cost": {f"echo_exp": c - (cum[i - 1] if i else 0), f"tuner_{r}": 10, "shell_credit": COIN[r]}}
             for i, c in enumerate(cum)]
    rarities.append({"id": r, "initial_subs": 0, "max_subs": len(cum), "steps": steps})
# 2 stelle: massimo +10 e nessuna secondaria, visti in gioco il 2026-12-29 coi crediti (150 e 262). L'esperienza è una
# stima: i crediti chiesti dai 5 stelle sono un decimo di quella inserita.
rarities.append({"id": 2, "initial_subs": 0, "max_subs": 0, "steps": [
    {"to": 5, "cost": {"echo_exp": 1500, "shell_credit": 150}}, {"to": 10, "cost": {"echo_exp": 2620, "shell_credit": 262}}]})
W8 = [23.45, 23.45, 23.45, 8.1, 8.1, 8.1, 2.7, 2.65]
t = lambda *v: [[x, w] for x, w in zip(v, W8 if len(v) == 8 else [1] * len(v))]
common = t(6.4, 7.1, 7.9, 8.6, 9.4, 10.1, 10.9, 11.6)
subs = {"hp": t(320, 360, 390, 430, 470, 510, 540, 580), "atk": t(30, 40, 50, 60), "def": t(40, 50, 60, 70),
        "hp_pct": common, "atk_pct": common, "def_pct": t(8.1, 9, 10, 10.9, 11.8, 12.8, 13.8, 14.7),
        "crit_rate": t(6.3, 6.9, 7.5, 8.1, 8.7, 9.3, 9.9, 10.5), "crit_dmg": t(12.6, 13.8, 15, 16.2, 17.4, 18.6, 19.8, 21),
        "energy": t(6.8, 7.6, 8.4, 9.2, 10, 10.8, 11.6, 12.4),
        **{k: common for k in ("basic", "heavy", "skill", "liberation")}}
base = ["atk_pct", "hp_pct", "def_pct"]
profile = {
    "id": "wuwa", "name": "Wuthering Waves", "stats": stats,
    "slots": [{"id": "cost4", "mains": ["crit_rate", "crit_dmg", *base, "heal"], "weight": 4},
              {"id": "cost3", "mains": [*ELEMENTS, *base, "energy"], "weight": 3}, {"id": "cost1", "mains": base, "weight": 1}],
    "pieces": 5, "weight_cap": 12, "rarities": rarities, "growth": "reveal", "main_excludes_sub": False,
    "subs": [{"stat": k, "weight": 1.0, "tiers": v} for k, v in subs.items()],
    # Scarto = etichetta: detto dal proprietario il 2026-12-28.
    "labels": {"lock": True, "discard_is_label": True, "auto_plans": 25},
    "stamina": {"name": "Waveplate", "per_day": 240},
    "names": {"cost4": "Costo 4", "cost3": "Costo 3", "cost1": "Costo 1", "echo_exp": "Esperienza Echo", "shell_credit": "Shell Credit",
              **{f"tuner_{r}": f"Sintonizzatori {r} stelle" for r in EXP}},
    "estimates": ["rarities.2 (esperienza)", "subs.tiers (valori e probabilità)", "subs.weight (uguali per tutte)", "stamina.per_day", "nomi delle statistiche a schermo"],
}
pathlib.Path(__file__).with_name("wuwa").joinpath("profile.json").write_text(json.dumps(profile, ensure_ascii=False, indent=1) + "\n")
