# Icone della barra in alto della home ritagliate dalle fixture e classificate da Jev (MISURE §F2.2 «icone del fuoco»).
# uso: set -a; . .env; set +a; uv run --directory harness python ../bench/jev_icone.py ../fixtures/frames/ps5_01.png …
import os, sys, time
from ludus.agent import ICON_CLASSES, ICON_MIN_CONF, crop_zone
from ludus import decide
ZONES = {"search": [925, 22, 40, 40], "settings": [990, 22, 40, 40], "profile": [1055, 22, 45, 45]}
ok = n = 0
lat = []
for f in sys.argv[1:]:
    png = open(f, "rb").read()
    for want, z in ZONES.items():
        t = time.monotonic()
        got = decide.classify_screen(crop_zone(png, z), ICON_CLASSES, threshold=0.0,
                                     instructions="Which icon is shown in `screen`? The image is a crop of a game console menu.")
        lat.append(time.monotonic() - t); n += 1
        ok += bool(got and got[0] == want and got[1] >= ICON_MIN_CONF)
        print(f"{os.path.basename(f)} {want:9} {got} {lat[-1]:.2f}s", flush=True)
lat.sort()
print(f"giusti sopra soglia {ok}/{n}; latenza mediana {lat[len(lat)//2]:.2f}s max {lat[-1]:.2f}s")
