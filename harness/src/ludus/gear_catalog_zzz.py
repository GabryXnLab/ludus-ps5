"""Catalogo di Zenless Zone Zero, per `python -m ludus.gear_catalog zzz`.

Due archivi su GitHub, fermi a un commit: `EnkaNetwork/API-docs` (agenti, W-Engine, set, nomi e icone, aggiornato) e
`malu-no996/ZenlessData` (tabelle del client: costi e consigli), che ha nomi dei campi offuscati e diversi a ogni versione.
Chi è uscito dopo il client ha i costi della sua specialità e del suo elemento, uguali per tutti gli altri; Core e guida dei
cinque di `LATER` vengono da una pagina ciascuno di nanoka, autorizzate dal proprietario (`handoff/zenless/README.md`).
"""

from __future__ import annotations

import time
from collections.abc import Callable
from pathlib import Path

from ludus import gear_bases_zzz
from ludus.gear_bases_zzz import STATS
from ludus.gear_catalog import Fetch, ImportFailed, Pages, level_steps

VERSION, CLIENT_VERSION = "3.4", "3.2"
ENKA_COMMIT, CLIENT_COMMIT = "20f2a252183db70a06bcd4efe80e3ec1e4a45492", "1277ebca4b8a7a6c3bcbaac6d5708dc9f4a55f23"
ENKA = f"https://raw.githubusercontent.com/EnkaNetwork/API-docs/{ENKA_COMMIT}/store/zzz/"
CLIENT = f"https://raw.githubusercontent.com/malu-no996/ZenlessData/{CLIENT_COMMIT}/"
PICTURES = "https://enka.network"
LATER_PAGES = f"https://static.nanoka.cc/zzz/{VERSION}/en/character/"
LATER = ("1601", "1631", "1641", "1651", "1661")  # le sole pagine autorizzate: per altre si chiede al proprietario
PAUSE_S = 2.0

# Nomi offuscati di `CLIENT_COMMIT`: a un commit nuovo si ricavano di nuovo.
AGENT, ITEM, AMOUNT = "PBNPPFFJCGN", "HJOEBMMFOMB", "CPKDEBLNOMN"
ROW, RARITY, NAME = "PFOAJKNPCHL", "CECLEKPMEJB", "HAKHHHCAENA"
LEVEL, EXP = "MPBONOJLLPF", "NNDHAMPNGCF"
TOP_LEVEL, STAGE_ITEMS = "OOHLCKIMDOJ", "GCABOLAIAIK"
SKILL, SKILL_LEVEL, SKILL_ITEMS = "NDGEGNEGKFF", "EKNBGPHEFLJ", "BPJAOGMIALI"
CORE_LEVEL, CORE_ITEMS = "HHACGOPKMGD", "BFONKKIEGFC"
BREAKS = "KKGKEDKLMEF"
STAR, STAR_MAIN, STAR_SECOND, LEVEL_MAIN = "EDIOFIDLPPF", "PFPPMCPKOEE", "PFMPCAJKLBE", "DPKJPJNGJEK"
BEST_SETS = ("IEKBEGKPJMK", "NKBFLFIAMDC", "COPKPOLGAMD")  # set da 4, set da 2, set da 2 di riserva
PAIRS = ("DAKLMDGKFNI", "CGJONMDDKOM", "MNAHLLNPPAJ")  # combinazioni: set da 4 e poi quelli da 2
MAINS = {"4": "EAINCNMKFPF", "5": "DDOFFFHCNOF", "6": "KLDEEHOFLBG"}
SUBS = "INKGDPBLEMN"

SKILLS = {0: "skill.basic", 1: "skill.special", 2: "skill.dodge", 3: "skill.chain", 6: "skill.assist"}
ELEMENTS = {
    "Physics": "physical", "Fire": "fire", "Ice": "ice", "Elec": "electric", "Ether": "ether", "Wind": "wind", "Lumen": "lumiflux",
}  # fmt: skip
CAPS = (10, 20, 30, 40, 50, 60)
SLOTS = ("1", "2", "3", "4", "5", "6")
FIXED = {"1": ["hp"], "2": ["atk"], "3": ["def"]}
# Il client dà le secondarie solo in ordine: il peso di ogni posto è una scelta nostra, come per gli altri giochi.
WEIGHTS = (1.0, 0.9, 0.7)
# Il Core chiede due materiali di boss diversi per agente: le quantità sono uguali per tutti, quali siano no.
UNKNOWN = {"item_core_small": "Core material (weekly challenge, not known yet)", "item_core_big": "Core material (boss, not known yet)"}
RESOURCES = {"denny": "Denny", "role_exp": "Agent EXP", "weapon_exp": "W-Engine EXP"}


def cost(items: list[dict]) -> dict[str, int]:
    return {"denny" if m[ITEM] == 10 else f"item_{m[ITEM]}": m[AMOUNT] for m in items}


