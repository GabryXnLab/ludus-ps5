"""Testo delle voci della mappa e id derivati da schermate e obiettivi."""

from __future__ import annotations

import re
import unicodedata

ENTRY_CHARS = 700  # una voce intera nel messaggio: i passi di un percorso stanno in ~300 caratteri


def entry_text(header: dict, body: str) -> str:
    """Una voce della mappa in poche righe per l'LLM: intestazione leggibile più l'inizio del testo libero."""
    lines = [f"{header['id']} — {header['title']}"]
    if header.get("screen_title"):
        lines.append(f"schermata «{header['screen_title']}»: " + " · ".join(header.get("items", [])))
    for e in header.get("exits", []):
        lines.append(f"  {e['item']} → {e['to']}")
    if header.get("steps"):
        lines.append(f"da {header['from']} a {header['to']}: " + " → ".join(header["steps"]))
    if header.get("text"):
        lines.append(header["text"])
    if header.get("value"):
        lines.append(f"valore: {header['value']} (letto {header['read_at']})")
    if header.get("evidence"):
        lines.append(f"evidenza: {header['evidence']}")
    if body.strip():
        lines.append(" ".join(body.split()))
    return "\n".join(lines)[:ENTRY_CHARS]


def page_id(screen: str | None) -> str | None:
    """Schermata di ludusd (`ps5.home`) → id della sua page nella mappa."""
    m = re.fullmatch(r"ps5\.([a-z0-9_]+)", screen or "")
    return f"ps5/map/page/{m.group(1)}" if m else None


def route_slug(goal: str) -> str:
    ascii_ = unicodedata.normalize("NFKD", goal).encode("ascii", "ignore").decode().lower()
    return re.sub(r"[^a-z0-9]+", "_", ascii_).strip("_")[:60] or "senza_nome"
