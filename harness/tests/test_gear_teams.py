"""Le squadre consigliate, su pagine con la forma di quelle vere."""

import json

import pytest

from ludus import gear_teams as gt
from ludus.gear_catalog import ImportFailed

ROW = {
    "AvatarID": 1, "TeamID": 2, "Position": 1, "MemberList": [2, 3, 8002], "BackupList1": [4, 99], "BackupList2": [], "BackupList3": [],
    "BackupGroupList1": [7], "BackupGroupList2": [], "BackupGroupList3": [],
}  # fmt: skip


def folder(tmp_path, *ids):
    (tmp_path / "catalog.json").write_text(json.dumps({"version": "9.9", "roles": [{"id": i, "name": f"Nome {i}"} for i in ids]}))
    return tmp_path


def fetch(rows):
    pages = {"TeamBuildConfig": rows, "TeamBuildGroupConfig": [{"GroupID": 7, "AvatarIDList": [4, 5]}]}
    return lambda url: json.dumps(pages[url.rsplit("/", 1)[1].removesuffix(".json")]).encode()


def test_the_client_seats_keep_order_and_known_people(tmp_path):
    known = folder(tmp_path, "1", "2", "3", "4", "5", "8001")
    teams, notes = gt.read("hsr", known, fetch([ROW, ROW | {"TeamID": 3, "MemberList": [2, 98, 3]}]))
    assert [t["seats"] for t in teams] == [[["1"], ["2", "4", "5"], ["3"], ["8001"]]], "8002 è lo stesso protagonista di 8001"
    assert "squadra 2 di Nome 1" in teams[0]["source"]
    assert notes == ["1/3: posti vuoti o di personaggi sconosciuti"]


def test_nothing_recognized_is_an_error(tmp_path):
    with pytest.raises(ImportFailed, match="nessuna"):
        gt.read("hsr", folder(tmp_path, "1"), fetch([ROW]))
    with pytest.raises(ImportFailed, match="forma inattesa"):
        gt.read("hsr", folder(tmp_path, "1"), fetch([{"AvatarID": 1}]))


def entry(text):
    tab = {"title": gt.TAB, "content": text}
    return {"id": "10", "name": "prova", "updated": "oggi", "modules": [{"title": "x", "components": [{"tabs": [tab]}, {"tabs": None}]}]}


def test_the_wiki_teams_stop_where_the_explanations_start():
    cell = "".join(f"<p>{x}</p>" for x in ["队伍组成", "A", "+", "B&middot;C", "+", "D", "/", "E", "-------", "A", "+", "谁", "+", "D", "核心：", "A", "+", "D"])
    names = {"A": ["1"], "B·C": ["2", "3"], "D": ["4"], "E": ["5"]}
    teams, notes = gt.wuwa_teams(entry(cell), names, {"1", "2", "4", "5"})
    assert [t["seats"] for t in teams] == [[["1"], ["2"], ["4", "5"]]]
    assert len(notes) == 1 and "谁" in notes[0], "un nome sconosciuto si dice, non si indovina"
