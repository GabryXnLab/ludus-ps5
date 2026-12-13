#!/usr/bin/env bash
# chiama-proprietario.sh "<cosa serve, dove, quanto dura>" — avviso Telegram immediato al proprietario quando una voce
# ha bisogno delle sue mani (controller collegato, seduta di gioco, PS5 da accendere, conferma su ludus-pc). Stesso bot e topic
# delle notifiche dell'autopilota (kit/autopilota.sh, notify). Lo stesso testo parte al più una volta ogni 6 ore: due
# sessioni di fila sullo stesso blocco non lo ripetono. Esiste perché i residui restavano in PROSSIMO.md fino a fine fase.
set -euo pipefail
msg=${1:?testo dell avviso}
s=$HOME/secrets
[ -r "$s/telegram-ci-token" ] && [ -r "$s/telegram-chat-id" ] || { echo "segreti Telegram assenti: avviso non inviato"; exit 1; }
stamp=$HOME/.cache/ludus-chiamate/$(printf %s "$msg" | sha1sum | cut -c1-16)
mkdir -p "$(dirname "$stamp")"
if [ -f "$stamp" ] && [ $(( $(date +%s) - $(stat -c %Y "$stamp") )) -lt 21600 ]; then echo "già inviato da meno di 6 h"; exit 0; fi
chi=$(basename "$(git rev-parse --show-toplevel 2>/dev/null || pwd)")
# Comando per seguire l'autopilota di questo checkout (orchestratore-ludus, orchestratore-ludus-traccia-d).
segui=''; [ -x "$HOME/.local/bin/orchestratore-$chi" ] && segui=$'\n▶ segui: orchestratore-'"$chi"
args=(-sS -m 15 -o /dev/null -w '%{http_code}' --data-urlencode "chat_id=$(tr -d '[:space:]' < "$s/telegram-chat-id")"
      --data-urlencode "text=🎮 Ludus ($chi) ha bisogno di te: $msg$segui")
[ -r "$s/telegram-topic-sistema" ] && args+=(--data-urlencode "message_thread_id=$(tr -d '[:space:]' < "$s/telegram-topic-sistema")")
code=$(curl "${args[@]}" "https://api.telegram.org/bot$(tr -d '[:space:]' < "$s/telegram-ci-token")/sendMessage" || true)
[ "$code" = 200 ] && { touch "$stamp"; echo "inviato"; } || { echo "invio fallito (HTTP $code)"; exit 1; }
