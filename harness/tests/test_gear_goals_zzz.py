"""Guide e squadre della community per Zenless, su pagine con la forma di quelle vere."""

import json

import pytest

from ludus import gear_goals_zzz as z
from ludus import gear_teams
from ludus.gear_catalog import ImportFailed

CATALOG = {
    "roles": [{"id": "1091", "name": "Uno"}, {"id": "2", "name": "Due & Mezzo"}, {"id": "3", "name": "Astra Yao"}, {"id": "4", "name": "Quattro"}],
    "weapons": [{"id": "w1", "name": "Lama - Rossa"}, {"id": "w2", "name": "[Eco] Lama"}],
    "gear_sets": {"Set & Uno [1]": ["Set & Uno"], "Set Due [1]": ["Set Due"]},
}
ROLES = [{"id": "uno", "name": "Uno"}, {"id": "due_mezzo", "name": "Due"}, {"id": "astra", "name": "Astra"}, {"id": "bozza"}, {"id": "quattro", "name": "Quattro"}]


def build(name, about="", mains=("ATK - Anomaly Mastery", "Ice DMG Bonus", "CRIT Rate"), subs=("CRIT DMG", "ATK", "ATK"), weapon="Lama - Rossa"):
    rows = "".join(f"<div><span>{slot}</span><div><div>{m}</div></div></div>" for slot, m in zip("654", mains, strict=True))
    return f"""<div><h3>{name}</h3><p>{about}</p><div><h4>Best W-Engines</h4><a href="/w-engines/x"><img src="x"><h5>{weapon}</h5></a>
      <a href="/w-engines/y"><h5>[Eco] Lama</h5></a></div>
      <div><h4>Drive Disc Build</h4><a href="/d/1"><h5>Set &amp; Uno</h5><p>4<!-- --> PC</p></a><a href="/d/2"><h5>Set Due</h5><p>2<!-- --> PC</p></a></div>
      <div><h4>Drive Main Stats</h4>{rows}</div><div><h4>Drive Substats</h4>{"".join(f"<div>{s}</div>" for s in subs)}</div></div>"""


def team(name, *members):
    seats = "".join(f'<a href="/en/zenless/characters/{m}"><div>Stun</div><h3>{m}</h3></a>' if m != "ignoto" else "<h3>ignoto</h3>" for m in members)
    return f'<div><h3>{name}</h3>{seats}<h4>Best Bangboos</h4><a href="/en/zenless/bangboos/b"><h3>Boo</h3></a></div>'


def page(builds="", teams=""):
    return f"""<html><head><title>Uno Build Guide (v9.9)</title><style>h3 {{}}</style></head><body><template><h3>finto</h3></template>
      <section id="builds"><h2>Best Builds</h2>{builds}</section><section id="teams"><h2>Teams</h2>{teams}</section></body></html>"""


def szgf(stats="", teams=()):
    return {"character": {"id": 1091, "name": "Uno"}, "last_updated": "oggi", "stat": {"baseline_stats": stats}, "team": {"teams": list(teams)}}


@pytest.fixture
def site(tmp_path, monkeypatch):
    monkeypatch.setattr(z, "SZGF_GUIDES", ("uno",))
    pages = {
        z.SITE: f"<script>const characters = {json.dumps(ROLES)}; altro</script>",
        f"{z.SITE}/uno": page(build("Prima", "Core Skill <b>requires 80% CRIT Rate</b> qui.") + build("Seconda", weapon="Mai Vista"), team("Bella", "uno", "due_mezzo", "astra")),
        f"{z.SITE}/due_mezzo": page(build("Sola"), team("Monca", "uno", "ignoto", "due_mezzo")),
        f"{z.SITE}/quattro": page(),
        f"{z.SZGF}uno.json": json.dumps(szgf("<atk> Atk: > 2,700 - 3400\nAP: < 300", [{"name": "Altra", "characters": [{"ids": [1091]}, {"ids": [2, 99]}, {"ids": [3, 4]}]}])),
    }
    asked = []

    def fetch(url):
        asked.append(url)
        return pages[url].encode()

    return z.Community(fetch, tmp_path, pause=0), pages, asked


def test_every_build_becomes_a_guide_with_its_source(site):
    guides, without = z.read_guides(site[0], CATALOG)
    first, second, other = guides
    assert first == {
        "role": "1091",
        "source": "GenshinBuilds uno 9.9, «Prima»; soglie: szgf, guida di Uno del oggi",
        "slots": ["1", "2", "3", "4", "5", "6"],
        "sets": [["Set & Uno", 4], ["Set Due", 2]],
        "mains": {"1": [["hp"]], "2": [["atk"]], "3": [["def"]], "4": [["crit_rate"]], "5": [["ice"]], "6": [["atk_pct"], ["mastery_pct"]]},
        "priority": [["crit_dmg"], ["atk_pct"], ["atk"]],
        "weapons": ["w1", "w2"],
        "floors": {"crit_rate": 80, "atk": 2700.0},
        "missing": ["soglia non letta «AP: < 300»"],
    }
    assert second["weapons"] == ["w2"] and "W-Engine non riconosciuto «Mai Vista»" in second["missing"]
    assert other["role"] == "2" and other["missing"] == ["soglie"]
    assert without == ["quattro: la pagina non ha una build", "Astra Yao: nessuna pagina"]


def test_a_threshold_whose_sentence_changed_is_not_used(site):
    site[1][f"{z.SITE}/uno"] = page(build("Prima", "requires 70% CRIT Rate"))
    guide = z.read_guides(site[0], CATALOG)[0][0]
    assert "crit_rate" not in guide["floors"] and any("non è più nella pagina" in m for m in guide["missing"])


@pytest.mark.parametrize(
    ("rows", "tiers"),
    [
        (["Anomaly Proficiency - ATK - PEN"], [["proficiency", "atk_pct", "pen"]]),
        (["CRIT Rate - Percent ATK - ATK"], [["crit_rate", "atk_pct", "atk"]]),
        (["DEF", "Percent DEF"], [["def"], ["def_pct"]]),
        (["HP", "HP"], [["hp_pct"], ["hp"]]),
    ],
)
def test_a_bare_name_is_the_percentage_unless_that_is_named_too(rows, tiers):
    missing = []
    assert z.priority_of(rows, missing) == tiers and not missing


def test_the_teams_keep_only_whole_ones(site, tmp_path):
    (tmp_path / "catalog.json").write_text(json.dumps(CATALOG))
    teams, notes = z.read_teams(site[0], CATALOG)
    assert [t["seats"] for t in teams] == [[["1091"], ["2"], ["3"]], [["1091"], ["2"], ["3", "4"]]]
    assert len(notes) == 1 and "ignoto" in notes[0]
    before = len(site[2])
    assert gear_teams.read("zzz", tmp_path, site[0].fetch)[0] == teams
    assert len(site[2]) == before, "la copia su disco basta"


def test_a_refusal_stops_everything(tmp_path):
    def refuse(url):
        raise OSError("403")

    with pytest.raises(ImportFailed, match="403"):
        z.read_guides(z.Community(refuse, tmp_path, pause=0), CATALOG)
    with pytest.raises(ImportFailed, match="elenco"):
        z.Community(lambda url: b"altro", tmp_path / "x", pause=0).agents()
