"""Contratti di proto/: gli schemi sono validi, gli esempi validi passano e quelli invalidi no."""

import json
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator
from referencing import Registry, Resource

PROTO = Path(__file__).resolve().parents[2] / "proto"
SCHEMAS = {p.name.removesuffix(".schema.json"): p for p in (PROTO / "schemas").glob("*.schema.json")}


def _registry() -> Registry:
    resources = []
    for path in SCHEMAS.values():
        schema = json.loads(path.read_text())
        resource = Resource.from_contents(schema)
        # $ref relativi fra file ("event.schema.json") si risolvono contro l'$id di chi li contiene.
        resources.append((schema["$id"], resource))
    return Registry().with_resources(resources)


REGISTRY = _registry()


def _validator(name: str) -> Draft202012Validator:
    schema = json.loads(SCHEMAS[name].read_text())
    return Draft202012Validator(
        schema, registry=REGISTRY, format_checker=Draft202012Validator.FORMAT_CHECKER
    )


def _lines(kind: str, name: str) -> list[dict]:
    path = PROTO / "examples" / kind / f"{name}.jsonl"
    return [json.loads(line) for line in path.read_text().splitlines() if line.strip()]


def _cases(kind: str) -> list:
    return [
        pytest.param(name, doc, id=f"{name}-{i}")
        for name in sorted(SCHEMAS)
        for i, doc in enumerate(_lines(kind, name))
    ]


def test_every_schema_has_examples():
    assert set(SCHEMAS) == {"command", "dodge_use", "event", "lan", "map", "observation", "registry", "rule", "sound"}
    for name in SCHEMAS:
        assert _lines("valid", name) and _lines("invalid", name), name


@pytest.mark.parametrize("name", sorted(SCHEMAS))
def test_schema_is_valid(name):
    Draft202012Validator.check_schema(json.loads(SCHEMAS[name].read_text()))


@pytest.mark.parametrize(("name", "doc"), _cases("valid"))
def test_valid_example(name, doc):
    # Gli esempi LAN sono coppie testo→albero: il testo resta come riferimento dorato per i parser.
    instance = doc["ast"] if name == "lan" else doc
    errors = [e.message for e in _validator(name).iter_errors(instance)]
    assert not errors


@pytest.mark.parametrize(("name", "doc"), _cases("invalid"))
def test_invalid_example(name, doc):
    assert doc["why"]
    assert not _validator(name).is_valid(doc["doc"]), doc["why"]