def leveling(first: int, unlocks: list[dict[str, int]], exp: Callable[[int], int], key: str) -> list[dict]:
    """`unlocks[n]` si paga sul primo livello oltre il tetto n; `exp(n)` porta da n a n+1."""
    steps, previous, unlock = [], first, {}
    for top, paid in zip(CAPS, [*unlocks, {}], strict=True):
        steps += level_steps(previous, top, lambda n: exp(n - 1), key, unlock)
        previous, unlock = top, paid
    return steps


def shared(costs: dict[str, object], group: Callable[[str], object]) -> dict[object, object]:
    """Il costo di ogni gruppo, se tutti i suoi membri hanno lo stesso: solo allora vale anche per chi non è nelle tabelle."""
    found: dict[object, list] = {}
    for key, value in costs.items():
        found.setdefault(group(key), []).append(value)
    return {g: values[0] for g, values in found.items() if all(v == values[0] for v in values)}


def by_agent(rows: list[dict], agents: dict) -> dict[str, list[dict]]:
    found: dict[str, list[dict]] = {}
    for row in rows:
        if str(row[AGENT]) in agents:
            found.setdefault(str(row[AGENT]), []).append(row)
    return found


def core_steps(rows: list[dict]) -> list[dict]:
    return [{"to": r[CORE_LEVEL], "cost": cost(r[CORE_ITEMS])} for r in sorted(rows, key=lambda r: r[CORE_LEVEL])]


def anonymous(steps: list[dict]) -> list[dict]:
    """Lo stesso Core coi materiali senza nome: il primo dopo i Denny è quello settimanale, il secondo quello del boss."""
    names = ("denny", *UNKNOWN)
    return [{"to": s["to"], "cost": dict(zip(names, s["cost"].values(), strict=False))} for s in steps]


def later_rows(page: dict, agent: str) -> tuple[list[dict], dict]:
    """La pagina di un agente nella forma delle tabelle del client: le righe del Core e quella dei consigli."""
    core = [
        {AGENT: int(agent), CORE_LEVEL: int(n), CORE_ITEMS: [{ITEM: int(i), AMOUNT: a} for i, a in paid.items()]}
        for n, paid in page["passive"]["materials"].items()
    ]
    advice = page["fairy_recommend"]
    # `part4`, `part5`, `part6` della pagina sono sfasati: le principali stanno nelle tre `alt_build`, in fila.
    builds = advice["alt_build"]
    row = {ROW: int(agent), SUBS: advice["part_sub_list"]}
    row |= dict(zip(BEST_SETS, (advice["slot4"], advice["slot2"], advice["slot_sub"]), strict=True))
    row |= {key: build["part_sub_list"] for key, build in zip(MAINS.values(), builds, strict=True)}
    row |= {key: build["suit_list"] for key, build in zip(PAIRS, builds, strict=True)}
    return core, row


def later(fetch: Fetch, cache: Path, wanted: list[str]) -> tuple[list[dict], list[dict], list[str]]:
    """Righe del Core e dei consigli di chi manca nel client. Se il sito non risponde si va avanti senza, e lo si dice."""

    def slowly(url: str) -> bytes:
        time.sleep(PAUSE_S)
        return fetch(url)

    pages = Pages(slowly, cache)
    cores, advice = [], []
    for agent in wanted:
        try:
            page = pages.get(f"{LATER_PAGES}{agent}.json")
        except ImportFailed as err:
            return cores, advice, [f"agenti usciti dopo il client {CLIENT_VERSION}: {err}"]
        core, row = later_rows(page, agent)
        cores += core
        advice.append(row)
    return cores, advice, []


def role_tracks(agents: dict, client: Callable[[str], list[dict]], later_cores: list[dict]) -> tuple[dict[str, dict[str, list]], list[str]]:
    exp = {r[LEVEL]: r[EXP] for r in client("AvatarLevel")}
    levels = {}
    for i, rows in by_agent(client("AvatarLevelAdvance"), agents).items():
        unlocks = [cost(r[STAGE_ITEMS]) for r in sorted(rows, key=lambda r: r[TOP_LEVEL])]
        levels[i] = leveling(1, unlocks[:-1], exp.__getitem__, "role_exp")
    skills: dict[str, dict[str, list]] = {}
    for i, rows in by_agent(client("AvatarSkillLevel"), agents).items():
        tracks = skills[i] = {track: [] for track in SKILLS.values()}
        for row in sorted(rows, key=lambda r: r[SKILL_LEVEL]):
            if row[SKILL] in SKILLS and row[SKILL_ITEMS]:
                tracks[SKILLS[row[SKILL]]].append({"to": row[SKILL_LEVEL] + 1, "cost": cost(row[SKILL_ITEMS])})
    cores = {i: core_steps(rows) for i, rows in by_agent(client("AvatarPassiveSkill") + later_cores, agents).items()}

    def job(i: str) -> str:
        return agents[i]["ProfessionType"]

    def element(i: str) -> str:
        return agents[i]["ElementTypes"][-1]

    level_of, skill_of = shared(levels, job), shared(skills, element)
    core_of = shared({i: anonymous(c) for i, c in cores.items()}, lambda _: "")
    tracks, notes = {}, []
    for i in agents:
        level, skill, core = levels.get(i) or level_of.get(job(i)), skills.get(i) or skill_of.get(element(i)), cores.get(i) or core_of.get("")
        if not (level and skill and core):
            raise ImportFailed(f"agente {i}: costi assenti, e chi gli somiglia non ne ha di uguali")
        tracks[i] = {"level": level, "core": core} | skill
        if i not in levels:
            unnamed = "" if i in cores else ", materiali del Core senza nome"
            notes.append(f"agente {i}: uscito dopo il client {CLIENT_VERSION}, costi della sua specialità e del suo elemento{unnamed}")
    return tracks, notes


