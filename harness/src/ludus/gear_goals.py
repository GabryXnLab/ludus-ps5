"""Importatore delle guide per gli obiettivi (`ludus_gear::goal`): set, costi, principali, priorità, soglia di energia.

Uso: `python -m ludus.gear_goals wuwa`. La fonte è la wiki ufficiale di Kuro, in cinese e non documentata: si legge di
rado, una richiesta alla volta, e la copia resta in `$XDG_DATA_HOME/ludus/games/wuwa/kuro/` (mai in git). Da lì nasce
`goal_guides.json`. Ciò che non si riconosce finisce in `missing` con il testo originale: non si indovina.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import time
import urllib.parse
import urllib.request
from collections.abc import Callable
from html.parser import HTMLParser
from pathlib import Path

from ludus.gear_catalog import ImportFailed, http_fetch, write_atomic

WIKI = "https://api.kurobbs.com/wiki/core/catalogue/item/"
NAMES = "https://api-v2.encore.moe/api/zh-Hans/"  # stessi id del catalogo, nomi in cinese
CATALOGUE = "1105"
PAUSE_S = 2.5
SECTIONS = re.compile("推荐|攻略|声骸|配装")
LINK = re.compile(r"https://wiki\.kurobbs\.com/mc/item/(\d+)")

Post = Callable[[str, dict[str, str]], bytes]


def http_post(url: str, form: dict[str, str]) -> bytes:
    headers = {"User-Agent": "guide-importer/1", "wiki_type": "9"}
    request = urllib.request.Request(url, urllib.parse.urlencode(form).encode(), headers)
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read()


class Wiki:
    """Un rifiuto o una risposta inattesa ferma tutto: non si riprova e non si aggira. Il già scaricato resta."""

    def __init__(self, post: Post, folder: Path, refresh: bool = False, pause: float = PAUSE_S):
        self.post, self.folder, self.refresh, self.pause, self.requests = post, folder, refresh, pause, 0

    def ask(self, method: str, form: dict[str, str]) -> dict:
        if self.requests:
            time.sleep(self.pause)
        self.requests += 1
        try:
            answer = json.loads(self.post(WIKI + method, form))
        except (OSError, ValueError) as err:
            raise ImportFailed(f"{method} {form}: {err}") from err
        if not isinstance(answer, dict) or answer.get("code") != 200:
            raise ImportFailed(f"{method} {form}: rifiutata ({str(answer)[:120]})")
        return answer["data"]

    def saved(self, name: str, read: Callable[[], object]):
        path = self.folder / f"{name}.json"
        if path.exists() and not self.refresh:
            return json.loads(path.read_bytes())
        value = read()
        write_atomic(path, json.dumps(value, ensure_ascii=False).encode())
        return value

    def index(self) -> list[dict]:
        def read() -> list[dict]:
            records = self.ask("getPage", {"catalogueId": CATALOGUE, "page": "1", "limit": "1000"})["results"]["records"]
            return [{"name": r["name"].strip(), "id": str(r["content"]["linkConfig"]["entryId"])} for r in records]

        return self.saved("index", read)

    def entry(self, entry_id: str) -> dict:
        """Della voce si tengono solo le sezioni di guida: il resto sono centinaia di KB di storie e voci."""

        def read() -> dict:
            data = self.ask("getEntryDetail", {"id": entry_id})
            modules = [m for m in data["content"]["modules"] if SECTIONS.search(m["title"])]
            return {"id": entry_id, "name": data["name"].strip(), "updated": data["lastUpdateTime"], "modules": modules}

        return self.saved(entry_id, read)


class _Text(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.out: list[str] = []

    def handle_starttag(self, tag, attrs):
        if tag in ("tr", "td", "th", "p", "li", "br", "div", "h1", "h2", "h3"):
            self.out.append("\n")

    def handle_data(self, data):
        self.out.append(data)


def lines_of(html: str) -> list[str]:
    parser = _Text()
    parser.feed(html)
    return [line.strip() for line in "".join(parser.out).replace("\xa0", " ").split("\n") if line.strip()]


def gear_tabs(entry: dict) -> list[tuple[str, list[str]]]:
    """Le schede sull'equipaggiamento: (titolo, righe)."""
    found = []
    for module in entry["modules"]:
        for part in module["components"]:
            for tab in part.get("tabs") or [{"title": part.get("title"), "content": part.get("content")}]:
                title, content = tab.get("title") or "", tab.get("content")
                if isinstance(content, str) and "声骸" in f"{module['title']}{part.get('title')}{title}":
                    found.append((title, lines_of(content)))
    return found


