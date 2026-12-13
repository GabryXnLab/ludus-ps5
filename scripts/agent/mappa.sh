#!/usr/bin/env bash
# mappa.sh — profilo dei simboli di un file o di una cartella con file:riga, al posto di sed -n a tentoni.
#   scripts/agent/mappa.sh crates/ludus-sense/src/cascade.rs      # fn/struct/enum/impl/const/test di un file
#   scripts/agent/mappa.sh crates/ludus-sense harness/src/ludus   # più percorsi (Rust e Python)
#   scripts/agent/mappa.sh -s Cascade crates/                      # solo i simboli che contengono «Cascade»
# Poi si legge solo la finestra che serve: sed -n <riga>,<riga+40>p <file>.
set -uo pipefail
filtro=''
[ "${1:-}" = -s ] && { filtro=${2:?uso: mappa.sh -s <testo> <percorso>…}; shift 2; }
[ $# -gt 0 ] || { sed -n '2,5p' "$0" | sed 's/^# \?//'; exit 2; }
rs='^\s*(pub(\([a-z]+\))? )?(async )?(unsafe )?(fn|struct|enum|trait|impl|const|static|type|mod) '
py='^\s*(async )?(def|class) |^[A-Z_]{3,} ='
out=$(rg -n --no-heading -g '*.rs' -g '*.py' -g '*.sh' -e "$rs" -e "$py" "$@" 2>/dev/null | cut -c1-150)
[ -n "$filtro" ] && out=$(grep -F -- "$filtro" <<<"$out")
printf '%s\n' "$out"
