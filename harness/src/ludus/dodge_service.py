"""Il servizio che impara a schivare guardando giocare (handoff/traccia-d/IMPARA.md, voce I4).

Ogni giro, lanciato da un timer: svuota la cartella di passaggio di `ludusd` (ritagli e diari chiusi), divide i diari in
battaglie, e a PC tranquillo ogni battaglia dal nemico noto aggiorna il piano di quel nemico. Una battaglia dal nemico
ignoto resta in attesa: non insegna niente a nessuno. Non preme, non usa la rete.

    radice/ritagli/<gioco>/<nemico>/*.clip      radice/battaglie/<gioco>/<nemico>/<ms>.facts.gz
    radice/piani/<gioco>/<nemico>.json      radice/capi/<gioco>.json
    radice/uso/<gioco>.json    ciò che `ludusd` legge: ritratti e piani promossi (proto/schemas/dodge_use.schema.json)
"""
from __future__ import annotations

import argparse
import gzip
import json
import os
import sys
import time
from collections.abc import Callable, Iterator, Mapping
from pathlib import Path

from ludus import dodge_clip, dodge_diary, settings
from ludus.daemon import Daemon, DaemonError
from ludus.dodge_diary import Diary
from ludus.dodge_enemy import SAME, Bosses
from ludus.dodge_learn import Game, Step, score, steps
from ludus.dodge_store import ClipStore
from ludus.dodge_versions import EnemyPlans

UNKNOWN = "ignoto"
QUIET = 30_000          # ms senza segnali né colpi che chiudono una battaglia: nelle registrazioni dentro una se ne vedono 23 s, fra due 130
MARGIN = 5_000          # righe tenute prima e dopo: tasti, e cifre che si rimpiccioliscono
SETTLED = 30            # s: appena chiuso un diario, `ludusd` può star aprendo il seguente della stessa battaglia
KEEP = 2_000            # battaglie in attesa per gioco, circa 5 KB l'una
BUSY = 0.5              # carico per core oltre il quale non si calcola

Who = Callable[[str, Diary, list[Path]], str | None]


def nobody(_game: str, _d: Diary, _clips: list[Path]) -> str | None:
    """Non si riconosce nessuno: si raccoglie soltanto."""
    return None


