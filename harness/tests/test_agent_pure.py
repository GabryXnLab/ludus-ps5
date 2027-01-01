"""Caratterizzazione delle parti pure di `agent` e `trial`: fissano il comportamento prima e dopo lo scorporo."""

import json

from ludus import lan, trial
from ludus.agent import (
    ENTRY_CHARS,
    MAX_IMAGES,
    TOOLS,
    Perception,
    _drop_old_images,
    count_button,
    count_x,
    entry_text,
    goto_tool,
    lan_ms,
    page_id,
    route_slug,
    shown_lines,
    walk_tools,
)


def test_entry_text_ordina_i_campi_e_tronca():
    header = {"id": "ps5/map/route/a", "title": "A", "screen_title": "S", "items": ["x", "y"],
              "exits": [{"item": "x", "to": "p"}], "steps": ["uno", "due"], "from": "f", "to": "t",
              "text": "regola", "value": "7", "read_at": "oggi", "evidence": "corsa"}  # fmt: skip
    assert entry_text(header, " corpo\n  libero ").split("\n") == [
        "ps5/map/route/a — A", "schermata «S»: x · y", "  x → p", "da f a t: uno → due", "regola",
        "valore: 7 (letto oggi)", "evidenza: corsa", "corpo libero"]  # fmt: skip
    assert len(entry_text({"id": "i", "title": "t"}, "z" * 2000)) == ENTRY_CHARS


def test_page_id_e_route_slug():
    assert page_id("ps5.home") == "ps5/map/page/home"
    assert page_id("game.hsr") is None and page_id(None) is None
    assert route_slug("Apri le Impostazioni, però!") == "apri_le_impostazioni_pero"
    assert route_slug("!!!") == "senza_nome" and len(route_slug("a" * 100)) == 60


def test_shown_lines_toglie_ora_e_glifi():
    lines, boxes = shown_lines(["Home", "12:30", "Q", "Gioco"], [[1], [2], [3], [4]])
    assert (lines, boxes) == (["Home", "Gioco"], [[1], [4]])


def test_conteggio_e_durata_lan():
    tree = lan.parse("X:100\n[ X:50 ; +200 O:70 ]\nwait screen=ps5.home 3000")
    assert count_x(tree) == 2 and count_button(tree, "O") == 1
    assert lan_ms(tree) == 100 + 270 + 3000


def test_drop_old_images_con_una_sola_immagine_ammessa():
    image = {"role": "user", "content": [{"type": "image_url"}]}
    messages = [dict(image), {"role": "user", "content": "testo"}, dict(image)]
    _drop_old_images(messages)
    assert MAX_IMAGES == 1
    assert [m["content"] for m in messages] == ["[immagine precedente rimossa]", "testo",
                                                "[immagine precedente rimossa]"]  # fmt: skip


def test_nomi_dei_tool():
    assert [t["function"]["name"] for t in TOOLS] == [
        "act", "type_text", "observe", "look", "wait", "py", "artifact_draft", "artifact_list", "macro_run",
        "note", "ricorda", "leggi", "impara", "ask_owner", "done"]  # fmt: skip
    assert goto_tool(["a"])["function"]["parameters"]["properties"]["target"]["enum"] == ["a"]
    assert [t["function"]["name"] for t in walk_tools(["r"])] == ["percorri", "percorri_tutti"]


def test_perception_consegna_gli_eventi_una_volta():
    p = Perception(t0=0.0)
    p.feed({"type": "screen.changed", "screen": "ps5.home", "conf": 0.9, "t": 2})
    p.feed({"type": "notif", "t": 3})
    p.feed({"type": "owner_input", "state": "active", "t": 1})
    obs = p.observation()
    assert obs["t"] == 3.0 and obs["scr"] == {"id": "ps5.home", "conf": 0.9} and p.owner_active
    assert [e["type"] for e in obs["ev"]] == ["notif", "owner_input"]
    assert "ev" not in p.observation()


def test_soglie_e_riepilogo_del_corridore():
    assert trial.gate_limits(None) == trial.GATE
    assert "mean_wall_s" not in trial.gate_limits({"success_rate": 0.5})
    s = trial.summarize([{"ok": True, "wall_s": 2.0, "cost_usd": 0.01}, {"ok": False}], 2)
    assert (s["ok"], s["success_rate"], s["mean_wall_s"], s["gate"]["passed"]) == (1, 0.5, 2.0, False)
    assert "**FALLITO**" in trial.table([{"id": "c1", "ok": False}])


def test_errors_of_conta_gli_sbagli_per_compito(tmp_path):
    (tmp_path / "c1").mkdir()
    recs = [{"kind": "tool", "name": "observe", "args": {}, "out": "scr=ps5.home?"},
            {"kind": "tool", "name": "act", "args": {"lan": "UP"}, "out": "nessun effetto"},
            {"kind": "tool", "name": "goto", "args": {"target": "t"}, "out": "nessun cammino"},
            {"kind": "llm"}]  # fmt: skip
    (tmp_path / "c1" / "agent.jsonl").write_text("".join(json.dumps(r) + "\n" for r in recs), encoding="utf-8")
    assert trial.errors_of(tmp_path) == {"c1": [("ps5.home", "UP"), ("ps5.home", "goto t")]}
