#!/usr/bin/env bash
# mattino.sh — alle 08:10 (timer utente ludus-mattino su dev-server): riaccende ludus-pc col WoL dal router e,
# se l'autopilota di Ludus non gira, lo rilancia sulla fase in corso.
# Perché: dalle 01:00 alle 08:00 i router sono spenti (presa Shelly) e alle 00:50 ludus-pc si spegne da solo
# (ludus-notte in /etc/nixos); di notte l'autopilota può essersi fermato. Voluto dal proprietario il 2026-10-31.
# Dal timer il PATH è quello di systemd, e .bashrc esce subito se non interattivo: claude & co. si aggiungono qui.
# Un .claude/autopilota.stop vale come «fermo per scelta»: si rispetta e non si rilancia.
set -u
. "$(dirname "$0")/local.sh"
export PATH="$HOME/.npm-global/bin:$HOME/.local/bin:$HOME/.cargo/bin:$PATH"
cd "$HOME/repos/ludus" || exit 1
log() { echo "$(date '+%F %T') mattino: $*"; }

t0=$(date +%s)
for i in 1 2 3 4 5 6; do
  "$LUDUS_SVEGLIA" wake && break
  log "ludus-pc non si sveglia (tentativo $i/6), riprovo fra 5 minuti"
  sleep 300
done

# Misura di F1.2 (da PC spento a ludusd attivo): si legge nel journal di ludus-mattino.
for i in $(seq 60); do
  if timeout 8 ssh "$LUDUS_REMOTO_HOST" 'systemctl --user is-active -q ludusd' 2>/dev/null; then
    log "F1.2: ludusd attivo su ludus-pc $(( $(date +%s) - t0 )) s dopo il primo WoL"
    break
  fi
  [ "$i" = 60 ] && log "F1.2: ludusd non attivo su ludus-pc dopo $(( $(date +%s) - t0 )) s"
  sleep 5
done

if [ -e .claude/autopilota.stop ]; then
  log "c'è .claude/autopilota.stop: l'autopilota resta fermo"
  exit 0
fi
if tmux -L claude has-session -t autopilota-ludus 2>/dev/null; then
  log "autopilota già in corso"
  exit 0
fi
# La fase in corso è l'ultima con un PROSSIMO.md che non dice «STATO: fatto».
fase=$(for d in $(ls -d handoff/fase-* 2>/dev/null | sort -V); do
  [ "$(head -1 "$d/PROSSIMO.md" 2>/dev/null)" = "STATO: fatto" ] || echo "$d"
done | tail -1)
[ -n "$fase" ] || { log "nessuna fase in corso in handoff/: non rilancio"; exit 0; }
tmux -L claude new -d -s autopilota-ludus -c "$HOME/repos/ludus" "scripts/agent/autopilota.sh $fase --tutte-le-fasi"
log "autopilota rilanciato su $fase"