class Service:
    def __init__(self, inbox: Path, root: Path, games: Mapping[str, Game], who: Who = nobody, store: ClipStore | None = None):
        self.inbox, self.root, self.games, self.who = inbox, root, games, who
        self.store = store or ClipStore(root / "ritagli")
        self.problems: list[str] = []

    def collect_clips(self) -> int:
        """I ritagli escono subito, anche mentre si gioca: la cartella di passaggio ne tiene pochi minuti."""
        n = 0
        for p in sorted(self.inbox.glob("*.clip")):
            try:
                why = {w for _, w in dodge_clip.read(p).why}
                kept = self.store.save(UNKNOWN, UNKNOWN, int(p.stem), _reason(why), p.read_bytes())
            except FileNotFoundError:
                continue        # l'ha tolto `ludusd` per far posto
            except (ValueError, KeyError) as e:
                self.problems.append(f"{p.name}: {e}")
                continue
            if kept is None:    # disco quasi pieno: resta a `ludusd`, che ha il suo tetto
                break
            p.unlink(missing_ok=True)
            n += 1
        return n

    def collect_battles(self, now: float) -> int:
        """Solo a diari tutti chiusi, altrimenti si taglierebbe a metà la battaglia in corso."""
        files = sorted(self.inbox.glob("*.facts"))
        if not files or any(self.inbox.glob("*.facts.part")) or now - max(p.stat().st_mtime for p in files) < SETTLED:
            return 0
        runs: dict[int, list[Path]] = {}        # per avvio del demone: un orologio solo
        for p in files:
            try:
                runs.setdefault(dodge_diary.read(p).epoch_ms, []).append(p)
            except (ValueError, KeyError) as e:
                self.problems.append(f"{p.name}: {e}")
        n = 0
        for epoch, paths in runs.items():
            lines = [line for p in paths for line in _whole(p.read_text().splitlines()[1:])]
            for game, first, last, mine in self._battles(lines):
                folder = self.root / "battaglie" / game / UNKNOWN
                folder.mkdir(parents=True, exist_ok=True)
                _write_gz(folder / f"{epoch + first:013d}.facts.gz", "\n".join([json.dumps({"v": 1, "epoch_ms": epoch}), *mine]))
                for old in sorted(folder.glob("*.facts.gz"))[:-KEEP]:
                    old.unlink()
                for c in self._clips(UNKNOWN, UNKNOWN, epoch + first, epoch + last):
                    self.store.give(c, game, UNKNOWN)
                n += 1
            for p in paths:
                p.unlink()
        return n

    def _battles(self, lines: list[str]) -> Iterator[tuple[str, int, int, list[str]]]:
        """(gioco, primo e ultimo segnale, righe). Ciò che nessun gioco conosciuto ha sentito non è una battaglia."""
        d = dodge_diary.parse(lines)
        times = [json.loads(x)["t"] for x in lines]
        marks = sorted([(t, r) for t, r in d.rules] + [(t, "") for t in d.hits()])
        groups: list[list[tuple[int, str]]] = []
        for m in marks:
            if groups and m[0] - groups[-1][-1][0] <= QUIET:
                groups[-1].append(m)
            else:
                groups.append([m])
        for g in groups:
            heard = {r for _, r in g}
            first, last = g[0][0], g[-1][0]
            if (game := next((n for n, x in self.games.items() if heard & x.hears), None)) is not None:
                # Una sospensione e un piano valgono anche per le battaglie dopo.
                yield game, first, last, [x for t, x in zip(times, lines) if first - MARGIN <= t <= last + MARGIN or (t < first and ('"suspended"' in x or '"plan"' in x))]

    def _clips(self, game: str, enemy: str, first: int, last: int) -> list[Path]:
        return [c for c in self.store.clips().get((game, enemy), []) if first - MARGIN <= int(c.name[:13]) <= last + MARGIN]

    def learn(self, busy: Callable[[], bool] = lambda: False) -> dict[str, str]:
        """Per ogni nemico toccato, a che punto è il suo piano."""
        out: dict[str, str] = {}
        for p in sorted(self.root.glob(f"battaglie/*/{UNKNOWN}/*.facts.gz"), key=lambda p: p.name):
            if busy():
                break
            game = p.parent.parent.name
            if game not in self.games:
                continue
            d = read_battle(p)
            marks = [t for t, _ in d.rules] + d.hits()
            clips = self._clips(game, UNKNOWN, d.epoch_ms + min(marks), d.epoch_ms + max(marks))
            if (enemy := self.who(game, d, clips)) is None:
                continue
            name, path = p.name.split(".")[0], self.root / "piani" / game / f"{enemy}.json"
            path.parent.mkdir(parents=True, exist_ok=True)
            plans = EnemyPlans.load(self.games[game], enemy, path)
            if name not in plans.battles:       # un giro interrotto a metà non la conta due volte
                taught = battle_steps(self.games[game], name, d)
                plans.after_battle(taught, real_outcomes(taught, d, enemy, plans.n))
                plans.battles.append(name)
                plans.save(path)
            for c in clips:
                self.store.give(c, game, enemy)
            to = p.parent.with_name(enemy)
            to.mkdir(exist_ok=True)
            p.replace(to / p.name)
            out[f"{game}/{enemy}"] = _where(plans)
        return out

    def publish(self, game: str, faces: Mapping[str, bytes]) -> None:
        """Il file d'uso intero, scritto solo se cambia: `ludusd` lo legge quando riconosce un nemico."""
        if not faces:
            return
        enemies = {}
        for name, face in faces.items():
            plans = EnemyPlans.load(self.games[game], name, self.root / "piani" / game / f"{name}.json")
            enemies[name] = {"face": face.hex(), "n": plans.n} | ({"plan": {k: list(v) for k, v in plans.plan.items()}} if plans.used else {})
        path, text = self.root / "uso" / f"{game}.json", json.dumps({"v": 1, "same": SAME, "enemies": enemies})
        if path.exists() and path.read_text() == text:
            return
        path.parent.mkdir(parents=True, exist_ok=True)
        part = path.with_suffix(".part")
        part.write_text(text)
        part.replace(path)

    def waiting(self) -> int:
        return sum(1 for _ in self.root.glob(f"battaglie/*/{UNKNOWN}/*.facts.gz"))


def battle_steps(game: Game, name: str, d: Diary) -> list[Step]:
    cues, signals = game.listened(d)
    presses = [t for t, f in d.facts if f.split(":", 1) in (["owner", game.button], ["daemon", game.button])]
    return steps(game, name, cues, signals, presses)


