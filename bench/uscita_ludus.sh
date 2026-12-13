#!/usr/bin/env bash
# Uscita headless LUDUS di Hyprland 0.55 (config Lua) per lo stream di chiaki-ng, lontana dal monitor del
# proprietario e col workspace `ludus`. Uso su ludus-pc: uscita_ludus.sh [crea|togli]
# Perché la danza dei workspace: l'uscita nuova si prende il primo workspace libero (anche l'1 del
# proprietario, dove va lo specchio) e spostare `ludus` passa il fuoco: alla fine l'1 torna su DP-1 e il
# fuoco al workspace che era attivo.
set -euo pipefail
export HYPRLAND_INSTANCE_SIGNATURE=${HYPRLAND_INSTANCE_SIGNATURE:-$(ls -t "$XDG_RUNTIME_DIR/hypr" | head -1)}
d() { hyprctl dispatch "$1" >/dev/null; }

case "${1:-crea}" in
crea)
  if hyprctl monitors | grep -q '^Monitor LUDUS '; then exit 0; fi
  attivo=$(hyprctl activeworkspace | sed -n '1s/^workspace ID \(-\?[0-9]*\) .*/\1/p')
  hyprctl output create headless LUDUS >/dev/null
  # hl.monitor non è un dispatcher: hyprctl risponde errore ma la regola si applica.
  hyprctl dispatch 'hl.monitor({ output = "LUDUS", mode = "1280x720@60", position = "10000x10000", scale = 1.0 })' >/dev/null 2>&1 || true
  preso=$(hyprctl monitors | awk '/^Monitor LUDUS /{m=1} m&&/active workspace:/{print $3; exit}')
  d 'hl.dsp.workspace.move({ workspace = "name:ludus", monitor = "LUDUS" })'
  [[ -n $preso && $preso != "$attivo" ]] && d "hl.dsp.workspace.move({ workspace = \"$preso\", monitor = \"DP-1\" })"
  d "hl.dsp.focus({ workspace = \"$attivo\" })"
  ;;
togli)
  hyprctl output remove LUDUS >/dev/null
  ;;
*) echo "uso: $0 [crea|togli]" >&2; exit 2 ;;
esac
