#!/usr/bin/env bash
# Collaudo a schermo in un solo turno: vedi.sh "<tasti>" [cartella]  (es. "UP:200 UP:200 O:200").
# Esegue gli input su ludus-pc con 1.5 s fra l'uno e l'altro, fa uno snap dopo ognuno e scrive UN foglio
# di miniature (cartella/foglio.png, ~1,5k token) da leggere con una sola Read. Senza tasti: solo lo snap.
# Esiste perché le sessioni 7c476487/b761b592 lo riscrivevano a mano e guardavano 13 immagini una per turno.
set -euo pipefail
. "$(dirname "$0")/local.sh"
keys=${1:-}; out=${2:-${CLAUDE_JOB_DIR:-/tmp}/vedi}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
rm -rf "$out"; mkdir -p "$out"
ssh -o ConnectTimeout=5 "$LUDUS_REMOTO_HOST" "exec 9>~/.cache/ludus-ps5.lock; flock -w 1800 9 || { echo \"PS5 occupata da un altro autopilota da 30 min\"; exit 75; }; export LUDUS_COLLAUDO=1; L=~/.local/bin/ludus; D=/tmp/vedi; rm -rf \$D; mkdir -p \$D
  \$L snap \$D/p00.png >/dev/null; i=1
  for k in $keys; do
    # ludusd rifiuta ogni X senza il frame di uno snap appena fatto e un expect (guard.rs): prima si scartava l'errore.
    case \$k in X|X:*) f=\$(\$L snap \$D/look.png); \$L act \$k --look \$f --expect 'collaudo vedi.sh' >/dev/null || echo \"rifiutato: \$k\";;
      *) \$L act \$k >/dev/null || echo \"rifiutato: \$k\";; esac; sleep 1.5; \$L snap \$D/p\$(printf %02d \$i).png >/dev/null; i=\$((i+1)); done"
scp -q "$LUDUS_REMOTO_HOST:/tmp/vedi/p*.png" "$out"/
python3 "$here/fogli.py" "$out/foglio.png" "$out"/p*.png
echo "$out/foglio.png (p00 = prima degli input; tasti: ${keys:-nessuno})"
