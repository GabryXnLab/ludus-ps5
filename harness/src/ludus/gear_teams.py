"""Squadre consigliate (`ludus_gear::teams::Team`), in `teams.json` accanto al catalogo: `python -m ludus.gear_teams hsr|wuwa|zzz`.

Star Rail: `TeamBuildConfig` del client, le squadre che il gioco stesso consiglia, con i sostituti di ogni posto. Wuthering
Waves: la scheda «主流队友» (compagni più usati) delle guide della wiki Kuro, già scaricate da `ludus.gear_goals`. Zenless: `ludus.gear_goals_zzz`.
"""

from __future__ import annotations

import argparse
import html
import json
import os
import re
import sys
from collections.abc import Callable, Collection
from pathlib import Path

from ludus import gear_goals_zzz
from ludus.gear_catalog import ImportFailed, http_fetch, write_atomic
from ludus.gear_catalog_hsr import CLIENT
from ludus.gear_goals import Wiki, fetch_names, http_post, lines_of

SIZE = {"hsr": 4, "wuwa": 3, "zzz": gear_goals_zzz.SIZE}
TAB = "主流队友"
LIST = "队伍组成"
RULE = re.compile("-{5,}")


def unique(ids: list[str]) -> list[str]:
    return list(dict.fromkeys(ids))


def hsr_teams(rows: list[dict], groups: list[dict], known: dict[str, str], version: str) -> tuple[list[dict], list[str]]:
    members = {g["GroupID"]: g["AvatarIDList"] for g in groups}

    def own(ids: list[int]) -> list[str]:
        # Il protagonista ha due id per Via, dispari e pari: il catalogo tiene il primo.
        both = (str(i) if str(i) in known or i < 8000 else str(i - 1) for i in ids)
        return unique([i for i in both if i in known])

    teams, notes = [], []
    for row in rows:
        seats = [own([row["AvatarID"]])]
        for n, member in enumerate(row["MemberList"], 1):
            grouped = [i for g in row[f"BackupGroupList{n}"] for i in members[g]]
            seats.append(own([member, *row[f"BackupList{n}"], *grouped]))
        if len(seats) == SIZE["hsr"] and all(seats):
            teams.append({"source": f"consigli del gioco {version}, squadra {row['TeamID']} di {known[seats[0][0]]}", "seats": seats})
        else:
            notes.append(f"{row['AvatarID']}/{row['TeamID']}: posti vuoti o di personaggi sconosciuti")
    return teams, notes


def team_lines(lines: list[str]) -> list[str]:
    """Le squadre scritte come «A + B + C / D»: i nomi stanno su righe loro, divise da un tratto, prima delle spiegazioni."""
    if LIST not in lines:
        return []
    found, parts = [], []
    for line in lines[lines.index(LIST) + 1 :]:
        if RULE.fullmatch(line):
            found.append("".join(parts))
            parts = []
        elif parts and not parts[-1].endswith(("+", "/")) and not line.startswith(("+", "/")):
            break
        else:
            parts.append(line)
    return [t for t in [*found, "".join(parts)] if t]


def wuwa_teams(entry: dict, names: dict[str, list[str]], known: Collection[str]) -> tuple[list[dict], list[str]]:
    teams, notes = [], []
    tabs = [t for m in entry["modules"] for p in m["components"] for t in p.get("tabs") or [] if t.get("title") == TAB]
    source = f"wiki Kuro {entry['id']}, aggiornata {entry['updated']}"
    for tab in tabs:
        for text in team_lines(lines_of(html.unescape(tab.get("content") or ""))):
            seats, odd = [], []
            for seat in text.split("+"):
                ids: list[str] = []
                for name in (n.strip() for n in seat.split("/")):
                    own = [i for i in names.get(name, []) if i in known]
                    ids += own
                    if not own:
                        odd.append(name)
                seats.append(unique(ids))
            # Un sostituto sconosciuto si perde, un posto senza nessuno no.
            if len(seats) == SIZE["wuwa"] and all(seats):
                teams.append({"source": source, "seats": seats})
            if odd or len(seats) != SIZE["wuwa"]:
                notes.append(f"{entry['name']}: «{text[:60]}», non riconosciuti {odd}")
    return teams, notes


def read(game: str, folder: Path, fetch: Callable[[str], bytes], wiki: Wiki | None = None) -> tuple[list[dict], list[str]]:
    try:
        catalog = json.loads((folder / "catalog.json").read_bytes())
        known = {r["id"]: r.get("name", r["id"]) for r in catalog["roles"]}
        if game == "hsr":
            rows, groups = (json.loads(fetch(f"{CLIENT}{n}.json")) for n in ("TeamBuildConfig", "TeamBuildGroupConfig"))
            teams, notes = hsr_teams(rows, groups, known, catalog["version"])
        elif game == "zzz":
            teams, notes = gear_goals_zzz.read_teams(gear_goals_zzz.Community(fetch, folder), catalog)
        else:
            wiki = wiki or Wiki(http_post, folder / "kuro")
            names = wiki.saved("names", lambda: fetch_names(fetch))["roles"]
            teams, notes = [], []
            linked = re.compile(r"https://wiki\.kurobbs\.com/mc/item/(\d+)")
            for item in wiki.index():
                entry = wiki.entry(item["id"])
                entries = [entry]
                # Le voci recenti tengono la guida in una pagina a parte.
                if link := linked.search(json.dumps(entry["modules"])):
                    entries.append(wiki.entry(link[1]))
                for e in entries:
                    more, odd = wuwa_teams(e, names, known)
                    teams, notes = teams + more, notes + odd
    except (OSError, ValueError, KeyError, TypeError) as err:
        raise ImportFailed(f"squadre {game}: forma inattesa ({err!r})") from err
    # La stessa squadra sta nella pagina di ognuno dei suoi membri.
    once = {json.dumps(t["seats"]): t for t in reversed(teams)}
    if not once:
        raise ImportFailed(f"squadre {game}: nessuna riconosciuta")
    return list(reversed(once.values())), unique(notes)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Genera le squadre consigliate, fuori da git.")
    parser.add_argument("game", choices=sorted(SIZE))
    args = parser.parse_args(argv)
    folder = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share") / "ludus" / "games" / args.game
    try:
        teams, notes = read(args.game, folder, http_fetch)
    except ImportFailed as err:
        print(f"importazione fallita, le squadre precedenti restano: {err}", file=sys.stderr)
        return 1
    write_atomic(folder / "teams.json", json.dumps(teams, ensure_ascii=False, indent=1).encode())
    for note in notes:
        print(f"avviso: {note}", file=sys.stderr)
    print(f"{folder / 'teams.json'}: {len(teams)} squadre")
    return 0


if __name__ == "__main__":
    sys.exit(main())
