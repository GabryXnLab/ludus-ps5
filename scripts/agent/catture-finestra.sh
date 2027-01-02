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
s hsr-classifica "${hsr[@]}" LUDUS_DESKTOP_TAB=3
s hsr-classifica-migliori "${hsr[@]}" LUDUS_DESKTOP_TAB=3 LUDUS_DESKTOP_RANK_WHICH=all LUDUS_DESKTOP_RANK_BY=luck LUDUS_DESKTOP_RANK_BEST=1 --larghezza 1920 --altezza 1080 --chiaro
s hsr-non-letti "${hsr[@]}" LUDUS_DESKTOP_ROLE=8005 LUDUS_DESKTOP_ROLE_SORT=luck --chiaro
s wuwa-bozza "${wuwa[@]}" LUDUS_DESKTOP_ROLE=1402 LUDUS_DESKTOP_DRAFT=1
s wuwa-alto "${wuwa[@]}" LUDUS_DESKTOP_ROLE=1205 --chiaro --altezza 2700
s wuwa-nessuno "${wuwa[@]}" --chiaro
s wuwa-farm "${wuwa[@]}" LUDUS_DESKTOP_TAB=1 --altezza 2700
s wuwa-classifica "${wuwa[@]}" LUDUS_DESKTOP_TAB=3 LUDUS_DESKTOP_RANK_BY=score
s zzz "${zzz[@]}" LUDUS_DESKTOP_ROLE=1021 --altezza 2700
s zzz-bozza "${zzz[@]}" LUDUS_DESKTOP_ROLE=1021 LUDUS_DESKTOP_DRAFT=1
s colonna-zzz LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=zzz LUDUS_DESKTOP_ROLE=1021 --larghezza 480 --altezza 2700
s colonna-hsr LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=hsr LUDUS_DESKTOP_ROLE=1004 --larghezza 480 --altezza 940
s colonna-hsr-alta LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=hsr LUDUS_DESKTOP_ROLE=1004 LUDUS_DESKTOP_MODE=1 LUDUS_DESKTOP_DRAFT=1 --larghezza 480 --altezza 2700
s colonna-hsr-classifica LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=hsr LUDUS_DESKTOP_TAB=1 LUDUS_DESKTOP_RANK_WHICH=all LUDUS_DESKTOP_RANK_BY=luck LUDUS_DESKTOP_RANK_BEST=1 --larghezza 480 --altezza 1200
s colonna-wuwa-alta LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=wuwa LUDUS_DESKTOP_ROLE=1402 --larghezza 480 --altezza 2700 --chiaro
s colonna-wuwa LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=wuwa --larghezza 480 --altezza 940 --chiaro
s colonna-wuwa-classifica LUDUS_DESKTOP_WINDOW=open LUDUS_DESKTOP_GAME=wuwa LUDUS_DESKTOP_TAB=1 --larghezza 480 --altezza 1200 --chiaro
s demo "${studio[@]}" LUDUS_DESKTOP_DEMO=1 LUDUS_DESKTOP_ROLE=r0 LUDUS_DESKTOP_DRAFT=1
# «Impostazioni», «Limiti» e «Migliora» coi tre stati delle risorse (wuwa: gli altri giochi ne hanno solo due), coi dati finti: la cartella dati non serve.
stretta=(LUDUS_DESKTOP_DEMO=1 LUDUS_DESKTOP_WINDOW=open --larghezza 480) grande=(LUDUS_DESKTOP_DEMO=1 "${studio[@]}")
s imp-stretta "${stretta[@]}" LUDUS_DESKTOP_TAB=impostazioni --altezza 1400
s imp-stretta-avanzate "${stretta[@]}" LUDUS_DESKTOP_TAB=impostazioni LUDUS_DESKTOP_ADVANCED=1 --altezza 4600 --chiaro
s imp-studio "${grande[@]}" LUDUS_DESKTOP_TAB=impostazioni --chiaro
s imp-studio-avanzate "${grande[@]}" LUDUS_DESKTOP_TAB=impostazioni LUDUS_DESKTOP_ADVANCED=1 --altezza 4000
s imp-studio-ricerca "${grande[@]}" LUDUS_DESKTOP_TAB=impostazioni LUDUS_DESKTOP_SEARCH=energia
s lim-stretta "${stretta[@]}" LUDUS_DESKTOP_TAB=limiti LUDUS_DESKTOP_CAPS=1 LUDUS_DESKTOP_GAME=wuwa --altezza 2400
s lim-stretta-chiaro "${stretta[@]}" LUDUS_DESKTOP_TAB=limiti LUDUS_DESKTOP_CAPS=1 LUDUS_DESKTOP_GAME=wuwa --altezza 2400 --chiaro
s lim-studio "${grande[@]}" LUDUS_DESKTOP_TAB=limiti LUDUS_DESKTOP_CAPS=1 LUDUS_DESKTOP_GAME=wuwa --altezza 1800
s lim-studio-chiaro "${grande[@]}" LUDUS_DESKTOP_TAB=limiti LUDUS_DESKTOP_CAPS=1 LUDUS_DESKTOP_GAME=wuwa --altezza 1800 --chiaro
s migliora-stretta "${stretta[@]}" LUDUS_DESKTOP_ROLE=r0 LUDUS_DESKTOP_IMPROVE=prima LUDUS_DESKTOP_CAPS=1 LUDUS_DESKTOP_GAME=wuwa --altezza 1800
s migliora-studio "${grande[@]}" LUDUS_DESKTOP_ROLE=r0 LUDUS_DESKTOP_IMPROVE=prima LUDUS_DESKTOP_CAPS=1 LUDUS_DESKTOP_GAME=wuwa --altezza 1500 --chiaro
s corsa-stretta "${stretta[@]}" LUDUS_DESKTOP_ROLE=r0 LUDUS_DESKTOP_IMPROVE=durante LUDUS_DESKTOP_CAPS=1 LUDUS_DESKTOP_GAME=wuwa --altezza 1400 --chiaro
wait
