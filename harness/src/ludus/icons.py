"""Ritagli dell'icona col fuoco: classi per Jev e striscia del nome per l'OCR."""

from __future__ import annotations

# Sotto questa confidenza di Jev l'icona del fuoco è «non riconosciuta» e l'agente deve fare look: una
# risposta sbagliata ma sicura di sé spingerebbe a premere X su ciò che non è (es. «riprendi» su «elimina»).
ICON_MIN_CONF = 0.7
ICON_MARGIN = 12  # px (a 1280×720) attorno alla zona, perché l'icona non venga tagliata sul bordo
# Jev rifiuta le immagini piccole («Invalid image dimensions» a 256×256, accettate da 300×300: misura del
# 2026-10-31, MISURE §F2.2 «icone del fuoco»): il ritaglio si ingrandisce fino a questo lato corto.
ICON_MIN_SIDE = 320
ICON_CLASSES = {
    "resume": "resume or play button (right-pointing triangle)",
    "pause": "pause button (two vertical bars)",
    "error": "error or warning mark (exclamation point or warning triangle)",
    "download": "download (arrow pointing down)",
    "delete": "delete or trash can",
    "search": "search (magnifying glass)",
    "settings": "settings (gear / cog wheel)",
    "profile": "user avatar: a small round picture or photo",
    "home": "home (house)",
    "notifications": "notifications (bell)",
    "other": "anything else, or unclear",
}
ICON_LABELS = {
    "resume": "riprendi/riproduci (triangolo ▶)",
    "pause": "pausa (‖)",
    "error": "errore/avviso (! o ⚠)",
    "download": "download (freccia giù)",
    "delete": "elimina/cestino",
    "search": "ricerca (lente)",
    "settings": "impostazioni (ingranaggio)",
    "profile": "profilo (avatar)",
    "home": "home (casa)",
    "notifications": "notifiche (campana)",
}
ICON_UNKNOWN = "fuoco su un'icona non riconosciuta: usa look"
LABEL_MAX_SIDE = 120
LABEL_HALF_W = 110
LABEL_H = 45
LABEL_SCALE = 3


def label_above(png: bytes, zone: list[int]) -> bytes | None:
    """Striscia sopra un'icona piccola, ingrandita per l'OCR; None se la zona non è un'icona o il PNG non si legge.

    La PS5 scrive il nome dell'icona col fuoco sopra di essa, in grigio piccolo che l'OCR a schermo intero non legge
    (cancello2-13 c05: «Game Base» sopra l'icona del centro di controllo, l'agente col solo look aprì Rete e Download).
    """
    x, y, w, h = zone
    if w > LABEL_MAX_SIDE or h > LABEL_MAX_SIDE or y < LABEL_H:
        return None
    try:
        import io

        from PIL import Image

        img = Image.open(io.BytesIO(png))
        sx, sy = img.width / 1280, img.height / 720
        cx = x + w / 2
        box = (max(0, round((cx - LABEL_HALF_W) * sx)), round((y - LABEL_H) * sy),
               min(img.width, round((cx + LABEL_HALF_W) * sx)), round((y - 2) * sy))
        crop = img.crop(box)
        crop = crop.resize((round(crop.width * LABEL_SCALE / sx), round(crop.height * LABEL_SCALE / sy)),
                           Image.LANCZOS)
        out = io.BytesIO()
        crop.save(out, "PNG")
        return out.getvalue()
    except (ImportError, OSError, ValueError):
        return None


def crop_zone(png: bytes, zone: list[int], margin: int = ICON_MARGIN) -> bytes | None:
    """Ritaglia la zona (coordinate a 1280×720) con un margine; None se Pillow manca o il PNG non si legge."""
    try:
        import io

        from PIL import Image

        img = Image.open(io.BytesIO(png))
        sx, sy = img.width / 1280, img.height / 720
        x, y, w, h = zone
        box = (max(0, round((x - margin) * sx)), max(0, round((y - margin) * sy)),
               min(img.width, round((x + w + margin) * sx)), min(img.height, round((y + h + margin) * sy)))
        crop = img.crop(box)
        k = ICON_MIN_SIDE / min(crop.size)
        if k > 1:
            crop = crop.resize((round(crop.width * k), round(crop.height * k)), Image.LANCZOS)
        out = io.BytesIO()
        crop.save(out, "PNG")
        return out.getvalue()
    except (ImportError, OSError, ValueError):
        return None
