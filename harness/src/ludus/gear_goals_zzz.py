"""Guide e squadre della community per Zenless Zone Zero, per `ludus.gear_goals zzz` e `ludus.gear_teams zzz`.

GenshinBuilds (una pagina HTML per agente): W-Engine in ordine, set, principali, secondarie, squadre. `seriaati/szgf` (GitHub, pochi
agenti): soglie e altre squadre. Una richiesta alla volta; la copia resta accanto al catalogo, mai in git.
"""

from __future__ import annotations

import json
import re
import time
from collections.abc import Callable, Iterable
from html.parser import HTMLParser
from pathlib import Path

from ludus.gear_catalog import ImportFailed, write_atomic

SITE = "https://genshin-builds.com/en/zenless/characters"
SZGF_COMMIT = "859c85bf210925414834ca649e5cd50bac124d16"
SZGF = f"https://raw.githubusercontent.com/seriaati/szgf/{SZGF_COMMIT}/guides/parsed/"
SZGF_GUIDES = ("astra", "harumasa", "miyabi", "ye-shunguang", "yixuan", "zhao")
PAUSE_S = 2.0
SIZE = 3
# Lo stesso agente con un indirizzo più vecchio: vecchio -> quello del catalogo.
OLD_IDS = {"astra": "astra_yao", "yinhu": "pan_yinhu"}

FIXED = {"1": [["hp"]], "2": [["atk"]], "3": [["def"]]}
STATS = {
    "crit rate": "crit_rate", "crit dmg": "crit_dmg", "pen ratio": "pen_ratio", "pen": "pen", "anomaly proficiency": "proficiency",
    "anomaly mastery": "mastery_pct", "impact": "impact_pct", "energy regen": "energy_pct", "percent hp": "hp_pct", "percent atk": "atk_pct",
    "percent def": "def_pct", "hp": "hp_pct", "atk": "atk_pct", "def": "def_pct",
}  # fmt: skip
ELEMENTS = ("physical", "fire", "ice", "electric", "ether", "wind")
FLAT = {"hp_pct": "hp", "atk_pct": "atk", "def_pct": "def"}

# Le soglie che GenshinBuilds scrive nel testo: id -> (frase, statistica, minimo). Lette una per una il 31/12; se la frase cambia la
# soglia non vale più e va riletta.
TOLD: dict[str, list[tuple[str, str, float]]] = {
    "1091": [("requires 80% CRIT Rate", "crit_rate", 80)],
    "1321": [("reaching 80% CRIT Rate", "crit_rate", 80)],
    "1361": [("at least 90% CRIT Rate", "crit_rate", 90)],
    "1391": [("at least 50% CRIT Rate", "crit_rate", 50), ("3400 ATK", "atk", 3400)],
    "1401": [("at least 140 Anomaly Mastery", "mastery", 140)],
    "1411": [("at least 3000 ATK", "atk", 3000), ("200 Anomaly Mastery", "mastery", 200)],
    "1451": [("at least 24,000 HP", "hp", 24000)],
    "1481": [("cap at 100%", "crit_rate", 100)],
    "1491": [("3,500 ATK", "atk", 3500)],
    "1521": [("1.4 requirement", "energy", 1.4)],
    "1581": [("reach 4,000 ATK", "atk", 4000)],
    "1641": [("255 Anomaly Mastery threshold", "mastery", 255)],
}


def key(name: str) -> str:
    return re.sub("[^a-z0-9]", "", name.lower())


