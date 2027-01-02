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


def echoes(titles=None):
    names = {
        "角": {"name": "Horn", "slot": "cost4", "looks": ["Phantom: Horn"]},
        "回响·海": {"name": "Sea", "slot": "cost4", "looks": []},
        "龙": {"name": "Drake", "slot": "cost3", "looks": []},
    }
    return gg.Echoes(names, (titles or {}).__getitem__)


def page(html):
    return {"modules": [{"title": "声骸套装推荐", "components": [{"title": "x", "tabs": [{"title": "主流声骸", "content": html}]}]}]}


def link(entry):
    return f'<a href="https://wiki.kurobbs.com/mc/item/{entry}"><img></a>'


def test_the_lead_is_read_where_the_older_page_writes_it():
    missing = []
    assert gg.leads_of(page(""), ["声骸首位推荐", "海   角", "甲乙丙"], echoes(), missing) == ("cost4", ["Sea", "Horn", "Phantom: Horn"])
    assert missing == []


def test_the_newer_page_links_it_next_to_each_set_and_may_state_the_first():
    titles = {"1": "甲乙丙", "2": "角（声骸）", "3": "回响·海（声骸）", "4": "龙（声骸）"}
    html = link(1) + link(2) + link(1) + link(3)
    assert gg.leads_of(page(html), ["毕业：43311"], echoes(titles), []) == ("cost4", ["Horn", "Phantom: Horn", "Sea"])
    assert gg.leads_of(page(html), ["毕业：43311（3甲+2乙，首位推荐海）"], echoes(titles), [])[1] == ["Sea", "Horn", "Phantom: Horn"]
    # Un principale di costo 3: quello di costo 4 non è un'alternativa, e lo si dice.
    missing = []
    assert gg.leads_of(page(link(4) + link(2)), ["毕业：34311"], echoes(titles), missing) == ("cost3", ["Drake"])
    assert len(missing) == 1 and "角" in missing[0]


def test_without_links_the_skill_described_for_the_set_names_it_unless_one_has_no_name():
    def guide(text):
        tabs = [{"title": "主流声骸", "content": ""}, {"title": "甲乙丙", "content": text}]
        return {"modules": [{"title": "声骸套装推荐", "components": [{"title": "x", "tabs": tabs}]}]}

    known = "<p>使用声骸技能，幻形回响·海，造成伤害。</p><p>在首位装配该声骸技能时，提升10%。</p>"
    assert gg.leads_of(guide(known), ["毕业：43311"], echoes(), []) == ("cost4", ["Sea"])
    missing = []
    other = "<p>使用声骸技能，召唤【幻刃】。</p><p>在首位装配该声骸技能时，提升10%。</p>"
    assert gg.leads_of(guide(known + other), ["毕业：43311"], echoes(), missing) == ("", []) and len(missing) == 2


def test_a_lead_nobody_names_is_missing_not_guessed():
    missing = []
    assert gg.leads_of(page(link(1)), ["毕业：43311"], echoes({"1": "甲乙丙"}), missing) == ("", [])
    assert gg.leads_of(page(""), ["声骸首位推荐", "神秘"], echoes(), missing) == ("", [])
    assert missing == ["Echo principale", "Echo principale"]


def test_the_cost_of_an_echo_is_that_of_its_highest_copy():
    zh = [{"Id": 1, "Name": "角", "Rarity": 3}, {"Id": 2, "Name": "角", "Rarity": 0}, {"Id": 3, "Name": "龙", "Rarity": 1}]
    en = [{"Id": 1, "Name": "Horn"}, {"Id": 2, "Name": "Horn"}, {"Id": 3, "Name": "Drake"}, {"Id": 9, "Name": "Phantom: Drake"}]
    found = gg.fetch_echoes(lambda url: json.dumps({"Echo": zh if "zh-Hans" in url else en}).encode())
    assert found == {"角": {"name": "Horn", "slot": "cost4", "looks": []}, "龙": {"name": "Drake", "slot": "cost3", "looks": ["Phantom: Drake"]}}


def test_a_main_echo_the_wiki_does_not_name_comes_from_another_source():
    guide = {"role": "1407", "source": "wiki", "lead_slot": "", "leads": [], "missing": [gg.UNNAMED_LEAD, gg.NO_LEAD, "soglia di energia"]}
    found = gg.named_elsewhere(guide)
    assert found["leads"] and found["lead_slot"] == "cost4" and found["missing"] == ["soglia di energia"]
    assert found["source"].startswith("wiki; ") and "dotesports" in found["source"]
    # Ciò che la wiki dice vince, e chi non è in elenco resta com'è.
    assert gg.named_elsewhere(guide | {"leads": ["Sea"]})["leads"] == ["Sea"]
    assert gg.named_elsewhere(guide | {"role": "1"}) == guide | {"role": "1"}


def test_alternatives_of_other_guides_follow_the_wiki_ones(tmp_path):
    slots = ["cost4", "cost3", "cost3", "cost1", "cost1"]
    silent = {"role": "1", "source": "wiki", "slots": slots, "mains": {"cost3": [["aero", "aero"]]}, "floors": {}, "missing": ["costi", "soglia di energia"]}
    told = silent | {"role": "2", "floors": {"energy": 110.0}, "missing": []}
    path = tmp_path / "alternatives.json"
    assert gg.with_alternatives([silent, told], path) == [silent, told]

    extra = {"source": "altra", "mains": {"cost3": [["aero", "energy"]]}, "floors": {"energy": 125.0}}
    path.write_text(json.dumps([{"role": role, **extra} for role in ("1", "2")]))
    one, two = gg.with_alternatives([silent, told], path)
    assert one["mains"]["cost3"] == two["mains"]["cost3"] == [["aero", "aero"], ["aero", "energy"]]
    assert one["floors"] == {"energy": 125.0} and one["missing"] == ["costi"] and one["source"] == "wiki; alternative: altra"
    assert two["floors"] == {"energy": 110.0}
    assert silent["mains"]["cost3"] == [["aero", "aero"]]

    path.write_text(json.dumps([{"role": "9", "source": "altra", "floors": {"energy": 120.0}}]))
    new = gg.with_alternatives([silent], path)[1]
    assert (new["role"], new["floors"], new["mains"], new["missing"]) == ("9", {"energy": 120.0}, {}, [gg.NO_GUIDE])

    # Il pezzo principale: a chi non ne ha uno, mai sopra quello della wiki.
    named = {"source": "altra", "leads": ["Adam"], "lead_slot": "cost4"}
    path.write_text(json.dumps([{"role": role, **named} for role in ("1", "2")]))
    one, two = gg.with_alternatives([silent, told | {"leads": ["Eva"], "lead_slot": "cost4"}], path)
    assert (one["leads"], one["lead_slot"], two["leads"]) == (["Adam"], "cost4", ["Eva"])

    for wrong in ({"role": "9"}, {"leads": ["Adam"]}, {"mains": {"cost3": [["energy"]]}}, {"mains": {"cost3": [["aero", "inventata"]]}}):
        path.write_text(json.dumps([{"role": "1", **extra, **wrong}]))
        with pytest.raises(gg.ImportFailed):
            gg.with_alternatives([silent], path)
