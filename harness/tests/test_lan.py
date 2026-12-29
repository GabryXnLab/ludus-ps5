"""Parser LAN: coppie dorate di proto/examples/valid/lan.jsonl, schema, testi errati."""

import json
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

from ludus.lan import LanError, parse

LAN_SCHEMA = Path(__file__).resolve().parents[2] / "proto"
VALIDATOR = Draft202012Validator(json.loads((LAN_SCHEMA / "schemas" / "lan.schema.json").read_text()))


def _lines(kind: str) -> list[dict]:
    path = LAN_SCHEMA / "examples" / kind / "lan.jsonl"
    return [json.loads(line) for line in path.read_text().splitlines() if line.strip()]


GOLDEN = [pytest.param(g["text"], g["ast"], id=g["text"].replace("\n", "|")) for g in _lines("valid")]


@pytest.mark.parametrize(("text", "ast"), GOLDEN)
def test_golden_pair(text, ast):
    assert parse(text) == ast


@pytest.mark.parametrize(("text", "ast"), GOLDEN)
def test_output_matches_schema(text, ast):
    assert not list(VALIDATOR.iter_errors(parse(text)))


def test_invalid_golden_trees_are_not_valid_output():
    # Gli invalidi dorati sono alberi, non testi: lo schema che valida l'output li rifiuta.
    for bad in _lines("invalid"):
        assert not VALIDATOR.is_valid(bad["doc"]), bad["why"]


@pytest.mark.parametrize(
    "bad",
    ["", "  \n ", "L2", "X:0", "L 360 1 100", "L 90 1.5 100", "[ X ; O", "[ X O ]",
     "wait screen 100", "JUMP", "X 3", "R circle 0.5 100 up", "X:600001", "X:1_0",
     "L 9_0 1 100", "L 90 nan 100", "L 90 inf 100", "L2 0.5 0", "wait Screen=a 10",
     "L 0>90>180 1 100", "X O"],
)
def test_bad_text_is_rejected(bad):
    with pytest.raises(LanError):
        parse(bad)


def test_error_carries_line_number():
    with pytest.raises(LanError, match="riga 3"):
        parse("X\n\nJUMP")


def test_brackets_need_no_spaces():
    assert parse("[X;+100 O]") == parse("[ X ; +100 O ]")


def test_edge_values():
    assert parse("X:600000")["hold_ms"] == 600_000
    assert parse("L 359.9 0 1")["motion"]["angle"] == 359.9
    assert parse("[ +0 X ]")["tracks"][0]["at_ms"] == 0
    assert parse("X\r\nO")["steps"][1]["button"] == "O"


def test_parentesi_annidate_a_fondo_sono_un_errore_non_una_ricorsione():
    nested = lambda n: "[" * n + "X" + "]" * n
    parse(nested(64))
    for n in (65, 100_000):
        with pytest.raises(LanError, match="annidat"):
            parse(nested(n))