class _Parts(HTMLParser):
    """Il testo della pagina come (tag che lo contiene, collegamento che lo contiene, testo), diviso per sezione."""

    VOID = frozenset({"img", "br", "input", "meta", "link", "hr", "source", "wbr", "area", "base", "col", "embed", "track"})

    def __init__(self) -> None:
        super().__init__()
        self.open: list[tuple[str, dict]] = []
        self.sections: dict[str, list[tuple[str, str, str]]] = {}
        self.title = ""

    def handle_starttag(self, tag, attrs):
        if tag not in self.VOID:
            self.open.append((tag, dict(attrs)))

    def handle_endtag(self, tag):
        at = next((i for i in range(len(self.open) - 1, -1, -1) if self.open[i][0] == tag), None)
        if at is not None:
            del self.open[at:]

    def handle_data(self, data):
        text = " ".join(data.split())
        tags = [t for t, _ in self.open]
        if not text or {"script", "style", "template"} & set(tags):
            return
        if tags and tags[-1] == "title":
            self.title = self.title or text
        section = next((a["id"] for t, a in reversed(self.open) if t == "section" and a.get("id")), "")
        link = next((a.get("href") or "" for t, a in reversed(self.open) if t == "a"), "")
        self.sections.setdefault(section, []).append((tags[-1] if tags else "", link, text))


def parts_of(page: str) -> _Parts:
    parser = _Parts()
    parser.feed(page)
    return parser


def stat_of(text: str) -> str | None:
    name = text.lower().strip()
    element = name.removesuffix(" dmg bonus").removesuffix(" dmg")
    return element if element in ELEMENTS else STATS.get(name)


def stats_of(text: str, missing: list[str]) -> list[str]:
    """«ATK - Electric DMG Bonus»: statistiche che valgono uguale."""
    out = []
    for token in re.split(r"\s+-\s+|\s*/\s*", text):
        if stat := stat_of(token):
            out.append(stat)
        else:
            missing.append(f"statistica non riconosciuta «{token}»")
    return out


def priority_of(rows: list[str], missing: list[str]) -> list[list[str]]:
    """Le secondarie a gradini. «ATK» è la percentuale; se la percentuale c'è già, è quella fissa."""
    tiers, seen = [], set()
    named = " ".join(rows).lower()
    for row in rows:
        tier = []
        for token in re.split(r"\s+-\s+|\s*/\s*", row):
            found = stats_of(token, missing)
            for stat in found:
                bare = not token.lower().startswith("percent")
                if stat in FLAT and bare and (stat in seen or f"percent {token.lower()}" in named):
                    stat = FLAT[stat]
                if stat not in seen:
                    seen.add(stat)
                    tier.append(stat)
        if tier:
            tiers.append(tier)
    return tiers


def builds_of(rows: list[tuple[str, str, str]]) -> list[dict]:
    """Le build della pagina, la prima è la principale."""
    builds: list[dict] = []
    part = slot = ""
    for tag, link, text in rows:
        if tag == "h3":
            builds.append({"name": text, "about": "", "weapons": [], "sets": [], "mains": {}, "subs": []})
            part = ""
        elif not builds:
            continue
        elif tag == "h4":
            part = text
        elif not part:
            builds[-1]["about"] = f"{builds[-1]['about']} {text}".strip()
        elif part == "Best W-Engines" and tag == "h5":
            builds[-1]["weapons"].append(text)
        elif part == "Drive Disc Build" and tag == "h5":
            builds[-1]["sets"].append([text, 0])
        elif part == "Drive Disc Build" and text.isdigit() and builds[-1]["sets"]:
            builds[-1]["sets"][-1][1] = int(text)
        elif part == "Drive Main Stats" and tag == "span":
            slot = text
        elif part == "Drive Main Stats":
            builds[-1]["mains"].setdefault(slot, []).append(text)
        elif part == "Drive Substats":
            builds[-1]["subs"].append(text)
    return [b for b in builds if b["sets"] or b["weapons"]]


