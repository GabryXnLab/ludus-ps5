#!/usr/bin/env bash
# Apre in questo terminale, dal vivo, la sessione Claude Code dell'orchestratore di Ludus (`claude attach`); fra due
# sessioni dell'autopilota (pause, attese) mostra cosa sta facendo e aspetta la successiva.
#
#   scripts/agent/orchestratore.sh               # l'orchestratore dell'autopilota, o la sessione in background più recente
#   scripts/agent/orchestratore.sh --elenco      # le sessioni in background di Ludus, il loro stato e l'autopilota
#   scripts/agent/orchestratore.sh --no-aspetta  # esce subito se non c'è una sessione da aprire
#
# L'implementazione è comune a tutti i progetti (kit della ricetta ottimizza-claude). Dentro: ← torna alla vista degli
# agenti, Ctrl+Z alla shell; la sessione continua. ⚠️ Quello che si scrive lì arriva all'orchestratore come messaggio
# del proprietario.
root=$(cd "$(dirname "$(readlink -f "$0")")/../.." && pwd -P)
exec "$HOME/.claude/skills/ottimizza-claude/kit/orchestratore.sh" "$root" "$HOME/.cache/ludus-autopilota" "$@"
