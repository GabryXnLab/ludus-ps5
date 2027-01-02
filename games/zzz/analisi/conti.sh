#!/bin/bash
# conti.sh sessione… : sul PC estrae segnali e suoni d'attacco (insieme), poi qui il giudice. Uscite in ~/.cache/ludus-schivata/conti/
. "$(dirname "$0")/../../../scripts/agent/local.sh"; d=$(cd "$(dirname "$0")" && pwd); O=~/.cache/ludus-schivata/conti; mkdir -p $O
scp -q $d/segnali.py $LUDUS_REMOTO_HOST:.cache/ludus-schivata/
for s in "$@"; do timeout 110 ssh $LUDUS_REMOTO_HOST "cd ~/.local/share/ludus/demos/games/zzz; export OMP_NUM_THREADS=1; (~/.local/bin/ludus sound scan ~/ludus-workspace/games/zzz/sounds/attacco_medio $s > ../zzz-analisi/suoni-$s.txt 2>&1) & nice uv run -q --no-project --with numpy --with scipy python ~/.cache/ludus-schivata/segnali.py $s >/dev/null; wait"
P=$LUDUS_REMOTO_HOST:.local/share/ludus/demos/games; scp -q $P/zzz-analisi/segnali-$s.json $P/zzz-analisi/suoni-$s.txt $O/; scp -q $P/zzz/$s/meta.json $O/meta-$s.json; scp -q $P/zzz/$s/events.jsonl $O/eventi-$s.jsonl 2>/dev/null || : > $O/eventi-$s.jsonl
uv run -q --directory $d/../../../harness python $d/giudica.py $O/$s > $O/giudizio-$s.txt; cat $O/giudizio-$s.txt; done
