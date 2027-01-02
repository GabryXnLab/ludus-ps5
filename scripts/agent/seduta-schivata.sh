#!/usr/bin/env bash
# seduta-schivata.sh — registra una battaglia del proprietario coi segni della barra spaziatrice (traccia D, D0.6).
# Modalità demo di ludusd: registra controller, audio, video ed eventi sullo stesso orologio e non preme niente.
#   prepara          ludusd col video fitto (riavvio del servizio, poi lo stream torna su)
#   via [minuti]     comincia: la barra segna «qui bisogna reagire»; si ferma da sola dopo i minuti dati (12)
#   via-libera [min] come `via` ma senza barra: battaglia vera, i segni si ricavano dopo dal suono e da owner.jsonl
#   stato            segni e dimensione fin qui
#   ferma            finisce, rende la barra alla finestra, conta segni e pressioni di ✕, L1 e R1, stampa la cartella
#   ripristina       ludusd torna al video leggero di sempre
# La barra passa da un bind di Hyprland creato a caldo (config in Lua): /dev/input della tastiera non è leggibile e non
# si cambiano permessi. Il segno prende l'ora quando ludusd lo riceve; il ritardo si misura con `prova`.
#   prova [n]        a stream acceso e senza il proprietario: n segni lanciati da Hyprland, ritardo di ognuno
# Il lock della PS5 lo tiene chi guida la seduta: qui non si prende, perché `via` ritorna subito.
set -euo pipefail
. "$(dirname "$0")/local.sh"
cmd=${1:-}; arg=${2:-}
case "$cmd" in prepara|via|via-libera|stato|ferma|ripristina|prova) ;; *) sed -n '2,14p' "$0"; exit 2 ;; esac
case "$arg" in *[!0-9]*) echo "«$arg»: serve un numero intero" >&2; exit 2 ;; esac
ssh -o ConnectTimeout=5 -o BatchMode=yes "$LUDUS_REMOTO_HOST" bash -s -- "$cmd" "$arg" <<'REMOTO'
set -euo pipefail
cmd=$1; arg=${2:-}
L=~/.local/bin/ludus; D=~/.cache/ludus-schivata; DEMO=~/.local/share/ludus/demos/games/zzz
VIDEO=640x360@20   # ~14 MB/s: 0,83 GB al minuto, 3-4 immagini in un lampo di 0,2 s; a 480 le tacche dei punti non si leggono
mkdir -p "$D"
export XDG_RUNTIME_DIR=/run/user/$(id -u)
HYPRLAND_INSTANCE_SIGNATURE=$(ls -t "$XDG_RUNTIME_DIR/hypr" 2>/dev/null | head -1) || true
[ -n "$HYPRLAND_INSTANCE_SIGNATURE" ] || { echo "Hyprland non è attivo"; exit 1; }
export HYPRLAND_INSTANCE_SIGNATURE
avviso() { hyprctl notify "$1" "$2" "$3" "fontsize:28 $4" >/dev/null; }
verde='rgb(33dd66)'; rosso='rgb(ff4444)'

# Gli script che girano sul PC anche quando questa ssh non c'è più.
scrivi() {
  { echo '#!/usr/bin/env bash'; declare -p XDG_RUNTIME_DIR HYPRLAND_INSTANCE_SIGNATURE D; cat <<'S'; } > "$D/segno.sh"
if ~/.local/bin/ludus demo-mark barra 2>>"$D/errori.log"; then
  hyprctl notify 5 700 'rgb(33dd66)' 'fontsize:28 segno' >/dev/null
else
  hyprctl notify 3 4000 'rgb(ff4444)' 'fontsize:28 SEGNO NON ARRIVATO' >/dev/null
fi
S
  # La fine toglie il bind per prima: se ludusd non risponde, la tastiera torna comunque com'era.
  { echo '#!/usr/bin/env bash'; declare -p XDG_RUNTIME_DIR HYPRLAND_INSTANCE_SIGNATURE D; cat <<'S'; } > "$D/fine.sh"
hyprctl binds -j | jq -e 'any(.[]; (.key|ascii_downcase)=="space" and .modmask==0)' >/dev/null && { hyprctl eval 'hl.unbind("SPACE")' >/dev/null || echo "barra NON liberata: hyprctl reload" >&2; }
~/.local/bin/ludus demo-stop || echo "demo-stop non riuscito" >&2
hyprctl dismissnotify >/dev/null
hyprctl notify 5 6000 'rgb(33dd66)' 'fontsize:28 Ludus: registrazione finita' >/dev/null
S
  chmod +x "$D/segno.sh" "$D/fine.sh"
}
barra_legata() { hyprctl binds -j | jq -e 'any(.[]; (.key|ascii_downcase)=="space" and .modmask==0)' >/dev/null; }
ultima() { ls -td "$DEMO"/schivata-*/ 2>/dev/null | head -1; }
segni() { jq -s '[.[]|select(.event.text=="demo: barra")]|length' "$1/events.jsonl"; }
in_demo() { $L status --json | jq -e '.mode=="demo"' >/dev/null; }

