from ludus import gear_bases as gb


def test_only_permanent_bonuses_enter_the_bases():
    def weapon(desc):
        values = [("ATK", "587.50"), ("Crit. Rate", "24.30%")]
        return {"Properties": [{"Name": n, "GrowthValues": [{"Value": v}]} for n, v in values], "Desc": desc}

    always = gb.weapon_base(weapon("Increases Energy Regen by <b>12.8%/16%</b>. When Skill is cast, increases ATK by 6%/7.5%."))
    assert always["base"] == {"atk": 587.5}
    assert always["bonus"] == {"seconda statistica": {"crit_rate": 24.3}, "passiva di grado 1": {"energy": 12.8}}
    for desc in ("When Skill is cast, increases ATK by 6%/7%.", "Increases ATK by 6%/7% upon dealing DMG.", "ATK is increased by 6%/7% for 5s."):
        assert "passiva di grado 1" not in gb.weapon_base(weapon(desc))["bonus"], desc
    node = {"PropertyNodeDescribe": "ATK increased by 1.80%."}
    odd = {"PropertyNodeDescribe": "Luck increased by 1%."}
    role = gb.role_base({"Properties": [{"Name": "HP", "GrowthValues": [{"value": 831}, {"value": 10387.5}]}], "SkillTree": [node, node, odd], "Skills": []})
    assert role["base"]["hp"] == 10387.5 and role["bonus"]["albero abilità"] == {"atk_pct": 3.6} and len(role["unknown"]) == 1


def test_set_thresholds():
    fetter = lambda i, key, text: {"Id": i, "Key": key, "EffectDescription": text}
    group = {"Name": "S", "Fetters": [fetter(1, 2, "x"), fetter(2, 5, "Increase the Resonator's ATK by {0}. More."), fetter(3, 5, "y")]}
    effects = {1: [{"Id": 10007, "Value": 0.1, "IsRatio": True}], 2: [], 3: []}
    found = gb.set_bonuses([{"FetterGroups": [group]}], effects)["S"]
    assert found == {"steps": [{"pieces": 2, "bonus": {"atk_pct": 10.0}}, {"pieces": 5, "bonus": {}}], "unknown": ["effetto da 5 pezzi"]}
