#!/usr/bin/env bash
# installa.sh <programma> <cartella games> <percorso delle librerie> — installa la finestra per l'utente, fuori da
# `target/` (che le pulizie del disco cancellano), con i servizi che la aprono insieme allo stream. Si rilancia per aggiornare.
set -euo pipefail
programma=$1 games=$2 librerie=$3
qui=$(cd "$(dirname "$0")" && pwd)
dest=$HOME/.local/share/ludus/finestra
unita=$HOME/.config/systemd/user
# Il PATH di un servizio utente non ha ~/.local/bin: senza `uv` «Leggi dal gioco» non avvia l'OCR.
uv=$(PATH="$HOME/.local/bin:$PATH" command -v uv)
mkdir -p "$dest/games" "$unita"
install -m755 "$programma" "$dest/ludus-desktop.nuovo"
mv "$dest/ludus-desktop.nuovo" "$dest/ludus-desktop"
cp -r "$games/." "$dest/games/"
install -m644 "$qui/guardia_stream.py" "$dest/"
# Solo per la finestra: esportata nella sessione, la variabile cambierebbe le librerie di ogni altro programma.
printf '#!/bin/sh\nexport LUDUS_GAMES=%q LD_LIBRARY_PATH=%q LUDUS_UV=%q\nexec %q "$@"\n' "$dest/games" "$librerie" "$uv" "$dest/ludus-desktop" >"$dest/avvia"
chmod 755 "$dest/avvia"
install -m644 "$qui"/*.service "$unita/"
systemctl --user daemon-reload
systemctl --user enable -q ludus-finestra-guardia.service
systemctl --user restart ludus-finestra-guardia.service
# La guardia agisce solo quando lo stream compare: una finestra già aperta va riavviata qui per prendere il programma nuovo.
systemctl --user try-restart ludus-finestra.service
echo "installata in $dest"
