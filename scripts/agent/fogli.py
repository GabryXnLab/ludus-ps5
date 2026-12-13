"""Fogli di miniature con etichetta: uso fogli.py <out.png> <img>… (4 colonne, 320x180). Un foglio = ~1,5k token."""
import sys
from PIL import Image, ImageDraw

out, files = sys.argv[1], sys.argv[2:]
W, H, cols = 320, 180, 4
rows = (len(files) + cols - 1) // cols
s = Image.new("RGB", (cols * W, rows * (H + 14)), "white")
d = ImageDraw.Draw(s)
for i, f in enumerate(files):
    x, y = (i % cols) * W, (i // cols) * (H + 14)
    s.paste(Image.open(f).convert("RGB").resize((W, H)), (x, y + 14))
    d.text((x + 2, y), "/".join(f.split("/")[-2:])[-40:], fill="black")
s.save(out)
