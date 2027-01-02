#!/usr/bin/env bash
# installa.sh — installa per l'utente il servizio che impara le schivate (handoff/traccia-d/IMPARA.md, I4). Si rilancia per aggiornare.
# Senza ~/.config/ludus/clips.json (la raccolta di ludusd) il servizio gira a vuoto. Togliere: systemctl --user disable --now ludus-impara.timer
set -euo pipefail
qui=$(cd "$(dirname "$0")" && pwd)
dest=$HOME/.local/share/ludus/impara
unita=$HOME/.config/systemd/user
mkdir -p "$dest/ludus" "$dest/games" "$unita"
cp "$qui"/../src/ludus/*.py "$dest/ludus/"
for g in "$qui"/../../games/*/dodge.json; do
  gioco=$(basename "$(dirname "$g")")
  mkdir -p "$dest/games/$gioco"
  cp "$g" "$dest/games/$gioco/"
done
install -m644 "$qui"/ludus-impara.service "$qui"/ludus-impara.timer "$unita/"
systemctl --user daemon-reload
systemctl --user enable -q --now ludus-impara.timer
echo "installato in $dest"