def weapon_tracks(weapons: dict, rows: list[dict], levels: list[dict]) -> tuple[dict[str, list], list[str]]:
    exp = {(r[RARITY], r[LEVEL]): r[EXP] for r in levels}

    def group(i: str) -> tuple[str, int]:
        return weapons[i]["ProfessionType"], weapons[i]["Rarity"]

    breaks = {}
    for row in rows:
        if (i := str(row[ITEM])) in weapons:
            pairs = [[p.split(":") for p in stage.split(",")] for stage in row[BREAKS].split("|")]
            breaks[i] = [cost([{ITEM: int(item), AMOUNT: int(n)} for item, n in stage]) for stage in pairs]
    common = shared(breaks, group)
    tracks, notes = {}, []
    for i, weapon in weapons.items():
        unlocks = breaks.get(i) or common.get(group(i))
        if not unlocks:
            raise ImportFailed(f"W-Engine {i}: costi assenti, e nessun altro {group(i)} da cui prenderli")
        # Un W-Engine nasce al livello 0.
        tracks[i] = leveling(0, unlocks, lambda n, r=weapon["Rarity"]: exp[r, n], "weapon_exp")
        if i not in breaks:
            notes.append(f"W-Engine {i}: uscito dopo il client {CLIENT_VERSION}, costi della sua specialità e rarità")
    return tracks, notes


def guide_for(role: str, row: dict, sets: dict[str, str], element: str, version: str) -> dict:
    fours, twos = [row[BEST_SETS[0]]], [row[s] for s in BEST_SETS[1:]]
    for pair in (row[p] for p in PAIRS if row[p]):
        fours.append(pair[0])
        twos += pair[1:]
    foreign = set(ELEMENTS.values()) - {element}
    try:
        four = dict.fromkeys(sets[str(s)] for s in fours)
        two = dict.fromkeys(sets[str(s)] for s in twos)
        mains = {slot: [STATS[str(p)][0] for p in row[key]] for slot, key in MAINS.items()}
        subs = [STATS[str(p)][0] for p in row[SUBS]]
    except KeyError as err:
        raise ImportFailed(f"guida di {role}: valore sconosciuto {err}") from err
    return {
        "role": role,
        "source": f"consigli del client {version}; pesi dall'ordine delle secondarie",
        "sets": list(four | two),
        "pieces": dict.fromkeys(two, 2) | dict.fromkeys(four, 4),
        "mains": FIXED | {slot: [m for m in found if m not in foreign] for slot, found in mains.items()},
        "weights": dict(sorted(zip(subs, WEIGHTS, strict=False))),
    }


