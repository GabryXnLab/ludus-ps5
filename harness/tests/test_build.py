"""DA.8: righe OCR (sintetiche, fixtures/demo/hsr_rows) → build.json; LLM finto, nessuna rete."""

import json
from datetime import UTC, datetime
from pathlib import Path

from ludus.build import BUILD_SCHEMA, RELIC_SLOTS, build_from_file
from ludus.llm import DeepSeek

ROWS = Path(__file__).resolve().parents[2] / "fixtures" / "demo" / "hsr_rows"
OFFPEAK = datetime(2026, 10, 31, 12, 0, tzinfo=UTC)


class Fake:
    def __init__(self, content: str):
        self.content, self.bodies = content, []

    def __call__(self, url, body, headers, timeout):
        self.bodies.append(body)
        usage = {"prompt_cache_hit_tokens": 0, "prompt_cache_miss_tokens": 400, "prompt_tokens": 400,
                 "completion_tokens": 80}
        return {"choices": [{"message": {"role": "assistant", "content": self.content},
                             "finish_reason": "stop"}], "usage": usage}


def llm_for(fake):
    return DeepSeek("k", transport=fake, clock=lambda: OFFPEAK)


def all_stats(b):
    return [*b["stats"], *(e for r in b["relics"] for e in (r["main"], *r["subs"]))]


def test_seele_con_sole_regole():
    fake = Fake("{}")
    b = build_from_file(ROWS / "seele.json", llm_for(fake))
    assert fake.bodies == []  # le regole bastano: nessuna chiamata
    assert b["character"]["value"] == "Seele" and b["level"]["value"] == 80
    stats = {s["stat"]: s["value"] for s in b["stats"]}
    assert stats["HP"] == 3032 and stats["ATK"] == 1504  # O → 0
    assert stats["DEF"] == 568 and stats["CRIT Rate"] == 50.0  # riga spezzata ricomposta
    assert [t["level"] for t in b["traces"]] == [6, 10, 10, 10]
    assert b["light_cone"]["name"]["value"] == "In the Night" and b["light_cone"]["superimposition"]["value"] == 1
    assert b["eidolon"]["value"] == 1
    assert len(b["relics"]) == RELIC_SLOTS
    assert all(r["main"]["stat"] and len(r["subs"]) == 4 and r["level"]["value"] == 15 for r in b["relics"])
    assert b["relics"][4]["main"] == {"stat": "Quantum DMG Boost", "value": 32.4, "unit": "percent",
                                      "raw": "Quantum DMG Boost 32.4%"}
    assert all(s["stat"] and s["value"] is not None for s in all_stats(b))


def test_bronya_llm_risolve_solo_cio_che_e_leggibile():
    reply = {"items": [{"id": 0, "stat": "SPD", "value": 2.3, "unit": "flat"},
                       {"id": 1, "stat": "Effect Hit Rate", "value": 3.5, "unit": "percent"}]}
    fake = Fake(json.dumps(reply))
    b = build_from_file(ROWS / "bronya.json", llm_for(fake))
    assert len(fake.bodies) == 1 and b["llm"]["calls"] == 1 and b["llm"]["cost_usd"] < 0.001
    assert fake.bodies[0]["max_tokens"] <= 400
    subs = b["relics"][0]["subs"][0]
    assert (subs["stat"], subs["value"]) == ("SPD", 2.3)
    bad = b["relics"][1]["subs"][0]  # 3.5 non è nella riga «3.?%»: scartato
    assert bad == {"stat": None, "value": None, "unit": None, "raw": "Ef#e@t H1t R?te +3.?%"}
    # valore illeggibile ma nome riconosciuto dalle regole: value null con la riga grezza, senza LLM
    rs = b["relics"][2]["subs"][1]
    assert (rs["stat"], rs["value"], rs["raw"]) == ("Effect RES", None, "Effect RES ?.?%")
    assert b["traces"][2] == {"name": "Ultimate", "level": None, "raw": "Ultimate: Lv. ?"}
    assert b["eidolon"]["value"] == 0


def test_esito_llm_non_valido_scartato():
    for content in ("non è json", '{"items": [{"id": 0, "stat": "Luck", "value": 9, "unit": "flat"}]}',
                    '{"items": [{"id": 0, "stat": "SPD", "value": 77, "unit": "flat"}]}', "{}"):
        b = build_from_file(ROWS / "bronya.json", llm_for(Fake(content)))
        assert b["llm"]["calls"] == 1
        for sub in (b["relics"][0]["subs"][0], b["relics"][1]["subs"][0]):
            assert (sub["stat"], sub["value"]) == (None, None) and sub["raw"], content


def test_senza_llm_o_con_errore_restano_null():
    b = build_from_file(ROWS / "bronya.json", None)
    assert b["llm"] == {"calls": 0, "cost_usd": 0.0}
    assert b["relics"][0]["subs"][0]["value"] is None and b["relics"][0]["subs"][0]["raw"] == "5PD +2.3"


def test_build_validi_per_schema():
    from jsonschema import Draft202012Validator

    Draft202012Validator.check_schema(BUILD_SCHEMA)
    for n in ("seele", "bronya"):
        Draft202012Validator(BUILD_SCHEMA).validate(build_from_file(ROWS / f"{n}.json", None))
