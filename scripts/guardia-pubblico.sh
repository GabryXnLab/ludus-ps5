#!/usr/bin/env bash
# Guardia «i file tracciati sono pubblici»: lo scanner dello specchio di build-kit sull'albero pubblico di HEAD (HEAD meno i
# percorsi di .github/public-sync/exclude), con i modelli personali se PUBLIC_SYNC_PATTERNS_FILE è impostata (il file si
# passa come argomento e non si legge qui). Stampa solo file, riga e id; esce 0 se pulito, 1 se trova, 2 senza build-kit.
set -euo pipefail
cd "$(dirname "$0")/.."
kit=${BUILD_KIT_DIR:-$HOME/repos/build-kit}/public-sync
[ -r "$kit/sync.py" ] || { echo "guardia-pubblico: manca $kit/sync.py (imposta BUILD_KIT_DIR)" >&2; exit 2; }
extra=()
[ -n "${PUBLIC_SYNC_PATTERNS_FILE:-}" ] && extra=(--extra-patterns "$PUBLIC_SYNC_PATTERNS_FILE")
tree=$(python3 - "$kit" <<'PY'
import sys
sys.path.insert(0, sys.argv[1])
import sync
print(sync.write_tree(sync.public_part(sync.ls_tree("HEAD"), sync.load_excludes())))
PY
)
python3 "$kit/sync.py" scan "$tree" "${extra[@]}"
