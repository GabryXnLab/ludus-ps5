import json

import pytest

from ludus import gear_goals as gg

SETS = {
    "甲乙丙": {"name": "Set A", "keys": [2, 5]},
    "丁戊己": {"name": "Set B", "keys": [3]},
    "庚辛壬": {"name": "Set C", "keys": [2, 5]},
}


def test_older_page_with_pairs_and_floor_in_brackets():
    tab = ["过渡配装 COST 44111", "庚辛壬 2", "毕业配装 COST 43311", "甲乙丙 2", "甲乙丙 5", "主词条", "4cost：暴击/暴伤", "3cost：热熔伤害+热熔伤害/攻击"]
    tab += ["1cost：攻击/任意", "副词条", "副词条：双暴＞技能增伤＞攻击百分比＞攻击力＞共鸣效率（共鸣效率达到110左右即可）＞其他"]
    guide = gg.parse_guide(tab, SETS)
    assert guide == {
        "slots": ["cost4", "cost3", "cost3", "cost1", "cost1"],
        "sets": [["Set A", 5]],
        "mains": {"cost4": [["crit_rate"], ["crit_dmg"]], "cost3": [["fusion", "fusion"], ["fusion", "atk_pct"]], "cost1": [["atk_pct", "atk_pct"]]},
        "priority": [["crit_rate", "crit_dmg"], ["skill"], ["atk_pct"], ["atk"], ["energy"]],
        "floors": {"energy": 110.0},
        "missing": [],
    }


def test_newer_page_with_mixed_sets():
    tab = ["丁戊己", "甲乙丙", "COST分配", "毕业：34311（3丁戊+2甲乙/庚辛，首位推荐）", "COST主词条", "COST4：暴击 \\ 暴击伤害"]
    tab += ["COST3：双气动伤害加成 \\ 气动伤害加成+攻击", "COST1：攻击", "声骸词条", "暴击=暴击伤害>攻击≈重击> 共鸣效率（推荐效率120%以上）"]
    guide = gg.parse_guide(tab, SETS)
    assert guide["sets"] == [["Set B", 3], ["Set A", 2]] and guide["floors"] == {"energy": 120.0} and guide["missing"] == []
    assert guide["mains"]["cost3"] == [["aero", "aero"], ["aero", "atk_pct"]]
    assert guide["priority"] == [["crit_rate", "crit_dmg"], ["atk_pct", "heavy"], ["energy"]]


def test_what_is_not_understood_is_reported_not_guessed():
    guide = gg.parse_guide(["COST分配", "毕业：43311", "COST4：神秘", "声骸词条", "暴击>神秘"], SETS)
    assert guide["priority"] == [["crit_rate"]] and guide["sets"] == [] and guide["floors"] == {}
    text = "; ".join(guide["missing"])
    assert all(w in text for w in ("神秘", "set non trovato", "principali di cost3", "soglia di energia")), text


def test_a_refusal_stops_everything_and_the_copy_is_not_asked_again(tmp_path):
    asked = []

    def post(url, form):
        asked.append(form)
        ok = {"code": 200, "data": {"name": "x", "lastUpdateTime": "t", "content": {"modules": [{"title": "声骸推荐", "components": []}, {"title": "故事"}]}}}
        return json.dumps(ok if form["id"] == "1" else {"code": 403, "msg": "no"}).encode()

    wiki = gg.Wiki(post, tmp_path, pause=0)
    assert [m["title"] for m in wiki.entry("1")["modules"]] == ["声骸推荐"]
    wiki.entry("1")
    with pytest.raises(gg.ImportFailed, match="403"):
        wiki.entry("2")
    assert len(asked) == 2 and not (tmp_path / "2.json").exists()
