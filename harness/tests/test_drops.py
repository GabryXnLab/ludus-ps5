"""`games/<gioco>/drops.json`: ogni numero ha fonte e campione (o è una stima), le distribuzioni fanno 1 e posti,
principali e crediti combaciano col profilo."""

import json
import sys
from pathlib import Path

import pytest

GAMES = Path(__file__).resolve().parents[2] / "games"
sys.path.insert(0, str(GAMES))
from misura_tiri import mains


def read(game: str, name: str) -> dict:
    return json.loads((GAMES / game / name).read_text())


def blocks(node):
    """Tutti i blocchi di dati: gli oggetti con un valore (`p`, `value`, `rarities`…) accanto alla fonte."""
    if isinstance(node, dict):
        if "source" in node:
            yield node
        else:
            for child in node.values():
                yield from blocks(child)
    elif isinstance(node, list):
        for child in node:
            yield from blocks(child)


@pytest.mark.parametrize("game", ["hsr", "zzz", "wuwa"])
def test_drops(game):
    profile, drops = read(game, "profile.json"), read(game, "drops.json")
    slots = {s["id"]: s["mains"] for s in profile["slots"]}
    assert drops["rarity"] == max(r["id"] for r in profile["rarities"])

    for farm in drops["farms"]:
        assert set(farm["slots"]["p"]) <= set(slots)
        for key in ("energy", "pieces", "slots", "sets"):
            assert "source" in farm[key], key
        # Chi prevede (`yields.rs`) usa i due capi di un posto solo.
        ranges = farm["slots"].get("range", {})
        assert len(ranges) <= 1
        for slot, (low, high) in ranges.items():
            assert 0 < low <= farm["slots"]["p"][slot] <= high < 1
    found = list(blocks(drops))
    for b in found:
        assert b["source"].strip()
        assert b["verified"] is False
        assert (isinstance(b["sample"], int) and b["sample"] > 0) or b["estimate"] is True, b["source"]
        if "p" in b:
            values = b["p"].values() if isinstance(b["p"], dict) else b["p"]
            assert sum(values) == pytest.approx(1, abs=1e-9), b["source"]
            assert all(v >= 0 for v in values)
    assert found

    assert set(drops["mains"]) == {s for s, m in slots.items() if len(m) > 1}
    for slot, b in drops["mains"].items():
        assert set(b["p"]) == set(slots[slot])

    if "credits" in drops:
        per_exp = drops["credits"]["per_exp"]
        assert set(drops["credits"]["rarities"]) == {str(r["id"]) for r in profile["rarities"]}
        for rarity in profile["rarities"]:
            expected = [
                {"to": s["to"], "credits": round(per_exp * sum(v for k, v in s["cost"].items() if k.endswith("_exp")))}
                for s in rarity["steps"]
            ]
            assert drops["credits"]["rarities"][str(rarity["id"])] == expected


def test_mains_counts_every_slot_of_the_profile():
    profile = {"slots": [{"id": "a", "mains": ["x", "y"]}]}
    assert mains(profile, [{"slot": "a", "main": "y"}, {"slot": "b", "main": "x"}]) == {"a": {"x": 0, "y": 1}}
