"""Osservazione compatta: resa in testo, delta e conformità al contratto §8.3."""

import json
from pathlib import Path

import pytest
from test_proto import _lines, _validator

from ludus.observe import delta, render

SET = [
    json.loads(line)
    for line in (Path(__file__).parent / "data" / "observations.jsonl").read_text().splitlines()
]
SCHEMA = _validator("observation")


def _stream():
    prev = None
    for cur in SET:
        yield cur, delta(prev, cur)
        prev = cur


@pytest.mark.parametrize("doc", SET + [d for _, d in _stream()])
def test_set_and_deltas_follow_the_contract(doc):
    SCHEMA.validate(doc)


def test_render_matches_contract_example():
    full = _lines("valid", "observation")[0]
    assert render(full) == (
        'scr=ps5.home focus=3\n'
        'el: 1"Astro Bot" 2"Gran Turismo 7" 3"Store" 4"Libreria" 5"Impostazioni"\n'
        'ev: +notif"Download completato" · reflex skip_dialog×3 · audio:notify\n'
        'last: act"RT" → focus 2→3 ok'
    )


def test_delta_on_same_screen_keeps_only_changes():
    prev, cur = SET[0], SET[1]
    d = delta(prev, cur)
    assert d["delta"] is True and "el" not in d and d["focus"] == cur["focus"]
    assert render(d).startswith("Δ scr=ps5.home focus=2")


def test_render_low_confidence_and_no_time():
    assert render({"t": 3.0, "scr": {"id": "ps5.home", "conf": 0.5}}) == "scr=ps5.home?"
    assert render({"t": 9.0, "scr": None}) == "scr=?"


def test_new_screen_or_unknown_is_full():
    home, settings = SET[0], next(o for o in SET if o["scr"] and o["scr"]["id"] == "ps5.settings")
    assert "delta" not in delta(home, settings)
    unknown = SET[-1]
    assert delta(unknown, unknown) == unknown


def test_lost_focus_and_cleared_conf_low_are_explicit():
    prev = {"t": 1, "scr": {"id": "a", "conf": 1}, "focus": 3, "conf_low": True}
    d = delta(prev, {"t": 2, "scr": {"id": "a", "conf": 1}})
    assert d["focus"] is None and d["conf_low"] is False
    SCHEMA.validate(d)
    assert "focus=-" in render(d)


def test_many_elements_are_truncated():
    el = [{"n": i, "text": f"v{i}"} for i in range(1, 13)]
    line = render({"t": 0, "scr": None, "el": el}).splitlines()[1]
    assert line.endswith('8"v8" +4')
