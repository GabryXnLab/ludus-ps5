import pytest

from ludus import gear_bases as gb


def grown(at, ascended, keys=("level", "value"), half=False):
    """La tabella di una fonte: ogni livello da 1 a 90, e quelli d'ascensione due volte. `ascended`: quanto aggiunge ogni ascensione."""
    rows, done = [], 0
    for level in range(1, 91):
        rows.append({keys[0]: level, keys[1]: at(level) + ascended * done})
        if level in gb.CAPS[:-1]:
            done += 1
            rows.append({keys[0]: level + 0.5 if half else level, keys[1]: at(level) + ascended * done})
    return rows


def test_only_permanent_bonuses_enter_the_bases():
    def weapon(desc):
        keys = ("Level", "Value")
        atk = [r | {"Value": f"{r['Value']:.2f}"} for r in grown(lambda n: 20.5 + 5 * n, 19.5, keys, half=True)]
        rate = [r | {"Value": f"{r['Value']:.2f}%"} for r in grown(lambda n: 6.3 + n // 5, 0, keys, half=True)]
        return {"Properties": [{"Name": "ATK", "GrowthValues": atk}, {"Name": "Crit. Rate", "GrowthValues": rate}], "Desc": desc}

    always = gb.weapon_base(weapon("Increases Energy Regen by <b>12.8%/16%</b>. When Skill is cast, increases ATK by 6%/7.5%."))
    assert always["base"] == {"atk": 587.5}
    assert always["bonus"] == {"seconda statistica": {"crit_rate": 24.3}, "passiva di grado 1": {"energy": 12.8}}
    # Al livello 80 prima dell'ascensione: 20,5 + 400 + cinque ascensioni; la seconda statistica sale ogni cinque livelli.
    step = next(s for s in always["climb"] if s["to"] == 80)
    assert step["first"]["atk"] + step["each"]["atk"] * 79 == pytest.approx(518.0)
    assert always["second"][80] == {"crit_rate": 22.3} and always["second"][1] == {"crit_rate": 6.3} and len(always["second"]) == 19
    for desc in ("When Skill is cast, increases ATK by 6%/7%.", "Increases ATK by 6%/7% upon dealing DMG.", "ATK is increased by 6%/7% for 5s."):
        assert "passiva di grado 1" not in gb.weapon_base(weapon(desc))["bonus"], desc
    node = {"PropertyNodeDescribe": "ATK increased by 1.80%."}
    odd = {"PropertyNodeDescribe": "Luck increased by 1%."}
    role = gb.role_base({"Properties": [{"Name": "HP", "GrowthValues": grown(lambda n: 100.0 + 100 * n, 197.5)}], "SkillTree": [node, node, odd], "Skills": []})
    assert role["base"]["hp"] == 10285.0 and role["bonus"]["albero abilità"] == {"atk_pct": 3.6} and len(role["unknown"]) == 1
    assert [s["first"]["hp"] + s["each"]["hp"] * (s["to"] - 1) for s in role["climb"]][-2:] == pytest.approx([9087.5, 10285.0])


def test_a_growth_table_without_an_ascension_is_refused():
    rows = [(r["level"], r["value"]) for r in grown(float, 10) if r["level"] != 50]
    with pytest.raises(ValueError, match="crescita"):
        gb.climb({"hp": rows})


def test_set_thresholds():
    fetter = lambda i, key, text: {"Id": i, "Key": key, "EffectDescription": text}
    group = {"Name": "S", "Fetters": [fetter(1, 2, "x"), fetter(2, 5, "Increase the Resonator's ATK by {0}. More."), fetter(3, 5, "y")]}
    effects = {1: [{"Id": 10007, "Value": 0.1, "IsRatio": True}], 2: [], 3: []}
    found = gb.set_bonuses([{"FetterGroups": [group]}], effects)["S"]
    assert found == {"steps": [{"pieces": 2, "bonus": {"atk_pct": 10.0}}, {"pieces": 5, "bonus": {}}], "unknown": ["effetto da 5 pezzi"]}