STATS = {
    "攻击": "atk_pct", "攻击力": "atk_pct", "攻击百分比": "atk_pct", "攻击力百分比": "atk_pct", "百分比攻击": "atk_pct",
    "固定攻击力": "atk", "固定攻击": "atk", "生命": "hp_pct", "生命值": "hp_pct", "生命百分比": "hp_pct", "防御": "def_pct", "防御力": "def_pct",
    "防御百分比": "def_pct", "暴击": "crit_rate", "暴击率": "crit_rate", "暴伤": "crit_dmg", "暴击伤害": "crit_dmg", "共鸣效率": "energy",
    "充能": "energy", "治疗": "heal", "治疗效果": "heal", "普攻": "basic", "常态攻击": "basic", "重击": "heavy", "技能": "skill",
    "共鸣技能": "skill", "大招": "liberation", "解放": "liberation", "共鸣解放": "liberation", "冷凝": "glacio", "冰": "glacio", "热熔": "fusion",
    "导电": "electro", "雷": "electro", "气动": "aero", "衍射": "spectro", "湮灭": "havoc",
}  # fmt: skip
PAIRS = {"双暴": ["crit_rate", "crit_dmg"], "暴击暴伤": ["crit_rate", "crit_dmg"]}
IGNORED = {"", "其他", "任意", "其他词条"}
SLOTS = {"4": "cost4", "3": "cost3", "1": "cost1"}
FLOOR = re.compile(r"效率[^\d>＞]{0,8}(\d{3})")
MAINS_OLD, MAINS_NEW = re.compile(r"([431])\s*cost[：:](.*)", re.IGNORECASE), re.compile(r"cost\s*([431])[：:](.*)", re.IGNORECASE)


def stats_of(token: str) -> list[str] | None:
    """Le statistiche di un termine cinese; `None` se non lo si riconosce."""
    token = re.sub(r"\(.*?\)|（.*?）|[\s\d%*]", "", token)
    if token in IGNORED:
        return []
    if token in PAIRS:
        return PAIRS[token]
    for name in (token, re.sub("(效果|伤害)?(加成|增伤|伤害|伤)$", "", token)):
        if name in STATS:
            return [STATS[name]]
    return None


def mains_of(text: str, count: int, piece_first: bool, missing: list[str]) -> list[list[str]]:
    """Le combinazioni di principali dei `count` pezzi di uno slot, la migliore per prima.

    Due grafie: «A+A/B» (un pezzo A, l'altro A o B) e «双A \\ A+B» (due pezzi A, oppure A e B).
    """

    def one(token: str) -> list[str]:
        stats = stats_of(token)
        if stats is None:
            missing.append(f"principale non riconosciuta «{token.strip()}»")
        return stats or []

    text = re.sub(r"（.*?）", "", text).replace("＋", "+")
    combos: list[list[str]] = []
    if piece_first and len(text.split("+")) <= count:
        pieces = [[s for t in re.split(r"[/＞>\\]", p) for s in one(t)] for p in text.split("+")]
        combos = [[]]
        for i in range(count):
            combos = [[*c, s] for c in combos for s in pieces[min(i, len(pieces) - 1)]]
    else:
        for option in re.split(r"[/＞>\\&]", text):
            double = option.strip().removeprefix("双")
            stats = [s for t in double.split("+") for s in one(t)]
            if stats:
                combos.append((stats * count)[:count] if len(stats) == 1 else stats)
    unique = list({tuple(sorted(c)): c for c in reversed(combos)}.values())[::-1]
    if bad := [c for c in unique if len(c) != count]:
        missing.append(f"principali {bad} per {count} pezzi")
    return [c for c in unique if len(c) == count]


def priority_of(text: str, missing: list[str]) -> list[list[str]]:
    text = re.sub(r"（.*?）|\(.*?\)", "", text.removeprefix("副词条").lstrip("：:"))
    ranked = [part for part in re.split("[，,。]", text) if re.search("[>＞]", part)]
    text = (ranked or [text])[0]
    percent = "百分比" in text  # solo allora «攻击力» da solo è quello fisso
    tiers, seen = [], set()
    for tier in re.split("[>＞]", text):
        found = []
        for token in re.split(r"[/=＝≈、&]", tier):
            stats = ["atk"] if percent and token.strip() == "攻击力" else stats_of(token)
            if stats is None:
                missing.append(f"secondaria non riconosciuta «{token.strip()}»")
            found += [s for s in stats or [] if s not in seen]
            seen.update(stats or [])
        if found:
            tiers.append(found)
    return tiers


def sets_of(lines: list[str], names: dict[str, dict], missing: list[str]) -> list[list]:
    """La prima combinazione consigliata: [[set, pezzi], …]."""
    text = " ".join(lines)
    start = max(text.find("毕业配装"), 0)
    ordered = sorted((m.start(), zh) for zh in names for m in re.finditer(re.escape(zh), text[start:]))
    if not ordered:
        missing.append("set non trovato")
        return []

    def named(short: str) -> str | None:
        return next((names[zh]["name"] for _, zh in ordered if zh.startswith(short)), None)

    if mixed := re.search(r"(\d)([^\d\s+/，）]+)\+(\d)([^\d\s+/，）]+)", text):
        pair = [[named(mixed[2]), int(mixed[1])], [named(mixed[4]), int(mixed[3])]]
        if all(name for name, _ in pair):
            return pair
    first = names[ordered[0][1]]
    top = max(first["keys"])
    if top < 5:
        missing.append(f"altri {5 - top} pezzi oltre a {first['name']}")
    return [[first["name"], top]]


