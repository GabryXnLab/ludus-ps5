#!/usr/bin/env bash
# chiaki_cmd di ludusd su ludus-pc: chiaki-ng (Flatpak) con la finestra sul workspace `ludus` dell'uscita
# LUDUS, non sul monitor del proprietario. Uso: chiaki_ludus.sh <argomenti di chiaki-ng>
# Perché un lanciatore: la finestra nasce sul workspace col fuoco e la config Lua di Hyprland non ha una
# regola per chiaki (il proprietario lo usa anche sul suo monitor); la si sposta appena compare e si
# rende il fuoco. Resta in primo piano nello stesso gruppo di processi: il supervisore lo chiude col gruppo.
# Configurazione propria (config-ludus, copia di quella del proprietario con disconnect_action=sleep):
# `--profile` scriverebbe current_profile nel Chiaki.conf del proprietario e cambierebbe anche il suo chiaki.
# `chiaki_ludus.sh --dormi` chiude la finestra: chiaki-ng manda la PS5 a riposo (GoToBed) e chiude lo stream.
set -u
id=io.github.streetpea.Chiaki4deck
# Flatpak sovrascrive --env=XDG_CONFIG_HOME: lo si imposta nella sandbox prima di chiaki (Command=chiaki).
app=(flatpak run --command=sh "$id" -c "export XDG_CONFIG_HOME=\$HOME/.var/app/$id/config-ludus; exec chiaki \"\$@\"" sh)
export HYPRLAND_INSTANCE_SIGNATURE=${HYPRLAND_INSTANCE_SIGNATURE:-$(ls -t "$XDG_RUNTIME_DIR/hypr" | head -1)}
case "${1:-}" in
discover | wakeup | list | --help) exec "${app[@]}" "$@" ;;
--dormi) exec hyprctl dispatch "hl.dsp.window.close({ window = \"class:$id\" })" ;;
esac

# chiaki dentro la sandbox non è nel gruppo di processi né nel cgroup del servizio (il Flatpak vive nel suo
# scope): un chiaki di Ludus rimasto terrebbe la sessione e i suoi frame farebbero sembrare su il nuovo. Si
# riconosce dall'ambiente; quello del proprietario no.
uccidi_ludus() {
  for p in $(pgrep -x chiaki); do
    tr '\0' '\n' <"/proc/$p/environ" 2>/dev/null | grep -q '^XDG_CONFIG_HOME=.*/config-ludus$' && kill -KILL "$p"
  done
}
# Specchio di sola lettura sul workspace 1 del proprietario (bench/specchio.sh): lanciato da Hyprland, non
# da qui, così sopravvive ai riavvii di chiaki; hl.exec_cmd risponde «expected a dispatcher» ma parte.
specchio() {
  pgrep -f 'bench/specchio.sh' >/dev/null && return
  hyprctl dispatch "hl.exec_cmd(\"bash $HOME/ludus-remoto/main/bench/specchio.sh\")" >/dev/null 2>&1
  local a=
  for _ in $(seq 40); do
    a=$(hyprctl clients | sed -n 's/^Window \([0-9a-f]*\) -> Ludus — PS5 (specchio):$/\1/p')
    [[ -n $a ]] && break
    sleep 0.25
  done
  [[ -n $a ]] && hyprctl dispatch "hl.dsp.window.move({ workspace = \"1\", window = \"address:0x$a\", follow = false })" >/dev/null
}
# Il fuoco non deve mai restare su LUDUS (tastiera e mouse del proprietario sparirebbero sull'uscita invisibile):
# lo riporta su DP-1 la guardia a eventi bench/fuoco_ludus.sh, anche a chiaki chiuso (prima: 30 s dal lancio).
pgrep -f 'bench/fuoco_ludus.sh' >/dev/null ||
  hyprctl dispatch "hl.exec_cmd(\"bash $HOME/ludus-remoto/main/bench/fuoco_ludus.sh\")" >/dev/null 2>&1
uccidi_ludus
"$(dirname "$(readlink -f "$0")")/uscita_ludus.sh" crea
attivo=$(hyprctl activeworkspace | sed -n '1s/^workspace ID \(-\?[0-9]*\) .*/\1/p')
"${app[@]}" "$@" &
pid=$!
trap 'uccidi_ludus; kill -KILL $pid 2>/dev/null; exit 143' TERM INT
for _ in $(seq 120); do
  if hyprctl clients | grep -q "class: $id"; then
    hyprctl dispatch "hl.dsp.window.move({ workspace = \"name:ludus\", window = \"class:$id\" })" >/dev/null
    # Dopo un riavvio `ludus` nasce qui, sul monitor col fuoco (DP-1): uscita_ludus.sh non poteva spostarlo.
    hyprctl dispatch 'hl.dsp.workspace.move({ workspace = "name:ludus", monitor = "LUDUS" })' >/dev/null
    [[ -n $attivo ]] && hyprctl dispatch "hl.dsp.focus({ workspace = \"$attivo\" })" >/dev/null
    break
  fi
  sleep 0.25
done
specchio
wait $pid
