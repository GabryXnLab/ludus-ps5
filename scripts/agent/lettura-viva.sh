#!/usr/bin/env bash
# lettura-viva.sh [nome…] — compila ludus-tour su ludus-pc e legge dal gioco i personaggi nominati (tutti, se nessuno), dal mondo di
# gioco e tornandoci. Sola lettura. Una riga JSON per personaggio; inventario e dubbi in ~/.local/share/ludus/games/wuwa.
# LUDUS_GIOCO=<gioco>: un altro gioco (predefinito wuwa). --niente-build (primo argomento): usa il programma già compilato.
set -euo pipefail
. "$(dirname "$0")/local.sh"
cd "$(dirname "$0")/../.."
if [ "${1:-}" = --niente-build ]; then shift; else LUDUS_REMOTO_MIN_GB=${LUDUS_REMOTO_MIN_GB:-4} scripts/agent/remoto.sh -- cargo build --release -q -p ludus-tour; fi
ssh "$LUDUS_REMOTO_HOST" "LUDUS_GIOCO=${LUDUS_GIOCO:-wuwa} bash -s -- ${*:+$(printf '%q ' "$@")}" <<'REMOTO'
set -o pipefail
exec 9>~/.cache/ludus-ps5.lock; flock -w 1800 9 || { echo "PS5 occupata da un altro autopilota da 30 min"; exit 75; }
export LUDUS_COLLAUDO=1 LUDUS_UV=$HOME/.local/bin/uv LUDUS_GAMES=$HOME/ludus-remoto/main/games
~/.cache/ludus-remoto/target/release/ludus-tour "$LUDUS_GIOCO" "$@" 2>&1 | grep --line-buffered -vE '^\[ocr\]|RapidOCR'
REMOTO
