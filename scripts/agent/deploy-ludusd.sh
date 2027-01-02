#!/usr/bin/env bash
# deploy-ludusd.sh — compila ludusd e ludus (release) su ludus-pc con remoto.sh, li installa in ~/.local/bin (copia precedente
# in ludusd.prec) e riavvia il servizio utente. Con --su porta anche su lo stream e attende la schermata PS5. Un solo comando invece di build+cp+restart a mano (4 volte nella 9be72b34).
set -euo pipefail
. "$(dirname "$0")/local.sh"
cd "$(dirname "$0")/../.."
t=$(scripts/agent/remoto.sh --target)
LUDUS_REMOTO_SOLO=1 timeout 1700 scripts/agent/remoto.sh -- cargo build --release -q -p ludusd 2>&1 | tail -3
ssh "$LUDUS_REMOTO_HOST" 'exec 9>~/.cache/ludus-ps5.lock; flock -w 1800 9 || { echo "PS5 occupata da un altro autopilota da 30 min"; exit 75; }; cp ~/.local/bin/ludus ~/.local/bin/ludus.prec && cp ~/'"$t"'/release/ludus ~/.local/bin/ludus.new && mv ~/.local/bin/ludus.new ~/.local/bin/ludus && cp ~/.local/bin/ludusd ~/.local/bin/ludusd.prec && cp ~/'"$t"'/release/ludusd ~/.local/bin/ludusd.new && mv ~/.local/bin/ludusd.new ~/.local/bin/ludusd && systemctl --user restart ludusd && sleep 8 && systemctl --user is-active ludusd && journalctl --user -u ludusd --since "-15s" | tail -4'
ssh "$LUDUS_REMOTO_HOST" "cmp ~/$t/release/ludusd ~/.local/bin/ludusd && cmp ~/$t/release/ludus ~/.local/bin/ludus && md5sum ~/.local/bin/ludusd"
# Attende che il demone risponda e stampa lo stato: evita i cicli di sleep/ssh a mano dopo il riavvio.
ssh "$LUDUS_REMOTO_HOST" 'for i in $(seq 30); do ~/.local/bin/ludus status 2>/dev/null && exit 0; sleep 2; done; echo "ludusd non risponde dopo 60 s"; exit 1'
# --su: dopo il riavvio ludusd è a riposo; porta su lo stream (LUDUS_COLLAUDO=1, PS5 vera) e attende la schermata PS5.
if [ "${1:-}" = "--su" ]; then
  ssh "$LUDUS_REMOTO_HOST" 'exec 9>~/.cache/ludus-ps5.lock; flock -w 1800 9 || { echo "PS5 occupata da un altro autopilota da 30 min"; exit 75; }; LUDUS_COLLAUDO=1 timeout 150 ~/.local/bin/ludus up >/dev/null; for i in $(seq 40); do s=$(~/.local/bin/ludus status); case "$s" in *"stream Up"*schermata\ ps5*) echo "$s" | cut -c1-120; exit 0;; esac; sleep 3; done; echo "stream non su dopo 120 s"; exit 1'
fi
