"""Importatore del catalogo di un gioco nella forma di `ludus_gear::catalog::Catalog`.

Uso: `python -m ludus.gear_catalog wuwa`. Scrive `$XDG_DATA_HOME/ludus/games/wuwa/catalog.json`: sono contenuti
del gioco e non vanno in git. Le risposte stanno in cache per versione del client: una versione nuova riscarica
tutto, gli elenchi si richiedono ogni volta.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import tempfile
import urllib.request
from collections import Counter
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

API = "https://api-v2.encore.moe/api/en/"
DATA = "https://raw.githubusercontent.com/Arikatsu/WutheringWaves_Data/HEAD/"
USER_AGENT = "catalog-importer/1"
PARALLEL = 4

SKILLS = {
    "Normal Attack": "skill.normal",
    "Resonance Skill": "skill.skill",
    "Resonance Liberation": "skill.liberation",
    "Intro Skill": "skill.intro",
    "Forte Circuit": "skill.forte",
}
# Proprietà del client -> id del profilo (le principali sono sempre percentuali).
PROPERTIES = {
    8: "crit_rate", 9: "crit_dmg", 11: "energy", 35: "heal",
    22: "glacio", 23: "fusion", 24: "electro", 25: "aero", 26: "spectro", 27: "havoc",
    10002: "hp_pct", 10007: "atk_pct", 10010: "def_pct",
}  # fmt: skip
ELEMENTS = ("glacio", "fusion", "electro", "aero", "spectro", "havoc")  # ElementId 1..6
DAMAGE_TYPES = {
    "Basic Attack": "basic",
    "Heavy Attack": "heavy",
    "Resonance Skill": "skill",
    "Resonance Liberation": "liberation",
}
SLOTS = {4: "cost4", 3: "cost3", 1: "cost1"}
GUIDE_KEYS = {"role", "source", "sets", "mains", "weights"}

Fetch = Callable[[str], bytes]


class ImportFailed(Exception):
    pass


def http_fetch(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read()


def write_atomic(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=".tmp-")
    try:
        with os.fdopen(fd, "wb") as out:
            out.write(data)
        os.replace(tmp, path)
    finally:
        Path(tmp).unlink(missing_ok=True)


class Pages:
    """Pagine JSON con cache su disco; una risposta che non è JSON non entra in cache."""

    def __init__(self, fetch: Fetch, cache: Path):
        self.fetch, self.cache = fetch, cache

    def get(self, url: str, keep: bool = True):
        name = url.removeprefix(API).removeprefix(DATA).replace("/", "_")
        path = self.cache / f"{name.removesuffix('.json')}.json"
        try:
            if keep and path.exists():
                return json.loads(path.read_bytes())
            raw = self.fetch(url)
            parsed = json.loads(raw)
        except (OSError, ValueError) as err:
            raise ImportFailed(f"{url}: {err}") from err
        if keep:
            write_atomic(path, raw)
        return parsed

    def many(self, urls: list[str]) -> list:
        with ThreadPoolExecutor(PARALLEL) as pool:
            return list(pool.map(self.get, urls))


def resource(item: int) -> str:
    return "shell_credit" if item == 2 else f"item_{item}"


def cost_of(consume: list[dict], **extra: int) -> dict[str, int]:
    cost: Counter = Counter()
    for entry in consume:
        cost[resource(entry["Key"])] += entry["Value"]
    cost.update(extra)
    return {k: v for k, v in sorted(cost.items()) if v}


# Crediti per punto di esperienza di un personaggio: 853.300 su 2.438.000 da 1 a 90 (totale pubblicato per Phoebe,
# 3.053.300). Per le armi e gli Echo la tassa non è nota: i loro crediti sono un minimo.
ROLE_CREDIT_PER_EXP = 0.35


def level_steps(previous: int, top: int, exp_to: Callable[[int], int], key: str, unlock: dict[str, int], fee: float = 0) -> list:
    """Un passo per livello; ciò che sblocca il tetto si paga sul primo livello oltre il precedente."""
    steps = []
    for n in range(previous + 1, top + 1):
        cost = Counter(unlock if n == previous + 1 else {})
        cost.update({key: exp_to(n), "shell_credit": round(exp_to(n) * fee)})
        steps.append({"to": n, "cost": {k: v for k, v in sorted(cost.items()) if v}})
    return steps


def role_tracks(char: dict, exp: dict[int, int]) -> dict[str, list]:
    """I materiali di un Breach sbloccano il suo stesso `MaxLevel`."""
    level, previous = [], 1
    for breach in sorted(char["Breaches"], key=lambda b: b["BreachLevel"]):
        top = breach["MaxLevel"]
        # `ExpCount` al livello L è l'esperienza per arrivarci (zero al livello 1).
        level += level_steps(previous, top, exp.__getitem__, "role_exp", cost_of(breach["BreachConsume"]), ROLE_CREDIT_PER_EXP)
        previous = top
    tracks = {"level": level}
    inherent = 0
    for skill in char["Skills"]:
        steps = sorted(skill["Consumes"], key=lambda s: s["SkillId"])  # SkillId = livello raggiunto
        if not any(s["Consume"] for s in steps):
            continue
        if skill["SkillType"] == "Inherent Skill":
            inherent += 1
            tracks[f"inherent.{inherent}"] = [{"to": 1, "cost": cost_of(steps[0]["Consume"])}]
        elif skill["SkillType"] in SKILLS:
            tracks[SKILLS[skill["SkillType"]]] = [
                {"to": s["SkillId"], "cost": cost_of(s["Consume"])} for s in steps if s["SkillId"] > 1
            ]
        else:
            raise ImportFailed(f"{char['Id']}: abilità con costo di tipo sconosciuto «{skill['SkillType']}»")
    for n, node in enumerate(char["SkillTree"], 1):
        tracks[f"node.{n}"] = [{"to": 1, "cost": cost_of(node["Consume"])}]
    return tracks


def weapon_tracks(weapon: dict, exp: dict[int, int]) -> dict[str, list]:
    """A differenza dei personaggi, i materiali di un Breach sbloccano il tetto del Breach successivo."""
    steps, previous, unlock = [], 1, {"Consume": [], "GoldConsume": 0}
    for breach in sorted(weapon["Breaches"], key=lambda b: b["Level"]):
        top = breach["LevelLimit"]
        # `Exp` al livello L è l'esperienza per passare a L+1.
        paid = cost_of(unlock["Consume"], shell_credit=unlock["GoldConsume"])
        steps += level_steps(previous, top, lambda n: exp[n - 1], "weapon_exp", paid)
        previous, unlock = top, breach
    return {"weapon": steps}


def weights_for(char: dict, crit_recommended: bool) -> tuple[dict[str, float], str]:
    tags = {t["TagName"] for t in char["Tags"]}
    damage = [d for s in char["Skills"] for d in s.get("DamageList") or []]
    note = ""
    if "Main Damage Dealer" in tags:
        dealer = True
    elif "Support and Healer" in tags:
        dealer = False
    elif crit_recommended:
        dealer = True
        note = "; ruolo non dichiarato dai Tags, trattato da attaccante perché il client consiglia il critico"
    else:
        return {}, "; pesi non determinabili: né i Tags né le principali consigliate dicono il ruolo"

    def stats(entries: list[dict]) -> Counter:
        return Counter(d["PropertyName"] for d in entries if d["PropertyName"] in ("ATK", "HP", "DEF"))

    heals = stats([d for d in damage if d["DmgType"] == "Heal"])
    counted = (not dealer and heals) or stats(damage)
    if not counted:
        return {}, "; pesi non determinabili: nessuna statistica di scala nei dati"
    scale = counted.most_common(1)[0][0]
    weights = {f"{scale.lower()}_pct": 0.7}
    if not dealer:
        weights["energy"] = 1.0
        return weights, note
    weights |= {"crit_rate": 1.0, "crit_dmg": 1.0, scale.lower(): 0.3, "energy": 0.4}
    share: Counter = Counter()
    total = 0.0
    for d in damage:
        if d["DmgType"] != "Damage" or d["PropertyName"] != scale or not d["RateLv"]:
            continue
        rate = float(d["RateLv"][-1].rstrip("%"))
        total += rate
        share[DAMAGE_TYPES.get(d["Type"])] += rate
    for stat in DAMAGE_TYPES.values():
        if share[stat]:
            weights[stat] = round(0.7 * share[stat] / total, 3)
    return weights, note


def guide_for(char: dict, groups: list[int], refine: list[dict], sets: dict[int, str], version: str) -> dict:
    own = ELEMENTS[char["ElementId"] - 1]
    mains: dict[str, list[str]] = {}
    for row in refine:
        if not set(row["FetterArray"]) & set(groups):
            continue
        slot = mains.setdefault(SLOTS[row["Cost"]], [])
        for prop in row["PropertyArray"]:
            stat = PROPERTIES.get(prop)
            if stat is None:
                raise ImportFailed(f"refinerecommend: proprietà sconosciuta {prop}")
            if stat not in slot and (stat not in ELEMENTS or stat == own):
                slot.append(stat)
    weights, note = weights_for(char, "crit_rate" in mains.get("cost4", []))
    unknown = [g for g in groups if g not in sets]
    if unknown:
        raise ImportFailed(f"{char['Id']}: set consigliati senza nome {unknown}")
    return {
        "role": str(char["Id"]),
        "source": f"calcolata dai dati del client {version}{note}",
        "sets": [sets[g] for g in groups],
        "mains": mains,
        "weights": dict(sorted(weights.items())),
    }


def build(fetch: Fetch, cache: Path, game: str = "wuwa") -> tuple[dict, list[str]]:
    """Il catalogo e gli avvisi da mostrare a chi lancia l'importazione."""
    try:
        readme = fetch(DATA + "README.md").decode()
    except (OSError, ValueError) as err:
        raise ImportFailed(f"{DATA}README.md: {err}") from err
    found = re.search(r"Game Version:\s*([\d.]+\d)", readme)
    if not found:
        raise ImportFailed(f"{DATA}README.md: versione del client non trovata")
    version = found[1]
    pages = Pages(fetch, cache / version)
    warnings: list[str] = []

    def table(path: str):
        return pages.get(f"{DATA}BinData/{path}")

    role_exp: dict[int, dict[int, int]] = {}
    for row in table("role_level/rolelevelconsume.json"):
        role_exp.setdefault(row["ConsumeGroupId"], {})[row["Level"]] = row["ExpCount"]
    weapon_exp: dict[int, dict[int, int]] = {}
    for row in table("weapon/weaponlevel.json"):
        weapon_exp.setdefault(row["LevelId"], {})[row["Level"]] = row["Exp"]
    recommended = {r["RoleId"]: r["RecommendFetterGroups"] for r in table("VisionRecommend/phantomrecommend.json")}
    refine = table("VisionRecommend/refinerecommend.json")

    echoes = pages.get(API + "echo", keep=False)["Echo"]
    sets: dict[int, str] = {}
    gear_sets: dict[str, list[str]] = {}
    for echo in echoes:
        names = gear_sets.setdefault(echo["Name"], [])
        for group in echo["FetterGroups"]:
            sets[group["Id"]] = group["Name"]
            if group["Name"] not in names:
                names.append(group["Name"])

    ids = [r["Id"] for r in pages.get(API + "character", keep=False)["roleList"]]
    roles: dict[str, dict] = {}
    guides: dict[str, dict] = {}
    for char in pages.many([f"{API}character/{i}" for i in ids]):
        name = char["Name"]["Content"]
        try:
            entry = {"id": str(char["Id"]), "name": name, "tracks": role_tracks(char, role_exp[char["LevelConsumeId"]])}
            if name not in roles:
                roles[name] = entry
            elif roles[name]["tracks"] != entry["tracks"]:
                warnings.append(f"{name}: {entry['id']} ha costi diversi da {roles[name]['id']}, tenuto il primo")
            if name not in guides and recommended.get(char["Id"]):
                guides[name] = guide_for(char, recommended[char["Id"]], refine, sets, version) | {"role": roles[name]["id"]}
        except (KeyError, IndexError, ValueError) as err:
            raise ImportFailed(f"{API}character/{char.get('Id')}: forma inattesa ({err!r})") from err
    warnings += [f"{name}: nessun set consigliato nel client, senza guida" for name in roles if name not in guides]

    ids = [w["Id"] for w in pages.get(API + "weapon", keep=False)["weapons"]]
    weapons: dict[str, dict] = {}
    for item_id, weapon in zip(ids, pages.many([f"{API}weapon/{i}" for i in ids]), strict=True):
        try:
            name = weapon["WeaponName"]
            if not weapon["Breaches"]:
                warnings.append(f"arma {name}: senza dati di ascensione, esclusa")
                continue
            tracks = weapon_tracks(weapon, weapon_exp[weapon["LevelId"]])
            weapons.setdefault(name, {"id": str(item_id), "name": name, "tracks": tracks})
        except (KeyError, ValueError) as err:
            raise ImportFailed(f"{API}weapon/{item_id}: forma inattesa ({err!r})") from err

    used = {
        key
        for entry in (*roles.values(), *weapons.values())
        for steps in entry["tracks"].values()
        for step in steps
        for key in step["cost"]
    }
    items = sorted({int(k.removeprefix("item_")) for k in used if k.startswith("item_")} | {2})
    resources = {"role_exp": "Resonator EXP", "weapon_exp": "Weapon EXP"}
    sources: dict[str, dict] = {}
    for item_id, item in zip(items, pages.many([f"{API}item/{i}" for i in items]), strict=True):
        key = resource(item_id)
        resources[key] = item["Name"]
        places = [p for p in item.get("AccessDescriptions") or [] if p]
        if places:
            sources[key] = {"place": "; ".join(places)}

    if not roles or not weapons:
        raise ImportFailed("elenco di personaggi o armi vuoto")
    catalog = {
        "game": game,
        "version": version,
        "roles": list(roles.values()),
        "weapons": list(weapons.values()),
        "guides": list(guides.values()),
        "resources": dict(sorted(resources.items())),
        "sources": sources,
        "gear_sets": dict(sorted(gear_sets.items())),
    }
    return catalog, warnings