comincia() {
  $L status --json | jq -e '.stream=="up"' >/dev/null || { echo "lo stream non è su: ludus up"; exit 1; }
  in_demo && { echo "una demo è già in corso"; exit 1; }
  [ -n "${2:-}" ] || ! barra_legata || { echo "la barra ha già un bind: non lo tocco"; exit 1; }
  libero=$(df --output=avail -BG ~ | tail -1 | tr -dc 0-9)
  serve=$(( $1 * 17 / 20 + 9 ))   # 0,83 GB al minuto, e ne restano almeno 8 liberi
  [ "$libero" -ge "$serve" ] || { echo "solo $libero GB liberi, ne servono $serve"; exit 1; }
  scrivi
  $L demo games/zzz schivata
  # Da qui in poi ogni errore deve rendere la barra e chiudere la demo.
  trap '"$D/fine.sh"' ERR
  [ -z "${2:-}" ] || return 0
  hyprctl eval "hl.bind(\"SPACE\", hl.dsp.exec_cmd(\"$D/segno.sh\"))" | grep -qx ok
  barra_legata
}

case "$cmd" in
  prepara)
    systemctl --user set-environment LUDUS_REC_VIDEO=$VIDEO
    systemctl --user restart ludusd
    for _ in $(seq 30); do $L status >/dev/null 2>&1 && break; sleep 1; done
    LUDUS_COLLAUDO=1 timeout 150 $L up
    # `up` ritorna subito: si aspetta lo stream, altrimenti `via` e `snap` falliscono.
    for _ in $(seq 120); do $L status --json | jq -e '.stream=="up"' >/dev/null && break; sleep 0.5; done
    $L status; $L status --json | jq -e '.stream=="up"' >/dev/null || { echo "lo stream non è tornato in 60 s"; exit 1; } ;;
  ripristina)
    systemctl --user unset-environment LUDUS_REC_VIDEO
    systemctl --user restart ludusd; sleep 3; $L status ;;
  via|via-libera)
    min=${arg:-12}
    if [ "$cmd" = via ]; then comincia "$min"; testo="barra spaziatrice quando bisogna reagire"; else comincia "$min" libera; testo="combatti normalmente, niente barra"; fi
    systemctl --user stop ludus-schivata-fine.timer 2>/dev/null || true
    systemd-run --user --quiet --unit=ludus-schivata-fine --on-active="${min}m" "$D/fine.sh"
    avviso 1 $((min * 60000)) "$verde" "Ludus REGISTRA: $testo"
    trap - ERR
    echo "registra in $(ultima) · si ferma da sola fra $min min" ;;
  stato)
    d=$(ultima); [ -n "$d" ] || { echo "nessuna registrazione"; exit 1; }
    in_demo && echo "in corso (il conto dei segni su disco è in ritardo: la conferma è l’avviso a schermo)" || echo "ferma"
    echo "$d · segni $(segni "$d") · $(du -sh "$d" | cut -f1)" ;;
  ferma)
    systemctl --user stop ludus-schivata-fine.timer 2>/dev/null || true
    if in_demo; then "$D/fine.sh"; else echo "già ferma"; fi
    barra_legata && { echo "ATTENZIONE: la barra è ancora legata"; exit 1; }
    d=$(ultima); [ -n "$d" ] || { echo "nessuna registrazione"; exit 1; }
    # bit di `buttons` nell'ordine di Button::ALL: 1 ✕, 16 L1, 32 R1. Il tasto della schivata lo dicono questi numeri.
    tasti=$(jq -rs 'def n(b): [.[]|(.buttons/b|floor)%2==1] as $p | [range(1;$p|length)|select($p[.] and ($p[.-1]|not))]|length;
      "✕ \(n(1)) · L1 \(n(16)) · R1 \(n(32))"' "$d/owner.jsonl")
    echo "$d · segni $(segni "$d") · pressioni $tasti · $(du -sh "$d" | cut -f1)"
    [ ! -s "$D/errori.log" ] || { echo "segni non arrivati:"; tail -3 "$D/errori.log"; } ;;
  prova)
    n=${arg:-20}; : > "$D/errori.log"
    comincia 1
    d=$(ultima)
    # date e l'evento stanno su orologi diversi: si confronta l'arrivo della riga di evento, che chiude anche il giro.
    $L events > "$D/eventi.log" & ev=$!
    sleep 1
    for i in $(seq "$n"); do
      prima=$(grep -c 'demo: barra' "$D/eventi.log" || true)
      t0=$(date +%s%N)
      hyprctl dispatch "hl.dsp.exec_cmd(\"$D/segno.sh\")" >/dev/null
      for _ in $(seq 400); do [ "$(grep -c 'demo: barra' "$D/eventi.log" || true)" -gt "$prima" ] && break; sleep 0.005; done
      echo $(( ($(date +%s%N) - t0) / 1000000 ))
      sleep 0.3
    done | sort -n | awk '{a[NR]=$1} END {print NR" segni, ritardo ms: p50 "a[int((NR+1)/2)]", massimo "a[NR]}'
    kill "$ev" 2>/dev/null || true
    trap - ERR
    "$D/fine.sh"
    barra_legata && { echo "ATTENZIONE: la barra è ancora legata"; exit 1; }
    echo "$d · segni registrati $(segni "$d") su $n" ;;
esac
REMOTO
