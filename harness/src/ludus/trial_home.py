"""La PS5 di nuovo alla home fra un compito e l'altro, senza mai un ✕ alla cieca."""

from __future__ import annotations

import time
from collections.abc import Callable
from pathlib import Path

from . import nav_trial
from .daemon import DaemonError

HOME = "ps5.home"

# Nella riga delle icone della home il dHash legge la schermata dallo sfondo del fuoco («hub_gioco», «home_app» sui
# giochi e le app); con l'OCR del titolo ludusd la riporta a ps5.home (cascade.rs, TextRule), senza no. ○ lì non
# cambia nulla: un passo di croce verso «Benvenuto» (a sinistra dei giochi) riporta a ps5.home.
_NUDGE_MAX = 6  # la riga dei giochi ha più icone con la stessa etichetta (hub_gioco): più spinte prima di PS
_ROW_NUDGE = {"ps5.home_app": "LT", "ps5.hub_gioco": "LT"}
CC = "ps5.centro_controllo"
MEDIA = "ps5.home_media"
# Etichetta dell'icona Home della barra del centro di controllo (x, y, w, h su 1280×720): la barra ha 12 icone in
# ordine fisso con Home a sinistra, e l'etichetta compare solo sopra l'icona a fuoco (fixtures cc_*, sessione 6).
CC_HOME_LABEL = (130, 612, 200, 44)


def screen_of(daemon) -> str | None:
    return daemon.request("status")["status"].get("screen") or None


def exit_game(daemon, look_bar: Callable[[], tuple[int | None, str]], step_s: float = 0.6) -> bool:
    """Dal gioco alla home della PS5: PS apre il centro di controllo sopra il gioco, ↓ porta il fuoco sulla barra delle
    icone, che ricorda l'ultima usata; a sinistra un passo alla volta finché l'etichetta dello slot Home dice «Home»,
    poi ✕. ○ lì chiude solo il centro e torna al gioco (corse 8-9 ferme), e LT su Home gira sull'icona di accensione:
    per questo si legge prima di ogni passo e ✕ parte solo sull'etichetta letta."""
    daemon.request("act", lan="PS")
    # Senza conferma della percezione si prosegue lo stesso: con HSR sotto, ludusd dice game.hsr anche a centro aperto
    # (cancello2-11) e uscire qui faceva premere a reset_home un altro PS, che lo richiude: giri a vuoto. La garanzia
    # resta l'etichetta «Home» letta sullo snap prima di ✕.
    nav_trial.settle(daemon, CC, 4.0 if step_s else 0.0)
    daemon.request("act", lan="DN")
    for _ in range(12):
        time.sleep(step_s)
        frame, label = look_bar()
        if frame is not None and "home" in label.casefold():
            try:
                daemon.request("act", lan="X", look=frame, expect="icona Home del centro di controllo: si torna alla home, il gioco resta sospeso")
            except DaemonError as e:
                # Fra lo snap e ✕ la schermata è cambiata (animazione del centro): ludusd rifiuta lo ✕ guardato;
                # si rilegge l'etichetta senza muovere il fuoco (corsa 2-8 persa per questo).
                if "rifai lo snap" not in str(e):
                    raise
                continue
            return True
        daemon.request("act", lan="LT")
    return False


def make_look_bar(daemon, ocr: Callable[[bytes], list[str]], snap_dir: Path) -> Callable[[], tuple[int | None, str]]:
    import io

    from PIL import Image

    counter = iter(range(1, 10**6))
    snap_dir.mkdir(parents=True, exist_ok=True)

    def look() -> tuple[int | None, str]:
        path = snap_dir / f"barra-{next(counter):04d}.png"
        frame = daemon.request("snap", path=str(path)).get("frame")
        x, y, w, h = CC_HOME_LABEL
        buf = io.BytesIO()
        Image.open(path).convert("RGB").crop((x, y, x + w, y + h)).save(buf, "PNG")
        return frame, " ".join(ocr(buf.getvalue()))

    return look


def reset_home(daemon, anomalies: list[str], settle_s: float = 1.5, rounds: int = 20, graph=None, guard=None,
               look_bar: Callable[[], tuple[int | None, str]] | None = None, step_s: float = 0.6) -> bool:
    """Riporta la PS5 alla home con ○ (e PS una volta se ○ non basta); la scheda Contenuti multimediali non
    risponde a ○: lì serve il cammino del grafo (con ✕ guardato). Mai ✕ alla cieca."""
    last, same = None, 0
    for i in range(rounds):
        cur = screen_of(daemon)
        if cur == HOME:
            return True
        if cur and "game." in cur:
            note = f"gioco inatteso ({cur}): {'centro di controllo → Home' if look_bar else 'PS'}"
            if note not in anomalies:
                anomalies.append(note)
            # Un solo PS per giro: con due (exit_game fallito + PS qui) un centro di controllo già aperto e non visto
            # dalla percezione si richiude a ogni giro e la fase non cambia mai (cancello2-11).
            if look_bar is None:
                daemon.request("act", lan="PS")
            else:
                exit_game(daemon, look_bar, step_s)
        elif cur is None and look_bar is not None and i >= 1:
            # Schermata sconosciuta (titolo di un gioco: «Press to Start»): ○ non fa nulla; il centro di controllo
            # si apre sopra qualunque cosa e ✕ parte solo sull'etichetta «Home» letta (cancello2-15 dopo c09).
            note = "schermata sconosciuta: centro di controllo → Home"
            if note not in anomalies:
                anomalies.append(note)
            exit_game(daemon, look_bar, step_s)
        elif cur == MEDIA and graph is not None:
            # ○ e PS lì non portano a ps5.home (reg30-36: arrivata qui dopo il giro 7, il grafo non veniva più provato).
            graph.goto(daemon, HOME, x_guard=guard, settle_s=settle_s)
        elif cur in _ROW_NUDGE and same < _NUDGE_MAX:
            same = same + 1 if cur == last else 1
            daemon.request("act", lan=_ROW_NUDGE[cur])
        elif cur in _ROW_NUDGE:
            # Le spinte non hanno cambiato schermata: è l'app vera (Raccolta giochi), non la home col fuoco
            # sull'icona; ○ lì non esce, PS corto apre il centro di controllo sopra la home.
            same = 0
            daemon.request("act", lan="PS")
        else:
            daemon.request("act", lan="PS" if i == 4 else "O")
        last = cur
        nav_trial.settle(daemon, HOME, settle_s)
        if i == 7 and graph is not None and screen_of(daemon) != HOME:
            graph.goto(daemon, HOME, x_guard=guard, settle_s=settle_s)
    return screen_of(daemon) == HOME


def focus_to_row(daemon, anomalies: list[str], step_s: float = 0.6, **reset) -> bool:
    """ps5.home vale anche col fuoco sulla barra in alto (schede, lente, ingranaggio), dove resta dopo ○ da una pagina
    aperta da lì: il primo ✕ dell'agente riapriva le Impostazioni o Contenuti multimediali invece del gioco
    (varianza-9, varianza-11 c10). ○ dalla barra torna sulla tessera ricordata della riga, ○ da un gioco porta a
    «Benvenuto», ○ su Benvenuto non fa nulla (fogli di vedi.sh, sessione 25): ○ ○ non apre mai nulla."""
    for _ in range(2):
        daemon.request("act", lan="O")
        nav_trial.settle(daemon, "", step_s)
    return reset_home(daemon, anomalies, **reset)
