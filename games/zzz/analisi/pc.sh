#!/bin/bash
# pc.sh script.py args…: lo porta sul PC e lo esegue a priorità bassa, un filo
. "$(dirname "$0")/../../../scripts/agent/local.sh"
s=$1; shift; scp -q $(dirname "$0")/$s $LUDUS_REMOTO_HOST:.cache/ludus-schivata/$s
timeout 100 ssh $LUDUS_REMOTO_HOST "cd ~/.local/share/ludus/demos/games/zzz; export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1; nice -n 15 timeout 95 uv run -q --no-project --with numpy --with scipy python ~/.cache/ludus-schivata/$s $*"
