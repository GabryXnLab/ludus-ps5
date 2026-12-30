#!/usr/bin/env bash
# deploy-finestra.sh — compila la finestra (desktop/) su ludus-pc, la installa fuori da target/ e la riavvia se era aperta.
# --solo-installa: riusa il programma già compilato. La toolchain e le librerie vengono da ~/ludus-remoto/ambiente (Nix); il
# profilo tiene le librerie al riparo dalla pulizia dello store.
set -euo pipefail
. "$(dirname "$0")/local.sh"
cd "$(dirname "$0")/../.."
LUDUS_REMOTO_MIN_GB=${LUDUS_REMOTO_MIN_GB:-4} scripts/agent/remoto.sh -- true
ssh "$LUDUS_REMOTO_HOST" "bash -l -s ${1:-}" <<'REMOTO'
set -euo pipefail
[ "${1:-}" = --solo-installa ] || bash ~/ludus-remoto/build-desktop.sh 2>&1 | grep -vE '^ *(Compiling|Downloaded|Downloading) ' | tail -40
d=~/ludus-remoto/main/desktop
lib=$(nix develop --profile ~/.local/share/ludus/finestra-ambiente "path:$HOME/ludus-remoto/ambiente" --override-input build-kit/rust-overlay github:oxalica/rust-overlay \
  --no-write-lock-file -c sh -c 'printf %s "$LD_LIBRARY_PATH"' 2>/dev/null)
[ -n "$lib" ] || { echo "ambiente senza LD_LIBRARY_PATH"; exit 1; }
bash $d/servizi/installa.sh $d/target/release/ludus-desktop ~/ludus-remoto/main/games "$lib"
REMOTO
