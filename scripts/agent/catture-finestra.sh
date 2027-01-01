#!/usr/bin/env bash
# catture-finestra.sh <cartella d'uscita> <cartella dati> [stato…]: catture della finestra (Xvfb, niente PS5), tre alla volta.
# LUDUS_CATTURA_ATTESA = secondi per caricare (12; con migliaia di pezzi in debug ne servono di più). La cartella dati fa da XDG_DATA_HOME: ludus/games/<gioco>/ con catalogo, icone e inventario; mai quella vera, che si potrebbe
# cambiare. Serve Kosmos in ~/repos/kosmos. Personaggi: 1222 e 1004 (hsr), 1205 e 1402 (wuwa),
# 1021 (zzz: le due fonti non concordano sul set).
set -uo pipefail
[ $# -ge 2 ] || { sed -n '2,5p' "$0"; exit 2; }
root=$(cd "$(dirname "$0")/../.." && pwd)
out=$1 data=$2; shift 2
want="$*"
mkdir -p "$out"
s() {
  local name=$1; shift
  [ -z "$want" ] || [[ " $want " == *" $name "* ]] || return 0
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
  timeout 280 ~/repos/kosmos/scripts/scatta.sh --app "$root/desktop:ludus-desktop" --attesa "${LUDUS_CATTURA_ATTESA:-12}" "XDG_DATA_HOME=$data" "$@" -o "$out/$name.png" 2>&1 | tail -12 &
}
studio=(LUDUS_DESKTOP_WINDOW=studio)
hsr=("${studio[@]}" LUDUS_DESKTOP_GAME=hsr) wuwa=("${studio[@]}" LUDUS_DESKTOP_GAME=wuwa) zzz=("${studio[@]}" LUDUS_DESKTOP_GAME=zzz)
s hsr "${hsr[@]}" LUDUS_DESKTOP_ROLE=1222
s hsr-bozza "${hsr[@]}" LUDUS_DESKTOP_ROLE=1004 LUDUS_DESKTOP_DRAFT=1 --larghezza 1920 --altezza 1080
s hsr-alto "${hsr[@]}" LUDUS_DESKTOP_ROLE=1222 LUDUS_DESKTOP_DRAFT=1 --altezza 2700
s hsr-modo "${hsr[@]}" LUDUS_DESKTOP_ROLE=1004 LUDUS_DESKTOP_MODE=1 --chiaro
s hsr-farm "${hsr[@]}" LUDUS_DESKTOP_TAB=1
s wuwa-bozza "${wuwa[@]}" LUDUS_DESKTOP_ROLE=1402 LUDUS_DESKTOP_DRAFT=1
s wuwa-alto "${wuwa[@]}" LUDUS_DESKTOP_ROLE=1205 --chiaro --altezza 2700
s wuwa-nessuno "${wuwa[@]}" --chiaro
s zzz "${zzz[@]}" LUDUS_DESKTOP_ROLE=1021 --altezza 2700
s zzz-bozza "${zzz[@]}" LUDUS_DESKTOP_ROLE=1021 LUDUS_DESKTOP_DRAFT=1
s colonna-zzz LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=zzz LUDUS_DESKTOP_ROLE=1021 --larghezza 480 --altezza 2700
s colonna-hsr LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=hsr LUDUS_DESKTOP_ROLE=1004 --larghezza 480 --altezza 940
s colonna-hsr-alta LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=hsr LUDUS_DESKTOP_ROLE=1004 LUDUS_DESKTOP_MODE=1 LUDUS_DESKTOP_DRAFT=1 --larghezza 480 --altezza 2700
s colonna-wuwa-alta LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=wuwa LUDUS_DESKTOP_ROLE=1402 --larghezza 480 --altezza 2700 --chiaro
s colonna-wuwa LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=wuwa --larghezza 480 --altezza 940 --chiaro
s demo "${studio[@]}" LUDUS_DESKTOP_DEMO=1 LUDUS_DESKTOP_ROLE=r0 LUDUS_DESKTOP_DRAFT=1
wait
