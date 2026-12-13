#!/usr/bin/env bash
# Hook SessionStart: lo stato del repo in poche righe, al posto di git status + ls + indici a mano.
in="$(cat 2>/dev/null)"
cd "${CLAUDE_PROJECT_DIR:-$(dirname "${BASH_SOURCE[0]}")/../..}" || exit 0
echo "## Stato del repo all'avvio (scripts/agent/session-brief.sh)"
echo "ramo: $(git status -sb | head -1 | sed 's/^## //')"
dirty=$(git status --porcelain --ignore-submodules | wc -l)
[ "$dirty" -gt 0 ] && { echo "file modificati: $dirty"; git status --porcelain --ignore-submodules | head -8 | sed 's/^/  /'; }
wt=$(git worktree list | tail -n +2)
[ -n "$wt" ] && { echo "worktree aperte (altri agenti?):"; echo "$wt" | awk '{print "  " $1 " " $3}'; }
for r in handoff/*/README.md; do
  [ -e "$r" ] || continue
  [ -z "$h" ] && { echo "handoff attivi:"; h=1; }
  st=$(grep -m1 -E '^\*\*Stato' "$r" | sed 's/\*\*//g' | cut -c1-140)
  # voci aperte di handoff/<x>/voci.json (Iris: 05a9dbda, controlli ripetuti per sapere cosa resta)
  n=$(jq '[.[]|select(.passes==false)]|length' "${r%README.md}voci.json" 2>/dev/null)
  echo "  ${r%/README.md} — ${st:-vedi README}${n:+ — voci aperte: $n}"
done
# Altre sessioni dello stesso progetto attive da poco: evita di dedurlo grep-ando i transcript.
pd="$HOME/.claude/projects/$(pwd | tr / -)"
act=$(find "$pd" -maxdepth 1 -name '*.jsonl' -mmin -10 2>/dev/null | xargs -r -n1 basename 2>/dev/null | cut -c1-8 | tr '\n' ' ')
[ -n "$act" ] && echo "sessioni attive negli ultimi 10 min (PS5/ludus-pc condivise): $act"
echo "ultimi commit:"; git log --oneline -5 | sed 's/^/  /'
echo "→ aree: tabella in CLAUDE.md · verifica: scripts/agent/verify.sh"
# Dopo una compattazione il riassunto perde i vincoli: si ristampano qui (matcher «compact»).
if grep -q '"source":"compact"\|"source": "compact"' <<<"$in"; then
  echo "## Dopo la compattazione: vincoli da rispettare"
  # prima sezione di vincoli che il CLAUDE.md del progetto ha (nomi diversi fra progetti)
  for h in 'Regole non negoziabili' 'Note architetturali importanti' 'Scelte e libertà' 'Convenzioni'; do
    grep -q "^## $h" CLAUDE.md && { sed -n "/^## $h/,/^## /p" CLAUDE.md | head -25; break; }
  done
fi
