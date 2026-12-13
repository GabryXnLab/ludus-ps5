#!/usr/bin/env bash
# Guardia del fuoco su ludus-pc: l'uscita LUDUS è invisibile e non confina con DP-1, quindi se il fuoco ci finisce
# (chiaki che si apre, va a schermo intero o si chiude lì) tastiera e mouse del proprietario spariscono
# (2026-11-01, due volte). A ogni evento `focusedmon>>LUDUS` di Hyprland il fuoco torna su DP-1, cursore compreso.
# A eventi e non a polling: da ferma è un socat bloccato in lettura. Lanciata da Hyprland (chiaki_ludus.sh),
# non da ludusd, così sopravvive ai suoi riavvii; una sola istanza.
set -u
export HYPRLAND_INSTANCE_SIGNATURE=${HYPRLAND_INSTANCE_SIGNATURE:-$(ls -t "$XDG_RUNTIME_DIR/hypr" | head -1)}
riporta() { hyprctl dispatch 'hl.dsp.focus({ monitor = "DP-1" })' >/dev/null; }
hyprctl monitors | grep -A20 '^Monitor LUDUS ' | grep -m1 'focused:' | grep -q yes && riporta
socat -U - "UNIX-CONNECT:$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/.socket2.sock" | while IFS= read -r e; do
  [[ $e == 'focusedmon>>LUDUS,'* ]] && riporta
done
