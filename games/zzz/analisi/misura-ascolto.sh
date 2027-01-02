#!/bin/bash
# misura-ascolto.sh [secondi a blocco, 100] : costo della raccolta (I1, I3) in ludusd, con e senza, stessa scena. Circa 10 minuti di console, quattro riavvii di ludusd più uno per tornare com'era.
# Prima: console ceduta per iscritto, allenamento con Ambusher già cominciato e personaggio fermo, interruttori spenti, niente compilazioni sul PC. Non preme niente in gioco; se il proprietario muove il controller si ferma e rimette ludusd com'era.
. "$(dirname "$0")/../../../scripts/agent/local.sh"; d=$(cd "$(dirname "$0")" && pwd); O=~/.cache/ludus-impara/misura-ascolto; H=$LUDUS_REMOTO_HOST; mkdir -p "$O"
[ "${CONSOLE_CEDUTA:-}" = 1 ] || { echo "CONSOLE_CEDUTA=1 solo dopo il messaggio dell'orchestratrice"; exit 1; }
ssh "$H" mkdir -p .cache/ludus-impara && scp -q "$d/misura-ascolto-pc.sh" "$H:.cache/ludus-impara/" || exit 1
ssh "$H" "systemd-run --user --quiet --collect --unit=ludus-misura bash ~/.cache/ludus-impara/misura-ascolto-pc.sh ${1:-100}" || exit 1
while sleep 15; do ssh -o ConnectTimeout=10 "$H" 'systemctl --user is-active -q ludus-misura'; r=$?; [ $r = 0 ] || [ $r = 255 ] || break; done   # 255 = rete caduta, non misura finita
rm -f "$O"/{eventi-*.jsonl,blocco-*.png,misura.log}; scp -q "$H:.cache/ludus-impara/misura/{misura.log,eventi-*.jsonl,blocco-*.png}" "$O/"; uv run -q --directory "$d/../../../harness" python "$d/misura_ascolto.py" "$O"
