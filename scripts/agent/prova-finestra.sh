#!/usr/bin/env bash
# prova-finestra.sh <cartella d'uscita> <cartella dati> <passi.sh>: la finestra con mouse e tastiera veri (Xvfb 1920x1080, niente PS5).
# La cartella dati fa da XDG_DATA_HOME e le scelte ci si SALVANO: usare una copia, mai quella vera. Si parte dalla colonna su
# LUDUS_DESKTOP_GAME e LUDUS_DESKTOP_ROLE (predefiniti hsr, 1004), con l'angolo in 720,70; la vista grande si apre in 242,90.
# I passi sono comandi bash: `clic X Y [secondi]`, `shot nome`, `scrivi testo`, `rotella giu|su N`, `fuoco` (tastiera alla vista
# grande), xdotool. Esempio: clic 1108 458 4; fuoco; clic 1137 296 2; shot conferma
# Trovato così il 30/12: la conferma di «Ripristina personaggio» chiudeva il programma, e nessuna cattura ferma lo mostrava.
set -uo pipefail
[ $# -eq 3 ] || { sed -n '2,7p' "$0"; exit 2; }
root=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$1"; out=$(realpath "$1") data=$(realpath "$2") steps=$(realpath "$3")
# Da dentro desktop/: è lì che sta la versione di Rust giusta.
cd "$root/desktop" || exit 1
cargo build -q -p ludus-desktop || exit 1
n=0 app='' d=120
while [ -e "/tmp/.X11-unix/X$d" ] || [ -e "/tmp/.X$d-lock" ]; do d=$((d + 1)); done
export DISPLAY=:$d
Xvfb "$DISPLAY" -screen 0 1920x1080x24 >/dev/null 2>&1 & x=$!
trap 'kill $app $x 2>/dev/null' EXIT
sleep 1
XDG_DATA_HOME=$data LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=${LUDUS_DESKTOP_GAME:-hsr} LUDUS_DESKTOP_ROLE=${LUDUS_DESKTOP_ROLE:-1004} \
  VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo run -q -p ludus-desktop >"$out/app.log" 2>&1 & app=$!
shot() { n=$((n + 1)); ffmpeg -loglevel error -y -f x11grab -video_size 1920x1080 -i "$DISPLAY" -frames:v 1 "$out/$n-$1.png"; }
clic() { xdotool mousemove "$1" "$2"; sleep .2; xdotool click 1; sleep "${3:-1}"; }
scrivi() { xdotool type --delay 40 "$1"; sleep .5; }
rotella() { local b=5; [ "$1" = su ] && b=4; for _ in $(seq "$2"); do xdotool click $b; sleep .05; done; sleep .5; }
fuoco() { xdotool windowfocus "$(xdotool search --name Ludus | tail -1)"; sleep .5; }
for _ in $(seq 60); do xdotool search --name . >/dev/null 2>&1 && break; sleep .5; done
sleep 4
. "$steps"
kill -0 $app 2>/dev/null || { echo "KO: il programma si è chiuso"; tail -5 "$out/app.log"; exit 1; }
echo "ok: $n catture in $out"