def parse_guide(tab: list[str], names: dict[str, dict]) -> dict:
    """Campi di `ludus_gear::goal::GoalGuide` letti dalle righe di una scheda."""
    missing: list[str] = []
    text = " ".join(tab)
    layout = re.search(r"(?:毕业(?:配装 COST ?|：)|套：)\s*(\d{5})", text)
    slots = [SLOTS[c] for c in sorted(layout[1], reverse=True)] if layout and set(layout[1]) <= set(SLOTS) else []
    if not slots:
        missing.append("costi")
    mains: dict[str, list[list[str]]] = {}
    for line in tab:
        old, new = MAINS_OLD.fullmatch(line), MAINS_NEW.fullmatch(line)
        if (found := old or new) and (count := slots.count(SLOTS[found[1]])) and SLOTS[found[1]] not in mains:
            mains[SLOTS[found[1]]] = mains_of(found[2], count, old is not None, missing)
    for slot in dict.fromkeys(slots):
        if not mains.get(slot):
            missing.append(f"principali di {slot}")
    at = max((i for i, line in enumerate(tab) if line in ("副词条", "声骸词条")), default=None)
    rest = tab[at + 1 :] if at is not None else []
    priority = priority_of(rest[0], missing) if rest else []
    if not priority:
        missing.append("priorità delle secondarie")
    floor = FLOOR.search(" ".join(rest))
    if not floor:
        missing.append("soglia di energia")
    return {
        "slots": slots,
        "sets": sets_of(tab, names, missing),
        "mains": {k: v for k, v in mains.items() if v},
        "priority": priority,
        "floors": {"energy": float(floor[1])} if floor else {},
        "missing": missing,
    }


def fetch_names(fetch: Callable[[str], bytes]) -> dict:
    """Nome cinese -> id del personaggio, e -> nome inglese e soglie del set."""
    try:
        roles = json.loads(fetch(NAMES + "character"))["roleList"]
        local = json.loads(fetch(NAMES + "echo"))["Echo"]
        english = json.loads(fetch(NAMES.replace("zh-Hans", "en") + "echo"))["Echo"]
    except (OSError, ValueError, KeyError) as err:
        raise ImportFailed(f"{NAMES}: {err!r}") from err
    ids: dict[str, list[str]] = {}
    for role in roles:
        ids.setdefault(role["Name"].strip(), []).append(str(role["Id"]))
    names = {g["Id"]: g["Name"] for e in english for g in e["FetterGroups"]}
    sets = {
        g["Name"]: {"name": names[g["Id"]], "keys": [f["Key"] for f in g["Fetters"]]}
        for e in local
        for g in e["FetterGroups"]
        if g["Id"] in names and g["Fetters"]
    }
    return {"roles": ids, "sets": sets}


def read_guides(wiki: Wiki, fetch: Callable[[str], bytes]) -> tuple[list[dict], list[str]]:
    """Le guide, una per id di personaggio, e le voci della wiki senza guida."""
    names = wiki.saved("names", lambda: fetch_names(fetch))
    guides: dict[str, dict] = {}
    without = []
    for item in wiki.index():
        entry = wiki.entry(item["id"])
        tabs = [lines for _, lines in gear_tabs(entry) if any("主词条" in line for line in lines)]
        # Le voci recenti rimandano a una pagina a parte.
        if not tabs and (link := LINK.search(json.dumps(entry["modules"]))):
            entry = wiki.entry(link[1])
            tabs = [lines for _, lines in gear_tabs(entry) if any("主词条" in line for line in lines)]
        roles = names["roles"].get(re.sub("-[女男]-", "·", item["name"]))
        if not tabs or not roles:
            without.append(f"{item['name']}: " + ("la wiki non ha una guida" if roles else "nome assente dal catalogo"))
            continue
        source = f"wiki Kuro {entry['id']}, aggiornata {entry['updated']}"
        # Il protagonista ha due voci (corpo maschile e femminile) con la stessa guida per entrambi gli id.
        guides |= {role: {"role": role, "source": source, **parse_guide(tabs[0], names["sets"])} for role in roles}
    return list(guides.values()), without


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Genera le guide per gli obiettivi, fuori da git.")
    parser.add_argument("game", choices=["wuwa"])
    parser.add_argument("--refresh", action="store_true", help="riscarica tutto (~110 richieste, 5 minuti)")
    args = parser.parse_args(argv)
    folder = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share") / "ludus" / "games" / args.game
    try:
        guides, without = read_guides(Wiki(http_post, folder / "kuro", args.refresh), http_fetch)
    except ImportFailed as err:
        print(f"importazione fallita, le guide precedenti restano: {err}", file=sys.stderr)
        return 1
    write_atomic(folder / "goal_guides.json", json.dumps(guides, ensure_ascii=False, indent=1).encode())
    for line in without:
        print(f"senza guida: {line}", file=sys.stderr)
    for guide in guides:
        if guide["missing"]:
            print(f"incompleta: {guide['role']}: {'; '.join(guide['missing'])}", file=sys.stderr)
    print(f"{folder / 'goal_guides.json'}: {len(guides)} guide, {sum(not g['missing'] for g in guides)} complete")
    return 0


if __name__ == "__main__":
    sys.exit(main())