def guide_of(role: str, source: str, build: dict, weapons: dict[str, str], sets: dict[str, str]) -> dict:
    """Campi di `ludus_gear::goal::GoalGuide`."""
    missing: list[str] = []

    def known(kind: str, name: str, names: dict[str, str]) -> str | None:
        if key(name) not in names:
            missing.append(f"{kind} non riconosciuto «{name}»")
        return names.get(key(name))

    mains = {s: [[m] for text in rows for m in stats_of(text, missing)] for s, rows in build["mains"].items() if s in ("4", "5", "6")}
    missing += [f"principali di {slot}" for slot in ("4", "5", "6") if not mains.get(slot)]
    found = {
        "role": role,
        "source": f"{source}, «{build['name']}»",
        "slots": ["1", "2", "3", "4", "5", "6"],
        "sets": [[name, n] for text, n in build["sets"] if n and (name := known("set", text, sets))],
        "mains": FIXED | {s: m for s, m in sorted(mains.items()) if m},
        "priority": priority_of(build["subs"], missing),
        "weapons": list(dict.fromkeys(i for text in build["weapons"] if (i := known("W-Engine", text, weapons)))),
        "floors": {},
        "missing": missing,
    }
    missing += [what for field, what in (("sets", "set"), ("priority", "priorità delle secondarie"), ("weapons", "W-Engine")) if not found[field]]
    return found


def teams_of(rows: list[tuple[str, str, str]], source: str, roles: dict[str, str]) -> tuple[list[dict], list[str]]:
    squads: list[tuple[str, list[str]]] = []
    for tag, link, text in rows:
        if tag != "h3" or "/bangboos/" in link:
            continue
        # Chi non ha ancora una scheda sta fra i membri senza collegamento, col suo id al posto del nome («any_anomaly_unit», «robin»).
        slug = link.rsplit("/", 1)[1] if link else text if re.fullmatch("[a-z0-9_]+", text) else ""
        if not slug:
            squads.append((text, []))
        elif squads:
            squads[-1][1].append(OLD_IDS.get(slug, slug))
    teams, notes = [], []
    for name, members in squads:
        ids = [roles.get(key(m)) for m in members]
        if len(ids) == SIZE and all(ids) and len(set(ids)) == SIZE:
            teams.append({"source": f"{source}, «{name}»", "seats": [[i] for i in ids]})
        else:
            notes.append(f"{source}, «{name}»: {members}")
    return teams, notes


LABELS = {"atk": "atk", "hp": "hp", "crit rate": "crit_rate", "cr": "crit_rate", "crate": "crit_rate", "crit dmg": "crit_dmg", "cd": "crit_dmg", "cdmg": "crit_dmg"}  # fmt: skip
FLOOR = re.compile(r"([A-Za-z ]+?)\s*%?\s*:?\s*>?\s*(\d[\d,.]*)\s*%?\s*(.*)")


def floors_of(text: str, missing: list[str]) -> dict[str, float]:
    """Le soglie scritte in righe «statistica: minimo». Di un intervallo vale il minimo; ciò che dipende dal W-Engine non si indovina."""
    out: dict[str, float] = {}
    for line in re.sub(r"<[a-z]+>", "", text).splitlines():
        found = FLOOR.fullmatch(line.strip())
        stat = LABELS.get(" ".join(found[1].lower().split())) if found else None
        if stat and stat not in out:
            out[stat] = float(found[2].replace(",", "").rstrip("."))
        elif line.strip():
            missing.append(f"soglia non letta «{line.strip()}»")
    return out


def szgf_teams(guide: dict, known: Iterable[str]) -> list[dict]:
    known, teams = set(known), []
    for team in guide["team"]["teams"]:
        seats = [[str(i) for i in c["ids"] if str(i) in known] for c in team["characters"]]
        if len(seats) == SIZE and all(seats):
            teams.append({"source": f"{szgf_source(guide)}, «{team['name']}»", "seats": seats})
    return teams


def szgf_source(guide: dict) -> str:
    return f"szgf, guida di {guide['character']['name']} del {guide['last_updated']}"


