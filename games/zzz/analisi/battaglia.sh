#!/bin/bash
# battaglia.sh nome secondi : il proprietario gioca, Ludus aggiunge R1 e L1. A differenza di ombra.sh NON si ferma quando il suo controller si muove.
# Gira sul PC staccato da questa connessione: si spegne da sé alla fine, sotto 4 GB liberi, se l'assistenza cade o con `ludus assist off`. REGOLE=… per cambiare le regole, OMBRA=1 per registrarne gli scatti senza premere, SOLO=1 se il proprietario non gioca: appena muove il controller si smette.
. "$(dirname "$0")/../../../scripts/agent/local.sh"; n=$1; s=$2; T=games/zzz/triggers
R=${REGOLE:-$T/parry_gold,$T/dodge_else,$T/dodge_chain}
scp -q "$(dirname "$0")/battaglia-pc.sh" $LUDUS_REMOTO_HOST:.cache/ludus-schivata/
ssh $LUDUS_REMOTO_HOST "systemd-run --user --quiet --collect --unit=ludus-battaglia --setenv=SOLO=${SOLO:-} bash ~/.cache/ludus-schivata/battaglia-pc.sh $n $s $R ${OMBRA:+--shadow}; sleep 4; ~/.local/bin/ludus status --json; echo; tail -3 /tmp/battaglia-$n.log"
