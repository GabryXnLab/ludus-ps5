#!/usr/bin/env bash
# Hook PreToolUse su Bash: divieti di QUESTO progetto (quelli comuni a tutta la macchina li dà
# l'hook globale guard-bash-comune.sh). Zero token quando non scatta; il motivo torna all'agente.
input="$(cat)"
cmd="$(jq -r '.tool_input.command // empty' <<<"$input")"
[ -z "$cmd" ] && exit 0
deny() {
  jq -n --arg r "⛔ guard-bash: $1" '{hookSpecificOutput:{hookEventName:"PreToolUse",permissionDecision:"deny",permissionDecisionReason:$r}}'
  exit 0
}
bare="$(python3 ~/.claude/skills/ottimizza-claude/kit/strip-shell-text.py <<<"$cmd" 2>/dev/null || printf '%s' "$cmd")"

# Python: il repo usa uv (harness/), mai pip o poetry.
grep -qE '(^|[;&|(][[:space:]]*)(pip3?[[:space:]]+install|python3?[[:space:]]+-m[[:space:]]+pip[[:space:]]+install|poetry[[:space:]]+(add|install))\b' <<<"$bare" &&
  deny "il repo usa uv: \`uv add <pacchetto>\` / \`uv sync\` dentro harness/."

# Formattatori su file interi: riformattano tutto e rendono il diff illeggibile.
grep -qE '(cargo[[:space:]]+fmt|ruff[[:space:]]+format|black[[:space:]]|clang-format\b.*-i)' <<<"$bare" &&
  deny "niente formattatori automatici su file interi: lo stile è quello del file che modifichi."

# Segreti: chiavi API (DeepSeek, Jev) e credenziali PSN/registrazione della console non vanno in git.
# Si guardano solo gli argomenti di `git add`: un messaggio di commit o un heredoc che cita «registrazione» non è un file.
add="$(grep -oE 'git[[:space:]]+add[^;&|[:cntrl:]]*' <<<"$cmd")"
if [ -n "$add" ] && grep -qE '\.env\b|secrets/|\.key\b|regist[a-z_-]*\.(key|pem|txt|json)\b' <<<"$add"; then
  deny "file segreto (chiavi API, registrazione PS5): non si aggiunge a git."
fi

# Build lunghe senza timeout: il Bash chiude a 120 s e le sposta in background, poi seguono attese e rilanci.
if grep -qE '(^|[;&|(])[[:space:]]*(cargo[[:space:]]+(build|test)|cmake[[:space:]]+--build|flatpak-builder)\b' <<<"$bare" &&
   ! grep -qE '(^|[;&|(][[:space:]]*)timeout[[:space:]]+[0-9]' <<<"$bare"; then
  t="$(jq -r '.tool_input.timeout // 0' <<<"$input")"
  bg="$(jq -r '.tool_input.run_in_background // false' <<<"$input")"
  [ "$bg" != true ] && [ "$t" -lt 300000 ] &&
    deny "build/test lunghi senza timeout adeguato: rilancia lo stesso comando col parametro timeout: 600000 del Bash, in primo piano."
fi

# PS5 reale e condivisa: un agente di sviluppo non manda input alla console senza che il prompt lo chieda.
grep -qE '\bludus[[:space:]]+(pad|press|stick|macro|play)\b' <<<"$bare" && [ -z "${LUDUS_COLLAUDO:-}" ] &&
  deny "input alla PS5 vera: dichiaralo con LUDUS_COLLAUDO=1 (autorizzato, CLAUDE.md regola 2: niente azioni distruttive né acquisti)."
exit 0
