"""Scrittura sulla tastiera a schermo (tool type_text), parte di `Agent`."""

from __future__ import annotations

from . import keyboard
from .daemon import DaemonError

TYPE_ATTEMPTS = 3  # tentativi per carattere di type_text
TYPE_CHECKS = 3  # letture del campo a fine type_text
TYPE_SETTLE_S = 2.0

class TypingTools:
    """Usa `_snap`, `_pump`, `tool_act` e lo stato del fuoco di `Agent`."""

    # --- tastiera a schermo (F2.10) --------------------------------------------------------
    def _read_crop(self, box: tuple[int, int, int, int]) -> tuple[list[str], list[list[int]]]:
        """Snap, ritaglio `box` (a 1280×720) ingrandito SCALE× e OCR: righe e riquadri nel ritaglio ingrandito."""
        import io

        from PIL import Image

        png = self._snap()[0]
        img = Image.open(io.BytesIO(png))
        k = img.width / 1280
        x0, y0, x1, y1 = box
        crop = img.crop((round(x0 * k), round(y0 * k), round(x1 * k), round(y1 * k)))
        crop = crop.resize((round(crop.width * keyboard.SCALE / k), round(crop.height * keyboard.SCALE / k)),
                           Image.LANCZOS)
        buf = io.BytesIO()
        crop.save(buf, "PNG")
        lines, boxes = self.ocr.read(buf.getvalue())
        # OcrProcess.read porta i riquadri a 1280×720 sull'immagine letta: qui serve il ritaglio ingrandito.
        sx, sy = crop.width / 1280, crop.height / 720
        return lines, [[round(x * sx), round(y * sy), round(w * sx), round(h * sy)] for x, y, w, h in boxes]

    def _keyboard_grid(self) -> keyboard.Grid | None:
        """La griglia dei tasti letti nel ritaglio della tastiera (None se non si legge)."""
        lines, raw = self._read_crop(keyboard.CROP)
        return keyboard.Grid.from_keys(keyboard.keys_from_ocr(lines, raw, keyboard.CROP, keyboard.SCALE))

    def _focus_cell(self, grid: keyboard.Grid, below: int = 0) -> tuple[int, int] | None:
        z = self.focus_zone
        if not z:
            return None
        cell = grid.cell_of(z[0] + z[2] / 2, z[1] + z[3] / 2)
        return cell if grid.contains(cell, below) else None

    def tool_type_text(self, text: str) -> str:
        if self.ocr is None or not hasattr(self.ocr, "read"):
            return "type_text non disponibile: serve l'OCR con riquadri"
        done = ""
        grid = None
        letters = 0
        for ch in text:
            if ch == " ":
                zone = self.focus_zone
                self.tool_act("T")
                self.focus_zone = zone  # △ scrive lo spazio senza spostare il fuoco
                if not self.last_act_ok:
                    return f"fermato su «spazio»: △ non accettato. Scritto: «{done}»"
                done += ch
                continue
            for attempt in range(TYPE_ATTEMPTS):
                try:
                    if grid is None or attempt > 0:
                        grid = self._keyboard_grid()
                    if grid is None:
                        return f"fermato su «{ch}»: tastiera non letta. Scritto: «{done}»"
                    # Le due file sotto le lettere (maiuscole, spazio, frecce, Fine) valgono come partenza: un UP riporta
                    # sulle lettere. Dal vivo (sessione 12) il fuoco finito su ▲ fermava tutte le stringhe seguenti.
                    cur = self._focus_cell(grid, below=2)
                    if cur is None:
                        self.tool_act("RT")
                        self.tool_act("LT")
                        cur = self._focus_cell(grid, below=2)
                        if cur is None:
                            return f"fermato su «{ch}»: fuoco ignoto (nessun action.effect). Scritto: «{done}»"
                    tgt = grid.find(ch) or grid.find(ch.swapcase()) or grid.guess(ch)
                    if tgt is None:
                        return f"fermato su «{ch}»: tasto non letto e fuori dal QWERTY. Scritto: «{done}»"
                    if (path := keyboard.moves(cur, tgt)):
                        self.tool_act(path)
                    now = self._focus_cell(grid, below=2)
                    if now is None or (path and now == cur):
                        # Fuoco fermo dopo una mossa: arrivata ma non vista (dal vivo, «minecraft»: DN DN LT LT letta
                        # «piccoli cambi senza fuoco», ripetuta dalla vecchia cella, fuoco finito sotto le lettere).
                        # I risultati si aggiornano anche secondi dopo la lettera e un loro titolo o copertina che cambia
                        # (50×24 … 250×154, sotto o a destra della tastiera) può essere la zona più grande: il fuoco non si
                        # è visto. Una sola andata e ritorno fra due tasti lo rivela; solo frecce, la X resta subordinata
                        # al fuoco sulla cella attesa (dal vivo, sessione 12: 7 stringhe su 20 ferme così).
                        cols = [c for _, c in grid.cells]
                        there, back = ("LT", "RT") if tgt[1] > min(cols) else ("RT", "LT")
                        self.tool_act(there)
                        self.tool_act(back)
                        now = self._focus_cell(grid, below=2)
                    if now is None:
                        # Fuori dalla tastiera ogni mossa in più va alla cieca, e una X lì apre lo Store.
                        return f"fermato su «{ch}»: fuoco fuori dalla tastiera dopo {path!r}: usa look. Scritto: «{done}»"
                    if now != tgt:
                        continue
                    _, frame = self._snap()
                    self.looked, self.look_frame = True, frame
                    zone = self.focus_zone
                    self.tool_act("X", f"digita «{ch}» nel campo di testo")
                    # X non sposta il fuoco, ma il suo effetto (campo e layout che cambiano) arriva come «screen»
                    # e azzera la zona: misurato su ludus-pc, «zelda» si fermava dopo la «z».
                    self.focus_zone = zone
                    # Dopo ogni lettera i risultati della ricerca si aggiornano sotto la tastiera (18 % dello schermo):
                    # una mossa in quel momento esce «screen» senza zona del fuoco (dal vivo, sessione 11).
                    self._pump(self.type_settle_s)
                except (DaemonError, OSError, RuntimeError) as e:
                    return f"fermato su «{ch}»: {e}. Scritto: «{done}»"
                if self.last_act_ok:
                    done += ch
                    letters += 1
                    grid = None if letters == 1 else grid
                    break
            else:
                return f"fermato su «{ch}»: {TYPE_ATTEMPTS} tentativi senza fuoco sulla cella attesa. Scritto: «{done}»"
        return self._typed_check(text)

    def _typed_check(self, text: str) -> str:
        # Una lettura OCR a testo ancora in animazione può sbagliare (sessione 35: «Call off  duty» per un campo
        # giusto): si rilegge fino a TYPE_CHECKS volte e basta una lettura che coincide.
        want = text.lower().replace(" ", "")
        lines: list[str] = []
        for i in range(TYPE_CHECKS):
            if i:
                self._pump(max(self.type_settle_s, 0.5))
            try:
                lines = self._read_crop(keyboard.FIELD)[0]
            except (DaemonError, OSError, RuntimeError) as e:
                return f"scritto «{text}», campo non riletto: {e}"
            for line in lines:
                # «in», non «endswith»: l'OCR legge il cursore dopo il testo come una «l» («Zelda|» → «Zeldal»).
                if want in line.lower().replace(" ", ""):
                    return f'campo letto: "{line}"; coincide: sì'
        return f'campo letto: {lines[:6]}; coincide: no (o testo non trovato)'
