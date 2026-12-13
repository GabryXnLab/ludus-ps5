"""Righe OCR delle schermate di un personaggio di Honkai: Star Rail → build.json (DA.8).

Prima regole deterministiche sulle righe; le sole righe con cifre che le regole non sanno classificare vanno, in
UNA chiamata DeepSeek fuori dal ciclo veloce, il cui esito è validato da uno schema e controllato contro la riga
grezza (il valore deve comparire nelle sue cifre). Ciò che non si legge resta `null` con la riga grezza accanto.
Lo schema sta qui e non in proto/: test_proto.py elenca gli schemi di proto/ per nome, ed è un contratto condiviso.
"""

from __future__ import annotations

import difflib
import json
import re
from pathlib import Path

from jsonschema import Draft202012Validator, ValidationError

from ludus.llm import DeepSeek, LlmError

ELEMENTS = ["Physical", "Fire", "Ice", "Lightning", "Wind", "Quantum", "Imaginary"]
STATS = [
    "HP", "ATK", "DEF", "SPD", "CRIT Rate", "CRIT DMG", "Effect Hit Rate", "Effect RES", "Break Effect",
    "Energy Regeneration Rate", "Outgoing Healing Boost", *(f"{e} DMG Boost" for e in ELEMENTS),
]
_STATS_LOWER = {s.lower(): s for s in STATS}
RELIC_SLOTS = 6
MAX_SUBS = 4
MAX_TOKENS = 400  # a 0,15/0,60 $ per Mtoken: con pochi item il costo resta ben sotto 0,001 $

_NUM_CHARS = "0-9OolI"
_VALUE = re.compile(rf"^\+?\s*(?P<val>[{_NUM_CHARS}][{_NUM_CHARS}.,]*)\s*(?P<pct>%)?$")
_LINE = re.compile(rf"^(?P<name>.*?[A-Za-z])\s*[:\s]\s*\+?\s*(?P<val>[{_NUM_CHARS}][{_NUM_CHARS}.,]*)\s*(?P<pct>%)?$")
_LEVEL = re.compile(r"\bLv\.?\s*(?P<lv>\S+?)(?:/\s*\d+)?$", re.IGNORECASE)
_RELIC_LEVEL = re.compile(r"^\+\s*(?P<lv>\d{1,2})$")
_SUPER = re.compile(r"(?:Superimposition|\bS)\s*(?P<s>[1-5])\b", re.IGNORECASE)
_EIDOLON = re.compile(r"(?:Eidolon\s*(?:Lv\.?)?\s*|\bE)(?P<e>[0-6])\b", re.IGNORECASE)
_JUNK_LEAD = re.compile(r"^[^A-Za-z0-9+?#]+")

# Una riga è `null` con la sua riga grezza accanto: {"value": …, "raw": …}.
_STR = {"type": "object", "required": ["value", "raw"], "additionalProperties": False,
        "properties": {"value": {"type": ["string", "null"]}, "raw": {"type": ["string", "null"]}}}
_INT = {"type": "object", "required": ["value", "raw"], "additionalProperties": False,
        "properties": {"value": {"type": ["integer", "null"]}, "raw": {"type": ["string", "null"]}}}
_STAT = {"type": "object", "required": ["stat", "value", "unit", "raw"], "additionalProperties": False,
         "properties": {"stat": {"enum": [*STATS, None]}, "value": {"type": ["number", "null"]},
                        "unit": {"enum": ["flat", "percent", None]}, "raw": {"type": ["string", "null"]}}}
_TRACE = {"type": "object", "required": ["name", "level", "raw"], "additionalProperties": False,
          "properties": {"name": {"type": "string"}, "level": {"type": ["integer", "null"]},
                         "raw": {"type": "string"}}}
BUILD_SCHEMA = {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "type": "object",
    "required": ["character", "level", "stats", "traces", "light_cone", "relics", "eidolon", "llm"],
    "additionalProperties": False,
    "properties": {
        "character": _STR, "level": _INT, "eidolon": _INT,
        "stats": {"type": "array", "items": _STAT},
        "traces": {"type": "array", "items": _TRACE},
        "light_cone": {"type": "object", "required": ["name", "level", "superimposition"],
                       "additionalProperties": False,
                       "properties": {"name": _STR, "level": _INT, "superimposition": _INT}},
        "relics": {"type": "array", "minItems": RELIC_SLOTS, "maxItems": RELIC_SLOTS, "items": {
            "type": "object", "required": ["slot", "name", "level", "main", "subs"], "additionalProperties": False,
            "properties": {"slot": {"type": "integer", "minimum": 1, "maximum": RELIC_SLOTS}, "name": _STR,
                           "level": _INT, "main": _STAT, "subs": {"type": "array", "items": _STAT, "maxItems": MAX_SUBS}}}},
        "llm": {"type": "object", "required": ["calls", "cost_usd"], "additionalProperties": False,
                "properties": {"calls": {"type": "integer"}, "cost_usd": {"type": "number"}}},
    },
}
# Risposta attesa dall'LLM: un item per riga non classificata.
_REPLY_SCHEMA = {
    "type": "object", "required": ["items"], "additionalProperties": False,
    "properties": {"items": {"type": "array", "items": {
        "type": "object", "required": ["id", "stat", "value", "unit"], "additionalProperties": False,
        "properties": {"id": {"type": "integer"}, "stat": {"enum": [*STATS, None]},
                       "value": {"type": ["number", "null"]}, "unit": {"enum": ["flat", "percent", None]}}}}},
}