def real_outcomes(taught: list[Step], d: Diary, enemy: str, n: int) -> list[bool]:
    """Com'è andato ogni attacco a cui ha risposto da solo il piano `n` di `enemy`. Un passo in cui preme anche il proprietario non dice niente del piano."""
    until = [t for t, *_ in d.plans[1:]] + [float("inf")]
    spans = [(t, end) for (t, who, k, live), end in zip(d.plans, until) if live and (who, k) == (enemy, n)]
    owner = [t for t, f in d.facts if f.startswith("owner:")]
    out = []
    for s in taught:
        if not any(a <= s.at and s.end <= b for a, b in spans) or any(s.at <= t < s.end for t in owner):
            continue
        r = score([p for p, _ in s.presses], s)
        if r.won + r.lost and not r.unknown:
            out.append(r.won > 0)
    return out


def read_battle(path: Path) -> Diary:
    head, *lines = gzip.decompress(path.read_bytes()).decode().splitlines()
    return dodge_diary.parse(lines, json.loads(head)["epoch_ms"])


def _where(plans: EnemyPlans) -> str:
    used = f"piano imparato in uso ({plans.used[-1].trial.why})" if plans.used else "strategia generale"
    return f"{used}; sfidante: {plans.challenge.why}" if plans.challenge else used


def _reason(why: set[str]) -> str:
    return "colpo" if "hit" in why else "segnale" if any(w.startswith("rule:") for w in why) else "tasto"


def _whole(lines: list[str]) -> list[str]:
    """Senza l'ultima riga se è a metà: dopo verranno quelle di un altro file."""
    try:
        json.loads(lines[-1]) if lines else None
    except json.JSONDecodeError:
        return lines[:-1]
    return lines


def _write_gz(path: Path, text: str) -> None:
    part = path.with_suffix(".part")
    part.write_bytes(gzip.compress(text.encode(), mtime=0))
    part.replace(path)


def load_games(folder: Path) -> dict[str, Game]:
    return {p.parent.name: Game.load(p) for p in sorted(folder.glob("*/dodge.json"))}


def main(argv: list[str] | None = None) -> int:
    a = argparse.ArgumentParser(prog="ludus.dodge_service", description=__doc__.splitlines()[0])
    home = Path.home()
    a.add_argument("--config", type=Path, default=home / ".config/ludus/clips.json", help="quella di ludusd: dice la cartella di passaggio")
    a.add_argument("--root", type=Path, default=home / ".local/share/ludus/schivate")
    a.add_argument("--games", type=Path, required=True)
    o = a.parse_args(argv)
    if not o.config.exists():
        return 0        # raccolta spenta
    inbox = Path(json.loads(o.config.read_text())["dir"])
    if not inbox.is_dir():
        return 0        # ludusd non l'ha ancora creata
    try:
        daemon = Daemon()
    except OSError:
        print("ludusd non risponde: senza lo spazio scelto dal proprietario non si cancella niente, si riprova al prossimo giro")
        return 0
    try:
        chosen = settings.read(daemon, {}, by=None)
    except DaemonError as e:
        print(f"impostazioni: {e}", file=sys.stderr)
        return 1
    store = ClipStore(o.root / "ritagli", int(chosen["clips.archive_gb"] * 1e9), int(chosen["clips.free_gb"] * 1e9))
    games = load_games(o.games)
    bosses = {g: Bosses(o.root / "capi" / f"{g}.json") for g in games}
    s = Service(inbox, o.root, games, lambda g, d, _clips: bosses[g].who(d), store)
    clips, battles = s.collect_clips(), s.collect_battles(time.time())
    # Un diario aperto vuol dire che si gioca.
    busy = lambda: os.getloadavg()[0] > BUSY * (os.cpu_count() or 1) or any(inbox.glob("*.facts.part"))
    learned = s.learn(busy)
    for g, b in bosses.items():
        s.publish(g, b.known)
    if clips or battles or learned:
        print(f"{clips} ritagli, {battles} battaglie nuove, {s.waiting()} in attesa del nemico; {learned}")
    for p in s.problems:
        print(f"illeggibile: {p}", file=sys.stderr)
    return 1 if s.problems else 0


if __name__ == "__main__":
    sys.exit(main())
