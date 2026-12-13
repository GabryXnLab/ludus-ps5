#!/usr/bin/env bash
# Picker di xdph per i collaudi F0.3: sceglie l'uscita headless di Ludus solo mentre esiste il file
# segnale; altrimenti è il picker normale, così la condivisione schermo del proprietario non cambia.
if [[ -e "$XDG_RUNTIME_DIR/ludus-picker" ]]; then
  echo "[SELECTION]/screen:$(cat "$XDG_RUNTIME_DIR/ludus-picker")"
else
  exec hyprland-share-picker "$@"
fi
