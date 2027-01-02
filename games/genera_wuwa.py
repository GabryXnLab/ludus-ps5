"""Scrive games/wuwa/profile.json. I costi vengono dalle tabelle del client (Arikatsu/WutheringWaves_Data, 4.0.0:
phantomlevel, phantomquality, phantommainproperty); valori e probabilità dei tiri dalla tabella che Kuro
pubblica per i 5 stelle, come la riporta b1o/wuwaecho (`substats.data.ts`): concorda con gli Echo del proprietario (MISURE §Probabilità)."""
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
# Anche l'esperienza si paga in crediti, un decimo di quella inserita (in gioco il 29/12: 500 e 1200 sui 5 stelle).
FEE = 10
rarities = []
for r, cum in EXP.items():
    steps = [{"to": 5 * (i + 1), "cost": {f"echo_exp": c - (cum[i - 1] if i else 0), f"tuner_{r}": 10, "shell_credit": COIN[r]}}
             for i, c in enumerate(cum)]
    for step in steps:
        step["cost"]["shell_credit"] += step["cost"]["echo_exp"] // FEE
    rarities.append({"id": r, "initial_subs": 0, "max_subs": len(cum), "steps": steps, "reveal": {f"tuner_{r}": 10, "shell_credit": COIN[r]}})
rarities[0]["odds"] = {"source": "tabella pubblicata da Kuro Games, riportata da b1o/wuwaecho; concorda con 491 tiri tuoi"}
# 2 stelle: massimo +10 e nessuna secondaria, visti in gioco il 2026-12-29 coi crediti (150 e 262). L'esperienza è una
# stima: i crediti chiesti dai 5 stelle sono un decimo di quella inserita.
rarities.append({"id": 2, "initial_subs": 0, "max_subs": 0, "steps": [
    {"to": 5, "cost": {"echo_exp": 1500, "shell_credit": 150}}, {"to": 10, "cost": {"echo_exp": 2620, "shell_credit": 262}}]})
USUAL = [6.7961, 7.767, 20.3883, 24.2718, 17.4757, 14.5631, 5.8252, 2.9126]
CRIT = [23.3333, 23.3333, 23.3333, 8, 8, 8, 3, 3]
t = lambda *v, w=USUAL: [list(x) for x in zip(v, w, strict=True)]
common = t(6.4, 7.1, 7.9, 8.6, 9.4, 10.1, 10.9, 11.6)
subs = {"hp": t(320, 360, 390, 430, 470, 510, 540, 580), "atk": t(30, 40, 50, 60, w=[6.7961, 52.4272, 37.8641, 2.9126]), "def": t(40, 50, 60, 70, w=[14.5631, 44.6602, 32.0388, 8.7379]),
        "hp_pct": common, "atk_pct": common, "def_pct": t(8.1, 9, 10, 10.9, 11.8, 12.8, 13.8, 14.7),
        "crit_rate": t(6.3, 6.9, 7.5, 8.1, 8.7, 9.3, 9.9, 10.5, w=CRIT), "crit_dmg": t(12.6, 13.8, 15, 16.2, 17.4, 18.6, 19.8, 21, w=CRIT),
        "energy": t(6.8, 7.6, 8.4, 9.2, 10, 10.8, 11.6, 12.4),
        **{k: common for k in ("basic", "heavy", "skill", "liberation")}}
base = ["atk_pct", "hp_pct", "def_pct"]
profile = {
    "id": "wuwa", "name": "Wuthering Waves", "stats": stats,
    "slots": [{"id": "cost4", "mains": ["crit_rate", "crit_dmg", *base, "heal"], "weight": 4},
              {"id": "cost3", "mains": [*ELEMENTS, *base, "energy"], "weight": 3}, {"id": "cost1", "mains": base, "weight": 1}],
    "pieces": 5, "weight_cap": 12, "lead": "cost4", "looks": ["Phantom: "], "rarities": rarities,
    "builds": {"frames": [["cost4", "cost3", "cost3", "cost1", "cost1"], ["cost4", "cost4", "cost1", "cost1", "cost1"]],
               "groups": [{"slots": ["cost4", "cost3", "cost1"], "plans": [{"pieces": [5], "worth": 1}, {"pieces": [2, 2], "worth": 0.85}]}]},
    "squad": {
        "seats": [{"duties": ["damage"], "hits": 0.5}, {"duties": ["support", "damage"]}, {"duties": ["sustain"]}],
        "duties": {"Main Damage Dealer": [{"does": "damage", "lacks": "heal"}, {"does": "sustain", "wants": "heal"}],
                   "Concerto Efficiency": [{"does": "support", "lacks": "heal"}, {"does": "sustain", "wants": "heal"}],
                   "Support and Healer": [{"does": "sustain"}]},
        "ready": {"level": 80, "weapon": 80},
    },
    "growth": "reveal", "main_excludes_sub": False,
    "subs": [{"stat": k, "weight": 1.0, "tiers": v} for k, v in subs.items()],
    # auto_plans: il gioco ammette un piano per ogni set (1/1/2027: 37 attivi insieme), nessun tetto trovato.
    # Scarto = etichetta: detto dal proprietario il 2026-12-28.
    "labels": {"lock": True, "discard_is_label": True, "auto_plans": 99, "discard_below": 5, "thresholds": ["energy"]},
    "stamina": {"name": "Waveplate", "per_day": 240},
    "names": {"damage": "attacco", "sustain": "cura", "support": "supporto", "cost4": "Costo 4", "cost3": "Costo 3", "cost1": "Costo 1", "echo_exp": "Esperienza Echo", "shell_credit": "Shell Credit",
              **{f"tuner_{r}": f"Sintonizzatori {r} stelle" for r in EXP}},
    "estimates": ["squad.ready (livelli di chi è pronto)", "rarities.2 (esperienza)", "stamina.per_day", "nomi delle statistiche a schermo"],
}
pathlib.Path(__file__).with_name("wuwa").joinpath("profile.json").write_text(json.dumps(profile, ensure_ascii=False, indent=1) + "\n")