def apply_override(catalog: dict, path: Path) -> None:
    """Le guide scelte a mano (lista di `RoleGuide`) vincono su quelle calcolate."""
    try:
        chosen = json.loads(path.read_bytes())
    except FileNotFoundError:
        return
    except (OSError, ValueError) as err:
        raise ImportFailed(f"{path}: {err}") from err
    if not isinstance(chosen, list) or not all(isinstance(g, dict) and set(g) == GUIDE_KEYS for g in chosen):
        raise ImportFailed(f"{path}: serve una lista di guide con i campi {sorted(GUIDE_KEYS)}")
    # A mano si scrive il nome; il resto del programma abbina per id.
    ids = {r["name"]: r["id"] for r in catalog["roles"]} | {r["id"]: r["id"] for r in catalog["roles"]}
    if missing := [g["role"] for g in chosen if g["role"] not in ids]:
        raise ImportFailed(f"{path}: personaggi sconosciuti {missing}")
    guides = {g["role"]: g for g in catalog["guides"]} | {ids[g["role"]]: g | {"role": ids[g["role"]]} for g in chosen}
    catalog["guides"] = list(guides.values())


def import_catalog(game: str, fetch: Fetch, data_home: Path, cache_home: Path) -> tuple[Path, dict, list[str]]:
    target = data_home / "ludus" / "games" / game / "catalog.json"
    catalog, warnings = build(fetch, cache_home / "ludus" / "gear" / game, game)
    apply_override(catalog, target.with_name("guides.override.json"))
    write_atomic(target, json.dumps(catalog, ensure_ascii=False, indent=1).encode())
    return target, catalog, warnings


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Genera il catalogo di un gioco, fuori da git.")
    parser.add_argument("game", choices=["wuwa"])
    args = parser.parse_args(argv)
    data = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")
    cache = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
    try:
        target, catalog, warnings = import_catalog(args.game, http_fetch, data, cache)
    except ImportFailed as err:
        print(f"importazione fallita, il catalogo precedente resta: {err}", file=sys.stderr)
        return 1
    for warning in warnings:
        print(f"avviso: {warning}", file=sys.stderr)
    counts = ", ".join(f"{len(catalog[k])} {k}" for k in ("roles", "weapons", "guides", "resources", "sources", "gear_sets"))
    print(f"{target} (client {catalog['version']}): {counts}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