def _digits(token: str) -> str:
    return token.translate(str.maketrans("OoIl", "0011"))


def _number(token: str) -> float | int | None:
    t = _digits(token).rstrip(".,")
    if re.fullmatch(r"\d{1,3}(,\d{3})+(\.\d+)?", t):
        t = t.replace(",", "")
    t = t.replace(",", ".") if re.fullmatch(r"\d+,\d+", t) else t
    if not re.fullmatch(r"\d+(\.\d+)?", t):
        return None
    return float(t) if "." in t else int(t)


def _stat_name(text: str) -> str | None:
    key = re.sub(r"\s+", " ", text.strip().lower())
    if key in _STATS_LOWER:
        return _STATS_LOWER[key]
    close = difflib.get_close_matches(key, list(_STATS_LOWER), n=1, cutoff=0.8)
    return _STATS_LOWER[close[0]] if close else None


def _entry(stat=None, value=None, unit=None, raw=None) -> dict:
    return {"stat": stat, "value": value, "unit": unit, "raw": raw}


def _field(value=None, raw=None) -> dict:
    return {"value": value, "raw": raw}


def _merge_split(lines: list[str]) -> list[str]:
    """«CRIT Rate» seguita da «50.0%» (l'OCR spezza la riga) → una riga sola."""
    out, i = [], 0
    while i < len(lines):
        cur = _JUNK_LEAD.sub("", lines[i]).strip()
        nxt = lines[i + 1].strip() if i + 1 < len(lines) else ""
        if cur and not re.search(r"\d", cur) and _stat_name(cur) and (m := _VALUE.match(nxt)) and _number(m["val"]) is not None:
            out.append(f"{cur} {nxt}")
            i += 2
        else:
            out.append(lines[i])
            i += 1
    return out


def _parse_stat(line: str) -> dict | None:
    """Entry se la riga è di statistica e le regole la risolvono (anche con valore illeggibile); None altrimenti."""
    text = _JUNK_LEAD.sub("", line).strip()
    if (m := _LINE.match(text)) and (name := _stat_name(m["name"])) and (num := _number(m["val"])) is not None:
        return _entry(name, num, "percent" if m["pct"] else "flat", line)
    bare = re.sub(r"[?#*.%+:\-\s]+$", "", text)
    if re.search(r"[?#]", text) and not re.search(r"\d", text) and (name := _stat_name(bare)):
        return _entry(name, None, "percent" if "%" in text else "flat", line)
    return None


def _stat_lines(lines: list[str], pending: list[dict]) -> list[dict]:
    """Entry di statistica per le righe che ne hanno l'aspetto; le righe con cifre ma non classificabili
    restano entry vuote con la riga grezza e finiscono in `pending` per l'LLM."""
    out = []
    for line in _merge_split(lines):
        if (e := _parse_stat(line)) is not None:
            out.append(e)
        elif re.search(r"\d", line) and not _LEVEL.search(line) and not _RELIC_LEVEL.match(line.strip()):
            e = _entry(raw=line)
            out.append(e)
            pending.append(e)
    return out


def _int(token: str) -> int | None:
    n = _number(token)
    return n if isinstance(n, int) else None


def _level(line: str) -> dict | None:
    if m := _LEVEL.search(line):
        return _field(_int(m["lv"]), line)
    return None


def _parse_stats_page(lines: list[str], pending: list[dict]):
    name = level = None
    body = []
    for i, line in enumerate(lines):
        if level is None and (lv := _level(line)):
            level = lv
        elif i == 0 and not re.search(r"\d", line):
            name = _field(line.strip(), line)
        else:
            body.append(line)
    return name or _field(), level or _field(), _stat_lines(body, pending)


