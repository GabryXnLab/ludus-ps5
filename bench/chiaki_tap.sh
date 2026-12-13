#!/usr/bin/env bash
# chiaki_cmd di ludusd su ludus-pc con chiaki-tap (bridge/chiaki-tap): chiaki-ng nativo dal flake, i frame vanno
# a ludusd su una FIFO (LUDUS_SENSE=cmd, LUDUS_SENSE_CMD="cat $XDG_RUNTIME_DIR/chiaki-tap.bgrx"), quindi
# niente uscita headless LUDUS, niente wf-recorder né specchio: la finestra sta sul workspace `ludus` del
# monitor vero e il proprietario la guarda passando a quel workspace. Il passo precedente è chiaki_ludus.sh.
# Uso: chiaki_tap.sh <argomenti di chiaki-ng> | chiaki_tap.sh --dormi
# Binario: ~/.local/share/ludus/chiaki-tap/bin/chiaki, link (radice del GC) da
#   nix build path:<repo>#chiaki-tap --out-link ~/.local/share/ludus/chiaki-tap
set -u
bin=$HOME/.local/share/ludus/chiaki-tap/bin/chiaki
# Stessa configurazione del lanciatore Flatpak (config-ludus, disconnect_action=sleep), non quella del proprietario.
export XDG_CONFIG_HOME=$HOME/.var/app/io.github.streetpea.Chiaki4deck/config-ludus
export CHIAKI_TAP_AUDIO=$XDG_RUNTIME_DIR/chiaki-tap.pcm  # DB.9: LUDUS_AUDIO=cmd, LUDUS_AUDIO_CMD="exec cat …/chiaki-tap.pcm"
export CHIAKI_TAP=$XDG_RUNTIME_DIR/chiaki-tap.bgrx CHIAKI_TAP_SIZE=${CHIAKI_TAP_SIZE:-1280x720} CHIAKI_TAP_FPS=${CHIAKI_TAP_FPS:-30}
export HYPRLAND_INSTANCE_SIGNATURE=${HYPRLAND_INSTANCE_SIGNATURE:-$(ls -t "$XDG_RUNTIME_DIR/hypr" | head -1)}
cls=chiaki-ng
case "${1:-}" in
discover | wakeup | list | --help) exec "$bin" "$@" ;;
--dormi) exec hyprctl dispatch "hl.dsp.window.close({ window = \"class:$cls\" })" ;;
esac

# Un chiaki di Ludus rimasto terrebbe la sessione della PS5: lo si riconosce da CHIAKI_TAP nell'ambiente
# (il binario avvolto da wrapQtApps si chiama .chiaki-wrapped); quello del proprietario (Flatpak) no.
uccidi_ludus() {
  for p in $(pgrep -f 'chiaki-wrapped|/bin/chiaki'); do
    tr '\0' '\n' <"/proc/$p/environ" 2>/dev/null | grep -q '^CHIAKI_TAP=' && kill -KILL "$p"
  done
}
uccidi_ludus
attivo=$(hyprctl activeworkspace | sed -n '1s/^workspace ID \(-\?[0-9]*\) .*/\1/p')
"$bin" "$@" &
pid=$!
trap 'uccidi_ludus; kill -KILL $pid 2>/dev/null; exit 143' TERM INT
for _ in $(seq 120); do
  if hyprctl clients | grep -q "class: $cls"; then
    hyprctl dispatch "hl.dsp.window.move({ workspace = \"name:ludus\", window = \"class:$cls\", follow = false })" >/dev/null
    [[ -n $attivo ]] && hyprctl dispatch "hl.dsp.focus({ workspace = \"$attivo\" })" >/dev/null
    break
  fi
  sleep 0.25
done
wait $pid