def build(fetch: Fetch, cache: Path, game: str = "zzz") -> tuple[dict, list[str]]:
    cache = cache / f"{VERSION}-{ENKA_COMMIT[:7]}-{CLIENT_COMMIT[:7]}"
    pages = Pages(fetch, cache)

    def client(name: str) -> list[dict]:
        (rows,) = pages.get(f"{CLIENT}FileCfg/{name}TemplateTb.json").values()
        return rows

    try:
        agents, weapons, equipment = (pages.get(f"{ENKA}{name}.json") for name in ("avatars", "weapons", "equipments"))
        names = pages.get(f"{ENKA}locs.json")["en"]
        texts = pages.get(f"{CLIENT}TextMap/TextMap_ENTemplateTb.json", keep=False)
        advice = {str(r[ROW]): (r, CLIENT_VERSION) for r in client("EquipmentAuto") if str(r[ROW]) in agents}
        later_cores, later_advice, warnings = later(fetch, cache, [i for i in LATER if i in agents and i not in advice])
        advice |= {str(r[ROW]): (r, f"{VERSION}, letti da nanoka") for r in later_advice}
        tracks, notes = role_tracks(agents, client, later_cores)
        warnings += notes
        engines, notes = weapon_tracks(weapons, client("Weapon"), client("WeaponLevel"))
        warnings += notes
        suits = {i: names[s["Name"]] for i, s in equipment["Suits"].items()}

        def picture(path: str) -> list[str]:
            return [PICTURES + path]

        kinds = ("roles", "role_looks", "role_elements", "weapons", "gear", "sets", "stats", "resources")
        icons: dict[str, dict[str, list[str]]] = {kind: {} for kind in kinds}
        icons["roles"] = {i: picture(a["CircleIcon"]) for i, a in agents.items()}
        icons["role_looks"] = {f"{i}/{look}": picture(s["CircleIcon"]) for i, a in agents.items() for look, s in a.get("Skins", {}).items()}
        icons["weapons"] = {i: picture(w["ImagePath"]) for i, w in weapons.items()}
        icons["sets"] = {suits[i]: picture(s["Icon"]) for i, s in equipment["Suits"].items()}
        # A schermo il nome di un disco finisce col suo posto: «Woodpecker Electro [4]».
        discs = {f"{name} [{slot}]": (name, slot) for name in suits.values() for slot in SLOTS}
        icons["gear"] = {disc: icons["sets"][name] for disc, (name, _) in discs.items()}

        elements = {i: ELEMENTS[a["ElementTypes"][-1]] for i, a in agents.items()}
        guides = [guide_for(i, row, suits, elements[i], version) for i, (row, version) in advice.items()]
        guided = {g["role"] for g in guides}
        warnings += [f"{names[a['Name']]}: nessun consiglio del client, senza guida" for i, a in agents.items() if i not in guided]

        level = {r[RARITY]: r[LEVEL_MAIN] for r in client("WeaponLevel") if r[LEVEL] == gear_bases_zzz.LEVEL}
        growth = {r[RARITY]: (level[r[RARITY]], r[STAR_MAIN], r[STAR_SECOND]) for r in client("WeaponStar") if r[STAR] == len(CAPS) - 1}
        bases, notes = gear_bases_zzz.build(agents, weapons, {suits[i]: s for i, s in equipment["Suits"].items()}, growth)
        warnings += notes

        paths = [steps for t in tracks.values() for steps in t.values()] + list(engines.values())
        used = {k for steps in paths for s in steps for k in s["cost"]}
        items = {f"item_{r[ROW]}": texts[r[NAME]] for r in client("Item") if f"item_{r[ROW]}" in used}
        # Un materiale nuovo quanto l'agente ha solo il numero.
        fresh = {f"item_{m[ITEM]}" for r in later_cores for m in r[CORE_ITEMS] if m[ITEM] != 10} - set(items)
        if fresh:
            warnings.append(f"materiali del Core senza nome nel client {CLIENT_VERSION}: {', '.join(sorted(fresh))}")
        items |= {key: f"Core material {key.removeprefix('item_')} (name not known yet)" for key in fresh}
        resources = RESOURCES | items | {k: v for k, v in UNKNOWN.items() if k in used}
        if missing := used - set(resources):
            raise ImportFailed(f"materiali senza nome {sorted(missing)}")
    except (KeyError, IndexError, TypeError, ValueError, AttributeError) as err:
        raise ImportFailed(f"Zenless Zone Zero {VERSION}: forma inattesa ({err!r})") from err
    if not agents or not weapons:
        raise ImportFailed("elenco di agenti o W-Engine vuoto")
    catalog = {
        "game": game,
        "version": VERSION,
        "roles": [{"id": i, "name": names[a["Name"]], "tracks": tracks[i]} for i, a in agents.items()],
        "weapons": [{"id": i, "name": names[w["ItemName"]], "tracks": {"weapon": engines[i]}} for i, w in weapons.items()],
        "guides": guides,
        "resources": dict(sorted(resources.items())),
        "sources": {},
        "gear_sets": {disc: [name] for disc, (name, _) in sorted(discs.items())},
        "gear_slots": {disc: slot for disc, (_, slot) in sorted(discs.items())},
        # La scheda dell'agente scrive il nome per intero («Hoshimi Miyabi»); chi è uscito dopo la 3.2 lì non c'è.
        "aliases": {full: i for i, a in agents.items() if (full := texts.get(f"{a['Name']}_FullName")) and full != names[a["Name"]]},
        "icons": icons,
        "bases": bases,
        "arms": {
            "roles": {i: a["ProfessionType"] for i, a in agents.items()},
            "weapons": {i: w["ProfessionType"] for i, w in weapons.items()},
        },
        "farm": {
            "domains": [],
            "traits": {i: {"element": elements[i], "kind": a["ProfessionType"], "person": names[a["Name"]]} for i, a in agents.items()},
        },
    }
    return catalog, warnings
