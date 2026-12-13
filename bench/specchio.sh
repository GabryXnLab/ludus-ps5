#!/usr/bin/env bash
# Finestra di sola lettura sull'uscita headless di chiaki-ng, per il proprietario: la si apre su un
# workspace del suo monitor e la si guarda quando vuole. È un secondo client screencopy: non tocca
# né la cattura di Ludus né l'input (il pad uinput non dipende dal fuoco). Uso: specchio.sh [uscita] [fps]
uscita=${1:-LUDUS}
fps=${2:-20}
wf-recorder -y -o "$uscita" -r "$fps" -c rawvideo -x bgr0 -m rawvideo -f /dev/stdout 2>/dev/null |
  ffplay -loglevel error -window_title "Ludus — PS5 (specchio)" -f rawvideo -pixel_format bgr0 \
    -video_size 1280x720 -framerate "$fps" -fflags nobuffer -i -
