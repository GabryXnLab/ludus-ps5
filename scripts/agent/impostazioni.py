#!/usr/bin/env python3
"""Ogni scelta deve potersi cambiare dalla finestra: rosso se una costante, un dato di un gioco, un'opzione o una variabile non è né nel
catalogo (crates/ludus-settings/catalog.json) né fra le eccezioni o le voci da fare (uncovered.json).
    impostazioni.py [radice]     uscita 0 verde, 1 rosso
Non vede un numero scritto in mezzo a una formula, senza nome."""
import fnmatch
import json
import re
import sys
from pathlib import Path

CONST = re.compile(r"^\s*(?:pub(?:\([a-z]+\))? )?const ([A-Z][A-Z_0-9]*): *(?:\[ *)?(?:f32|f64|[ui](?:8|16|32|64|size))\b", re.M)
DURATION = re.compile(CONST.pattern.replace("size))", "size)|(?:std::time::)?Duration)"), re.M)
STARTS = re.compile(r"^( *)(?:pub )?fn (default|usual|default_limits)\(.*?^\1}", re.M | re.S)
FIELD = re.compile(r"\b([a-z_]+): *-?[0-9][0-9_.]*")
CHOSEN = {"aims.rs": ("AimEdits",), "choices.rs": ("Choices", "RoleChoices", "Mode"), "upgrade.rs": ("Limits",)}
PY_CONST = re.compile(r"^([A-Z][A-Z_0-9]*(?:, *[A-Z][A-Z_0-9]*)*) *(?::[^=\n]+)?= *-?\(?-?[0-9]", re.M)
PY_START = re.compile(r"^    def run\((.*?)\) *->", re.M | re.S)
DEEP = {"labels", "squad", "builds"}


def found(root: Path):
    for path in [*root.glob("crates/ludus-gear/src/**/*.rs"), *root.glob("desktop/panel/src/*.rs")]:
        name, text = path.relative_to(root).as_posix(), path.read_text()
        if "/bin/" in name or path.stem in ("tests", "demo"):
            continue
        yield from (f"{name}#{c}" for c in CONST.findall(text))
        yield from (f"{name}#{m[2]}.{f}" for m in STARTS.finditer(text) for f in FIELD.findall(m[0]))
        for struct in CHOSEN.get(path.name, ()) if "ludus-gear" in name else ():
            body = re.search(rf"pub struct {struct} {{(.*?)^}}", text, re.M | re.S)
            if not body:
                raise SystemExit(f"impostazioni: {name} non ha più la struttura {struct}: aggiorna CHOSEN")
            yield from (f"{name}#{struct}.{f}" for f in re.findall(r"^    pub (\w+):", body[1], re.M))
    for path in [p for c in ("ludusd", "ludus-gateway", "ludus-pad", "ludus-life") for p in root.glob(f"crates/{c}/src/**/*.rs")]:
        name, text = path.relative_to(root).as_posix(), path.read_text()
        if not path.stem.endswith("tests"):
            yield from (f"{name}#{c}" for c in DURATION.findall(text.partition("#[cfg(test)]\nmod tests")[0]))
    for path in root.glob("harness/src/ludus/*.py"):
        name, text = path.relative_to(root).as_posix(), path.read_text()
        yield from (f"{name}#{c.strip()}" for group in PY_CONST.findall(text) for c in group.split(","))
        yield from (f"{name}#{f}" for args in PY_START.findall(text) for f in re.findall(r"(\w+): *\w+ *= *[0-9]", args))
    for path in root.glob("games/*/*.json"):
        for key, value in json.loads(path.read_text()).items():
            base = f"games/{path.parent.name}/{path.name}#{key}"
            yield from (f"{base}.{k}" for k in value) if key in DEEP and path.name == "profile.json" else (base,)
    for path in [*root.glob("crates/ludus-gear/src/**/*.rs"), *root.glob("crates/ludus-tour/src/**/*.rs"), *root.glob("desktop/panel/src/*.rs")]:
        text = path.read_text()
        yield from (f"file:{f}" for f in re.findall(r'"([a-z_]+(?:\.[a-z]+)?\.json)"', text))
        yield from (f"cli:{o}" for o in re.findall(r'"(--[a-z][a-z-]+)', text))
    for path in [*root.glob("crates/*/src/**/*.rs"), *root.glob("desktop/*/src/**/*.rs"), *root.glob("harness/src/**/*.py")]:
        yield from (f"env:{v}" for v in re.findall(r"\bLUDUS_[A-Z0-9_]*[A-Z0-9]\b", path.read_text()))


def alive(root: Path, cover: str, names: set) -> bool:
    """Una dichiarazione vale finché indica qualcosa: un nome trovato, o una parola ancora scritta in quel file."""
    if fnmatch.filter(names, cover):
        return True
    path, _, word = cover.partition("#")
    return bool(word) and any(re.search(rf"\b{re.escape(word)}\b", p.read_text()) for p in root.glob(path) if p.is_file())


def check(root: Path):
    home = root / "crates/ludus-settings"
    catalog = json.loads((home / "catalog.json").read_text())
    rest = json.loads((home / "uncovered.json").read_text())
    names, errors = set(found(root)), []
    entries = [(s["id"], s["covers"], "") for s in catalog]
    for kind, reason in (("exceptions", "why"), ("todo", "item")):
        for e in rest[kind]:
            if not e.get(reason, "").strip():
                errors.append(f"{e['id']}: manca «{reason}»")
            entries.append((e["id"], e["covers"], e.get("branch", "")))
    left = set(names)
    for ident, covers, branch in entries:
        for cover in covers:
            left -= set(fnmatch.filter(names, cover))
            if not branch and not alive(root, cover, names):
                errors.append(f"{ident}: «{cover}» non esiste più")
    errors += [f"{n}: scelta non dichiarata. Nel catalogo se è dell'utente, in uncovered.json col motivo se non lo è" for n in sorted(left)]
    both = {s["id"] for s in catalog} & {e["id"] for e in rest["todo"]}
    errors += [f"{i}: è nel catalogo, va tolta dalle voci da fare" for i in sorted(both)]
    return errors, len(catalog), len(rest["todo"]), len(rest["exceptions"])


if __name__ == "__main__":
    errors, done, todo, out = check(Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[2])
    print("\n".join(errors) or f"impostazioni: {done} nella finestra, {todo} da portare, {out} gruppi di eccezioni")
    sys.exit(bool(errors))