class Community:
    """Le due fonti con la copia su disco. Un rifiuto ferma tutto: non si riprova e non si aggira."""

    def __init__(self, fetch: Callable[[str], bytes], folder: Path, refresh: bool = False, pause: float = PAUSE_S):
        self.fetch, self.folder, self.refresh, self.pause, self.requests = fetch, folder, refresh, pause, 0
        self.fresh: set[str] = set()

    def page(self, name: str, url: str) -> str:
        path = self.folder / "community" / name
        if path.exists() and (not self.refresh or name in self.fresh):
            return path.read_text()
        if self.requests:
            time.sleep(self.pause)
        self.requests += 1
        try:
            raw = self.fetch(url)
        except OSError as err:
            raise ImportFailed(f"{url}: {err}") from err
        write_atomic(path, raw)
        self.fresh.add(name)
        return raw.decode()

    def agents(self) -> list[str]:
        """Gli indirizzi degli agenti: l'elenco sta in uno script della pagina."""
        text = self.page("characters.html", SITE)
        start = text.find("characters = [")
        if start < 0:
            raise ImportFailed(f"{SITE}: elenco degli agenti assente")
        rows, _ = json.JSONDecoder().raw_decode(text[start + len("characters = ") :])
        return [r["id"] for r in rows if r.get("name") and r["id"] not in OLD_IDS]

    def agent(self, name: str) -> _Parts:
        return parts_of(self.page(f"{name}.html", f"{SITE}/{name}"))

    def szgf(self) -> list[dict]:
        return [json.loads(self.page(f"szgf-{n}.json", f"{SZGF}{n}.json")) for n in SZGF_GUIDES]


def source_of(name: str, page: _Parts) -> str:
    version = re.search(r"\(v([\d.]+)\)", page.title)
    return f"GenshinBuilds {name}" + (f" {version[1]}" if version else "")


def catalog_in(folder: Path) -> dict:
    try:
        return json.loads((folder / "catalog.json").read_bytes())
    except (OSError, ValueError) as err:
        raise ImportFailed(f"prima serve il catalogo (ludus.gear_catalog zzz): {err}") from err


def names_in(catalog: dict) -> tuple[dict[str, str], dict[str, str], dict[str, str]]:
    roles, weapons = ({key(r["name"]): r["id"] for r in catalog[kind]} for kind in ("roles", "weapons"))
    return roles, weapons, {key(s): s for own in catalog["gear_sets"].values() for s in own}


def read_guides(site: Community, catalog: dict) -> tuple[list[dict], list[str]]:
    """La guida di ogni agente, seguita dalle sue altre build, e gli agenti senza guida."""
    roles, weapons, sets = names_in(catalog)
    guides, without = [], []
    told = {str(g["character"]["id"]): g for g in site.szgf()}
    for name in site.agents():
        role = roles.get(key(name))
        page = site.agent(name)
        builds = builds_of(page.sections.get("builds", []))
        if not role or not builds:
            without.append(f"{name}: " + ("la pagina non ha una build" if role else "assente dal catalogo"))
            continue
        for build in builds:
            guide = guide_of(role, source_of(name, page), build, weapons, sets)
            for phrase, stat, least in TOLD.get(role, []):
                if any(phrase in b["about"] for b in builds):
                    guide["floors"][stat] = least
                else:
                    guide["missing"].append(f"la soglia «{phrase}» non è più nella pagina")
            if role in told:
                more = floors_of(told[role]["stat"]["baseline_stats"] or "", guide["missing"])
                guide["floors"] = more | guide["floors"]
                guide["source"] += f"; soglie: {szgf_source(told[role])}" if more else ""
            if not guide["floors"]:
                guide["missing"].append("soglie")
            guides.append(guide)
    covered = {g["role"] for g in guides} | {roles.get(key(w.split(":")[0])) for w in without}
    without += [f"{r['name']}: nessuna pagina" for r in catalog["roles"] if r["id"] not in covered]
    if not guides:
        raise ImportFailed(f"{SITE}: nessuna guida riconosciuta")
    return guides, without


def read_teams(site: Community, catalog: dict) -> tuple[list[dict], list[str]]:
    roles, _, _ = names_in(catalog)
    teams, notes = [], []
    for name in site.agents():
        page = site.agent(name)
        more, odd = teams_of(page.sections.get("teams", []), source_of(name, page), roles)
        teams, notes = teams + more, notes + odd
    for guide in site.szgf():
        teams += szgf_teams(guide, roles.values())
    return teams, notes