def _parse_traces(lines: list[str]) -> list[dict]:
    out = []
    for line in lines:
        if (m := re.match(r"^(?P<name>[A-Za-z' ]+?)\s*[:\s]\s*Lv\.?\s*(?P<lv>\S+?)(?:/\s*\d+)?$", line.strip(), re.IGNORECASE)):
            out.append({"name": m["name"].strip(), "level": _int(m["lv"]), "raw": line})
    return out


def _parse_light_cone(lines: list[str]) -> dict:
    name, level, sup = _field(), _field(), _field()
    for line in lines:
        if (lv := _level(line)) and level["raw"] is None:
            level = lv
        elif (m := _SUPER.search(line)) and sup["raw"] is None:
            sup = _field(int(m["s"]), line)
        elif name["raw"] is None and re.search(r"[A-Za-z]{3}", line) and not _JUNK_LEAD.sub("", line).lower().startswith("path"):
            name = _field(line.strip(), line)
    return {"name": name, "level": level, "superimposition": sup}


def _parse_relic(slot: int, lines: list[str] | None, pending: list[dict]) -> dict:
    name, level, rest = _field(), _field(), []
    for i, line in enumerate(lines or []):
        if m := _RELIC_LEVEL.match(line.strip()):
            level = _field(int(m["lv"]), line)
        elif i == 0 and not re.search(r"\d", line):
            name = _field(line.strip(), line)
        else:
            rest.append(line)
    stats = _stat_lines(rest, pending)
    return {"slot": slot, "name": name, "level": level, "main": stats[0] if stats else _entry(),
            "subs": stats[1:1 + MAX_SUBS]}


def _llm_resolve(pending: list[dict], llm: DeepSeek) -> tuple[int, float]:
    """Una chiamata per tutte le righe in sospeso. Ogni item vale solo se supera lo schema e se il valore è
    leggibile nella riga grezza; altrimenti l'entry resta vuota (mai inventata)."""
    items = [{"id": i, "raw": e["raw"]} for i, e in enumerate(pending)]
    system = (
        "Righe OCR di statistiche di Honkai: Star Rail (interfaccia in inglese), con errori di lettura. Per ogni riga "
        f"rispondi con la statistica fra {STATS} e il valore letto; se la riga non è leggibile con certezza, "
        'stat e value null. Mai indovinare cifre assenti. Solo JSON: {"items":[{"id":0,"stat":"SPD","value":2.3,'
        '"unit":"flat"|"percent"|null}]}'
    )
    try:
        reply = llm.chat([{"role": "system", "content": system},
                          {"role": "user", "content": json.dumps(items, ensure_ascii=False)}], max_tokens=MAX_TOKENS)
    except LlmError:
        return 0, 0.0
    try:
        text = re.sub(r"^```(?:json)?\s*|\s*```$", "", (reply.message.get("content") or "").strip())
        data = json.loads(text)
        Draft202012Validator(_REPLY_SCHEMA).validate(data)
    except (ValueError, ValidationError):
        return 1, reply.usage.cost_usd
    for it in data["items"]:
        if not 0 <= it["id"] < len(pending) or it["stat"] is None or it["value"] is None:
            continue
        e = pending[it["id"]]
        if re.sub(r"\D", "", f"{it['value']:g}") not in re.sub(r"\D", "", _digits(e["raw"])):
            continue
        e.update(stat=it["stat"], value=it["value"], unit=it["unit"])
    return 1, reply.usage.cost_usd


def build_character(pages: dict[str, list[str]], llm: DeepSeek | None = None) -> dict:
    """pages: `stats`, `traces`, `light_cone`, `relic_1`…`relic_6`, `eidolon`, ognuna una lista di righe OCR."""
    pending: list[dict] = []
    character, level, stats = _parse_stats_page(pages.get("stats", []), pending)
    eid = _field()
    for line in pages.get("eidolon", []):
        if m := _EIDOLON.search(line):
            eid = _field(int(m["e"]), line)
            break
    build = {
        "character": character, "level": level, "stats": stats,
        "traces": _parse_traces(pages.get("traces", [])),
        "light_cone": _parse_light_cone(pages.get("light_cone", [])),
        "relics": [_parse_relic(n, pages.get(f"relic_{n}"), pending) for n in range(1, RELIC_SLOTS + 1)],
        "eidolon": eid, "llm": {"calls": 0, "cost_usd": 0.0},
    }
    if pending and llm is not None:
        calls, cost = _llm_resolve(pending, llm)
        build["llm"] = {"calls": calls, "cost_usd": cost}
    Draft202012Validator(BUILD_SCHEMA).validate(build)
    return build


def build_from_file(path: Path, llm: DeepSeek | None = None) -> dict:
    return build_character(json.loads(Path(path).read_text())["pages"], llm)
