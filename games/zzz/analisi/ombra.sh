#!/bin/bash
# ombra.sh nome secondi [vera] : registra con l'assistenza in ombra (o vera, solo dopo un'ombra riuscita) e si ferma da sé
. "$(dirname "$0")/../../../scripts/agent/local.sh"; n=$1; s=$2; m=--shadow; [ "${3:-}" = vera ] && m=
timeout $((s+25)) ssh $LUDUS_REMOTO_HOST "export LUDUS_COLLAUDO=1; L=~/.local/bin/ludus; R=~/.local/share/ludus/demos/games/zzz/$n; [ ! -e \$R ] || { echo esiste; exit 1; }
[ \$(df --output=avail -BG ~ | tail -1 | tr -dc 0-9) -ge $((s/60+9)) ] || { echo 'disco: meno di 9 GB'; exit 1; }
\$L assist on --rules games/zzz/triggers/${REGOLA:-dodge} $m --ttl $((s+15)) || exit 1; \$L rec \$R; for i in \$(seq $s); do sleep 1; \$L status --json | grep -q '\"owner\":\"absent\"' || { echo PROPRIETARIO; break; }; done; \$L assist off; \$L rec-stop; \$L snap /tmp/vedi/fine.png"
